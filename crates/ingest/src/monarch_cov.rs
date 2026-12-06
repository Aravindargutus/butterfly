// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Coverage from a Monarch run's per-test profiles (#20).
//!
//! With `--coverage-profiles`, Monarch keeps each test's LLVM profile in a
//! directory of its own and records it in the results file with its size,
//! SHA-256, and whether it can be trusted (Monarch TOR §28). Monarch measures
//! nothing. Here Butterfly turns those profiles into the run's aggregate
//! coverage and one export per eligible test, with the same version-matched
//! `llvm-profdata` and `llvm-cov` the build uses, so the rest of ingest reads
//! them as it reads any coverage export and per-test exports (#41).
//!
//! What a profile must be to be used:
//!
//! - **Its test's own file.** The record's `file` is exactly
//!   `<sha256 of the test's identity>/<decimal pid>.profraw` (Monarch
//!   TOR-MON-292, 294). Two tests whose paths and digests were swapped would
//!   each match their own record while carrying the other's coverage; the
//!   directory name, computed here from the record's own identity, is what
//!   ties the file to the test.
//! - **The bytes checked are the bytes analysed.** It is read once, as a
//!   regular file and not through a link, its size and digest compared with
//!   the record, and those bytes written to a private copy that the tools
//!   read. A file changed after its check is never the one analysed.
//! - **In the aggregate** when collected, exited, and read as recorded.
//! - **Attributed to its test** only when also fork-free: a process created
//!   by `fork` keeps the test's profile name and can write its own counters
//!   into it (Monarch TOR-MON-303).

use anyhow::{bail, Context, Result};
use butterfly_model::limits::{self, Kind, Limits};
use butterfly_model::monarch::{TestCoverage, TestResults};
use butterfly_model::{ExternalTool, InputArtifact};
use sha2::{Digest, Sha256};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// What the profiles gave, for the rest of ingest.
pub struct Prepared {
    /// The private directory the copies and exports are in; removed when
    /// this is dropped.
    scratch: PathBuf,
    /// The aggregate: one `llvm-cov export` of the merge of every profile in
    /// it.
    pub coverage_json: PathBuf,
    /// One export per eligible test, with the test's identity.
    pub tests: Vec<(PathBuf, String)>,
    /// Per test, by its position in the results: what was made of its
    /// profile. `test_run` is filled in later, by the per-test attribution.
    pub decisions: Vec<TestCoverage>,
    /// The coverage binary and every profile read, for provenance.
    pub inputs: Vec<InputArtifact>,
    /// `llvm-profdata` and `llvm-cov`, as run.
    pub tools: Vec<(ExternalTool, Option<String>)>,
}

impl Drop for Prepared {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.scratch);
    }
}

fn sha_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

pub use butterfly_model::monarch::names_its_test;

/// A new directory only this user can enter, for the copies and exports.
fn private_dir() -> Result<PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    let base = std::path::absolute(std::env::temp_dir())?;
    for n in 0..64u32 {
        // Not guessable: anyone who can write in the temporary directory
        // could otherwise occupy every candidate name first (#21 review).
        let mut h = Sha256::new();
        h.update(std::process::id().to_le_bytes());
        h.update(n.to_le_bytes());
        h.update(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0).to_le_bytes());
        let here = 0u8;
        h.update((std::ptr::addr_of!(here) as usize).to_le_bytes());
        let tag: String = h.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect();
        let p = base.join(format!("butterfly-monarch-{tag}"));
        match std::fs::DirBuilder::new().mode(0o700).create(&p) {
            Ok(()) => return Ok(p),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e).with_context(|| format!("cannot create a private directory in {}", base.display())),
        }
    }
    bail!("no unused private directory name in {}", base.display())
}

/// How a profile could not be read where its record says it is.
enum Unread {
    /// Nothing at the test's directory or file.
    Missing,
    /// The test's directory is not a directory of its own inside the
    /// coverage directory (a link, or not a directory).
    Elsewhere,
    /// The file is there but could not be read as a regular file.
    Unreadable,
    /// Reading it would pass a size limit: the whole ingest stops, rather
    /// than leaving the profile out of the aggregate (#21 review).
    Limit(String),
}

/// Reads `<test dir>/<file>` in the coverage directory once, through
/// descriptors: the test's directory is opened relative to the coverage
/// directory and the file relative to it, neither through a link, so the
/// read cannot leave the coverage directory (#20 review).
fn read_profile(cov: &crate::fsauth::HeldDir, file: &str, lim: &Limits) -> Result<Vec<u8>, Unread> {
    let (test_dir, name) = file.split_once('/').expect("checked by names_its_test");
    let held = match cov.subdir(OsStr::new(test_dir)) {
        Ok(d) => d,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Unread::Missing),
        Err(_) => return Err(Unread::Elsewhere),
    };
    let f = match held.open_file(OsStr::new(name)) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Unread::Missing),
        // open_file refuses a symlink as `Other`: the profile is not the
        // file its record names, but one somewhere else
        Err(e) if e.kind() == std::io::ErrorKind::Other => return Err(Unread::Elsewhere),
        Err(_) => return Err(Unread::Unreadable),
    };
    let path = held.path().join(name);
    {
        use std::os::unix::fs::MetadataExt;
        match f.metadata() {
            Ok(m) if !m.is_file() => return Err(Unread::Unreadable),
            // A hard link is another name for a file that may be outside the
            // coverage directory; O_NOFOLLOW does not see it (#21 review).
            Ok(m) if m.nlink() > 1 => return Err(Unread::Elsewhere),
            Ok(_) => {}
            Err(_) => return Err(Unread::Unreadable),
        }
    }
    // A regular file of one name, opened: what can still fail is a limit,
    // or the read itself, and either stops the ingest.
    limits::read_bounded_from(f, &path, Kind::Coverage, lim).map_err(Unread::Limit)
}

/// Runs one of the LLVM tools, failing with its own diagnostics.
fn run_tool(tool: &Path, args: &[&OsStr], stdout_cap: u64) -> Result<Vec<u8>> {
    let bounds = crate::helper::Bounds::standard().with_stdout(stdout_cap);
    let (status, out, err) = crate::helper::run_any(tool, args, None, bounds).map_err(|e| anyhow::anyhow!("{}: {e}", tool.display()))?;
    if !status.success() {
        bail!("{} {} failed ({status}): {}", tool.display(), args.iter().map(|a| a.to_string_lossy()).collect::<Vec<_>>().join(" "), String::from_utf8_lossy(&err).trim());
    }
    Ok(out)
}

/// The inputs of a merge as `llvm-profdata merge --input-files` reads them:
/// one `<weight>,<path>` entry per line. Each carries weight 1, the plain
/// merge's, so that LLVM, which splits an entry at its first comma, reads a
/// comma inside a path as part of the path. LLVM also trims whitespace from
/// an entry's ends and skips one starting with `#`, so a path that a line
/// break or edge whitespace would change is refused rather than misread.
fn input_list(inputs: &[&Path]) -> Result<Vec<u8>> {
    use std::os::unix::ffi::OsStrExt;
    let mut out = Vec::new();
    for p in inputs {
        let b = p.as_os_str().as_bytes();
        let edge = |c: Option<&u8>| c.is_some_and(|&c| c.is_ascii_whitespace() || c == 0x0b);
        if b.is_empty() || b.iter().any(|&c| c == b'\n' || c == b'\r') || edge(b.first()) || edge(b.last()) {
            bail!("{:?}: a profile path that is empty, holds a line break, or begins or ends with whitespace cannot be listed for llvm-profdata", p);
        }
        out.extend_from_slice(b"1,");
        out.extend_from_slice(b);
        out.push(b'\n');
    }
    Ok(out)
}

/// Reads the profiles of `results` from `dir`, decides what each is used
/// for, and runs the tools. `binaries` are the build's instrumented binaries
/// (those discovery set aside from object analysis): the coverage binary is
/// the one whose SHA-256 is Monarch's executable digest.
pub fn prepare(results: &TestResults, dir: &Path, binaries: &[PathBuf], llvm_bin: Option<&Path>, lim: &Limits) -> Result<Prepared> {
    let Some(run) = &results.coverage_profiles else {
        bail!(
            "{}: --monarch-profiles is given, but this Monarch run recorded no coverage profiles (its header has no coverage_profiles); run Monarch with --coverage-profiles",
            results.path
        );
    };
    // The coverage binary: what Monarch ran, by digest, among the build's
    // instrumented binaries.
    // Its bytes are kept: the snapshot whose digest binds the run is the one
    // every export reads (#20 review).
    let mut binary: Option<(Vec<u8>, InputArtifact)> = None;
    for b in binaries {
        // found by discovery, so read as discovery reads: never through a
        // symlink or hard link (#21 review)
        let f = crate::fsauth::open_discovered(b).with_context(|| format!("{}: cannot be read as a single-name regular file", b.display()))?;
        let bytes = limits::read_bounded_from(f, b, Kind::Object, lim).map_err(|e| anyhow::anyhow!("{e}"))?;
        if sha_hex(&bytes) == results.executable_sha256 {
            let input = InputArtifact { role: "coverage-binary".into(), path: b.display().to_string(), sha256: results.executable_sha256.clone(), bytes: bytes.len() as u64 };
            binary = Some((bytes, input));
            break;
        }
    }
    let Some((binary_bytes, binary_input)) = binary else {
        bail!(
            "{}: the Monarch run is not bound to this build: no instrumented binary in it has Monarch's executable digest {} ({} examined: {})",
            results.path,
            results.executable_sha256,
            binaries.len(),
            binaries.iter().map(|b| b.display().to_string()).collect::<Vec<_>>().join(", ")
        );
    };

    // The guard that removes the private directory exists before anything
    // is written into it or can fail, so no copy is left behind (#20
    // review).
    let scratch = private_dir()?;
    let mut prepared = Prepared {
        scratch: scratch.clone(),
        coverage_json: scratch.join("coverage.json"),
        tests: Vec::new(),
        decisions: Vec::new(),
        inputs: vec![binary_input],
        tools: Vec::new(),
    };
    let binary = scratch.join("coverage-binary");
    std::fs::write(&binary, &binary_bytes).with_context(|| format!("cannot write {}", binary.display()))?;
    let cov_dir = crate::fsauth::HeldDir::open(dir).with_context(|| format!("cannot open the coverage directory {}", dir.display()))?;
    // Every profile is decided first, so a run with none usable is refused
    // with every test's reason, before any tool runs.
    let mut aggregate: Vec<PathBuf> = Vec::new();
    let mut eligible: Vec<(usize, PathBuf)> = Vec::new();
    for (i, t) in results.tests.iter().enumerate() {
        let p = t.coverage_profile.as_ref().expect("checked on parse: every test carries a profile under coverage_profiles");
        let mut decide = |reason: Option<&str>, in_aggregate: bool| {
            prepared.decisions.push(TestCoverage { in_aggregate, eligible: reason.is_none(), reason: reason.map(str::to_string), test_run: None });
        };
        match p.state.as_str() {
            "absent" => {
                decide(Some("absent"), false);
                continue;
            }
            "unreadable" => {
                decide(Some("unreadable"), false);
                continue;
            }
            _ => {}
        }
        if !names_its_test(&p.file, &t.id) {
            decide(Some("wrong-path"), false);
            continue;
        }
        // Decided before the read: a test that did not exit is never in the
        // aggregate, so its profile is not read or charged (#21 review).
        if !p.exited {
            decide(Some("not-exited"), false);
            continue;
        }
        let path = dir.join(&p.file);
        let bytes = match read_profile(&cov_dir, &p.file, lim) {
            Ok(b) => b,
            Err(Unread::Missing) => {
                decide(Some("missing-file"), false);
                continue;
            }
            Err(Unread::Elsewhere) => {
                decide(Some("wrong-path"), false);
                continue;
            }
            Err(Unread::Unreadable) => {
                decide(Some("digest-mismatch"), false);
                continue;
            }
            Err(Unread::Limit(e)) => bail!("{e}"),
        };
        if Some(bytes.len() as u64) != p.bytes || p.sha256.as_deref() != Some(sha_hex(&bytes).as_str()) {
            decide(Some("digest-mismatch"), false);
            continue;
        }
        let copy = scratch.join(format!("{i}.profraw"));
        std::fs::write(&copy, &bytes).with_context(|| format!("cannot write {}", copy.display()))?;
        prepared.inputs.push(InputArtifact { role: "monarch-profile".into(), path: path.display().to_string(), sha256: sha_hex(&bytes), bytes: bytes.len() as u64 });
        aggregate.push(copy.clone());
        if p.fork_free {
            decide(None, true);
            eligible.push((i, copy));
        } else {
            decide(Some("fork-free-not-established"), true);
        }
    }
    if aggregate.is_empty() {
        let reasons: Vec<String> = results.tests.iter().zip(&prepared.decisions).map(|(t, d)| format!("{}: {}", t.id, d.reason.as_deref().unwrap_or("?"))).collect();
        bail!(
            "{}: coverage is unavailable: the run declares coverage profiles (in {}), but none can be used, so there is nothing to measure from and no evidence is written. {}",
            results.path,
            run.directory,
            if reasons.is_empty() { "The run has no test records.".to_string() } else { reasons.join("; ") }
        );
    }

    let profdata = crate::objectcode::find_llvm_tool("llvm-profdata", llvm_bin)?;
    let cov = crate::objectcode::find_llvm_tool("llvm-cov", llvm_bin)?;
    for (name, path) in [("llvm-profdata", &profdata), ("llvm-cov", &cov)] {
        let (mut tool, caveat) = crate::provenance::identify(name, path);
        let bytes = limits::read_bounded(path, Kind::Object, lim).map_err(|e| anyhow::anyhow!("{e}"))?;
        tool.sha256 = Some(sha_hex(&bytes));
        prepared.tools.push((tool, caveat));
    }
    let cap = lim.cap(Kind::Coverage);
    let export = |profile: &Path, out: &Path| -> Result<()> {
        let instr = format!("-instr-profile={}", profile.display());
        let text = run_tool(&cov, &[OsStr::new("export"), OsStr::new("-format=text"), OsStr::new(&instr), binary.as_os_str()], cap)?;
        std::fs::write(out, text).with_context(|| format!("cannot write {}", out.display()))
    };
    // the binary as the build has it, not the private copy removed after
    let built = prepared.inputs[0].path.clone();
    // The inputs go in a list file, not on the command line: a large run's
    // profiles would pass the host's argument limit, and the merge would
    // then produce no coverage at all (review of 7515f80).
    let merge = |inputs: &[&Path], out: &Path| -> Result<()> {
        let list = out.with_extension("inputs");
        std::fs::write(&list, input_list(inputs)?).with_context(|| format!("cannot write {}", list.display()))?;
        let mut listed = std::ffi::OsString::from("--input-files=");
        listed.push(list.as_os_str());
        let args: Vec<&OsStr> = vec![OsStr::new("merge"), OsStr::new("-sparse"), listed.as_os_str(), OsStr::new("-o"), out.as_os_str()];
        run_tool(&profdata, &args, cap).map(|_| ()).with_context(|| {
            format!(
                "llvm-profdata could not read the profiles; a raw profile's format version must be one this llvm-profdata ({}) reads, so it must come from the toolchain that built {}",
                profdata.display(),
                built
            )
        })
    };
    let all = scratch.join("all.profdata");
    merge(&aggregate.iter().map(PathBuf::as_path).collect::<Vec<_>>(), &all)?;
    export(&all, &prepared.coverage_json)?;
    for (i, copy) in eligible {
        let data = scratch.join(format!("{i}.profdata"));
        merge(&[copy.as_path()], &data)?;
        let out = scratch.join(format!("{i}.json"));
        export(&data, &out)?;
        prepared.tests.push((out, results.tests[i].id.clone()));
    }
    Ok(prepared)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_names_its_own_test_exactly() {
        let id = "lim::clamp";
        let dir = sha_hex(id.as_bytes());
        assert!(names_its_test(&format!("{dir}/4242.profraw"), id));
        for bad in [
            format!("{}/4242.profraw", sha_hex(b"lim::other")),
            format!("{dir}/x.profraw"),
            format!("{dir}/.profraw"),
            format!("{dir}/4242.profdata"),
            format!("{dir}/sub/4242.profraw"),
            format!("../{dir}/4242.profraw"),
            format!("/{dir}/4242.profraw"),
            format!("{}/4242.profraw", dir.to_uppercase()),
        ] {
            assert!(!names_its_test(&bad, id), "{bad}");
        }
    }

    /// The merge's input list (review of 7515f80): every path, each on its
    /// own line with weight 1, however many there are; a comma stays in its
    /// path; a path the list format would change is refused.
    #[test]
    fn the_merge_inputs_are_listed_one_per_line() {
        let many: Vec<PathBuf> = (0..100_000).map(|i| PathBuf::from(format!("/tmp/butterfly-monarch-0123456789abcdef/{i}.profraw"))).collect();
        let refs: Vec<&Path> = many.iter().map(PathBuf::as_path).collect();
        let list = input_list(&refs).unwrap();
        let text = String::from_utf8(list).unwrap();
        assert_eq!(text.lines().count(), many.len());
        assert!(text.lines().zip(&many).all(|(l, p)| l == format!("1,{}", p.display())));
        assert_eq!(input_list(&[Path::new("/t/a,b/1.profraw")]).unwrap(), b"1,/t/a,b/1.profraw\n");
        assert_eq!(input_list(&[]).unwrap(), b"");
        for bad in ["/t/a\nb.profraw", "/t/a\rb.profraw", " /t/1.profraw", "/t/1.profraw ", "/t/1.profraw\t", "/t/1.profraw\u{b}", ""] {
            assert!(input_list(&[Path::new(bad)]).is_err(), "{bad:?}");
        }
    }

    /// The reads a profile's record cannot vouch for (#21 review): a hard
    /// link and a symlink are elsewhere, never read; a profile past a size
    /// limit stops the ingest rather than leaving the aggregate short.
    #[test]
    fn a_linked_or_oversized_profile_is_not_read_as_one() {
        let root = std::env::temp_dir().join(format!("bf-monarch-cov-unit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (cov, outside) = (root.join("cov"), root.join("outside"));
        std::fs::create_dir_all(cov.join("t")).unwrap();
        std::fs::write(&outside, b"secret").unwrap();
        std::fs::write(cov.join("t/1.profraw"), b"profile").unwrap();
        std::fs::hard_link(&outside, cov.join("t/2.profraw")).unwrap();
        std::os::unix::fs::symlink(&outside, cov.join("t/3.profraw")).unwrap();
        let held = crate::fsauth::HeldDir::open(&cov).unwrap();
        let big = 1 << 30;
        let roomy = Limits::new(big, big, big, big, big, big, big);
        assert_eq!(read_profile(&held, "t/1.profraw", &roomy).ok(), Some(b"profile".to_vec()));
        assert!(matches!(read_profile(&held, "t/2.profraw", &roomy), Err(Unread::Elsewhere)), "a hard link");
        assert!(matches!(read_profile(&held, "t/3.profraw", &roomy), Err(Unread::Elsewhere)), "a symlink");
        assert!(matches!(read_profile(&held, "t/4.profraw", &roomy), Err(Unread::Missing)));
        let tight = Limits::new(3, big, big, big, big, big, big);
        match read_profile(&held, "t/1.profraw", &tight) {
            Err(Unread::Limit(e)) => assert!(e.contains("BUTTERFLY_MAX_COVERAGE_MB"), "{e}"),
            _ => panic!("a profile past the limit stops the ingest"),
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}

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
    /// The test's directory (`dir`) or the file could not be read, with the
    /// system's word for why.
    Unreadable { dir: bool, why: String },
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
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => return Err(Unread::Unreadable { dir: true, why: e.to_string() }),
        Err(_) => return Err(Unread::Elsewhere),
    };
    let f = match held.open_file(OsStr::new(name)) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Unread::Missing),
        // open_file refuses a symlink as `Other`: the profile is not the
        // file its record names, but one somewhere else
        Err(e) if e.kind() == std::io::ErrorKind::Other => return Err(Unread::Elsewhere),
        Err(e) => return Err(Unread::Unreadable { dir: false, why: e.to_string() }),
    };
    let path = held.path().join(name);
    {
        use std::os::unix::fs::MetadataExt;
        match f.metadata() {
            Ok(m) if !m.is_file() => return Err(Unread::Unreadable { dir: false, why: "not a regular file".into() }),
            // A hard link is another name for a file that may be outside the
            // coverage directory; O_NOFOLLOW does not see it (#21 review).
            Ok(m) if m.nlink() > 1 => return Err(Unread::Elsewhere),
            Ok(_) => {}
            Err(e) => return Err(Unread::Unreadable { dir: false, why: e.to_string() }),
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

/// The coverage binary: what Monarch ran, by digest, among the build's
/// instrumented binaries, with its bytes -- the snapshot whose digest binds
/// the run is the one every export reads (#20 review). Refused, as ingest
/// refuses the run, when the run recorded no profiles or no binary is the
/// one it ran. `doctor` asks the same question before ingest does.
pub fn coverage_binary(results: &TestResults, binaries: &[PathBuf], lim: &Limits) -> Result<(Vec<u8>, InputArtifact)> {
    if results.coverage_profiles.is_none() {
        bail!(
            "{}: --monarch-profiles is given, but this Monarch run recorded no coverage profiles (its header has no coverage_profiles); run Monarch with --coverage-profiles",
            results.path
        );
    }
    for b in binaries {
        // found by discovery, so read as discovery reads: never through a
        // symlink or hard link (#21 review)
        let f = crate::fsauth::open_discovered(b).with_context(|| format!("{}: cannot be read as a single-name regular file", b.display()))?;
        let bytes = limits::read_bounded_from(f, b, Kind::Object, lim).map_err(|e| anyhow::anyhow!("{e}"))?;
        if sha_hex(&bytes) == results.executable_sha256 {
            let input = InputArtifact { role: "coverage-binary".into(), path: b.display().to_string(), sha256: results.executable_sha256.clone(), bytes: bytes.len() as u64 };
            return Ok((bytes, input));
        }
    }
    bail!(
        "{}: the Monarch run is not bound to this build: no instrumented binary in it has Monarch's executable digest {} ({} examined: {})",
        results.path,
        results.executable_sha256,
        binaries.len(),
        binaries.iter().map(|b| b.display().to_string()).collect::<Vec<_>>().join(", ")
    )
}

/// What `doctor` learns of a Monarch run whose profiles ingest would take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunCoverage {
    /// The instrumented binary the run executed, by digest.
    pub binary: PathBuf,
    /// How many tests' profiles go into the coverage, of all the run's tests.
    pub used: usize,
    pub tests: usize,
}

/// Why ingest would refuse a Monarch run's profiles as the coverage, in
/// ingest's words, and what to change, which depends on why: where no
/// test's profile can be used, one fix for each reason a test holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub reason: String,
    pub fixes: Vec<String>,
}

/// What `doctor` checks of a Monarch run before ingest makes coverage of it,
/// in ingest's order and with ingest's functions: the results file reads,
/// its run recorded profiles, an instrumented binary in the build is the one
/// the run executed, `profiles` opens as the coverage directory, and at
/// least one test's profile is there to use, read and checked against the
/// size and digest the run recorded. No tool runs, nothing is written, and
/// the run's commit is not compared with the source revision: that needs
/// the files the build used, which only ingest reads.
pub fn check_binding(results: &Path, profiles: &Path, binaries: &[PathBuf], lim: &Limits) -> std::result::Result<RunCoverage, Refusal> {
    let refuse = |e: anyhow::Error, fix: &str| Refusal { reason: format!("{e:#}"), fixes: vec![fix.to_string()] };
    // a limit is not another run's: the limit is what to change, whichever
    // it is -- the total budget as much as the results file's own cap
    // (review of 23e46aa, and of 30e4bed)
    let read_fix = |e: &str| {
        if limits::is_limit(e) {
            "raise the limit the reason names, or ingest a run whose results file is within it"
        } else {
            "give --monarch-results the run's own results file, as Monarch wrote it"
        }
    };
    let bytes = limits::read_bounded(results, Kind::Auxiliary, lim).map_err(|e| refuse(anyhow::anyhow!("{e}"), read_fix(&e)))?;
    let r = crate::monarch::parse(&bytes, &results.display().to_string(), &sha_hex(&bytes)).map_err(|e| refuse(anyhow::anyhow!("{e}"), read_fix("")))?;
    let (_, input) = coverage_binary(&r, binaries, lim).map_err(|e| match r.coverage_profiles {
        None => refuse(e, "run Monarch with --coverage-profiles, and ingest that run"),
        Some(_) if limits::is_limit(&format!("{e:#}")) => refuse(e, "raise the limit the reason names, or ingest a build whose instrumented binary is within it"),
        // none to examine: discovery leaves an object past its cap out of
        // the build's files without a word, so the fix that names the build
        // also names the limit
        Some(_) if binaries.is_empty() => refuse(
            e,
            "ingest the build the run executed, with its instrumented binary in it; discovery leaves out a binary larger than the object limit (BUTTERFLY_MAX_OBJECT_MB), so if the build holds one, raise that limit",
        ),
        Some(_) => refuse(e, "ingest the build the run executed, whose instrumented binary has the run's executable digest, or run Monarch on this build's instrumented binary"),
    })?;
    let run = r.coverage_profiles.as_ref().expect("coverage_binary refuses a run without profiles");
    // Whether the directory given is the run's own: then the fix is not to
    // give it, which is what was done, but what became of it (review of
    // 30e4bed).
    let own = same_place(profiles, Path::new(&run.directory));
    let elsewhere = format!("give --monarch-profiles the run's own coverage directory, which its results name: {}", run.directory);
    let cov_dir = open_profiles(profiles).map_err(|e| {
        let fix = match e.root_cause().downcast_ref::<std::io::Error>().map(std::io::Error::kind) {
            Some(std::io::ErrorKind::PermissionDenied) => format!("make {} readable to the user running butterfly", profiles.display()),
            Some(std::io::ErrorKind::NotFound) if own => {
                format!("the run's own coverage directory {} is not there: it was moved or removed since the run -- restore it, or run the tests again", run.directory)
            }
            _ => elsewhere.clone(),
        };
        refuse(e, &fix)
    })?;
    let (decisions, causes) =
        decide_profiles(&r, profiles, &cov_dir, lim, |_, _, _| Ok(())).map_err(|e| refuse(e, "raise the limit the reason names, or ingest a run whose profiles are within it"))?;
    let used = decisions.iter().filter(|d| d.in_aggregate).count();
    if used == 0 {
        return Err(Refusal { reason: format!("{:#}", none_usable(&r, &decisions, &causes)), fixes: none_usable_fixes(&r, &decisions, &causes, own) });
    }
    Ok(RunCoverage { binary: PathBuf::from(input.path), used, tests: decisions.len() })
}

/// Whether two names lead to the same directory: by device and inode where
/// both are there, and by the names, made absolute, where they are not.
fn same_place(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(x), Ok(y)) => (x.dev(), x.ino()) == (y.dev(), y.ino()),
        _ => matches!((std::path::absolute(a), std::path::absolute(b)), (Ok(x), Ok(y)) if x.components().eq(y.components())),
    }
}

/// What a test's reason does not say of why it has it, where that changes
/// what to do (review of 30e4bed).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Cause {
    /// The reason says it all.
    Reason,
    /// `wrong-path`: the results record the profile outside the test's own
    /// directory, so the results file is what is wrong, not the directory.
    Recorded,
    /// The profile (`digest-mismatch`: it could not be compared) or its
    /// test's directory (`wrong-path`) could not be read: the system's word.
    Unread(String),
}

/// The coverage directory, held open while its profiles are read from it.
/// A symlink as its last component is refused, as every input is (#20
/// review), so a directory that only links to the profiles is not one.
fn open_profiles(dir: &Path) -> Result<crate::fsauth::HeldDir> {
    crate::fsauth::HeldDir::open(dir).with_context(|| format!("cannot open the coverage directory {}", dir.display()))
}

/// Decides every test's profile as ingest decides it, before any tool runs:
/// read once from the coverage directory `cov_dir` (which is `dir`), bounded,
/// and compared with the size and digest the results record. Each profile
/// that goes into the aggregate is handed to `take` with its test's index,
/// its path and its bytes; the decisions come back in test order. `doctor`
/// takes nothing, ingest keeps a private copy of each. Beside each decision,
/// what its reason does not say ([`Cause`]).
fn decide_profiles(
    results: &TestResults,
    dir: &Path,
    cov_dir: &crate::fsauth::HeldDir,
    lim: &Limits,
    mut take: impl FnMut(usize, PathBuf, Vec<u8>) -> Result<()>,
) -> Result<(Vec<TestCoverage>, Vec<Cause>)> {
    let mut decisions = Vec::with_capacity(results.tests.len());
    let mut causes = Vec::with_capacity(results.tests.len());
    for (i, t) in results.tests.iter().enumerate() {
        let p = t.coverage_profile.as_ref().expect("checked on parse: every test carries a profile under coverage_profiles");
        let mut decide = |reason: Option<&str>, in_aggregate: bool, cause: Cause| {
            decisions.push(TestCoverage { in_aggregate, eligible: reason.is_none(), reason: reason.map(str::to_string), test_run: None });
            causes.push(cause);
        };
        match p.state.as_str() {
            "absent" => {
                decide(Some("absent"), false, Cause::Reason);
                continue;
            }
            "unreadable" => {
                decide(Some("unreadable"), false, Cause::Reason);
                continue;
            }
            _ => {}
        }
        if !names_its_test(&p.file, &t.id) {
            decide(Some("wrong-path"), false, Cause::Recorded);
            continue;
        }
        // Decided before the read: a test that did not exit is never in the
        // aggregate, so its profile is not read or charged (#21 review).
        if !p.exited {
            decide(Some("not-exited"), false, Cause::Reason);
            continue;
        }
        let bytes = match read_profile(cov_dir, &p.file, lim) {
            Ok(b) => b,
            Err(Unread::Missing) => {
                decide(Some("missing-file"), false, Cause::Reason);
                continue;
            }
            Err(Unread::Elsewhere) => {
                decide(Some("wrong-path"), false, Cause::Reason);
                continue;
            }
            Err(Unread::Unreadable { dir, why }) => {
                decide(Some(if dir { "wrong-path" } else { "digest-mismatch" }), false, Cause::Unread(why));
                continue;
            }
            Err(Unread::Limit(e)) => bail!("{e}"),
        };
        if Some(bytes.len() as u64) != p.bytes || p.sha256.as_deref() != Some(sha_hex(&bytes).as_str()) {
            decide(Some("digest-mismatch"), false, Cause::Reason);
            continue;
        }
        take(i, dir.join(&p.file), bytes)?;
        if p.fork_free {
            decide(None, true, Cause::Reason);
        } else {
            decide(Some("fork-free-not-established"), true, Cause::Reason);
        }
    }
    Ok((decisions, causes))
}

/// The reasons a profile is not used, in the order their fixes are given.
const NOT_USED: [&str; 6] = ["missing-file", "wrong-path", "digest-mismatch", "not-exited", "absent", "unreadable"];

/// The tests each reason holds, by id and with their [`Cause`]: in
/// [`NOT_USED`]'s order, and any other reason after, as first held.
fn by_reason<'a>(results: &'a TestResults, decisions: &'a [TestCoverage], causes: &'a [Cause]) -> Vec<(&'a str, Vec<(&'a str, &'a Cause)>)> {
    let mut groups: Vec<(&str, Vec<(&str, &Cause)>)> = Vec::new();
    for ((t, d), c) in results.tests.iter().zip(decisions).zip(causes) {
        let reason = d.reason.as_deref().unwrap_or("?");
        match groups.iter_mut().find(|(r, _)| *r == reason) {
            Some((_, ids)) => ids.push((&t.id, c)),
            None => groups.push((reason, vec![(&t.id, c)])),
        }
    }
    groups.sort_by_key(|(r, _)| NOT_USED.iter().position(|n| n == r).unwrap_or(NOT_USED.len()));
    groups
}

/// How many of `tests` could not be read, and the system's word for the
/// first.
fn unread<'a>(tests: &[(&str, &'a Cause)]) -> Option<(usize, &'a str)> {
    let whys: Vec<&str> = tests.iter().filter_map(|(_, c)| if let Cause::Unread(why) = c { Some(why.as_str()) } else { None }).collect();
    whys.first().map(|w| (whys.len(), *w))
}

/// The refusal of a run none of whose profiles can be used: the tests each
/// reason holds, the first five named and the rest counted. Every test's
/// reason, one by one, made a refusal of 1.3 KB for a run of 16 tests
/// (review of 23e46aa).
///
/// Those that could not be read are said so, with the system's word: they
/// were counted as changed or misplaced, and the only fix offered was
/// another directory (review of 30e4bed).
fn none_usable(results: &TestResults, decisions: &[TestCoverage], causes: &[Cause]) -> anyhow::Error {
    let run = results.coverage_profiles.as_ref().expect("coverage_binary refuses a run without profiles");
    let groups: Vec<String> = by_reason(results, decisions, causes)
        .into_iter()
        .map(|(reason, tests)| {
            let ids: Vec<&str> = tests.iter().map(|(id, _)| *id).collect();
            let (first, rest) = ids.split_at(ids.len().min(5));
            let more = if rest.is_empty() { String::new() } else { format!(", and {} more", rest.len()) };
            let unreadable = unread(&tests).map(|(n, why)| format!(", {n} of them unreadable: {why}")).unwrap_or_default();
            format!("{reason}: {} test(s) ({}{more}){unreadable}", ids.len(), first.join(", "))
        })
        .collect();
    anyhow::anyhow!(
        "{}: coverage is unavailable: the run declares coverage profiles (in {}), but none can be used, so there is nothing to measure from and no evidence is written. {}",
        results.path,
        run.directory,
        if groups.is_empty() { "The run has no test records.".to_string() } else { groups.join("; ") }
    )
}

/// What to change when no profile can be used: a fix for each reason a test
/// holds, in [`NOT_USED`]'s order, and within a reason for each [`Cause`]
/// its tests have. The fix for a profile missing from the directory given
/// was offered whatever the reason, naming the directory already given
/// (review of 23e46aa); and still named it where the directory given was
/// the run's own, a record naming another test's path was a directory's
/// fault, and an unreadable profile a changed one (review of 30e4bed).
/// `own`: the directory given is the run's own.
fn none_usable_fixes(results: &TestResults, decisions: &[TestCoverage], causes: &[Cause], own: bool) -> Vec<String> {
    let run = results.coverage_profiles.as_ref().expect("coverage_binary refuses a run without profiles");
    let mut fixes = Vec::new();
    for (reason, tests) in by_reason(results, decisions, causes) {
        let has = |want: fn(&Cause) -> bool| tests.iter().any(|(_, c)| want(c));
        let mut fix = |text: String| fixes.push(format!("{reason}: {text}"));
        match reason {
            "missing-file" if own => fix(format!(
                "the run's own coverage directory {} no longer holds these tests' profiles: they were moved or removed since the run -- restore them, or run the tests again",
                run.directory
            )),
            "wrong-path" | "digest-mismatch" => {
                if reason == "wrong-path" && has(|c| *c == Cause::Recorded) {
                    fix("the results record a profile outside its test's own directory, where Monarch never writes one: give --monarch-results the run's own results file, as Monarch wrote it".into());
                }
                if has(|c| *c == Cause::Reason) {
                    fix(if reason == "wrong-path" {
                        "give --monarch-profiles the run's own coverage directory as Monarch wrote it: a profile behind a link, or with more than one name, is not the file the run wrote".into()
                    } else {
                        "the profiles are not as the run recorded them -- changed since, or another run's: give --monarch-profiles this run's own coverage directory, unchanged, or run the tests again".into()
                    });
                }
                if let Some((n, why)) = unread(&tests) {
                    fix(format!("{n} could not be read ({why}): make the coverage directory and its profiles readable to the user running butterfly"));
                }
            }
            "not-exited" => {
                fix("a test that did not exit -- it crashed, or was stopped at its timeout -- leaves no complete profile: make the tests exit, and run them again".into())
            }
            "absent" | "unreadable" => fix("Monarch found no profile it could read after these tests: run them again with the instrumented binary and --coverage-profiles".into()),
            _ => fix(format!("give --monarch-profiles the run's own coverage directory, which its results name: {}", run.directory)),
        }
    }
    fixes
}

/// Reads the profiles of `results` from `dir`, decides what each is used
/// for, and runs the tools. `binaries` are the build's instrumented binaries
/// (those discovery set aside from object analysis): the coverage binary is
/// the one whose SHA-256 is Monarch's executable digest.
pub fn prepare(results: &TestResults, dir: &Path, binaries: &[PathBuf], llvm_bin: Option<&Path>, lim: &Limits) -> Result<Prepared> {
    let (binary_bytes, binary_input) = coverage_binary(results, binaries, lim)?;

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
    let cov_dir = open_profiles(dir)?;
    // Every profile is decided first, so a run with none usable is refused
    // with every test's reason, before any tool runs.
    let mut aggregate: Vec<PathBuf> = Vec::new();
    let mut copies: Vec<(usize, PathBuf)> = Vec::new();
    let causes;
    (prepared.decisions, causes) = decide_profiles(results, dir, &cov_dir, lim, |i, path, bytes| {
        let copy = scratch.join(format!("{i}.profraw"));
        std::fs::write(&copy, &bytes).with_context(|| format!("cannot write {}", copy.display()))?;
        prepared.inputs.push(InputArtifact { role: "monarch-profile".into(), path: path.display().to_string(), sha256: sha_hex(&bytes), bytes: bytes.len() as u64 });
        aggregate.push(copy.clone());
        copies.push((i, copy));
        Ok(())
    })?;
    if aggregate.is_empty() {
        return Err(none_usable(results, &prepared.decisions, &causes));
    }
    // the profiles that are their tests' own: in the aggregate, and fork-free
    let eligible: Vec<(usize, PathBuf)> = copies.into_iter().filter(|(i, _)| prepared.decisions[*i].eligible).collect();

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

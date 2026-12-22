// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `butterfly prepare`: Butterfly's own builds of an analysis build
//! (Module 03; BF-SETUP-010, -028, -033).
//!
//! The engineer's build -- the analysis build, configured with
//! `CMAKE_EXPORT_COMPILE_COMMANDS=ON` -- is never reconfigured or written
//! to. Its `CMakeCache.txt` becomes a seed: every entry but the INTERNAL
//! and STATIC ones, with its type and exact value, set with FORCE. From it
//! `prepare` makes two builds, with the analysis build's own `cmake` and
//! generator, in folders named after the SHA-256 of the seed, `<builds>`
//! being `<checkout>-builds` beside the checkout unless given:
//!
//! * `<builds>/ref-<12 hex>`, the **reference build**: the analysis build's
//!   settings as they are;
//! * `<builds>/cov-<12 hex>`, the **coverage build**: the same, with only the
//!   coverage options added (`-fprofile-instr-generate -fcoverage-mapping`
//!   on the C and C++ flags, `-fprofile-instr-generate` on the linker
//!   flags).
//!
//! Both are configured with Butterfly's compiler and linker launchers
//! (`butterfly record-step`), checked through CMake's File API to write
//! every target's outputs inside their own folder before anything is built,
//! and built in full; each keeps the record of its steps
//! (`butterfly-steps.json`). A folder of that name is used again only when
//! its cache holds every seeded entry with the seeded value; otherwise it is
//! left as it is and the conflict named. The analysis build and the
//! checkout are compared before and after: a change to either fails the
//! preparation.
//!
//! The coverage build records which analysis and reference builds it was
//! prepared with (`butterfly-coverage.json`), so a collection there carries
//! both records into its run, and ingest shows from them whether the
//! coverage can be transferred to the analysis executable (see
//! `butterfly_ingest::equivalence`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use serde_json::json;

use butterfly_ingest::equivalence::{Step, Steps, INSTRUMENTATION, PROOF_REVISION, STEPS_SCHEMA};

/// The file in a coverage build naming the analysis build it was prepared
/// from.
pub const MARKER: &str = "butterfly-coverage.json";

pub struct Options {
    /// The seed SHA-256 the approved plan names, if any: a preparation of
    /// other settings is refused.
    pub seed: Option<String>,
    /// The engineer's configured analysis build.
    pub analysis: PathBuf,
    /// Where coverage builds are kept; `<checkout>-builds` when `None`.
    pub builds: Option<PathBuf>,
}

/// One cache entry: name, type, value.
type Entry = (String, String, String);

/// The entries of a `CMakeCache.txt`, as written: comments and blank lines
/// left out.
fn entries(cache: &str) -> Vec<Entry> {
    cache
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("//") && !l.trim().is_empty())
        .filter_map(|l| {
            let (key, value) = l.split_once('=')?;
            let (name, ty) = key.split_once(':')?;
            Some((name.to_string(), ty.to_string(), unquote(value).to_string()))
        })
        .collect()
}

/// A cache value as CMake reads it: one enclosing pair of single quotes,
/// which CMake writes around a value ending in a space, taken off.
pub(crate) fn unquote(v: &str) -> &str {
    match v.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')) {
        Some(inner) if v.len() >= 2 => inner,
        _ => v,
    }
}

/// `v` as a CMake bracket argument: read literally, spaces, semicolons,
/// quotes and backslashes included.
fn bracket(v: &str) -> String {
    // the first `]=*]` closing it must be the one appended
    let mut eq = String::new();
    while format!("{v}]{eq}]").find(&format!("]{eq}]")) != Some(v.len()) {
        eq.push('=');
    }
    format!("[{eq}[{v}]{eq}]")
}

/// The seed, its entries in name order: the analysis build's settings,
/// with the coverage options added when `coverage`.
pub(crate) fn seed(cache: &str, coverage: bool) -> (String, Vec<Entry>) {
    let mut kept: Vec<Entry> = entries(cache).into_iter().filter(|(_, ty, _)| ty != "INTERNAL" && ty != "STATIC").collect();
    let append = |e: &mut Vec<Entry>, name: &str, ty: &str, add: &str| match e.iter_mut().find(|(n, _, _)| n == name) {
        Some((_, _, v)) => *v = if v.is_empty() { add.to_string() } else { format!("{v} {add}") },
        None => e.push((name.into(), ty.into(), add.into())),
    };
    let compile = INSTRUMENTATION.join(" ");
    if coverage {
        for lang in ["C", "CXX"] {
            if kept.iter().any(|(n, _, _)| n == &format!("CMAKE_{lang}_COMPILER")) {
                append(&mut kept, &format!("CMAKE_{lang}_FLAGS"), "STRING", &compile);
            }
        }
        for kind in ["EXE", "SHARED", "MODULE"] {
            append(&mut kept, &format!("CMAKE_{kind}_LINKER_FLAGS"), "STRING", INSTRUMENTATION[0]);
        }
    }
    kept.retain(|(n, _, _)| n != "CMAKE_EXPORT_COMPILE_COMMANDS");
    kept.push(("CMAKE_EXPORT_COMPILE_COMMANDS".into(), "BOOL".into(), "ON".into()));
    kept.sort();
    let mut text = String::from(if coverage {
        "# butterfly coverage seed 2: the analysis build's cache (INTERNAL and STATIC entries left out),\n# with only the coverage options and the compile-commands export added.\n"
    } else {
        "# butterfly reference seed 2: the analysis build's cache (INTERNAL and STATIC entries left out),\n# with only the compile-commands export added.\n"
    });
    for (name, ty, value) in &kept {
        // `set(... CACHE <type>)` takes BOOL, FILEPATH, PATH and STRING; an
        // entry given on the command line without a type is a STRING
        let ty = if ty == "UNINITIALIZED" { "STRING" } else { ty };
        text.push_str(&format!("set({name} {} CACHE {ty} \"\" FORCE)\n", bracket(value)));
    }
    (text, kept)
}

/// The checkout the sources are in, or the source folder outside one.
fn checkout(home: &Path) -> PathBuf {
    Command::new("git")
        .current_dir(home)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
        .and_then(|t| std::fs::canonicalize(t).ok())
        .unwrap_or_else(|| std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf()))
}

/// Where coverage builds are kept by default: `<checkout>-builds` beside
/// the checkout.
fn default_builds(top: &Path) -> PathBuf {
    let name = top.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "project".into());
    top.with_file_name(format!("{name}-builds"))
}

/// Why the analysis build cannot be prepared for coverage, if it cannot.
fn refusal(analysis: &Path, value: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let generator = value("CMAKE_GENERATOR").unwrap_or_default();
    if generator != "Unix Makefiles" && generator != "Ninja" {
        return Some(format!(
            "the analysis build uses the {generator:?} generator: Butterfly prepares coverage for single-configuration Unix Makefiles and Ninja builds; run the tests by hand for another"
        ));
    }
    // what CMake decided when it configured the build (a toolchain file
    // naming another system, or CMAKE_SYSTEM_NAME given), as it wrote it
    if value("CMAKE_CROSSCOMPILING").is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1" || v.eq_ignore_ascii_case("on")) || cross_compiling(analysis) {
        return Some(
            "the analysis build cross-compiles (CMake configured it for another system than this computer's): Butterfly cannot run its tests here, and does not prepare coverage for it in this version"
                .into(),
        );
    }
    if !value("CMAKE_EXPORT_COMPILE_COMMANDS").is_some_and(|v| ["ON", "TRUE", "1", "YES"].contains(&v.to_ascii_uppercase().as_str()))
        || !analysis.join("compile_commands.json").is_file()
    {
        return Some(format!(
            "the analysis build exports no compile commands, which Butterfly reads to bind what it compiles: configure it with -DCMAKE_EXPORT_COMPILE_COMMANDS=ON (cmake -S <source> -B {} -DCMAKE_EXPORT_COMPILE_COMMANDS=ON) and build it, then prepare again",
            analysis.display()
        ));
    }
    for lang in ["C", "CXX"] {
        if value(&format!("CMAKE_{lang}_FLAGS")).is_some_and(|f| butterfly_ingest::equivalence::shell_words(&f).iter().any(|w| INSTRUMENTATION.contains(&w.as_str()))) {
            return Some(format!(
                "the analysis build is already built for coverage (CMAKE_{lang}_FLAGS holds the coverage options): collect from it directly, or prepare from a build without them"
            ));
        }
    }
    for lang in ["C", "CXX"] {
        for step in ["COMPILER", "LINKER"] {
            let key = format!("CMAKE_{lang}_{step}_LAUNCHER");
            if let Some(l) = value(&key) {
                return Some(format!(
                    "the analysis build sets {key} ({l}): Butterfly records each compile and link of its own builds through a launcher of its own, and does not run another; prepare from a build without one"
                ));
            }
        }
    }
    for lang in ["C", "CXX"] {
        if let Some(why) = value(&format!("CMAKE_{lang}_COMPILER")).and_then(|c| wrapper(&c)) {
            return Some(format!("the analysis build's CMAKE_{lang}_COMPILER {why}: Butterfly records each compile through a launcher of its own and does not run it through another program; prepare from a build configured with the LLVM clang itself"));
        }
    }
    let cc = value("CMAKE_C_COMPILER").or_else(|| value("CMAKE_CXX_COMPILER")).unwrap_or_default();
    let (version, _) = crate::collect::identify_compiler(&cc);
    if version.is_none() {
        return Some(format!("the analysis build is compiled by {cc:?}, which is not an LLVM clang: automatic coverage needs Clang"));
    }
    if [analysis.display().to_string(), value("CMAKE_HOME_DIRECTORY").unwrap_or_default()].iter().any(|p| p.contains('%')) {
        return Some("a path of the project or its build contains '%', which LLVM's profile file names cannot carry: move it".into());
    }
    None
}

/// Whether CMake configured `analysis` for another system: what it wrote in
/// `CMakeFiles/<version>/CMakeSystem.cmake`.
fn cross_compiling(analysis: &Path) -> bool {
    let Ok(rd) = std::fs::read_dir(analysis.join("CMakeFiles")) else { return false };
    rd.flatten().any(|e| {
        std::fs::read_to_string(e.path().join("CMakeSystem.cmake"))
            .is_ok_and(|t| t.lines().any(|l| l.trim().replace(' ', "").eq_ignore_ascii_case("set(CMAKE_CROSSCOMPILING\"TRUE\")")))
    })
}

/// Why a compiler is a wrapper, if it is: a compiler cache or distributor
/// (ccache, sccache, distcc, icecc), however it is reached, or a script.
fn wrapper(compiler: &str) -> Option<String> {
    let p = if compiler.contains('/') {
        PathBuf::from(compiler)
    } else {
        std::env::var_os("PATH").and_then(|path| std::env::split_paths(&path).map(|d| d.join(compiler)).find(|p| p.is_file()))?
    };
    let real = std::fs::canonicalize(&p).ok()?;
    let name = real.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    if ["ccache", "sccache", "distcc", "icecc"].iter().any(|w| name.contains(w)) {
        return Some(format!("is {name} ({}), a compiler cache or distributor", real.display()));
    }
    let mut head = [0u8; 2];
    let script = std::fs::File::open(&real).and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head)).is_ok() && &head == b"#!";
    script.then(|| format!("is a script ({}) that runs the compiler", real.display()))
}

/// What preparing an analysis build would do, read without writing
/// anything: the seed and the folder it goes to.
pub(crate) struct Resolved {
    pub analysis: PathBuf,
    pub cmake: PathBuf,
    pub home: PathBuf,
    pub generator: String,
    /// The seeds of the reference and coverage builds.
    pub reference_text: String,
    pub text: String,
    pub seed_sha: String,
    pub reference_seeded: Vec<Entry>,
    pub seeded: Vec<Entry>,
    pub reference: PathBuf,
    pub cov: PathBuf,
    pub checkout: PathBuf,
    /// The analysis build as its cache and the file system spell it.
    pub analysis_spellings: Vec<String>,
}

/// `text` with the analysis build, wherever it names it as a folder or a
/// path in it, replaced by `to`.
fn rebase(text: &str, from: &[String], to: &Path) -> String {
    let to = to.display().to_string();
    let mut out = text.to_string();
    for f in from {
        let mut done = String::with_capacity(out.len());
        let mut rest = out.as_str();
        while let Some(k) = rest.find(f.as_str()) {
            let after = rest[k + f.len()..].chars().next();
            done.push_str(&rest[..k]);
            if after.is_none_or(|c| matches!(c, '/' | ';' | ']' | '"' | '\n' | ' ')) {
                done.push_str(&to);
            } else {
                done.push_str(f);
            }
            rest = &rest[k + f.len()..];
        }
        done.push_str(rest);
        out = done;
    }
    out
}

/// The coverage build of `analysis`, or why there can be none: what
/// `prepare` checks before writing, and what init shows in its plan.
pub(crate) fn resolve(analysis: &Path, builds: Option<&Path>) -> Result<Resolved, String> {
    let analysis = std::fs::canonicalize(analysis).map_err(|e| format!("the analysis build {}: {e}", analysis.display()))?;
    let cache = std::fs::read_to_string(analysis.join("CMakeCache.txt")).map_err(|_| format!("{} is not a configured CMake build (no CMakeCache.txt)", analysis.display()))?;
    let all = entries(&cache);
    let value = |k: &str| all.iter().find(|(n, _, _)| n == k).map(|(_, _, v)| v.clone()).filter(|v| !v.is_empty());
    if let Some(why) = refusal(&analysis, &value) {
        return Err(why);
    }
    let (cmake, home, generator) = match (value("CMAKE_COMMAND"), value("CMAKE_HOME_DIRECTORY"), value("CMAKE_GENERATOR")) {
        (Some(c), Some(h), Some(g)) => (PathBuf::from(c), PathBuf::from(h), g),
        _ => return Err("the analysis build's cache names no CMAKE_COMMAND, CMAKE_HOME_DIRECTORY or CMAKE_GENERATOR".into()),
    };
    // the sources it configures are part of what the folder is named by: two
    // projects with equal settings never share a coverage build
    let (mut text, seeded) = seed(&cache, true);
    let (mut reference_text, reference_seeded) = seed(&cache, false);
    for t in [&mut text, &mut reference_text] {
        t.insert_str(0, &format!("# source: {}\n", home.display()));
    }
    let seed_sha = crate::collect::sha256_hex(text.as_bytes());
    let checkout = checkout(&home);
    let builds = match builds {
        Some(b) => {
            // a `..` is resolved by the file system only once the folder is
            // made, after the check (self-review of dca5b00, P1-2)
            if b.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
                return Err(format!("--builds {} contains '..': give the folder without it", b.display()));
            }
            let b = std::path::absolute(b).map_err(|e| format!("{}: {e}", b.display()))?;
            // its nearest existing folder, as the file system resolves it
            let mut base = b.clone();
            let mut rest = Vec::new();
            while !base.exists() {
                let Some(name) = base.file_name().map(|n| n.to_os_string()) else { break };
                rest.push(name);
                base.pop();
            }
            let mut b = std::fs::canonicalize(&base).unwrap_or(base);
            b.extend(rest.iter().rev());
            b
        }
        None => default_builds(&checkout),
    };
    if [analysis.as_path(), builds.as_path()].iter().any(|p| p.display().to_string().contains('%')) {
        return Err("a path of the build or its coverage folder contains '%', which LLVM's profile file names cannot carry".into());
    }
    // the launcher is given to CMake as a list, which ';' separates
    let me = std::env::current_exe().map(|m| m.display().to_string()).unwrap_or_default();
    if builds.display().to_string().contains(';') || me.contains(';') {
        return Err(format!(
            "the coverage folder {} or Butterfly's own path {me} contains ';', which CMake reads as a list separator in the launcher Butterfly records the builds with",
            builds.display()
        ));
    }
    if builds.starts_with(&checkout) || builds.starts_with(&analysis) {
        return Err(format!(
            "{} is inside {}: coverage builds are kept outside the checkout and the analysis build; give --builds a folder beside them",
            builds.display(),
            if builds.starts_with(&analysis) { analysis.display() } else { checkout.display() }
        ));
    }
    // a setting that names the analysis build (an output folder, CMake's
    // own FETCHCONTENT_BASE_DIR) names each of Butterfly's builds in its
    // place, so neither reads or writes there (reviews of 2492bfb, P1-E,
    // and 52dc4e1, P2-1)
    let mut analysis_spellings = vec![analysis.display().to_string()];
    analysis_spellings.extend(value("CMAKE_CACHEFILE_DIR"));
    for a in analysis_spellings.clone() {
        if let Some(rest) = ["/private/tmp/", "/private/var/"].iter().find(|x| a.starts_with(*x)).map(|_| a["/private".len()..].to_string()) {
            analysis_spellings.push(rest);
        }
    }
    analysis_spellings.sort_by_key(|s| std::cmp::Reverse(s.len()));
    analysis_spellings.dedup();
    if isolation_tool().is_none() {
        return Err(
            "this computer offers no way to stop the project's CMake code from writing into the checkout or the analysis build while Butterfly builds it: on Linux install bubblewrap (bwrap); on macOS /usr/bin/sandbox-exec is needed"
                .into(),
        );
    }
    let cov = builds.join(format!("cov-{}", &seed_sha[..12]));
    let reference = builds.join(format!("ref-{}", &seed_sha[..12]));
    Ok(Resolved { analysis_spellings, analysis, cmake, home, generator, reference_text, text, seed_sha, reference_seeded, seeded, reference, cov, checkout })
}

/// `butterfly prepare`. Returns the exit status: 0 prepared, 2 refused
/// (nothing marked prepared), 3 the configuration or the build failed, or
/// the analysis build or the checkout changed while it ran.
pub fn run(o: &Options) -> Result<i32> {
    let r = match resolve(&o.analysis, o.builds.as_deref()) {
        Ok(r) => r,
        Err(why) => {
            eprintln!("refused    {why}");
            eprintln!("nothing was written");
            return Ok(2);
        }
    };
    if let Some(want) = o.seed.as_deref().map(|s| s.trim_start_matches("sha256:")) {
        if want != r.seed_sha {
            eprintln!(
                "refused    the analysis build's settings changed since the plan was made (seed SHA-256 {} now, {} planned): run butterfly init again for a plan of these settings",
                r.seed_sha, want
            );
            eprintln!("nothing was written");
            return Ok(2);
        }
    }
    let builds = r.cov.parent().expect("a coverage build is in its builds folder").to_path_buf();
    eprintln!("analysis   {} ({}, compile commands exported)", r.analysis.display(), r.generator);
    eprintln!(
        "seed       {} cache entries, SHA-256 {} (the reference build has the analysis build's settings; the coverage build adds only the coverage options)",
        r.seeded.len(),
        r.seed_sha
    );
    // a folder of either build's name that is not this seed's is left as it
    // is, untouched, before anything is written (review of the matrix r1,
    // B04)
    for (dir, seeded) in [(&r.reference, &r.reference_seeded), (&r.cov, &r.seeded)] {
        if let Some(why) = conflict(&r, dir, seeded) {
            eprintln!("refused    {why}");
            eprintln!("nothing was built");
            return Ok(2);
        }
    }
    // a preparation that does not finish leaves nothing marked prepared
    // (review of 2492bfb, P2-1)
    let _ = std::fs::remove_file(r.cov.join(MARKER));
    let before = (snapshot(&r), checkout_state(&r.checkout));
    std::fs::create_dir_all(&builds).with_context(|| format!("cannot create {}", builds.display()))?;
    // where it is, now that it exists: a link to the checkout or the
    // analysis build is refused too
    let real = std::fs::canonicalize(&builds)?;
    if real.starts_with(&r.checkout) || real.starts_with(&r.analysis) {
        eprintln!("refused    {} is {}, inside the checkout or the analysis build: give --builds a folder beside them", builds.display(), real.display());
        return Ok(2);
    }
    // kept from writing: the checkout, the analysis build, and where a link
    // in either leads (review of 52dc4e1, P1-3)
    let mut guarded: Vec<PathBuf> = vec![r.checkout.clone(), r.analysis.clone()];
    for target in link_targets(&r.checkout).into_iter().chain(link_targets(&r.analysis)) {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        if real.starts_with(&target) || home.starts_with(&target) || std::env::temp_dir().starts_with(&target) || target.parent().is_none() {
            eprintln!(
                "refused    a link in the checkout or the analysis build leads to {}, which holds Butterfly's builds, the home folder or the temporary folder: Butterfly cannot keep the project from writing there. Remove the link, or give --builds a folder outside it",
                target.display()
            );
            return Ok(2);
        }
        if !guarded.iter().any(|g| target.starts_with(g)) {
            guarded.push(target);
        }
    }
    let guard: Vec<&Path> = guarded.iter().map(PathBuf::as_path).collect();
    for (which, dir, text) in [("reference", &r.reference, &r.reference_text), ("coverage", &r.cov, &r.text)] {
        let code = build(&r, which, dir, text, &guard)?;
        if code != 0 {
            return Ok(code);
        }
    }
    // nothing of Butterfly's can write there; a change seen now is another
    // program's (an editor, a redirect into the checkout), named so the
    // engineer knows (review of 52dc4e1, P2-4)
    let after = (snapshot(&r), checkout_state(&r.checkout));
    if after != before {
        let mut changed: Vec<String> = Vec::new();
        for (p, s) in &after.0 {
            if before.0.get(p) != Some(s) {
                changed.push(p.display().to_string());
            }
        }
        changed.extend(before.0.keys().filter(|p| !after.0.contains_key(*p)).map(|p| format!("{} (removed)", p.display())));
        if after.1 != before.1 {
            changed.push(format!("the checkout {} (git status changed)", r.checkout.display()));
        }
        eprintln!(
            "note       the checkout or the analysis build changed while Butterfly built, by another program (Butterfly's builds cannot write there): {}",
            changed.iter().take(5).cloned().collect::<Vec<_>>().join(", ")
        );
    }
    // every unit and link of the coverage build carries the coverage
    // options: a project that sets its own flags over CMAKE_<LANG>_FLAGS
    // leaves a unit unmeasured (self-review of dca5b00, P1-1)
    let record: Steps = serde_json::from_slice(&std::fs::read(r.cov.join(STEPS))?)?;
    let bare: Vec<String> = record
        .steps
        .iter()
        .filter(|s| !butterfly_ingest::equivalence::missing_instrumentation(s).is_empty())
        .map(|s| format!("{} ({})", s.output.path, butterfly_ingest::equivalence::missing_instrumentation(s).join(" ")))
        .collect();
    if !bare.is_empty() {
        eprintln!(
            "refused    the coverage build does not instrument every unit: {} {} compiled or linked without the coverage options in effect, or holds code no coverage record covers ({}). The project sets its own flags over CMAKE_C_FLAGS, CMAKE_CXX_FLAGS or the linker flags there (Butterfly adds the coverage options only through those), or leaves functions out of measurement (no_profile_instrument_function, -fprofile-list), which this version does not support. The builds are not marked prepared",
            bare.len(),
            if bare.len() == 1 { "is" } else { "are" },
            bare.iter().take(5).cloned().collect::<Vec<_>>().join(", ")
        );
        return Ok(2);
    }
    let marker = json!({
        "schema": "butterfly-coverage-build/2",
        "proof_revision": PROOF_REVISION,
        "analysis_build": r.analysis.display().to_string(),
        "reference_build": r.reference.display().to_string(),
        "seed_sha256": r.seed_sha,
        "reference_steps": r.reference.join(STEPS).display().to_string(),
        "coverage_steps": r.cov.join(STEPS).display().to_string(),
    });
    std::fs::write(r.cov.join(MARKER), serde_json::to_vec_pretty(&marker)?)?;
    eprintln!("prepared   {} from {} (reference build {})", r.cov.display(), r.analysis.display(), r.reference.display());
    eprintln!("next       butterfly init --build {}", crate::init::sh_quote(&r.cov.display().to_string()));
    Ok(0)
}

/// The record of a build's steps, in its folder.
pub const STEPS: &str = "butterfly-steps.json";

/// Why the folder `dir` of a build of `r` is not one to configure: it exists
/// and is no configured build; or its cache is not the seed's (another
/// source, another generator, a seeded entry changed or missing); or its
/// marker names another seed of the same short name.
fn conflict(r: &Resolved, dir: &Path, seeded: &[Entry]) -> Option<String> {
    if !dir.exists() {
        return None;
    }
    if !dir.join("CMakeCache.txt").is_file() {
        return Some(format!(
            "{} exists and is not a configured build (a preparation was interrupted, or something else made it): it is left as it is. Remove it if it is Butterfly's (rm -r {}), or give --builds another folder, then prepare again",
            dir.display(),
            crate::init::sh_quote(&dir.display().to_string())
        ));
    }
    // what names the analysis build names this build instead
    let seeded: Vec<Entry> = seeded.iter().map(|(n, t, v)| (n.clone(), t.clone(), rebase(v, &r.analysis_spellings, dir))).collect();
    let have = entries(&std::fs::read_to_string(dir.join("CMakeCache.txt")).unwrap_or_default());
    let get = |k: &str| have.iter().find(|(n, _, _)| n == k).map(|(_, _, v)| v.clone()).unwrap_or_default();
    let mut differ: Vec<String> = Vec::new();
    if get("CMAKE_HOME_DIRECTORY") != r.home.display().to_string() {
        differ.push(format!("it configures the sources in {:?}, not {:?}", get("CMAKE_HOME_DIRECTORY"), r.home.display().to_string()));
    }
    if get("CMAKE_GENERATOR") != r.generator {
        differ.push(format!("it is generated for {:?}, not {:?}", get("CMAKE_GENERATOR"), r.generator));
    }
    differ.extend(seeded.iter().filter(|(n, _, v)| !have.iter().any(|(hn, _, hv)| hn == n && hv == v)).map(|(n, _, v)| match have.iter().find(|(hn, _, _)| hn == n) {
        Some((_, _, hv)) => format!("{n} is {hv:?}, the seed says {v:?}"),
        None => format!("{n} is missing (the seed says {v:?})"),
    }));
    let marked =
        std::fs::read(dir.join(MARKER)).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()).and_then(|m| m["seed_sha256"].as_str().map(str::to_string));
    if let Some(m) = marked.filter(|m| *m != r.seed_sha) {
        differ.push(format!("it was prepared from the seed SHA-256 {m}, not {}", r.seed_sha));
    }
    (!differ.is_empty()).then(|| {
        format!(
            "{} holds a cache other than its seed ({}): it was changed outside Butterfly and is left as it is. Give --builds another folder for fresh builds",
            dir.display(),
            differ.iter().take(5).cloned().collect::<Vec<_>>().join("; ")
        )
    })
}

/// One of the two builds: configured (anew, or again when its cache is the
/// seed's), its outputs checked to stay inside it, built in full under the
/// recording launchers, and its steps collected.
fn build(r: &Resolved, which: &str, dir: &Path, text: &str, guard: &[&Path]) -> Result<i32> {
    // what names the analysis build names this build instead
    let text = &rebase(text, &r.analysis_spellings, dir);
    if dir.join("CMakeCache.txt").is_file() {
        // checked before anything was written ([`conflict`])
        eprintln!("{which:<10} {} (reused: its cache holds every seeded entry with the seeded value)", dir.display());
    } else {
        std::fs::create_dir(dir).with_context(|| format!("cannot create {}", dir.display()))?;
        eprintln!("{which:<10} {} (new)", dir.display());
    }
    // the seed, and the launchers that record each step of this build
    let steps_dir = dir.join("butterfly-steps");
    let me = std::fs::canonicalize(std::env::current_exe()?)?;
    let mut seed = text.to_string();
    for (lang, kind, step) in [("C", "COMPILER", "compile"), ("CXX", "COMPILER", "compile"), ("C", "LINKER", "link"), ("CXX", "LINKER", "link")] {
        // the coverage build's compiles are made again without the coverage
        // options, so their object code is compared with the reference's
        let step = if step == "compile" && which == "coverage" { "compile-shadow" } else { step };
        let launcher = format!("{};record-step;{step};{};--", me.display(), steps_dir.display());
        seed.push_str(&format!("set(CMAKE_{lang}_{kind}_LAUNCHER {} CACHE STRING \"\" FORCE)\n", bracket(&launcher)));
    }
    std::fs::write(dir.join("butterfly-seed.cmake"), &seed)?;
    // what CMake plans to write, asked before anything is built
    let query = dir.join(".cmake/api/v1/query/codemodel-v2");
    std::fs::create_dir_all(query.parent().expect("a query folder"))?;
    std::fs::write(&query, "")?;
    let configure = [
        "-S".into(),
        r.home.display().to_string(),
        "-B".into(),
        dir.display().to_string(),
        "-G".into(),
        r.generator.clone(),
        "-C".into(),
        dir.join("butterfly-seed.cmake").display().to_string(),
    ];
    if !step("configure", &r.cmake, &configure, guard)? {
        return Ok(3);
    }
    match outside(dir) {
        Ok(out) if out.is_empty() => {}
        Ok(out) => {
            eprintln!(
                "refused    the project writes outside the {which} build Butterfly makes: {}. Building it would write there, into the analysis build or the checkout; nothing was built. Make these outputs relative to the build folder (CMAKE_BINARY_DIR), or prepare from a build that does not set them",
                out.iter().take(5).cloned().collect::<Vec<_>>().join("; ")
            );
            return Ok(2);
        }
        Err(e) => {
            eprintln!("refused    where the {which} build writes cannot be established ({e}): nothing was built");
            return Ok(2);
        }
    }
    if steps_dir.exists() {
        std::fs::remove_dir_all(&steps_dir).with_context(|| format!("cannot clear {}", steps_dir.display()))?;
    }
    let _ = std::fs::remove_file(dir.join(STEPS));
    // in full: every step of this build is recorded by this build
    if !step("build", &r.cmake, &["--build".into(), dir.display().to_string(), "--clean-first".into()], guard)? {
        return Ok(3);
    }
    let mut steps: Vec<Step> = Vec::new();
    for e in std::fs::read_dir(&steps_dir).with_context(|| format!("the {which} build recorded no step in {}", steps_dir.display()))? {
        let p = e?.path();
        if p.extension().is_some_and(|x| x == "json") {
            steps.push(serde_json::from_slice(&std::fs::read(&p)?).with_context(|| format!("{} is not a recorded step", p.display()))?);
        }
    }
    steps.sort_by(|a, b| (&a.kind, &a.output.path).cmp(&(&b.kind, &b.output.path)));
    let cache = std::fs::read_to_string(dir.join("CMakeCache.txt"))?;
    let canonical = std::fs::canonicalize(dir)?;
    let mut roots = vec![canonical.display().to_string(), dir.display().to_string()];
    roots.extend(crate::collect::cache_value(&cache, "CMAKE_CACHEFILE_DIR"));
    roots.sort();
    roots.dedup();
    let record = Steps { schema: STEPS_SCHEMA.into(), proof_revision: Some(PROOF_REVISION), root: canonical.display().to_string(), roots, generator: r.generator.clone(), steps };
    eprintln!(
        "recorded   {} compile(s) and {} link(s) of the {which} build",
        record.steps.iter().filter(|s| s.kind == "compile").count(),
        record.steps.iter().filter(|s| s.kind == "link").count()
    );
    std::fs::write(dir.join(STEPS), serde_json::to_vec_pretty(&record)?)?;
    Ok(0)
}

/// What CMake's File API says the configured build at `dir` will write
/// outside it: each target's artifacts, in every configuration, and each
/// source it generates.
fn outside(dir: &Path) -> Result<Vec<String>, String> {
    let canonical = std::fs::canonicalize(dir).map_err(|e| e.to_string())?;
    let reply = dir.join(".cmake/api/v1/reply");
    let index = std::fs::read_dir(&reply)
        .map_err(|e| format!("CMake wrote no File API reply in {} ({e})", reply.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("index-")))
        .max()
        .ok_or("CMake wrote no File API index")?;
    let read = |p: &Path| -> Result<serde_json::Value, String> {
        serde_json::from_slice(&std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?).map_err(|e| format!("{}: {e}", p.display()))
    };
    let index = read(&index)?;
    let codemodel = index["reply"]["codemodel-v2"]["jsonFile"].as_str().ok_or("the File API reply has no code model")?;
    let codemodel = read(&reply.join(codemodel))?;
    let inside = |p: &str| {
        let p = Path::new(p);
        let p = if p.is_absolute() { p.to_path_buf() } else { canonical.join(p) };
        // lexically: what a build will write need not exist yet
        let mut n = PathBuf::new();
        for c in p.components() {
            match c {
                std::path::Component::ParentDir => {
                    n.pop();
                }
                std::path::Component::CurDir => {}
                c => n.push(c),
            }
        }
        // its nearest existing folder as the file system resolves it: CMake
        // may spell a folder through a link (/tmp for /private/tmp) (review
        // of 2492bfb, P2-4)
        let mut base = n.clone();
        let mut rest = Vec::new();
        while !base.exists() {
            let Some(name) = base.file_name().map(|x| x.to_os_string()) else { break };
            rest.push(name);
            base.pop();
        }
        let mut resolved = std::fs::canonicalize(&base).unwrap_or(base);
        resolved.extend(rest.iter().rev());
        resolved.starts_with(&canonical) || n.starts_with(&canonical) || n.starts_with(dir)
    };
    let mut out = Vec::new();
    for config in codemodel["configurations"].as_array().map(Vec::as_slice).unwrap_or_default() {
        for t in config["targets"].as_array().map(Vec::as_slice).unwrap_or_default() {
            let target = read(&reply.join(t["jsonFile"].as_str().ok_or("a target with no File API file")?))?;
            let name = target["name"].as_str().unwrap_or("?");
            for a in target["artifacts"].as_array().map(Vec::as_slice).unwrap_or_default() {
                let p = a["path"].as_str().unwrap_or_default();
                if !inside(p) {
                    out.push(format!("target {name} writes {p}"));
                }
            }
            // a generated source in the source tree is written into the
            // checkout: the File API gives those relative to it
            for s in target["sources"].as_array().map(Vec::as_slice).unwrap_or_default() {
                let p = s["path"].as_str().unwrap_or_default();
                if s["isGenerated"] == true && (!Path::new(p).is_absolute() || !inside(p)) {
                    out.push(format!("target {name} generates {p}"));
                }
            }
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// Every entry of the checkout (its `.git` left out: Git's own) and of
/// the analysis build, ignored files included.
fn snapshot(r: &Resolved) -> BTreeMap<PathBuf, (u64, Option<std::time::SystemTime>, u32)> {
    let mut all = tree_state(&r.analysis);
    let git = r.checkout.join(".git");
    all.extend(tree_state(&r.checkout).into_iter().filter(|(p, _)| !p.starts_with(&git)));
    all
}

/// How this computer keeps a command from writing into given folders:
/// `sandbox-exec` on macOS, bubblewrap on Linux.
fn isolation_tool() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        Some(PathBuf::from("/usr/bin/sandbox-exec")).filter(|p| p.is_file())
    } else {
        std::env::var_os("PATH").and_then(|path| std::env::split_paths(&path).map(|d| d.join("bwrap")).find(|p| p.is_file()))
    }
}

/// `cmake args`, run so that it cannot write into `guard`.
fn isolated(cmake: &Path, args: &[String], guard: &[&Path]) -> Result<Command> {
    let tool = isolation_tool().context("no isolation tool")?;
    let mut c = Command::new(&tool);
    if cfg!(target_os = "macos") {
        let quote = |p: &Path| p.display().to_string().replace('\\', "\\\\").replace('"', "\\\"");
        let mut deny = String::new();
        for g in guard {
            for p in [g.to_path_buf(), std::fs::canonicalize(g).unwrap_or_else(|_| g.to_path_buf())] {
                deny.push_str(&format!(" (subpath \"{}\")", quote(&p)));
            }
        }
        c.args(["-p", &format!("(version 1)(allow default)(deny file-write*{deny})")]);
    } else {
        c.args(["--dev-bind", "/", "/"]);
        for g in guard {
            let g = std::fs::canonicalize(g).unwrap_or_else(|_| g.to_path_buf());
            c.arg("--ro-bind").arg(&g).arg(&g);
        }
        c.arg("--");
    }
    c.arg(cmake).args(args);
    Ok(c)
}

/// Where each link under `dir` (outside `.git`) leads, as the file system
/// resolves it, when that is outside `dir`.
fn link_targets(dir: &Path) -> Vec<PathBuf> {
    let git = dir.join(".git");
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.starts_with(&git) {
                continue;
            }
            let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
            if m.file_type().is_symlink() {
                if let Ok(t) = std::fs::canonicalize(&p) {
                    if !t.starts_with(dir) {
                        out.push(t);
                    }
                }
            } else if m.is_dir() {
                stack.push(p);
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Every entry under `dir`, not following links: its size, modification
/// time and mode.
fn tree_state(dir: &Path) -> BTreeMap<PathBuf, (u64, Option<std::time::SystemTime>, u32)> {
    use std::os::unix::fs::MetadataExt;
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
            if m.is_dir() {
                stack.push(p.clone());
            }
            out.insert(p, (if m.is_dir() { 0 } else { m.len() }, if m.is_dir() { None } else { m.modified().ok() }, m.mode()));
        }
    }
    out
}

/// What Git says of the checkout: changed and untracked files. Asked
/// without the index refresh `git status` otherwise writes into `.git`.
fn checkout_state(checkout: &Path) -> Option<String> {
    Command::new("git")
        .current_dir(checkout)
        .args(["--no-optional-locks", "status", "--porcelain=v1", "-z", "--untracked-files=all"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// Runs `cmake` with `args`, kept from writing into `guard` (the checkout
/// and the analysis build), its output passed through; whether it
/// succeeded.
fn step(what: &str, cmake: &Path, args: &[String], guard: &[&Path]) -> Result<bool> {
    eprintln!("{what:<10} {} {}", cmake.display(), args.iter().map(|a| crate::init::sh_quote(a)).collect::<Vec<_>>().join(" "));
    let status = isolated(cmake, args, guard)?.status().with_context(|| format!("cannot run {}", cmake.display()))?;
    if !status.success() {
        eprintln!(
            "failed     {what} exited with {status}: the build is left as it is, for the output above. Butterfly keeps the project from writing into the checkout or the analysis build while it builds: an \"Operation not permitted\" or \"Read-only file system\" above on a path there is the project writing where it must not (write it under CMAKE_BINARY_DIR instead)"
        );
    }
    Ok(status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seed_keeps_every_typed_value_and_adds_only_coverage() {
        let cache = "# comment\n//help\nCMAKE_C_COMPILER:FILEPATH=/llvm/bin/clang\nCMAKE_C_FLAGS:STRING=-Wall\nLIST:STRING=a;b c;\"q\"\nOFF_OPT:BOOL=OFF\nEMPTY:STRING=\nTRICKY:STRING=x]]y]=]\nCMAKE_EXPORT_COMPILE_COMMANDS:BOOL=ON\nGIVEN:UNINITIALIZED=v\nproj_BINARY_DIR:STATIC=/b\nCMAKE_CACHEFILE_DIR:INTERNAL=/b\n";
        let (text, kept) = seed(cache, true);
        assert!(text.contains("set(LIST [[a;b c;\"q\"]] CACHE STRING \"\" FORCE)\n"), "{text}");
        assert!(text.contains("set(OFF_OPT [[OFF]] CACHE BOOL \"\" FORCE)\n") && text.contains("set(EMPTY [[]] CACHE STRING \"\" FORCE)\n"), "{text}");
        assert!(text.contains("set(TRICKY [==[x]]y]=]]==] CACHE STRING \"\" FORCE)\n"), "{text}");
        assert!(text.contains("set(CMAKE_C_FLAGS [[-Wall -fprofile-instr-generate -fcoverage-mapping]] CACHE STRING \"\" FORCE)\n"), "{text}");
        assert!(text.contains("set(CMAKE_EXE_LINKER_FLAGS [[-fprofile-instr-generate]] CACHE STRING \"\" FORCE)\n"), "{text}");
        assert!(text.contains("set(GIVEN [[v]] CACHE STRING \"\" FORCE)\n"), "{text}");
        assert!(!text.contains("proj_BINARY_DIR") && !text.contains("CMAKE_CACHEFILE_DIR"), "INTERNAL and STATIC left out: {text}");
        assert!(!text.contains("CMAKE_CXX_FLAGS"), "no C++ flags without a C++ compiler: {text}");
        assert_eq!(kept.iter().filter(|(n, _, _)| n == "CMAKE_EXPORT_COMPILE_COMMANDS").count(), 1);
        // deterministic: the same cache in another order is the same seed
        let reordered: String = cache.lines().rev().map(|l| format!("{l}\n")).collect();
        assert_eq!(seed(&reordered, true).0, text);
        // the reference seed is the same settings, with nothing added but
        // the export
        let (reference, _) = seed(cache, false);
        assert!(reference.contains("set(CMAKE_C_FLAGS [[-Wall]] CACHE STRING \"\" FORCE)\n") && !reference.contains("fprofile"), "{reference}");
        // a value CMake quoted for its trailing space is the value itself
        // (self-review of dca5b00, P2-4)
        let (text, _) = seed("TRAIL:STRING='a b '\nCMAKE_C_FLAGS:STRING='-Wall '\nCMAKE_C_COMPILER:FILEPATH=/cc\nQ:STRING='\n", true);
        assert!(text.contains("set(TRAIL [[a b ]] CACHE") && text.contains("set(CMAKE_C_FLAGS [[-Wall  -fprofile-instr-generate -fcoverage-mapping]] CACHE"), "{text}");
        assert!(text.contains("set(Q [[']] CACHE"), "a lone quote is a value: {text}");
    }
}

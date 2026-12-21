// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `butterfly collect`: run each test of a CMake build on its own, measure
//! it on its own, and close the run so that every measurement stays tied to
//! the one execution it was taken from (setup plan r6.1 §4.1).
//!
//! A per-test coverage export that only carries a test's name says nothing
//! about which execution produced it: two exports exchanged, or one taken
//! from another build, would give a test the reach of another. Here each
//! test runs in a fresh folder of its own, with its own `LLVM_PROFILE_FILE`
//! and JUnit report; its profiles are merged and exported there; and every
//! file is recorded by its SHA-256 in a run record whose own digest is
//! computed last. `butterfly ingest --run` verifies all of it before it
//! credits a test with anything, and refuses the whole run when any link
//! is broken.
//!
//! What is written, into a new folder published in one rename that never
//! replaces anything already at that name:
//!
//! ```text
//! results.jsonl            butterfly-results/1: each test's outcome
//! coverage.profdata/.json  every execution's profile, merged and exported
//! executions/eN/           junit.xml, ctest.log, *.profraw,
//!                          coverage.profdata, coverage.json
//! symbols/<exe>.dSYM/      macOS: the executable's debug information,
//!                          written by the run for the run
//! run-record.json          butterfly-collection/1: every file's digest
//! ```
//!
//! Nothing is written outside the new folder: not beside the executable,
//! not in the build directory, and an existing folder is never replaced.
//!
//! Scope of this version: the tests of one CMake build (CTest 3.21 or later
//! writes the JUnit), all running one executable, instrumented by Clang.

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

/// The run record's schema. Distinct from `butterfly-run/1`, which names
/// a JUnit run manifest.
pub const RECORD_SCHEMA: &str = "butterfly-collection/1";
pub const RECORD: &str = "run-record.json";
pub const RESULTS: &str = "results.jsonl";
const RESULTS_SCHEMA: &str = "butterfly-results/1";

pub struct Options {
    pub build: PathBuf,
    pub out: PathBuf,
    pub llvm_bin: Option<PathBuf>,
    /// Only these CTest tests, when given.
    pub tests: Vec<String>,
    /// Reads the trace's case and procedure versions, for the results
    /// header: called once the entry snapshot is taken.
    #[allow(clippy::type_complexity)]
    pub versions: Option<Box<dyn Fn() -> Result<butterfly_trace::results::Digests>>>,
    /// The setup plan the command was printed by, as `butterfly init`
    /// printed it once the plan was applied (`sha256:` and 64 hex digits):
    /// a reference, recorded in the run and its evidence, which collect
    /// cannot check (BF-SETUP-026). Given only with `operation`.
    pub plan: Option<String>,
    /// The project configuration given with --config, if any.
    pub config: Option<PathBuf>,
    /// The digest of the collection init planned (see
    /// [`crate::init::operation`]): the tests registered, the executable,
    /// the tools, the run folder and the settings. Checked against the
    /// operation as it is now before anything runs; a difference runs
    /// nothing (case A24).
    pub operation: Option<String>,
    /// A diagnostic run, decided before it ran (`--diagnostic`, printed by
    /// `butterfly init --diagnostic`): it is recorded as one, whatever the
    /// checkout is when it runs (Module 05 V01/V03).
    pub diagnostic: bool,
}

/// The compiler the build compiles with, as its compile commands name it
/// (Module 08 H1): the one driver of every compile command, so a C++
/// program's is its `clang++`, by the path the build used; with several,
/// the C++ compiler when it is one of them. A build with no compile
/// commands: `CMAKE_C_COMPILER`, else `CMAKE_CXX_COMPILER`.
pub(crate) fn compiler_of(cache: &str, build: &Path) -> Option<String> {
    let drivers = compiler_drivers(cache, build);
    let (c, cxx) = (cache_value(cache, "CMAKE_C_COMPILER"), cache_value(cache, "CMAKE_CXX_COMPILER"));
    // a build with no compile commands keeps the compiler it always
    // recorded, CMAKE_C_COMPILER; one with them, the C++ compiler when it
    // compiled any of it
    let commands = build.join("compile_commands.json").is_file();
    match drivers.len() {
        0 | 1 => drivers.into_iter().next(),
        _ if !commands => c.filter(|x| drivers.contains(x)).or_else(|| drivers.into_iter().next()),
        _ => cxx.filter(|x| drivers.contains(x)).or_else(|| drivers.into_iter().next()),
    }
}

/// Every compiler the build's compile commands use, each once, sorted:
/// the first word of each command as a POSIX shell reads it, so a path
/// with a space, which CMake quotes, is one word. A build with no compile
/// commands: `CMAKE_C_COMPILER`, else `CMAKE_CXX_COMPILER`.
pub(crate) fn compiler_drivers(cache: &str, build: &Path) -> Vec<String> {
    let commands: Value = std::fs::read(build.join("compile_commands.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    let drivers: BTreeSet<String> = commands
        .as_array()
        .map(|a| a.iter().filter_map(|e| e["arguments"][0].as_str().map(str::to_string).or_else(|| e["command"].as_str().and_then(first_word))).collect())
        .unwrap_or_default();
    if drivers.is_empty() {
        // with no compile commands to say which compiled what, every
        // compiler the build names is one of its compilers (self-review of
        // 28ee0f9, P2-A)
        let named: BTreeSet<String> = ["CMAKE_C_COMPILER", "CMAKE_CXX_COMPILER"].iter().filter_map(|k| cache_value(cache, k)).filter(|v| !v.is_empty()).collect();
        return named.into_iter().collect();
    }
    drivers.into_iter().collect()
}

/// The first word of a command line as a POSIX shell splits it: single
/// and double quotes and backslash escapes.
fn first_word(cmd: &str) -> Option<String> {
    // Windows command lines are not POSIX: a backslash there is a path
    if cfg!(windows) {
        return cmd.split_whitespace().next().map(str::to_string);
    }
    let (mut word, mut any, mut quote): (String, bool, Option<char>) = (String::new(), false, None);
    let mut chars = cmd.trim_start().chars();
    while let Some(ch) = chars.next() {
        match (quote, ch) {
            (None, c) if c.is_whitespace() => break,
            (None, '\\') => {
                if let Some(n) = chars.next() {
                    word.push(n);
                }
                any = true;
            }
            // in double quotes a backslash escapes only $ ` " \ and newline
            (Some('"'), '\\') => {
                match chars.clone().next() {
                    Some(n) if matches!(n, '$' | '`' | '"' | '\\' | '\n') => {
                        word.push(n);
                        chars.next();
                    }
                    _ => word.push('\\'),
                }
                any = true;
            }
            (None, '\'' | '"') => {
                quote = Some(ch);
                any = true;
            }
            (Some(q), c) if c == q => quote = None,
            (_, c) => {
                word.push(c);
                any = true;
            }
        }
    }
    any.then_some(word)
}

/// The roles of a build's compilers past the first: each is bound and
/// recorded, so the operation and the run cover every compile.
const MORE_COMPILERS: [&str; 7] = ["compiler-2", "compiler-3", "compiler-4", "compiler-5", "compiler-6", "compiler-7", "compiler-8"];

/// Why a build compiled by more than one compiler is a diagnostic: one of
/// them not an LLVM clang other than Apple's, two LLVM releases, or more
/// compilers than are bound. `None` with one compiler (its identity is
/// [`identify_compiler`]'s) or when every one is the same eligible release.
pub(crate) fn drivers_withheld(drivers: &[String]) -> Option<String> {
    if drivers.len() < 2 {
        return None;
    }
    let mut why = Vec::new();
    let mut releases = BTreeSet::new();
    for d in drivers {
        match identify_compiler(d) {
            (_, Some(w)) => why.push(format!("{d}: {w}")),
            (Some(v), None) => {
                releases.insert(llvm_version(&v).unwrap_or(v));
            }
            (None, None) => why.push(format!("{d}: not identified")),
        }
    }
    if releases.len() > 1 {
        why.push(format!("they are of {} LLVM releases ({}), and a run's profiles are read with one", releases.len(), releases.into_iter().collect::<Vec<_>>().join(", ")));
    }
    if drivers.len() > MORE_COMPILERS.len() + 1 {
        why.push(format!("it uses {} compilers, more than the {} a run binds", drivers.len(), MORE_COMPILERS.len() + 1));
    }
    (!why.is_empty()).then(|| format!("the build compiles with {} compilers ({}), and its runs are diagnostic only: {}", drivers.len(), drivers.join(", "), why.join("; ")))
}

/// The governing tool directory of a collection (Module 08 R5): `--llvm-bin`,
/// else `LLVM_BIN`, else the LLVM directory beside the compiler. Every LLVM
/// tool of the run comes from it, and no other copy is used.
pub(crate) fn governing_dir(cache: &str, build: &Path, llvm_bin: Option<&Path>) -> Option<PathBuf> {
    llvm_bin
        .map(Path::to_path_buf)
        .or_else(|| std::env::var_os("LLVM_BIN").filter(|v| !v.is_empty()).map(PathBuf::from))
        .or_else(|| compiler_of(cache, build).and_then(|c| crate::builder::clang_llvm_bin(&c, build)))
}

/// The readers of a macOS run's debug information, which must be in the
/// governing directory: no xcrun, Xcode or PATH copy stands in (R5).
pub(crate) const MAC_READERS: [&str; 2] = ["dsymutil", "llvm-dwarfdump"];

/// Why a collection of this build can only be a diagnostic, decided from
/// its toolchain before anything runs (Module 08 H2, H3): Apple's clang,
/// and on macOS a reader missing from the governing directory. One reason
/// per line; empty when there is none.
pub(crate) fn toolchain_diagnostic(cache: &str, build: &Path, llvm_bin: Option<&Path>) -> Vec<String> {
    let mut why = Vec::new();
    let drivers = compiler_drivers(cache, build);
    for cc in &drivers {
        if let (Some(v), Some(_)) = identify_compiler(cc) {
            if v.starts_with("Apple clang") {
                why.push(format!("the compiler {cc} is {v}: Apple clang runs are diagnostic only, credited with nothing"));
            }
        }
    }
    why.extend(drivers_withheld(&drivers));
    if cfg!(target_os = "macos") {
        if let Some(dir) = governing_dir(cache, build, llvm_bin) {
            for t in MAC_READERS.iter().filter(|t| !dir.join(t).is_file()) {
                why.push(format!(
                    "the governing tool directory {} has no {t}: the run's debug information cannot be made and read with the tools matched to the compiler, so a run is a diagnostic (no xcrun, Xcode or PATH copy is used)",
                    dir.display()
                ));
            }
        }
    }
    why
}

/// The first line of a tool's version query that says a version, as the
/// tool answers it: llvm-profdata only through a subcommand (LLVM 14's has
/// no top-level `--version`), every other tool `--version`. `None` when the
/// query does not exit 0, whatever it printed.
pub(crate) fn tool_version(tool: &Path) -> Option<String> {
    version_text(tool).ok()?.lines().map(str::trim).find(|l| l.to_lowercase().contains("version")).map(str::to_string)
}

/// The arguments a tool answers its version with on every supported LLVM:
/// llvm-profdata only through a subcommand (LLVM 14's top-level
/// `--version` is "Unknown command!", exit 1), every other tool
/// `--version`.
fn version_args(tool: &Path) -> &'static [&'static str] {
    if tool.file_name().is_some_and(|n| n.to_string_lossy().starts_with("llvm-profdata")) {
        &["show", "--version"]
    } else {
        &["--version"]
    }
}

/// What a tool's version query printed, stdout then stderr: an error when
/// it cannot run, does not answer within a probe's bounds, or exits other
/// than 0, whatever it printed.
fn version_text(tool: &Path) -> Result<String, String> {
    let args: Vec<&std::ffi::OsStr> = version_args(tool).iter().map(std::ffi::OsStr::new).collect();
    let (status, out, err) =
        butterfly_ingest::helper::run_any(tool, &args, None, butterfly_ingest::helper::Bounds::probe()).map_err(|e| format!("{} cannot be run ({e})", tool.display()))?;
    if !status.success() {
        return Err(format!("{} {} exited {status}", tool.display(), version_args(tool).join(" ")));
    }
    Ok(String::from_utf8_lossy(&out).into_owned() + &String::from_utf8_lossy(&err))
}

/// The tools a collection of this build runs, found as collect finds
/// them: the compiler its compile commands use ([`compiler_of`]), the
/// ctest beside its cmake, and llvm-profdata, llvm-cov and on macOS
/// llvm-dwarfdump and dsymutil from the governing directory
/// ([`governing_dir`]) only. `None` for a tool not found there.
pub(crate) fn run_tools(cache: &str, build: &Path, llvm_bin: Option<&Path>) -> Vec<(&'static str, Option<PathBuf>)> {
    let cc = compiler_of(cache, build);
    let ctest = cache_value(cache, "CMAKE_COMMAND").map(|c| Path::new(&c).with_file_name(if cfg!(windows) { "ctest.exe" } else { "ctest" }));
    let llvm = governing_dir(cache, build, llvm_bin);
    let others: Vec<String> = compiler_drivers(cache, build).into_iter().filter(|d| Some(d) != cc.as_ref()).collect();
    let mut tools = vec![
        ("compiler", cc.map(PathBuf::from)),
        ("ctest", ctest),
        ("llvm-profdata", llvm.as_ref().map(|d| d.join("llvm-profdata"))),
        ("llvm-cov", llvm.as_ref().map(|d| d.join("llvm-cov"))),
    ];
    for (role, d) in MORE_COMPILERS.iter().zip(&others) {
        tools.push((role, Some(PathBuf::from(d))));
    }
    if cfg!(target_os = "macos") {
        let ours = |name: &str| llvm.as_ref().map(|d| d.join(name)).filter(|p| p.is_file());
        tools.push(("llvm-dwarfdump", ours("llvm-dwarfdump")));
        tools.push(("dsymutil", ours("dsymutil")));
    }
    tools
}

/// Whether `s` is a plan digest as init prints one.
pub fn is_plan_digest(s: &str) -> bool {
    s.strip_prefix("sha256:").is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The SHA-256 of no bytes.
const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

fn sha256_file(p: &Path) -> Result<String> {
    Ok(sha256_hex(&std::fs::read(p).with_context(|| format!("cannot read {}", p.display()))?))
}

pub(crate) fn cache_value(cache: &str, key: &str) -> Option<String> {
    cache.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.split(':').next() == Some(key)).then(|| crate::prepare::unquote(v.trim()).to_string()).filter(|v| !v.is_empty())
    })
}

/// A test name as a CTest regular expression that matches it alone.
fn exactly(name: &str) -> String {
    let mut s = String::from("^");
    for c in name.chars() {
        if "\\^$.|?*+()[]{}".contains(c) {
            s.push('\\');
        }
        s.push(c);
    }
    s.push('$');
    s
}

#[derive(Clone)]
struct Listed {
    name: String,
    exe: PathBuf,
    /// The arguments CTest gives the executable.
    args: Vec<String>,
    /// The folder CTest runs it in, as CTest reports it.
    cwd: Option<String>,
    /// Its CTest fixture properties (FIXTURES_SETUP, FIXTURES_CLEANUP,
    /// FIXTURES_REQUIRED), as CTest lists them.
    fixtures: Vec<String>,
}

impl Listed {
    /// How the test is registered: its name, its command and its folder.
    fn registration(&self) -> Value {
        let mut command = vec![self.exe.display().to_string()];
        command.extend(self.args.iter().cloned());
        json!({ "test": self.name, "command": command, "cwd": self.cwd })
    }
}

/// The CTest arguments that run test `name` alone as execution `id`, its
/// JUnit report written in the run's own folder (`root`).
fn selection(name: &str, junit: &str) -> Vec<String> {
    ["--no-tests=error", "-R", &exactly(name), "--output-junit", junit].map(str::to_string).to_vec()
}

/// What an execution came to, from what its JUnit report says and how
/// CTest exited, which must agree: a report of a pass from a CTest that
/// failed, or of a failure from one that did not, is an error, and never a
/// pass. CTest exits 0 for a test it skipped (`SKIP_RETURN_CODE`).
fn decide(said: &'static str, message: Option<String>, exit: Option<i32>) -> (&'static str, Option<String>) {
    match (said, exit) {
        ("pass" | "skip", Some(0)) => (said, message),
        ("fail", Some(c)) if c != 0 => (said, message),
        _ => (
            "error",
            Some(format!(
                "its JUnit report says {said}, and CTest {}: the two contradict each other",
                exit.map_or_else(|| "was stopped by a signal".to_string(), |c| format!("exited {c}"))
            )),
        ),
    }
}

fn list_tests(ctest: &Path, build: &Path) -> Result<Vec<Listed>> {
    list_selected(ctest, build, &[])
}

/// The tests CTest lists, given `select` (no selection: every test).
fn list_selected(ctest: &Path, build: &Path, select: &[&str]) -> Result<Vec<Listed>> {
    let out = Command::new(ctest).arg("--show-only=json-v1").args(select).current_dir(build).output().with_context(|| format!("cannot run {}", ctest.display()))?;
    if !out.status.success() {
        bail!("{} --show-only=json-v1 failed: {}", ctest.display(), String::from_utf8_lossy(&out.stderr).trim());
    }
    let v: Value = serde_json::from_slice(&out.stdout).context("ctest's test list is not JSON")?;
    let mut listed = Vec::new();
    for t in v["tests"].as_array().map(Vec::as_slice).unwrap_or_default() {
        let name = t["name"].as_str().context("ctest listed a test with no name")?.to_string();
        let Some(exe) = t["command"].as_array().and_then(|c| c.first()).and_then(Value::as_str) else {
            bail!("test {name} has no command CTest can run (is its executable built?)");
        };
        let exe = std::fs::canonicalize(exe).with_context(|| format!("test {name} runs {exe}, which does not exist: build the project first"))?;
        let args = t["command"].as_array().map(|c| c[1..].iter().map(|a| a.as_str().unwrap_or_default().to_string()).collect()).unwrap_or_default();
        let cwd = t["properties"]
            .as_array()
            .and_then(|ps| ps.iter().find(|p| p["name"] == "WORKING_DIRECTORY"))
            .and_then(|p| p["value"].as_str())
            .map(|d| std::fs::canonicalize(d).map_or_else(|_| d.to_string(), |c| c.display().to_string()));
        let fixtures = t["properties"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter(|p| p["name"].as_str().is_some_and(|n| n.starts_with("FIXTURES_")))
            .map(|p| format!("{} {}", p["name"].as_str().unwrap_or_default(), p["value"]))
            .collect();
        listed.push(Listed { name, exe, args, cwd, fixtures });
    }
    Ok(listed)
}

/// The sources' Git revision and whether they match it, for the build at
/// `build`: the sources are CMake's source directory, as the build's cache
/// names it. No revision when they are not in Git.
fn git_state(build: &Path) -> (Option<String>, bool) {
    let build = std::fs::canonicalize(build).unwrap_or_else(|_| build.to_path_buf());
    let cache = std::fs::read_to_string(build.join("CMakeCache.txt")).unwrap_or_default();
    let source = cache_value(&cache, "CMAKE_HOME_DIRECTORY").map(PathBuf::from).unwrap_or(build);
    let revision = git(&source, &["rev-parse", "HEAD"]);
    let clean = revision.is_some() && git(&source, &["status", "--porcelain", "--untracked-files=no", "--", "."]).is_some_and(|s| s.is_empty());
    (revision, clean)
}

/// The configuration files of a run that are untracked or differ from
/// their commit, each said as such: the `--config` given, and the
/// `butterfly.toml` of the source root, when there. Untracked and ignored
/// files are seen, where the sources' own check does not look for them.
pub(crate) fn config_uncommitted(source: &Path, config: Option<&Path>) -> Vec<String> {
    let mut files: Vec<PathBuf> = config.map(|c| std::fs::canonicalize(c).unwrap_or_else(|_| c.to_path_buf())).into_iter().collect();
    let beside = source.join("butterfly.toml");
    if beside.is_file() {
        files.push(std::fs::canonicalize(&beside).unwrap_or(beside));
    }
    files.sort();
    files.dedup();
    files
        .iter()
        .filter_map(|f| {
            let dir = f.parent()?;
            let name = f.file_name()?.to_string_lossy().into_owned();
            let shown = f.strip_prefix(std::fs::canonicalize(source).unwrap_or_else(|_| source.to_path_buf())).unwrap_or(f).display().to_string();
            // tracked first: an ignored file is as uncommitted as an
            // untracked one, and `git status` shows neither by default
            match git(dir, &["ls-files", "--", &name]) {
                None => return Some(format!("{shown} is not in a Git checkout")),
                Some(t) if t.is_empty() => return Some(format!("{shown} is untracked")),
                Some(_) => {}
            }
            match git(dir, &["status", "--porcelain", "--", &name]) {
                Some(st) if st.is_empty() => None,
                _ => Some(format!("{shown} differs from its commit")),
            }
        })
        .collect()
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git").arg("-C").arg(root).args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn tool(dir: &Path, name: &str) -> Result<PathBuf> {
    let p = dir.join(name);
    if !p.is_file() {
        bail!("{} has no {name}: pass --llvm-bin naming the LLVM tools of the compiler that built the tests", dir.display());
    }
    Ok(p)
}

fn run_tool(cmd: &mut Command, what: &str) -> Result<Vec<u8>> {
    let out = cmd.output().with_context(|| format!("cannot run {what}"))?;
    if !out.status.success() {
        bail!("{what} failed ({}): {}", out.status, String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(out.stdout)
}

/// The profile names LLVM's own reader lists more than once in one raw
/// profile: two functions of the program under one name, whose counts the
/// merged profile adds into one record and the export puts on one of them
/// (review of 8fe66b8, P1). A function the linker keeps once (a C++ inline
/// function, a weak definition) is listed once. Read from what the tests
/// wrote, so it does not depend on either build's records.
pub fn shared_profile_names(profdata_tool: &Path, profiles: &[PathBuf]) -> Result<Vec<String>> {
    let mut shared = BTreeSet::new();
    for p in profiles {
        let out = run_tool(Command::new(profdata_tool).arg("show").arg("--all-functions").arg(p), "llvm-profdata show")?;
        let text = String::from_utf8_lossy(&out);
        let mut seen = BTreeSet::new();
        // a function's entry: its name, indented by two, then a colon
        for name in text.lines().filter(|l| l.starts_with("  ") && !l.starts_with("   ") && l.ends_with(':')).map(|l| &l[2..l.len() - 1]) {
            if !seen.insert(name) {
                shared.insert(name.to_string());
            }
        }
        if seen.is_empty() {
            bail!("llvm-profdata listed no function of {}", p.display());
        }
    }
    Ok(shared.into_iter().collect())
}

/// The LLVM version a tool's `--version` names ("… LLVM version 23.1.7"),
/// or a compiler's ("… clang version 23.1.7").
fn llvm_version(text: &str) -> Option<String> {
    // the release only, `N.N.N`: a distribution's suffix is not part of it
    // ("Ubuntu clang version 14.0.0-1ubuntu1.1" and "Ubuntu LLVM version
    // 14.0.0" are one release; self-review of 28ee0f9, P1-A)
    let k = text.find(" version ")?;
    let r: String = text[k + " version ".len()..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let r = r.trim_end_matches('.');
    (r.split('.').count() == 3 && r.split('.').all(|p| !p.is_empty())).then(|| r.to_string())
}

/// Whether `tool` is of the LLVM version of `compiler` (its recorded
/// `--version` line): a run's raw profiles are read only with the LLVM that
/// wrote their format. The run records no digest of the tool, so this is
/// its identity at ingest.
pub fn llvm_tool_matches(tool: &Path, compiler: Option<&str>) -> Result<(), String> {
    let said = version_text(tool)?;
    match (llvm_version(&said), compiler.and_then(llvm_version)) {
        (Some(t), Some(c)) if t == c => Ok(()),
        (t, c) => Err(format!(
            "{} is of LLVM {}, and the run was compiled by LLVM {}: not known to be the llvm-profdata that wrote its profiles",
            tool.display(),
            t.as_deref().unwrap_or("of no version it names"),
            c.as_deref().unwrap_or("of no recorded version")
        )),
    }
}

/// Merge `profiles` into `profdata` and export it as `export`.
fn close(profdata_tool: &Path, cov: &Path, exe: &Path, profiles: &[PathBuf], profdata: &Path, export: &Path) -> Result<()> {
    run_tool(Command::new(profdata_tool).arg("merge").arg("-sparse").args(profiles).arg("-o").arg(profdata), "llvm-profdata merge")?;
    let json = run_tool(Command::new(cov).arg("export").arg("-format=text").arg(format!("-instr-profile={}", profdata.display())).arg(exe), "llvm-cov export")?;
    std::fs::write(export, json).with_context(|| format!("cannot write {}", export.display()))
}

fn file_entry(root: &Path, p: &Path) -> Result<Value> {
    let rel = p.strip_prefix(root).unwrap_or(p).to_string_lossy().replace('\\', "/");
    let bytes = std::fs::read(p).with_context(|| format!("cannot read {}", p.display()))?;
    Ok(json!({ "path": rel, "sha256": sha256_hex(&bytes), "size": bytes.len() as u64 }))
}

/// The publication receipt: written into the run folder only after it was
/// published under its name, naming the run. A run without it was never
/// published by collect.
pub const RECEIPT: &str = "published.json";
const RECEIPT_SCHEMA: &str = "butterfly-publication/1";

/// Write the receipt of this collection's own run into its own folder,
/// `held` (opened before the rename, so it is that folder wherever it is
/// now), naming `run_id`, the run this collector closed and checked -- never
/// one read back by the name `out` (review of d27eee8, P1). Only when `out`
/// still names that folder: a folder put in its place before the receipt is
/// left as it is, unreceipted, and the collection fails, saying so. The
/// receipt is written whole under a temporary name and renamed, through the
/// held descriptor.
fn write_receipt(held: &butterfly_ingest::fsauth::HeldDir, out: &Path, run_id: &str) -> Result<()> {
    use std::os::unix::fs::MetadataExt;
    let ours = held.identity().context("cannot read the run folder's identity")?;
    let named = std::fs::symlink_metadata(out).ok().filter(|m| m.is_dir()).map(|m| (m.dev(), m.ino()));
    if named != Some(ours) {
        bail!(
            "{} is no longer the folder this collection published: another was put in its place, or it was moved, before the receipt was written. This collection wrote no receipt, so its run is not one ingest accepts, and nothing at {0} was changed. Collect again into another --out",
            out.display()
        );
    }
    let receipt = json!({ "schema": RECEIPT_SCHEMA, "run_id": run_id });
    held.publish(std::ffi::OsStr::new(RECEIPT), (serde_json::to_string_pretty(&receipt)? + "\n").as_bytes())?;
    Ok(())
}

/// The run's receipt names its record's run: else why the run was never
/// published (I05.1, R5). The receipt proves publication of that run, not
/// the record's bytes: those are the closure's to prove, and a record
/// rewritten consistently stays assumption (d). Runs collected before
/// receipts were written have none, and are refused alike: collect them
/// again.
fn published(dir: &Path, record: &Value) -> Result<(), String> {
    let unfinished = |why: String| {
        format!(
            "{why}: collect never finished publishing this run. It is an unfinished collection (interrupted, under its own name, renamed, moved or copied), or a run collected before Butterfly wrote receipts. It is not a run; collect again"
        )
    };
    let text = match std::fs::read_to_string(dir.join(RECEIPT)) {
        Ok(t) => t,
        Err(_) => return Err(unfinished(format!("it has no publication receipt {RECEIPT}"))),
    };
    let r: Value = serde_json::from_str(&text).map_err(|_| unfinished(format!("its {RECEIPT} is not a receipt")))?;
    let holds = r["schema"] == RECEIPT_SCHEMA && r["run_id"].is_string() && r["run_id"] == record["run_id"];
    if holds {
        Ok(())
    } else {
        Err(unfinished(format!("its {RECEIPT} is not the receipt of this record")))
    }
}

/// What marks a collection's staging folder: `.<out>.partial-<random>`,
/// beside the output it would have been published as.
const PARTIAL: &str = ".partial-";

/// The staging folders of collections into `out_name` found in `parent`,
/// by name, sorted.
fn unfinished_beside(parent: &Path, out_name: &std::ffi::OsStr) -> Vec<String> {
    let prefix = format!(".{}{PARTIAL}", out_name.to_string_lossy());
    let mut v: Vec<String> =
        std::fs::read_dir(parent).into_iter().flatten().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with(&prefix)).collect();
    v.sort();
    v
}

/// Why `dir` is a collection that was never published, if it is one: its
/// name is a staging folder's (F12, I05.1). Such a folder may hold a
/// complete, closed record -- a collection killed after sealing it -- and
/// is still no run: it was never published, and it may still be written.
pub fn unfinished(dir: &Path) -> Option<String> {
    let real = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let name = real.file_name()?.to_string_lossy().into_owned();
    let out = name.strip_prefix('.')?.split_once(PARTIAL)?.0;
    let record = if dir.join(RECORD).is_file() { String::new() } else { format!(" It has no readable {RECORD}.") };
    Some(format!(
        "{} is an unfinished collection into {out}: it was stopped before it was published, or is still being written, and is not a run.{record} Collect again; remove it once nothing is writing it",
        dir.display()
    ))
}

/// Write the run's file `name` into the staging folder `root`, naming it
/// when the write fails: the staging folder is then removed, so nothing is
/// published and nothing half written is left (Module 05 F5, I12).
///
/// A debug build fails the write part-way when `BUTTERFLY_COLLECT_FAIL_WRITE`
/// names `what` (`results` or `record`), and says so first, in a line of its
/// own (F0); a release build has no injection.
fn write_run_file(root: &Path, name: &str, bytes: &[u8], what: &str) -> Result<()> {
    use std::io::Write;
    let path = root.join(name);
    let written = (|| -> std::io::Result<()> {
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).open(&path)?;
        #[cfg(debug_assertions)]
        if std::env::var("BUTTERFLY_COLLECT_FAIL_WRITE").as_deref() == Ok(what) {
            let n = bytes.len().div_ceil(2);
            f.write_all(&bytes[..n])?;
            eprintln!("injected write failure: {name} after {n} bytes (BUTTERFLY_COLLECT_FAIL_WRITE={what}, a debug build)");
            return Err(std::io::Error::other(format!("injected write failure after {n} bytes")));
        }
        let _ = what;
        f.write_all(bytes)?;
        f.sync_all()
    })();
    written.map_err(|e| anyhow::anyhow!("cannot write {name} of the run. Nothing was published, and the unfinished run folder was removed; collect again\n  cause: {e}"))
}

/// A debug build stops at `point` when `BUTTERFLY_COLLECT_PAUSE` names it:
/// it creates `paused` in `BUTTERFLY_COLLECT_PAUSE_DIR` and waits for
/// `resume` there, so a test can change something at exactly that point
/// (Module 04 decision 2). The points: `entry` (inputs taken, no CTest call
/// yet), `listed` (the final listing done, nothing launched) and `after-e1`
/// (execution e1 closed), `sealed` (the record closed and checked, the
/// run not yet published) and `renamed` (published under its name, its
/// receipt not yet written). A release build has no barrier.
fn pause(point: &str) {
    pause_on("BUTTERFLY_COLLECT_PAUSE", point);
}

/// [`pause`], for the barrier variable `var`: ingest's points are named by
/// `BUTTERFLY_INGEST_PAUSE` (`record`, `acquired`, `verified`,
/// `before-write`), with the same folder protocol.
#[cfg(debug_assertions)]
pub(crate) fn pause_on(var: &str, point: &str) {
    let (Ok(want), Some(dir)) = (std::env::var(var), std::env::var_os("BUTTERFLY_COLLECT_PAUSE_DIR")) else { return };
    if want != point {
        return;
    }
    let dir = PathBuf::from(dir);
    if std::fs::write(dir.join("paused"), point).is_err() {
        return;
    }
    // bounded: a test that never resumes does not hold collect forever
    let start = std::time::Instant::now();
    while !dir.join("resume").exists() && start.elapsed() < std::time::Duration::from_secs(600) {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[cfg(not(debug_assertions))]
pub(crate) fn pause_on(_: &str, _: &str) {}

/// A file's identity when its execution closed: where it is, which object
/// it is, its size and its digest.
#[derive(PartialEq)]
struct Closed {
    path: PathBuf,
    dev: u64,
    ino: u64,
    size: u64,
    sha: String,
}

fn closed(p: &Path) -> Option<Closed> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::symlink_metadata(p).ok()?;
    let bytes = std::fs::read(p).ok()?;
    Some(Closed { path: p.to_path_buf(), dev: m.dev(), ino: m.ino(), size: bytes.len() as u64, sha: sha256_hex(&bytes) })
}

/// The profiles of an execution folder `dir` that are not as they were when
/// it closed (`was`): new ones, changed ones and removed ones, sorted.
fn late_now(dir: &Path, was: &[Closed]) -> Vec<PathBuf> {
    let mut late: Vec<PathBuf> = profraws(dir).into_iter().filter(|p| !was.iter().any(|c| &c.path == p)).collect();
    late.extend(was.iter().filter(|c| closed(&c.path).as_ref() != Some(*c)).map(|c| c.path.clone()));
    late.sort();
    late.dedup();
    late
}

/// A file in execution `x`'s folder `dir` that is neither a profile nor one
/// its record names: what no execution of the run wrote.
fn stray(dir: &Path, x: &Value, root: &Path) -> Option<PathBuf> {
    let recorded: Vec<PathBuf> = ["junit", "log", "profdata", "export"].iter().filter_map(|k| x[*k]["path"].as_str().map(|p| root.join(p))).collect();
    std::fs::read_dir(dir).ok()?.filter_map(|e| e.ok().map(|e| e.path())).find(|p| !recorded.contains(p) && p.extension().is_none_or(|e| e != "profraw"))
}

fn profraws(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> =
        std::fs::read_dir(dir).map(|r| r.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "profraw")).collect()).unwrap_or_default();
    v.sort();
    v
}

/// Whether CTest itself says it stopped test `name` at its timeout: its own
/// status line, never what the test printed (N1). The test's output is not
/// in CTest's own output without `-V` or `--output-on-failure`.
fn ctest_timed_out(log: &str, name: &str) -> bool {
    ctest_status(log, name).any(|s| s.starts_with("***Timeout"))
}

/// CTest's status for test `name`, from its own lines `Test #N: name
/// ....... status`: what follows the exact name and its dot padding, so a
/// name that reads like a status is never taken for one.
fn ctest_status<'a>(log: &'a str, name: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    log.lines()
        .take_while(|l| !l.trim_start().starts_with("The following tests"))
        .filter_map(move |l| {
            let at = l.find("Test #")?;
            let rest = &l[at + "Test #".len()..];
            let rest = rest.trim_start_matches(|c: char| c.is_ascii_digit()).strip_prefix(": ")?;
            let rest = rest.strip_prefix(name)?.strip_prefix(' ')?;
            Some(rest.trim_start_matches(['.', ' ']))
        })
        // CTest prints a test's status line before anything of its output: the
        // first is CTest's own, whatever the test printed after it
        .take(1)
}

/// Whether CTest says test `name` is disabled (its DISABLED property): its
/// own status line (N3).
fn ctest_disabled(log: &str, name: &str) -> bool {
    ctest_status(log, name).any(|s| s.trim_start_matches('*').starts_with("Not Run (Disabled)"))
}

/// What an execution came to, from its JUnit report, CTest's exit and
/// CTest's own output (`log`): [`decide`], with a timeout CTest reports
/// named (N1) and a test CTest reports disabled a skip (N3). Collect and
/// verify decide it alike.
fn judge(xml: &str, name: &str, exit: Option<i32>, log: &str) -> Result<(&'static str, Option<String>, &'static str), String> {
    let (said, message) = one_outcome(xml, name)?;
    // only CTest's explicit disabled status: an ordinary skip CTest
    // contradicts stays an error
    if said == "skip" && (message.as_deref() == Some("status=\"disabled\"") || ctest_disabled(log, name)) {
        return Ok(("skip", Some("disabled in CTest (its DISABLED property): its body was not run".to_string()), said));
    }
    let (outcome, message) = decide(said, message, exit);
    if outcome == "fail" && ctest_timed_out(log, name) {
        return Ok(("fail", Some(format!("timeout: CTest stopped the test at its TIMEOUT{}", message.map(|m| format!(" ({m})")).unwrap_or_default())), said));
    }
    Ok((outcome, message, said))
}

/// The digest a record closes with: of its JSON without the digest itself.
fn closure_of(record: &Value) -> String {
    let mut body = record.clone();
    if let Some(o) = body.as_object_mut() {
        o.remove("closure_sha256");
    }
    sha256_hex(&serde_json::to_vec(&body).unwrap_or_default())
}

/// Run every selected test on its own and publish the closed run at
/// `o.out`. Returns how many executions wrote no profile.
pub fn collect(o: &Options) -> Result<usize> {
    for (flag, d) in [("--plan", &o.plan), ("--operation", &o.operation)] {
        if let Some(d) = d.as_deref().filter(|d| !is_plan_digest(d)) {
            bail!("{flag} {d}: not a digest; give it as init printed it, sha256: and 64 hexadecimal digits");
        }
    }
    if o.plan.is_some() && o.operation.is_none() {
        bail!(
            "--plan names the setup plan a command was printed by, and is given with the --operation init printed beside it, which collect checks the run against: nothing was run"
        );
    }
    // what the collection reads, taken when collect starts; checked again
    // before the first CTest call, after the final listing and at close
    // (Module 04 F1)
    let inputs = crate::init::inputs_now(&o.build, o.config.as_deref());
    // the source revision and whether the sources match it, read when
    // collect starts: a dirty start never qualifies, even when restored
    // before the tests are listed (review of f605335)
    let entry_git = git_state(&o.build);
    let versions = o.versions.as_ref().map(|read| read()).transpose()?;
    pause("entry");
    let changed = crate::init::input_changes(&inputs, &crate::init::inputs_now(&o.build, o.config.as_deref()));
    if !changed.is_empty() {
        bail!("{} after collect started, before any CTest call. Nothing was run", changed.join("; "));
    }
    // the operation init planned, checked before anything runs: tests
    // registered since, another executable, other tools, another run
    // folder, other settings or other trace records run nothing under it
    // (case A24)
    let planned = match &o.operation {
        Some(want) => {
            let (live, digest) = crate::init::operation_now(&o.build, &o.out, &o.tests, o.config.as_deref(), o.llvm_bin.as_deref())
                .map_err(|e| anyhow::anyhow!("the operation init planned cannot be checked: {e}. Nothing was run"))?;
            if &digest != want {
                bail!(
                    "this is not the collection init planned ({want}): as it is now it is {digest}, with {}. Nothing was run. Run butterfly init again for a fresh plan, and the command it prints",
                    crate::init::operation_summary(&live)
                );
            }
            Some(live)
        }
        None => None,
    };
    let build = std::fs::canonicalize(&o.build).with_context(|| format!("build directory {} does not exist", o.build.display()))?;
    let cache = std::fs::read_to_string(build.join("CMakeCache.txt"))
        .with_context(|| format!("{} is not a configured CMake build directory (it has no CMakeCache.txt): run cmake first", build.display()))?;
    let cmake = cache_value(&cache, "CMAKE_COMMAND").context("CMakeCache.txt names no CMAKE_COMMAND")?;
    let ctest = Path::new(&cmake).with_file_name(if cfg!(windows) { "ctest.exe" } else { "ctest" });
    if !ctest.is_file() {
        bail!("no ctest beside {cmake}, the cmake that configured this build");
    }
    let cc = compiler_of(&cache, &build).unwrap_or_default();
    let (compiler, compiler_withheld) = identify_compiler(&cc);
    let llvm = governing_dir(&cache, &build, o.llvm_bin.as_deref())
        .with_context(|| format!("no LLVM tools found for the compiler {cc:?}: pass --llvm-bin naming the directory with its llvm-profdata and llvm-cov"))?;
    // a reader of the debug information missing from the governing
    // directory: no other copy is used, and the run is a diagnostic that
    // names it (Module 08 R5, H3)
    let missing_readers: Vec<&str> = if cfg!(target_os = "macos") { MAC_READERS.into_iter().filter(|t| !llvm.join(t).is_file()).collect() } else { Vec::new() };
    let mut toolchain_withheld: Vec<String> = missing_readers
        .iter()
        .map(|t| format!("the governing tool directory {} has no {t}: the run's debug information cannot be made and read with the tools matched to the compiler (no xcrun, Xcode or PATH copy is used), so it is a diagnostic", llvm.display()))
        .collect();
    // every compiler of the build, not only the one recorded: one that is
    // not eligible, or two LLVM releases, make the run a diagnostic
    // (self-review of 7acbd0c, P1-1)
    let drivers = compiler_drivers(&cache, &build);
    toolchain_withheld.extend(drivers_withheld(&drivers));
    // a compiler not identified as an LLVM clang other than Apple's is not
    // a toolchain the evidence is qualified with: a run of it shows what
    // happens, and says that it is diagnostic (BF-SETUP-071)
    let diagnostic = compiler_withheld.is_some() || !toolchain_withheld.is_empty();
    if !llvm.join("llvm-objdump").is_file() {
        eprintln!("warning    the governing tool directory {} has no llvm-objdump: ingest reads the run's objects with it, and will refuse the run: restore the approved llvm-objdump there, or prepare and collect again with the tools you mean", llvm.display());
    }
    let (profdata_tool, cov) = (tool(&llvm, "llvm-profdata")?, tool(&llvm, "llvm-cov")?);

    let listed = list_tests(&ctest, &build)?;
    let mut tests = listed.clone();
    if !o.tests.is_empty() {
        for want in &o.tests {
            if !tests.iter().any(|t| &t.name == want) {
                bail!("CTest has no test named {want} in {}", build.display());
            }
        }
        tests.retain(|t| o.tests.contains(&t.name));
    }
    if tests.is_empty() {
        bail!("CTest lists no test in {}", build.display());
    }
    // one name, one test: two registered under one name cannot be told
    // apart by the name a result carries, so neither is collected (T03.1)
    for t in &tests {
        let same: Vec<&Listed> = listed.iter().filter(|l| l.name == t.name).collect();
        if same.len() > 1 {
            bail!(
                "CTest registers {} tests named {:?}: {}. A result names its test, so which of them a run of {:?} is cannot be told. Nothing was run. Give each a name of its own, or choose other tests with --test",
                same.len(),
                t.name,
                same.iter().map(|l| format!("{} in {}", l.registration()["command"], l.cwd.as_deref().unwrap_or("its build folder"))).collect::<Vec<_>>().join("; "),
                t.name
            );
        }
    }
    // the selection each execution will be run with, asked of CTest before
    // anything runs: it lists that one test, as registered (T03.5)
    for t in &tests {
        let pattern = exactly(&t.name);
        let chosen = list_selected(&ctest, &build, &["-R", &pattern]).with_context(|| format!("asking CTest which tests -R {pattern} selects"))?;
        let others: Vec<&str> = chosen.iter().filter(|c| c.name != t.name).map(|c| c.name.as_str()).collect();
        // CTest adds a fixture's setup and cleanup tests to a selection of a
        // test that requires the fixture: named, with what it means (N2)
        let fixture = chosen.iter().any(|c| !c.fixtures.is_empty());
        if fixture && !others.is_empty() {
            bail!(
                "the selection -R {pattern} for test {:?} makes CTest run {} with it, a CTest fixture's setup or cleanup ({}). What {:?} alone reached could not be told apart from what {} reached, so its individual reach is unavailable. Nothing was run. Collect it without the fixture, or measure the suite as a whole",
                t.name,
                others.iter().map(|n| format!("{n:?}")).collect::<Vec<_>>().join(", "),
                chosen.iter().flat_map(|c| c.fixtures.iter().map(move |f| format!("{} {f}", c.name))).collect::<Vec<_>>().join("; "),
                t.name,
                others.iter().map(|n| format!("{n:?}")).collect::<Vec<_>>().join(", ")
            );
        }
        if chosen.len() != 1 || chosen[0].registration() != t.registration() {
            bail!(
                "the selection -R {pattern} for test {:?} selects {}, not that test alone: nothing was run",
                t.name,
                if chosen.is_empty() { "no test".to_string() } else { chosen.iter().map(|c| format!("{:?}", c.name)).collect::<Vec<_>>().join(", ") }
            );
        }
    }
    let exes: BTreeSet<&Path> = tests.iter().map(|t| t.exe.as_path()).collect();
    if exes.len() > 1 {
        bail!(
            "the tests run {} executables ({}); this version collects the tests of one executable at a time: choose them with --test",
            exes.len(),
            exes.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")
        );
    }
    let exe = tests[0].exe.clone();
    let exe_sha = sha256_file(&exe)?;
    // what CTest lists is what the check read from its files
    if let Some(live) = &planned {
        let mut names: Vec<&str> = tests.iter().map(|t| t.name.as_str()).collect();
        names.sort_unstable();
        if live["executable"]["path"] != exe.display().to_string().as_str() || live["executable"]["sha256"] != exe_sha.as_str() || live["tests"] != json!(names) {
            bail!("CTest lists tests or an executable other than its files register ({}): nothing was run", names.join(", "));
        }
        // each test's arguments and folder, as CTest will run it, are the
        // ones planned (review of 5932207)
        for t in &tests {
            let planned = live["commands"].as_array().and_then(|c| c.iter().find(|c| c["test"] == t.name.as_str()));
            let same = planned.is_some_and(|c| c["args"] == json!(t.args) && t.cwd.as_deref().is_some_and(|d| c["cwd"] == d));
            if !same {
                bail!(
                    "CTest runs test {} as {} {} in {}, not as planned ({}): nothing was run. Run butterfly init again for a fresh plan",
                    t.name,
                    t.exe.display(),
                    t.args.join(" "),
                    t.cwd.as_deref().unwrap_or("a folder it does not report"),
                    planned.map_or("not planned".to_string(), |c| format!("{} in {}", c["args"], c["cwd"]))
                );
            }
        }
    }

    // the final listing is done: nothing it was taken from may change
    // before the first launch (Module 04 F1, check 2)
    pause("listed");
    let relisted = list_tests(&ctest, &build)?;
    if relisted.iter().map(Listed::registration).collect::<Vec<_>>() != listed.iter().map(Listed::registration).collect::<Vec<_>>() {
        bail!("the tests CTest registers changed after they were listed, before any was launched. Nothing was run");
    }
    // checked after the final listing, the last CTest call before a launch:
    // a file it regenerated is seen here, whatever property it changed
    // (review of 29c7fb9)
    let changed = crate::init::input_changes(&inputs, &crate::init::inputs_now(&o.build, o.config.as_deref()));
    if !changed.is_empty() {
        bail!("{} after the tests were listed, before any was launched. Nothing was run", changed.join("; "));
    }
    if let Some(approved) = &planned {
        let (now, _) = crate::init::operation_now(&o.build, &o.out, &o.tests, o.config.as_deref(), o.llvm_bin.as_deref())
            .map_err(|e| anyhow::anyhow!("the operation init planned cannot be checked after the tests were listed: {e}. Nothing was run"))?;
        let changes = crate::init::operation_changes(approved, &now);
        if !changes.is_empty() {
            bail!("{} after the tests were listed, before any was launched. Nothing was run", changes.join("; "));
        }
    }
    if sha256_file(&exe)? != exe_sha {
        bail!("{} changed after the tests were listed, before any was launched. Nothing was run", exe.display());
    }

    // a coverage build `butterfly prepare` made names its analysis build:
    // the run records it, and ingest shows the two equivalent before it
    // transfers the coverage there (BF-SETUP-010)
    let marker: Option<Value> = match std::fs::read(build.join(crate::prepare::MARKER)) {
        Ok(b) => Some(serde_json::from_slice(&b).with_context(|| format!("{}/{} is not JSON", build.display(), crate::prepare::MARKER))?),
        Err(_) => None,
    };
    let analysis_build: Option<String> = match &marker {
        Some(m) => {
            let a = m["analysis_build"].as_str().with_context(|| format!("{}/{} names no analysis build", build.display(), crate::prepare::MARKER))?;
            eprintln!("analysis   {a} (the build this coverage build was prepared from: ingest checks the two are equivalent)");
            Some(a.to_string())
        }
        None => None,
    };
    let source = cache_value(&cache, "CMAKE_HOME_DIRECTORY").map(PathBuf::from).unwrap_or_else(|| build.clone());
    let (revision, clean) = entry_git;

    // a new folder, filled beside where it goes and published in one rename:
    // a run that stops part way leaves nothing that looks like a run
    let out_name = o.out.file_name().context("--out names no folder")?.to_os_string();
    let parent = match o.out.parent().filter(|p| !p.as_os_str().is_empty()) {
        Some(p) => std::fs::canonicalize(p).with_context(|| format!("{} does not exist", p.display()))?,
        None => std::env::current_dir()?,
    };
    let out = parent.join(&out_name);
    // never replaced, whatever is there: a previous run, notes kept with it,
    // or anything else (review of 8d0f205, P1-04)
    if out.symlink_metadata().is_ok() {
        bail!("{} exists: collect writes a new run folder and never replaces or deletes one. Choose another --out, or move the old one away yourself", out.display());
    }
    // a collection into this output that never published (killed, or
    // stopped by a power loss) left its staging folder: it is no run, it is
    // left as it is, and it is named so it is not taken for one (F12, I05.1)
    for left in unfinished_beside(&parent, &out_name) {
        eprintln!(
            "note       {} is an unfinished collection into {}: stopped before it was published, or still being written by another collect. It is not a run, and ingest refuses it; it is left as it is. Remove it once nothing is writing it",
            parent.join(&left).display(),
            out.display()
        );
    }
    let staging = tempfile::Builder::new().prefix(&format!(".{}{PARTIAL}", out_name.to_string_lossy())).tempdir_in(&parent)?;
    let root = staging.path().to_path_buf();
    let symbols = debug_info(&exe, &llvm, &root, "symbols")?;
    // the analysis build's executable, at the same place in its folder, as
    // it is now: its debug information is made in the run, never in the
    // analysis build, so ingest can read the object code the coverage is
    // transferred to (Mac collection rule, plan r6.1 section 9.2)
    let analysis = match &analysis_build {
        Some(a) => {
            let x = Path::new(a).join(exe.strip_prefix(&build).unwrap_or(&exe));
            match std::fs::read(&x) {
                Ok(b) => {
                    let symbols = debug_info(&x, &llvm, &root, "analysis-symbols")?;
                    json!({ "executable": x, "executable_sha256": sha256_hex(&b), "symbols": symbols })
                }
                Err(e) => {
                    eprintln!("warning    the analysis build has no executable {} to transfer the coverage to ({e})", x.display());
                    json!({ "executable": x, "executable_sha256": null, "symbols": null })
                }
            }
        }
        None => Value::Null,
    };
    // the records of both builds' steps, and the reference build's
    // executable, carried into the run: ingest shows the equivalence from
    // these, as they were when the tests ran (review of dca5b00, P1.2)
    let equivalence = match marker.as_ref().filter(|m| m["schema"] == "butterfly-coverage-build/2") {
        Some(m) => {
            let dir = root.join("equivalence");
            std::fs::create_dir_all(&dir)?;
            let copy = |from: &Path, to: &str| -> Result<Value> {
                let target = dir.join(to);
                std::fs::copy(from, &target).with_context(|| format!("cannot copy {} into the run", from.display()))?;
                file_entry(&root, &target)
            };
            let reference = PathBuf::from(m["reference_build"].as_str().unwrap_or_default());
            let carried = (|| -> Result<Value> {
                let reference_exe = reference.join(exe.strip_prefix(&build).context("the executable is not in the coverage build")?);
                Ok(json!({
                    "reference_build": reference,
                    "reference_steps": copy(Path::new(m["reference_steps"].as_str().context("the coverage build names no reference record")?), "reference-steps.json")?,
                    "coverage_steps": copy(Path::new(m["coverage_steps"].as_str().context("the coverage build names no record of its steps")?), "coverage-steps.json")?,
                    "reference_executable": copy(&reference_exe, "reference-executable")?,
                }))
            })();
            // the tests are collected all the same; only the transfer is not
            // possible (review of 2492bfb, P2-2)
            match carried {
                Ok(v) => v,
                Err(e) => {
                    let _ = std::fs::remove_dir_all(&dir);
                    eprintln!("note       {e:#}: the coverage cannot be transferred to the analysis build from this run (prepare again to restore it)");
                    json!({ "unavailable": format!("{e:#}") })
                }
            }
        }
        None => Value::Null,
    };

    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let run_id = format!("collect-{}", &sha256_hex(format!("{exe_sha} {revision:?} {nanos} {}", std::process::id()).as_bytes())[..16]);

    let mut executions = Vec::new();
    let mut outcomes = Vec::new();
    let mut unmeasured = 0;
    // each execution's profile files as they were when it closed
    let mut at_close: Vec<Vec<Closed>> = Vec::new();
    // the private copies of the raw profiles, made as each execution closes:
    // every merge and export reads these, never the folder a test can write
    // to, so what is measured is the bytes whose identity was taken
    // (Module 04 A3; review of 29c7fb9). Removed before publication.
    let work = root.join(".work");
    let private = |p: &Path| work.join(p.strip_prefix(&root).unwrap_or(p));
    for (i, t) in tests.iter().enumerate() {
        let id = format!("e{}", i + 1);
        let dir = root.join("executions").join(&id);
        std::fs::create_dir_all(&dir)?;
        let junit = dir.join("junit.xml");
        let args = selection(&t.name, &junit.display().to_string());
        let ran = Command::new(&ctest)
            .args(&args)
            .current_dir(&build)
            .env("LLVM_PROFILE_FILE", dir.join("%p.profraw"))
            // the verdict is read from CTest's own lines and the JUnit
            // report: no test output is echoed among them (review of 29c7fb9)
            .env_remove("CTEST_OUTPUT_ON_FAILURE")
            .output()
            .with_context(|| format!("cannot run {}", ctest.display()))?;
        let log = dir.join("ctest.log");
        std::fs::write(&log, [ran.stdout.as_slice(), ran.stderr.as_slice()].concat())?;
        let xml = std::fs::read_to_string(&junit).with_context(|| {
            format!("ctest wrote no JUnit report for {} ({}; CTest 3.21 or later writes one): {}", t.name, ran.status, String::from_utf8_lossy(&ran.stderr).trim())
        })?;
        let exit = ran.status.code();
        let log_text = String::from_utf8_lossy(&std::fs::read(&log)?).into_owned();
        let (outcome, message, _) = judge(&xml, &t.name, exit, &log_text).map_err(|e| anyhow::anyhow!("the JUnit report of {} cannot be used: {e}", t.name))?;
        let mut written: Vec<PathBuf> = std::fs::read_dir(&dir)?.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "profraw")).collect();
        written.sort();
        // LLVM's runtime creates its profile file when the process starts,
        // and fills it when the process exits: one that ended another way
        // (exec, a signal) leaves it empty. That is no profile, and merged it
        // would read as a test that reached nothing (T05.14).
        let (empty, profiles): (Vec<PathBuf>, Vec<PathBuf>) = written.into_iter().partition(|p| std::fs::metadata(p).is_ok_and(|m| m.len() == 0));
        // each profile's identity as it closed, and its private copy: a file
        // that changed while it was copied matches no identity, and is late
        let mut ids = Vec::new();
        for p in profiles.iter().chain(&empty) {
            let copy = private(p);
            std::fs::create_dir_all(copy.parent().context("a profile has a folder")?)?;
            std::fs::copy(p, &copy).with_context(|| format!("cannot copy {}", p.display()))?;
            let copied = sha256_file(&copy)?;
            ids.push(match closed(p) {
                Some(c) if c.sha == copied => c,
                _ => Closed { path: p.clone(), dev: 0, ino: 0, size: u64::MAX, sha: String::new() },
            });
        }
        let copies: Vec<PathBuf> = profiles.iter().map(|p| private(p)).collect();
        // one execution with an empty profile beside valid ones (a child
        // process that wrote its profile, a parent that ended by exec or a
        // signal): its valid counters count toward the run's coverage, but
        // what the test reached is not measured, and no reach is taken from
        // it (matrix M1, decision D4)
        let incomplete = !profiles.is_empty() && !empty.is_empty();
        let (profdata, export) = if profiles.is_empty() {
            unmeasured += 1;
            let why = if empty.is_empty() {
                "wrote no profile".to_string()
            } else {
                format!("left {} empty profile file(s), the process having ended before it wrote them,", empty.len())
            };
            eprintln!("warning    {id} {}: {why} so what it reached will not be measured", t.name);
            (Value::Null, Value::Null)
        } else if incomplete {
            unmeasured += 1;
            let (pd, ex) = (dir.join("coverage.profdata"), dir.join("coverage.json"));
            close(&profdata_tool, &cov, &exe, &copies, &pd, &ex).with_context(|| format!("closing {id} ({})", t.name))?;
            std::fs::remove_file(&ex)?;
            eprintln!(
                "warning    {id} {}: left {} empty profile file(s) beside {} written one(s), a process having ended before it wrote its own, so what it reached will not be measured; the written counters count toward the run's coverage, which is incomplete",
                t.name,
                empty.len(),
                profiles.len()
            );
            (file_entry(&root, &pd)?, Value::Null)
        } else {
            let (pd, ex) = (dir.join("coverage.profdata"), dir.join("coverage.json"));
            close(&profdata_tool, &cov, &exe, &copies, &pd, &ex).with_context(|| format!("closing {id} ({})", t.name))?;
            (file_entry(&root, &pd)?, file_entry(&root, &ex)?)
        };
        eprintln!("{id:<10} {:<32} {outcome:<5} {} profile(s)", t.name, profiles.len());
        executions.push(json!({
            "id": id,
            "test": t.name,
            // exactly how CTest was run, its report named inside the run,
            // and how it exited
            "ctest": { "args": selection(&t.name, &format!("executions/{id}/junit.xml")), "exit": exit },
            "outcome": outcome,
            "message": message,
            "junit": file_entry(&root, &junit)?,
            "log": file_entry(&root, &log)?,
            "profiles": profiles.iter().map(|p| file_entry(&root, p)).collect::<Result<Vec<_>>>()?,
            "empty_profiles": empty.iter().map(|p| file_entry(&root, p)).collect::<Result<Vec<_>>>()?,
            "profdata": profdata,
            "export": export,
            "late_profiles": [],
            "removed_profiles": [],
            "incomplete": incomplete,
        }));
        at_close.push(ids);
        outcomes.push((t.name.clone(), outcome, message));
        if i == 0 {
            pause("after-e1");
        }
    }
    // what CTest registers, asked again: the last CTest call of the run, so
    // that every check of the files below sees what was there after it
    // (Module 04 F1; review of f605335)
    let relisted = match list_tests(&ctest, &build) {
        Ok(now) if now.iter().map(Listed::registration).collect::<Vec<_>>() == listed.iter().map(Listed::registration).collect::<Vec<_>>() => None,
        Ok(_) => Some("the tests CTest registers changed while the tests ran: what an execution ran may not be what its record says".to_string()),
        Err(e) => Some(format!("what CTest registers cannot be listed again at the close of the run ({e:#})")),
    };
    // the run is sealed in rounds: each checks the files, builds the run's
    // coverage, results and record from the stable subset, and ends with a
    // last check of everything the tests could write to, after the last
    // external command. A change found there is taken in by another round;
    // a run that stays unsettled is not published (Module 04 A3; review of
    // 29c7fb9)
    let mut round = 0;
    let withheld = loop {
        round += 1;
        // a changed executable refuses the run before anything else is decided
        if sha256_file(&exe)? != exe_sha {
            bail!("{} changed while the tests ran: collect again from a build nothing else is writing", exe.display());
        }
        // a profile that appeared or changed after its execution closed (a late
        // writer): that execution is incomplete, with no reach of its own, and
        // only the stable on-time profiles count (Module 04 A3)
        for (x, was) in executions.iter_mut().zip(&at_close) {
            let id = x["id"].as_str().unwrap_or_default().to_string();
            let dir = root.join("executions").join(&id);
            // any other file appearing there could not be published as part of
            // a run, and is no profile to set aside: the run is refused
            if let Some(stray) = stray(&dir, x, &root) {
                bail!("{} appeared in {id}'s folder after it closed: a process still writing there; collect again. Nothing was published", stray.display());
            }
            let late = late_now(&dir, was);
            if late.is_empty() {
                continue;
            }
            let keep = |key: &str, x: &Value| -> Vec<Value> {
                x[key]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default()
                    .iter()
                    .filter(|e| !late.iter().any(|l| root.join(e["path"].as_str().unwrap_or_default()) == *l))
                    .cloned()
                    .collect()
            };
            let (profiles, empty) = (keep("profiles", x), keep("empty_profiles", x));
            // counted once: an execution already incomplete, or that wrote no
            // profile, is counted already
            let counted = x["incomplete"] == true || x["profdata"].is_null();
            for f in ["coverage.profdata", "coverage.json"] {
                let _ = std::fs::remove_file(dir.join(f));
            }
            x["profiles"] = json!(profiles);
            x["empty_profiles"] = json!(empty);
            x["late_profiles"] = json!(late.iter().filter(|p| p.is_file()).map(|p| file_entry(&root, p)).collect::<Result<Vec<_>>>()?);
            // a profile gone since it closed: named, so the record says why
            x["removed_profiles"] = json!(late.iter().filter(|p| !p.exists()).map(|p| p.strip_prefix(&root).unwrap_or(p).to_string_lossy().replace('\\', "/")).collect::<Vec<_>>());
            x["profdata"] = Value::Null;
            x["export"] = Value::Null;
            if !counted {
                unmeasured += 1;
            }
            x["incomplete"] = json!(true);
            eprintln!(
            "warning    {id} {}: {} profile file(s) appeared, changed or disappeared after it closed (a process still writing), so what it reached is not measured; only the profiles stable since it closed count toward the run's coverage",
            x["test"].as_str().unwrap_or_default(),
            late.len()
        );
        }
        // the run's coverage, from every execution's stable raw profiles
        let raw: Vec<PathBuf> =
            executions.iter().flat_map(|x| x["profiles"].as_array().cloned().unwrap_or_default()).filter_map(|e| e["path"].as_str().map(|p| private(&root.join(p)))).collect();
        if raw.is_empty() {
            if executions.iter().any(|x| x["late_profiles"].as_array().is_some_and(|l| !l.is_empty())) {
                bail!("no profile stayed as it was when its execution closed: what the tests reached cannot be measured, and nothing was published");
            }
            bail!("no test wrote a profile: is {} built with -fprofile-instr-generate -fcoverage-mapping?", exe.display());
        }
        let (pd, ex) = (root.join("coverage.profdata"), root.join("coverage.json"));
        close(&profdata_tool, &cov, &exe, &raw, &pd, &ex).context("merging the run's coverage")?;
        // which functions own the counters, read from the raw profiles: a name
        // two functions share is neither's measurement (review of 8fe66b8, P1)
        let ownership = match shared_profile_names(&profdata_tool, &raw) {
            Ok(names) => {
                for n in &names {
                    eprintln!("warning    two functions of the program share the profile name {n}: LLVM counts them as one, so neither is measured and the run credits nothing");
                }
                json!({ "shared_profile_names": names })
            }
            Err(e) => {
                eprintln!("warning    which functions own the counters cannot be read ({e:#}), so the run credits nothing");
                json!({ "unread": format!("{e:#}") })
            }
        };
        let mut withheld = withheld(&exe, &ex, &root, &symbols, compiler_withheld.as_deref(), revision.as_deref(), clean)?;
        withheld.extend(toolchain_withheld.clone());
        withheld.extend(relisted.clone());
        // registrations read only by running CTest (an include, a variable):
        // the command each test ran cannot be confirmed, so the run is manual
        // collection with no individual credit (Module 04 A1, dynamic includes)
        let unmodelled = crate::init::unmodelled(&build);
        if !unmodelled.is_empty() {
            withheld.push(format!(
            "CTest registers the tests through what Butterfly does not read without running CTest ({}), so the command each test ran cannot be confirmed: the run is a diagnostic, with no individual credit. Register the tests with add_test, then plan the collection with butterfly init",
            unmodelled.join("; ")
        ));
        }
        // the operation approved, worked out again after the last CTest call:
        // a tool or any other part of it changed since is a run that cannot be
        // credited (Module 04 F1; review of f605335)
        if let Some(approved) = &planned {
            match crate::init::operation_now(&o.build, &o.out, &o.tests, o.config.as_deref(), o.llvm_bin.as_deref()) {
                Ok((now, _)) => withheld.extend(crate::init::operation_changes(approved, &now).into_iter().map(|c| format!("{c}: it changed while the tests ran"))),
                Err(e) => withheld.push(format!("the operation approved cannot be worked out again at the close of the run: {e}")),
            }
        }
        // what the run read, again at its close: a change since it started is
        // a run that cannot be credited, kept as a diagnostic (Module 04 F1)
        for c in crate::init::input_changes(&inputs, &crate::init::inputs_now(&o.build, o.config.as_deref())) {
            withheld.push(format!("{c} while the tests ran"));
        }
        let revision_end = git(&source, &["rev-parse", "HEAD"]);
        if revision_end != revision {
            withheld.push(format!(
                "the source revision changed after collect started: commit {} when it started, {} at the end",
                revision.as_deref().map_or("none", |r| &r[..r.len().min(12)]),
                revision_end.as_deref().map_or("none", |r| &r[..r.len().min(12)])
            ));
        }
        let dirty_end = git(&source, &["status", "--porcelain", "--untracked-files=no", "--", "."]).filter(|s| !s.is_empty());
        if clean && revision_end == revision {
            if let Some(d) = &dirty_end {
                let files: Vec<&str> = d.lines().map(|l| l.get(3..).unwrap_or(l)).collect();
                withheld.push(format!(
                    "the sources differed from commit {} when the tests ended: {} changed while they ran",
                    revision.as_deref().map_or("", |r| &r[..r.len().min(12)]),
                    files.join(", ")
                ));
            }
        }
        // the configuration the run is planned and traced with is an input
        // like the sources: untracked, or changed from its commit, it is
        // not the reviewed one, and the run is a diagnostic that says so
        // (Module 05 F4, V01). Checked at the close, so a configuration
        // committed or changed while the tests ran is judged as it ended.
        let config_dirty = config_uncommitted(&source, o.config.as_deref());
        if revision.is_some() {
            for c in &config_dirty {
                withheld.push(format!("{c}: the configuration is not the one committed, so the run is a diagnostic. Commit it before collecting (Butterfly never commits)"));
            }
        }
        // decided before the run: the command carries it, so a commit made
        // between init and collect does not turn it into a creditable run
        if o.diagnostic {
            withheld.push(
                "collected with --diagnostic, a run init offers only as a diagnostic (butterfly.toml uncommitted, or a toolchain whose runs are diagnostic): it is a diagnostic whatever the checkout is now. For a creditable run, remove the cause and run butterfly init again for an ordinary plan"
                    .into(),
            );
        }
        let clean = clean && dirty_end.is_none() && revision_end == revision && config_dirty.is_empty();

        // with no trace selected, neither version key: an absent key is no
        // version, and an empty map would claim an empty set (Module 04 F4)
        let mut header = json!({ "schema": RESULTS_SCHEMA, "run_id": run_id, "attempts": "none-allowed" });
        if let Some(v) = &versions {
            header["case_versions"] = json!(v.case_versions);
            header["procedure_versions"] = json!(v.procedure_versions);
        }
        let mut results = serde_json::to_string(&header)? + "\n";
        for (name, outcome, message) in &outcomes {
            // a run that cannot be credited records no revision: no result of
            // it can then be bound to an analysed build, by the trace or
            // anything else that reads the results alone (review of d099efa,
            // P1-B). The outcomes stay, as observations.
            let mut build = json!({ "executable_sha256": exe_sha });
            match revision.as_ref() {
                Some(r) if withheld.is_empty() => build["revision"] = json!(r),
                _ if !withheld.is_empty() => build["withheld"] = json!(withheld),
                _ => {}
            }
            let mut line = json!({ "build": build, "test": name, "outcome": outcome });
            if let Some(m) = message {
                line["message"] = json!(m);
            }
            results += &(serde_json::to_string(&line)? + "\n");
        }
        write_run_file(&root, RESULTS, results.as_bytes(), "results")?;
        // a test build stops here as an interrupted collection would: its
        // results written, its record not (COL-06). Debug builds only.
        #[cfg(debug_assertions)]
        if std::env::var("BUTTERFLY_COLLECT_STOP").as_deref() == Ok("before-record") {
            eprintln!("stopped    BUTTERFLY_COLLECT_STOP=before-record: the results are written in {}, and the run is not closed", root.display());
            std::process::exit(130);
        }

        let mut record = json!({
            "schema": RECORD_SCHEMA,
            "run_id": run_id,
            "plan": o.plan,
            "operation": o.operation,
            // the canonical operation whose digest init printed and collect
            // checked: ingest checks the run against it (Module 04 F2)
            "approved_operation": planned,
            "source": { "root": source, "revision": revision, "clean": clean },
            "build": { "dir": build, "executable": exe, "executable_sha256": exe_sha, "analysis_build": analysis_build },
            "tools": {
                "ctest": ctest,
                "llvm_profdata": profdata_tool,
                "llvm_profdata_sha256": sha256_file(&profdata_tool)?,
                "llvm_cov": cov,
                "llvm_cov_sha256": sha256_file(&cov)?,
                "compiler": cc,
                "compilers": drivers,
                "compiler_version": compiler,
                "diagnostic": diagnostic
            },
            // the governing tool directory every LLVM tool came from, and the
            // compiler's own (Module 08 R5, H1)
            "tool_dirs": { "governing": llvm, "compiler": Path::new(&cc).parent() },
            // the Butterfly that collected the run (Module 08 H1)
            "butterfly": { "version": env!("CARGO_PKG_VERSION"), "sha256": std::env::current_exe().ok().and_then(|p| sha256_file(&p).ok()) },
            // no verified configuration is defined: no run claims one
            // (BF-SETUP-016, -032; Module 08 H4)
            "verified_configuration": null,
            "images": images(&root, &llvm, &exe, &exe_sha, &symbols, &analysis)?,
            "symbols": symbols,
            "analysis": analysis,
            "equivalence": equivalence,
            "ownership": ownership,
            "credit": { "withheld": withheld },
            // the tests collected, as CTest registers them, in the order of
            // their executions: each one's name, command and folder
            "inventory": tests.iter().map(Listed::registration).collect::<Vec<_>>(),
            "results": file_entry(&root, &root.join(RESULTS))?,
            "coverage": { "profdata": file_entry(&root, &pd)?, "export": file_entry(&root, &ex)? },
            "executions": executions,
        });
        record["closure_sha256"] = json!(closure_of(&record));
        write_run_file(&root, RECORD, (serde_json::to_string_pretty(&record)? + "\n").as_bytes(), "record")?;
        // the last check, after the last external command: the executable, and
        // every execution folder as the record describes it
        if sha256_file(&exe)? != exe_sha {
            bail!("{} changed while the run was being closed: collect again from a build nothing else is writing. Nothing was published", exe.display());
        }
        let unsettled: Vec<String> = executions
            .iter()
            .zip(&at_close)
            .filter(|(x, was)| {
                let dir = root.join("executions").join(x["id"].as_str().unwrap_or_default());
                let late = late_now(&dir, was);
                let recorded: Vec<PathBuf> = ["late_profiles"]
                    .iter()
                    .flat_map(|k| x[*k].as_array().cloned().unwrap_or_default())
                    .filter_map(|e| e["path"].as_str().map(|p| root.join(p)))
                    .chain(x["removed_profiles"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(|p| root.join(p))))
                    .collect();
                let mut recorded = recorded;
                recorded.sort();
                let entries = late.iter().filter(|p| p.is_file()).map(|p| file_entry(&root, p).ok()).collect::<Option<Vec<_>>>();
                late != recorded || entries.map(Value::from) != Some(x["late_profiles"].clone()) || stray(&dir, x, &root).is_some()
            })
            .map(|(x, _)| x["id"].as_str().unwrap_or_default().to_string())
            .collect();
        if unsettled.is_empty() {
            break withheld;
        }
        if round >= 3 {
            bail!("the profiles of {} kept changing while the run was being closed: its coverage cannot be settled; collect again when nothing else is writing. Nothing was published", unsettled.join(", "));
        }
        eprintln!("note       {} changed while the run was being closed: closing it again from the profiles that stayed as they were", unsettled.join(", "));
    };
    std::fs::remove_dir_all(&work).with_context(|| format!("cannot remove {}", work.display()))?;
    // the record is closed and every check done; only the rename is left
    pause("sealed");
    // the staging folder, held: the receipt goes into this folder and no
    // other, whatever is renamed around it (review of d27eee8, P1)
    let held = butterfly_ingest::fsauth::HeldDir::open(&root).with_context(|| format!("cannot hold the run folder {}", root.display()))?;
    rename_noreplace(&root, &out).with_context(|| format!("cannot publish the run as {}; nothing there was replaced, and the run was not kept", out.display()))?;
    // published: the folder is the run's now, not the staging's to remove
    let _ = staging.keep();
    pause("renamed");
    // the receipt says collect published this run, after the rename: a
    // folder without one -- interrupted before it, under any name, moved or
    // copied -- is no run, and ingest refuses it (F12, I05.1, R5)
    write_receipt(&held, &out, &run_id).with_context(|| {
        format!("this collection's publication receipt {RECEIPT} was not written for {}, so ingest refuses its run as unfinished. Collect again into another --out", out.display())
    })?;

    eprintln!("run        {run_id}: {} execution(s) of {}", tests.len(), exe.display());
    let count = |o: &str| outcomes.iter().filter(|(_, x, _)| *x == o).count();
    eprintln!(
        "outcomes   {} pass, {} fail, {} error, {} skip{}",
        count("pass"),
        count("fail"),
        count("error"),
        count("skip"),
        if unmeasured > 0 { format!("; {unmeasured} wrote no profile, so what it reached is not measured") } else { String::new() }
    );
    if let Some(d) = &o.operation {
        eprintln!("operation  {d} (checked before the tests ran: the tests registered, the executable, the tools, the run folder and the settings are the ones init planned)");
    }
    if let Some(p) = &o.plan {
        eprintln!("plan       {p} (the setup plan this command was printed by, as given: a reference collect does not check)");
    }
    if let Some(why) = &compiler_withheld {
        eprintln!("warning    {why}; build with a Homebrew or upstream LLVM clang for evidence");
    }
    for w in &withheld {
        eprintln!("withheld   {w}");
    }
    if !withheld.is_empty() {
        eprintln!("diagnostic the run is kept, but it can be credited with nothing: its results record no source revision, and ingest binds none of its tests");
    }
    eprintln!("wrote      {}", out.display());
    Ok(unmeasured)
}

/// The UUID and architecture of each image in `p`, as llvm-dwarfdump or
/// Xcode's dwarfdump print them: `UUID: 1A2B... (arm64) path`.
fn uuids(dwarfdump: &Path, p: &Path) -> Option<BTreeSet<String>> {
    // the governing directory's reader only: no PATH dwarfdump (R5)
    if !dwarfdump.is_file() {
        return None;
    }
    let o = Command::new(dwarfdump).arg("--uuid").arg(p).output().ok()?;
    let set: BTreeSet<String> = String::from_utf8_lossy(&o.stdout)
        .lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            (w.next()? == "UUID:").then(|| format!("{} {}", w.next().unwrap_or_default(), w.next().unwrap_or_default()))
        })
        .collect();
    (o.status.success() && !set.is_empty()).then_some(set)
}

/// Every regular file under `d`, sorted; a symlink in it is an error.
fn files_under(d: &Path) -> Result<Vec<PathBuf>> {
    fn walk(d: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
        for e in std::fs::read_dir(d).with_context(|| format!("cannot list {}", d.display()))? {
            let p = e?.path();
            let m = p.symlink_metadata()?;
            if m.is_dir() {
                walk(&p, out)?;
            } else if m.is_file() {
                out.push(p);
            } else {
                bail!("{} is not a regular file", p.display());
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(d, &mut out)?;
    out.sort();
    Ok(out)
}

/// On macOS the linker leaves the debug information in the object files,
/// and ingest reads the files the code was compiled from out of a `.dSYM`:
/// without one the source revision is not established, and no test of the
/// run is credited. The run keeps its own, in `symbols/` of the run
/// folder, and writes nothing beside the executable (review of 8d0f205,
/// decision 5):
///
/// - a bundle beside the executable whose UUID and architecture are the
///   executable's is copied in, unchanged; a stale one is left alone;
/// - otherwise dsymutil writes one into the run.
///
/// Either is kept only when its UUID and architecture are the executable's
/// and it holds a line table: dsymutil run after the build's object files
/// were removed writes a bundle with the right UUID and no lines.
/// Elsewhere the debug information is in the executable itself.
///
/// The record's `symbols`: null, or the bundle, its DWARF file and every
/// file in it with its digest.
/// The executable's debug information, written into the run's folder `sub`
/// (`symbols`, or `analysis-symbols` for the analysis build's executable,
/// whose own folder is never written to); `Null` when it cannot be had,
/// with a warning saying what that costs.
fn debug_info(exe: &Path, llvm: &Path, root: &Path, sub: &str) -> Result<Value> {
    if !cfg!(target_os = "macos") {
        return Ok(Value::Null);
    }
    let name = exe.file_name().context("the executable has no file name")?.to_string_lossy().to_string();
    let dwarfdump = llvm.join("llvm-dwarfdump");
    let want = uuids(&dwarfdump, exe);
    let has_lines = |dwarf: &Path| -> bool {
        dwarfdump.is_file()
            && Command::new(&dwarfdump).arg("--debug-line").arg(dwarf).output().is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).contains("file_names["))
    };
    let dir = root.join(sub);
    std::fs::create_dir(&dir)?;
    let bundle = dir.join(format!("{name}.dSYM"));
    let dwarf = bundle.join("Contents/Resources/DWARF").join(&name);
    let mut beside = exe.as_os_str().to_os_string();
    beside.push(".dSYM");
    let beside = PathBuf::from(beside);
    let mut how = String::new();
    if beside.symlink_metadata().is_ok_and(|m| m.is_dir()) && want.is_some() && uuids(&dwarfdump, &beside) == want {
        let copied = (|| -> Result<()> {
            for f in files_under(&beside)? {
                let to = bundle.join(f.strip_prefix(&beside)?);
                std::fs::create_dir_all(to.parent().context("a file in a bundle has a folder")?)?;
                std::fs::copy(&f, &to)?;
            }
            Ok(())
        })();
        if copied.is_ok() && has_lines(&dwarf) {
            how = format!("copied {} (UUID and architecture match the executable)", beside.display());
        } else {
            let _ = std::fs::remove_dir_all(&bundle);
        }
    }
    if how.is_empty() {
        // the governing directory's dsymutil only: no xcrun (R5)
        let ours = llvm.join("dsymutil");
        let ran = if ours.is_file() {
            Command::new(&ours).arg(exe).arg("-o").arg(&bundle).output()
        } else {
            Err(std::io::Error::other(format!("the governing tool directory {} has no dsymutil", llvm.display())))
        };
        let why = match ran {
            Ok(o) if o.status.success() => match (&want, uuids(&dwarfdump, &bundle)) {
                (Some(w), Some(d)) if *w == d && has_lines(&dwarf) => None,
                (Some(w), Some(d)) if *w == d => Some("dsymutil wrote debug information with no line table: the build's object files are gone. Keep the .dSYM the build writes beside the executable (clang -g writes one when it links), or the object files".to_string()),
                _ => Some("the debug information dsymutil wrote does not carry the executable's UUID and architecture".to_string()),
            },
            Ok(o) => Some(format!("dsymutil failed: {}", String::from_utf8_lossy(&o.stderr).trim())),
            Err(e) => Some(format!("dsymutil could not run: {e}")),
        };
        if let Some(why) = why {
            std::fs::remove_dir_all(&dir)?;
            if sub == "symbols" {
                eprintln!("warning    {why}; without debug information the source revision is not established, and ingest will credit no test of this run");
            } else {
                eprintln!("warning    {} (the analysis build's): {why}; without its debug information the coverage cannot be transferred to it", exe.display());
            }
            return Ok(Value::Null);
        }
        how = "wrote it with dsymutil (UUID and architecture match the executable)".to_string();
    }
    let files = files_under(&bundle)?;
    if !files.contains(&dwarf) {
        bail!("the run's debug information has no {}", dwarf.display());
    }
    eprintln!("dsym       {sub}/{name}.dSYM in the run: {how}");
    let rel = |p: &Path| p.strip_prefix(root).unwrap_or(p).to_string_lossy().replace('\\', "/");
    Ok(json!({
        "bundle": rel(&bundle),
        "dwarf": rel(&dwarf),
        "files": files.iter().map(|f| file_entry(root, f)).collect::<Result<Vec<_>>>()?,
    }))
}

/// The identity of the run's images (Module 08 H1): the executable the
/// tests ran and the analysis build's, each by path and SHA-256 and, from
/// the governing llvm-dwarfdump, UUID and architecture, with its debug
/// information in the run (`companion`: the DWARF file and its UUID and
/// architecture) when it has one.
fn images(root: &Path, llvm: &Path, exe: &Path, exe_sha: &str, symbols: &Value, analysis: &Value) -> Result<Value> {
    let dwarfdump = llvm.join("llvm-dwarfdump");
    let id = |p: &Path| -> (Value, Value) {
        match uuids(&dwarfdump, p).filter(|s| s.len() == 1).and_then(|s| s.into_iter().next()) {
            Some(e) => {
                let (u, a) = e.split_once(' ').unwrap_or((&e, ""));
                (json!(u), json!(a.trim_matches(|c| c == '(' || c == ')')))
            }
            None => (Value::Null, Value::Null),
        }
    };
    let image = |role: &str, path: &Path, sha: Value, symbols: &Value| -> Value {
        let (uuid, arch) = id(path);
        let companion = symbols["dwarf"].as_str().map(|d| {
            let (u, a) = id(&root.join(d));
            json!({ "dwarf": d, "uuid": u, "arch": a })
        });
        json!({ "role": role, "path": path, "sha256": sha, "uuid": uuid, "arch": arch, "companion": companion })
    };
    let mut out = vec![image("executable", exe, json!(exe_sha), symbols)];
    if let Some(x) = analysis["executable"].as_str() {
        out.push(image("analysis-executable", Path::new(x), analysis["executable_sha256"].clone(), &analysis["symbols"]));
    }
    Ok(Value::from(out))
}

/// The compiler the build names (`CMAKE_C_COMPILER`, else
/// `CMAKE_CXX_COMPILER`), as it says it is: its `--version` line, and why
/// its runs are credited with nothing, if they are. Only an LLVM clang that
/// is positively identified as one and is not Apple's is eligible; one that
/// cannot be run, exits unsuccessfully, or does not say it is a clang is
/// not identified, and is withheld until it is (review of 52a20f9, P2-02).
pub(crate) fn identify_compiler(cc: &str) -> (Option<String>, Option<String>) {
    if cc.is_empty() {
        return (None, Some("the build names no C or C++ compiler (CMAKE_C_COMPILER), so what built it is not identified".into()));
    }
    // a bounded probe: a compiler that does not answer at once is not
    // identified (self-review of 28ee0f9)
    let (status, stdout) = match butterfly_ingest::helper::run_any(Path::new(cc), &[std::ffi::OsStr::new("--version")], None, butterfly_ingest::helper::Bounds::probe()) {
        Ok((status, out, _)) => (status, out),
        Err(e) => return (None, Some(format!("the compiler that built it, {cc}, cannot be run to identify it ({e})"))),
    };
    if !status.success() {
        return (None, Some(format!("the compiler that built it, {cc}, did not identify itself: `--version` exited with {status}")));
    }
    let text = String::from_utf8_lossy(&stdout);
    let Some(version) = text.lines().find(|l| l.contains("clang version")).map(str::to_string) else {
        let first = text.lines().next().unwrap_or("nothing").trim().to_string();
        return (None, Some(format!("the compiler that built it, {cc}, is not identified as an LLVM clang: it says {first:?}")));
    };
    // Apple's clang and its Xcode LLVM tools are not a toolchain the
    // evidence is qualified with (BF-SETUP-071)
    let why = version.starts_with("Apple clang").then(|| format!("it was built by {version}, whose runs are diagnostic only"));
    (Some(version), why)
}

/// Why the run cannot be credited, decided once it is measured and
/// recorded in it (`credit.withheld`); empty when it can. Credit needs a
/// clean, committed checkout, a compiler whose runs are not diagnostic, and
/// every source the coverage names proven to be the one the executable was
/// compiled from by the checksums its debug information records
/// ([`butterfly_ingest::identity`]): a clean checkout alone does not say
/// the executable was built from it (review of d099efa, P1-A).
fn withheld(exe: &Path, export: &Path, root: &Path, symbols: &Value, compiler: Option<&str>, revision: Option<&str>, clean: bool) -> Result<Vec<String>> {
    let mut why = Vec::new();
    if let Some(c) = compiler {
        why.push(c.to_string());
    }
    match revision {
        None => why.push("the sources are not in a Git repository, so it records no source revision".to_string()),
        Some(r) if !clean => why.push(format!("the sources differed from commit {} when the tests ran", &r[..r.len().min(12)])),
        Some(_) => {}
    }
    let dwarf = symbols["dwarf"].as_str().map(|d| root.join(d));
    if cfg!(target_os = "macos") && dwarf.is_none() {
        why.push("it holds no debug information of the executable".to_string());
        return Ok(why);
    }
    let lim = butterfly_model::limits::Limits::from_env();
    let tables = match butterfly_ingest::objectcode::line_table_checksums(exe, dwarf.as_deref(), &lim) {
        Ok(t) => t,
        Err(e) => {
            why.push(format!("its debug information cannot be read: {e:#}"));
            return Ok(why);
        }
    };
    let cov: Value = serde_json::from_slice(&std::fs::read(export)?).context("the run's export is not JSON")?;
    let mut sources = Vec::new();
    for f in cov["data"][0]["files"].as_array().map(Vec::as_slice).unwrap_or_default() {
        let name = f["filename"].as_str().context("the run's export names a file without a name")?.to_string();
        match butterfly_model::limits::read_bounded(Path::new(&name), butterfly_model::limits::Kind::Source, &lim) {
            Ok(bytes) => sources.push((name, bytes)),
            Err(e) => why.push(format!("{name}: it cannot be read to compare with the build's checksum ({e})")),
        }
    }
    let named: Vec<(&str, &[u8])> = sources.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
    why.extend(butterfly_ingest::identity::unproven(&named, &tables));
    Ok(why)
}

/// Rename `from` to `to` only if nothing is at `to`: an empty directory
/// there is not replaced either, as a plain rename would.
fn rename_noreplace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let c =
        |p: &Path| std::ffi::CString::new(p.as_os_str().as_bytes()).map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, format!("{} holds a NUL byte", p.display())));
    let (f, t) = (c(from)?, c(to)?);
    #[cfg(target_os = "macos")]
    // SAFETY: two NUL-terminated paths that outlive the call
    let r = unsafe { libc::renamex_np(f.as_ptr(), t.as_ptr(), libc::RENAME_EXCL) };
    #[cfg(target_os = "linux")]
    // SAFETY: as above; renameat2 through the system call, which every
    // supported kernel has, whatever the C library wraps
    let r = unsafe { libc::syscall(libc::SYS_renameat2, libc::AT_FDCWD, f.as_ptr(), libc::AT_FDCWD, t.as_ptr(), libc::RENAME_NOREPLACE) } as libc::c_int;
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let r: libc::c_int = {
        let _ = (f, t);
        return Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "publishing a run without replacing needs macOS or Linux"));
    };
    if r == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// The outcome of the one test a report holds, which must be `name`. CTest
/// writes `classname` as the test's name again.
fn one_outcome(xml: &str, name: &str) -> Result<(&'static str, Option<String>), String> {
    let all = butterfly_trace::junit::outcomes(xml)?;
    let twice = format!("{name}::{name}");
    match all.len() {
        0 => Err("it reports no test".into()),
        1 => {
            let (id, v) = all.into_iter().next().unwrap_or_default();
            if id == name || id == twice {
                Ok(v)
            } else {
                Err(format!("it reports {id}, not {name}"))
            }
        }
        n => Err(format!("it reports {n} tests, not one: a CTest fixture or dependency ran with it, so what this test alone reached cannot be told apart")),
    }
}

// ---- verification, for `butterfly ingest --run` ----

/// One execution of a verified run.
pub struct Execution {
    pub id: String,
    pub test: String,
    /// The execution's own coverage export, when it wrote a whole profile.
    pub export: Option<(PathBuf, String)>,
    /// It left an empty profile beside written ones: its counters count
    /// toward the run's coverage, and it has no reach of its own.
    pub incomplete: bool,
    /// A profile of it was written or changed after it closed (a late
    /// writer): only its profiles stable since then count.
    pub late: bool,
}

/// What the equivalence of a prepared run's builds is shown from.
pub struct EquivalenceFiles {
    pub reference_steps: PathBuf,
    pub coverage_steps: PathBuf,
    pub reference_executable: PathBuf,
}

/// A run whose every link was verified.
pub struct Verified {
    pub run_id: String,
    /// The setup plan the run's command was printed by, as given: a
    /// reference, not checked.
    pub plan: Option<String>,
    /// The planned operation the run was checked against before it ran.
    pub operation: Option<String>,
    /// The build the run's coverage build was prepared from, and the
    /// coverage build itself, when `butterfly prepare` made it.
    pub analysis_build: Option<PathBuf>,
    pub build: PathBuf,
    pub results_sha256: String,
    pub export: PathBuf,
    pub export_sha256: String,
    pub executable: PathBuf,
    pub executable_sha256: String,
    /// The bytes verified as the executable: the private copy acquired with
    /// the run, which is what is analysed; `executable` only names it.
    pub executable_copy: PathBuf,
    pub source_root: PathBuf,
    /// The commit the sources were at when the tests ran, and whether the
    /// checkout was clean then.
    pub revision: Option<String>,
    pub clean: bool,
    /// Built by a compiler whose runs are diagnostic only (BF-SETUP-071),
    /// as the compiler said of itself.
    pub diagnostic: Option<String>,
    /// The run's own debug information: the DWARF file and its digest.
    pub dwarf: Option<(PathBuf, String)>,
    /// The analysis build's executable as it was when the run was
    /// collected, by digest, and its debug information made in the run.
    pub analysis_executable_sha256: Option<String>,
    pub analysis_dwarf: Option<(PathBuf, String)>,
    /// The analysis build's executable the run recorded.
    pub analysis_executable: Option<PathBuf>,
    /// The run's copies of both builds' records and of the reference
    /// executable, each checked against its digest.
    pub equivalence: Option<EquivalenceFiles>,
    /// Why the run holds no such files, when collect said.
    pub equivalence_unavailable: Option<String>,
    /// Why the run cannot be credited, as collect decided and recorded it.
    pub withheld: Vec<String>,
    /// The profile names two functions of the program share, as collect
    /// read them from the raw profiles; or why they were not read.
    pub ownership: Result<Vec<String>, String>,
    /// Every written raw profile of the run, each checked against its
    /// digest; and the llvm-profdata collect read them with.
    pub raw_profiles: Vec<PathBuf>,
    pub llvm_profdata: Option<PathBuf>,
    /// The compiler's `--version` line, as collect recorded it.
    pub compiler_version: Option<String>,
    /// The governing tool directory the run's LLVM tools came from (H1):
    /// ingest reads the run's objects with its llvm-objdump (H5).
    pub governing: Option<PathBuf>,
    pub executions: Vec<Execution>,
}

/// Every file of the run is one its record lists, once: a file added after
/// the run closed, or one listed twice, is not the run that was closed.
fn undeclared(dir: &Path, record: &Value) -> Result<(), String> {
    let mut listed = vec![RECORD.to_string(), RECEIPT.to_string()];
    for e in [
        &record["results"],
        &record["coverage"]["profdata"],
        &record["coverage"]["export"],
        &record["equivalence"]["reference_steps"],
        &record["equivalence"]["coverage_steps"],
        &record["equivalence"]["reference_executable"],
    ] {
        listed.extend(e["path"].as_str().map(str::to_string));
    }
    for e in record["symbols"]["files"].as_array().into_iter().chain(record["analysis"]["symbols"]["files"].as_array()).flatten() {
        listed.extend(e["path"].as_str().map(str::to_string));
    }
    for x in record["executions"].as_array().map(Vec::as_slice).unwrap_or_default() {
        for e in [&x["junit"], &x["log"], &x["profdata"], &x["export"]] {
            listed.extend(e["path"].as_str().map(str::to_string));
        }
        for p in x["profiles"].as_array().into_iter().chain(x["empty_profiles"].as_array()).chain(x["late_profiles"].as_array()).flatten() {
            listed.extend(p["path"].as_str().map(str::to_string));
        }
    }
    let mut once = BTreeSet::new();
    for p in &listed {
        if !once.insert(p.as_str()) {
            return Err(format!("the record lists {p} twice"));
        }
    }
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) -> std::io::Result<()> {
        for e in std::fs::read_dir(dir)? {
            let p = e?.path();
            if p.is_dir() {
                walk(root, &p, out)?;
            } else {
                out.push(p.strip_prefix(root).unwrap_or(&p).to_string_lossy().replace('\\', "/"));
            }
        }
        Ok(())
    }
    let mut found = Vec::new();
    walk(dir, dir, &mut found).map_err(|e| format!("the run cannot be listed: {e}"))?;
    found.sort();
    match found.iter().find(|f| !once.contains(f.as_str())) {
        Some(f) => Err(format!("the run holds {f}, which its record does not list: it was added after the run closed")),
        None => Ok(()),
    }
}

/// A file a record names, inside `dir`, that still has its digest.
fn checked(dir: &Path, entry: &Value, what: &str) -> Result<(PathBuf, String), String> {
    let rel = entry["path"].as_str().ok_or_else(|| format!("{what} names no file"))?;
    let want = entry["sha256"].as_str().ok_or_else(|| format!("{what} records no SHA-256"))?;
    let p = Path::new(rel);
    if rel.is_empty() || !p.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(format!("{what} names {rel:?}, which is not a path inside the run"));
    }
    let full = dir.join(p);
    // a regular file named once: never a link, never an alias of another
    {
        use std::os::unix::fs::MetadataExt;
        let m = std::fs::symlink_metadata(&full).map_err(|e| format!("{what} {rel} cannot be read: {e}"))?;
        if !m.file_type().is_file() {
            return Err(format!("{what} {rel} is a link or not a regular file: every file of a run is a regular file named once"));
        }
        if m.nlink() > 1 {
            return Err(format!("{what} {rel} has {} names (a hard link, an alias of another file): every file of a run is a regular file named once", m.nlink()));
        }
    }
    let bytes = std::fs::read(&full).map_err(|e| format!("{what} {rel} cannot be read: {e}"))?;
    let got = sha256_hex(&bytes);
    if got != want {
        return Err(format!("{what} {rel} is not the file the run recorded (SHA-256 {got}, recorded {want})"));
    }
    match entry["size"].as_u64() {
        Some(n) if n == bytes.len() as u64 => {}
        Some(n) => return Err(format!("{what} {rel} is not the file the run recorded ({} bytes, recorded {n})", bytes.len())),
        None => return Err(format!("{what} {rel} records no size: the run was collected by an earlier version of Butterfly; collect again")),
    }
    Ok((full, got))
}

/// The run executes exactly the tests the approved operation selects, each
/// with the program, arguments and folder approved; order is the listing's
/// and is checked apart (Module 04 A2).
fn approved_selection(approved: &Value, record: &Value, inventory: &[Value], executions: &[Execution]) -> Result<(), String> {
    // the build, the executable and the tools approved are the run's
    if approved["build"] != record["build"]["dir"] {
        return Err(format!("the run was collected from the build {}, not the approved {}", record["build"]["dir"], approved["build"]));
    }
    if approved["executable"]["path"] != record["build"]["executable"] || approved["executable"]["sha256"] != record["build"]["executable_sha256"] {
        return Err(format!(
            "the run's executable {} (SHA-256 {}) is not the approved one, {} (SHA-256 {})",
            record["build"]["executable"], record["build"]["executable_sha256"], approved["executable"]["path"], approved["executable"]["sha256"]
        ));
    }
    let approved_tool = |role: &str| approved["tools"].as_array().and_then(|t| t.iter().find(|t| t["tool"] == role)).cloned().unwrap_or(Value::Null);
    for (role, key) in [("llvm-profdata", "llvm_profdata"), ("llvm-cov", "llvm_cov")] {
        let a = approved_tool(role);
        if a["path"] != record["tools"][key] || a["sha256"] != record["tools"][&format!("{key}_sha256")] {
            return Err(format!("the run's {role} {} is not the approved one, {} (SHA-256 {})", record["tools"][key], a["path"], a["sha256"]));
        }
    }
    // every compiler the operation bound is the run's (self-review of
    // 7acbd0c, P3)
    if approved_tool("compiler")["path"] != record["tools"]["compiler"] {
        return Err(format!("the run's compiler {} is not the approved one, {}", record["tools"]["compiler"], approved_tool("compiler")["path"]));
    }
    let mut bound: Vec<Value> = std::iter::once("compiler").chain(MORE_COMPILERS).map(approved_tool).filter(|t| !t.is_null()).map(|t| t["path"].clone()).collect();
    bound.sort_by(|a, b| a.as_str().cmp(&b.as_str()));
    let ran: Vec<Value> = record["tools"]["compilers"].as_array().cloned().unwrap_or_default();
    // an operation that bound more than one compiler is the run's only if
    // the run names them all (self-review of 28ee0f9); a build of more
    // compilers than are bound is a diagnostic, and its bound ones must be
    // among the run's
    let many = bound.len() > 1;
    if (many || !ran.is_empty()) && !(ran == bound || (ran.len() > bound.len() && bound.len() == MORE_COMPILERS.len() + 1 && bound.iter().all(|b| ran.contains(b)))) {
        return Err(format!("the run's compilers {} are not the approved ones, {}", record["tools"]["compilers"], Value::from(bound)));
    }
    if approved_tool("ctest")["path"] != record["tools"]["ctest"] {
        return Err(format!("the run's ctest {} is not the approved one, {}", record["tools"]["ctest"], approved_tool("ctest")["path"]));
    }
    let want: BTreeSet<&str> = approved["tests"].as_array().map(Vec::as_slice).unwrap_or_default().iter().filter_map(Value::as_str).collect();
    let ran: BTreeSet<&str> = executions.iter().map(|x| x.test.as_str()).collect();
    let missing: Vec<&str> = want.difference(&ran).copied().collect();
    if !missing.is_empty() {
        return Err(format!("the approved operation selects {}, which the run does not execute: it is not the run approved", missing.join(", ")));
    }
    let extra: Vec<&str> = ran.difference(&want).copied().collect();
    if !extra.is_empty() {
        return Err(format!("the run executes {}, which the approved operation does not select", extra.join(", ")));
    }
    for listed in inventory {
        let test = listed["test"].as_str().unwrap_or_default();
        let Some(c) = approved["commands"].as_array().and_then(|c| c.iter().find(|c| c["test"] == test)) else {
            return Err(format!("the approved operation has no command for {test}"));
        };
        let command = listed["command"].as_array().map(Vec::as_slice).unwrap_or_default();
        if command.first() != Some(&c["program"]) {
            return Err(format!("{test} ran {}, not the approved program {}", command.first().unwrap_or(&Value::Null), c["program"]));
        }
        if json!(command.get(1..).unwrap_or_default()) != c["args"] {
            return Err(format!("{test}'s recorded command arguments {} are not the approved arguments {}", json!(command.get(1..).unwrap_or_default()), c["args"]));
        }
        if listed["cwd"] != c["cwd"] {
            return Err(format!("{test}'s recorded working directory {} is not the approved one {}", listed["cwd"], c["cwd"]));
        }
    }
    Ok(())
}

/// Each execution's coverage and the run's, made again from the verified
/// raw profiles with the recorded tools, equal byte for byte to what the
/// run retains: a retained export is never taken on its own word (Module 04
/// F3). A tool missing, changed or of another LLVM refuses; there is no
/// fallback to a retained export.
fn regenerated(dir: &Path, record: &Value, exe: &Path, executions: &[(String, Vec<PathBuf>, Value, Value)]) -> Result<(), String> {
    let mut tools = Vec::new();
    for (role, key) in [("llvm-profdata", "llvm_profdata"), ("llvm-cov", "llvm_cov")] {
        let path = PathBuf::from(record["tools"][key].as_str().ok_or_else(|| format!("the record names no {role}"))?);
        let want = record["tools"][&format!("{key}_sha256")]
            .as_str()
            .ok_or_else(|| format!("the record keeps no digest of its {role}: collected by an earlier version of Butterfly; collect again"))?;
        let bytes = std::fs::read(&path).map_err(|e| format!("the recorded {role} {} cannot be read ({e}): the run's coverage cannot be regenerated", path.display()))?;
        if sha256_hex(&bytes) != want {
            return Err(format!("the recorded {role} {} is not the tool the run was collected with (SHA-256 {}, recorded {want})", path.display(), sha256_hex(&bytes)));
        }
        // the tool is the one collect ran, by its digest; and, where the
        // compiler is identified, of its LLVM (a run of an unidentified
        // compiler is diagnostic, and has no version to compare)
        if let Some(c) = record["tools"]["compiler_version"].as_str() {
            llvm_tool_matches(&path, Some(c)).map_err(|e| format!("the recorded {role}: {e}"))?;
        }
        tools.push(path);
    }
    let (profdata_tool, cov) = (&tools[0], &tools[1]);
    let tmp = tempfile::tempdir().map_err(|e| format!("no folder to regenerate the coverage in: {e}"))?;
    let same = |entry: &Value, made: &Path, what: &str| -> Result<(), String> {
        let rel = entry["path"].as_str().unwrap_or("?");
        let kept = std::fs::read(dir.join(rel)).map_err(|e| format!("{what} {rel} cannot be read: {e}"))?;
        let again = std::fs::read(made).map_err(|e| e.to_string())?;
        if kept != again {
            return Err(format!("{what} {rel} differs from the one regenerated from the raw profiles with the recorded tools: it does not match what was measured"));
        }
        Ok(())
    };
    let mut all = Vec::new();
    for (k, (id, profiles, pd, ex)) in executions.iter().enumerate() {
        all.extend(profiles.iter().cloned());
        if profiles.is_empty() || pd.is_null() {
            continue;
        }
        let (p, e) = (tmp.path().join(format!("{k}.profdata")), tmp.path().join(format!("{k}.json")));
        close(profdata_tool, cov, exe, profiles, &p, &e).map_err(|e| format!("{id}'s coverage cannot be regenerated: {e:#}"))?;
        same(pd, &p, &format!("{id}'s profile data"))?;
        if !ex.is_null() {
            same(ex, &e, &format!("{id}'s export"))?;
        }
    }
    let (p, e) = (tmp.path().join("run.profdata"), tmp.path().join("run.json"));
    close(profdata_tool, cov, exe, &all, &p, &e).map_err(|e| format!("the run's coverage cannot be regenerated: {e:#}"))?;
    same(&record["coverage"]["profdata"], &p, "the run's merged profile data")?;
    same(&record["coverage"]["export"], &e, "the run's merged export")
}

/// Verify a collected run before anything of it is credited: its record's
/// digest, every file's digest, that the results and each JUnit report say
/// what the record says of each execution, and that the executable is
/// still the one the tests ran. Any broken link is the whole run's.
/// A run and the executable its tests ran, copied into a private folder
/// (mode 0700, outside the project) before anything of them is verified:
/// what ingest verifies and then reads are these copies, so a file
/// replaced in the run or the build after acquisition changes nothing that
/// is analysed (Module 05 F1). Dropped, the copies are removed.
pub struct Acquired {
    pub dir: PathBuf,
    pub executable: PathBuf,
    _private: Private,
}

/// A private folder of this process, listed for removal at exit while it
/// exists: unlisted when it is removed here, so the exit never removes a
/// path that may by then name another folder (independent review of
/// 7165f90, P3-9).
struct Private(Option<tempfile::TempDir>);

impl Private {
    fn path(&self) -> &Path {
        self.0.as_ref().expect("held until dropped").path()
    }
}

impl Drop for Private {
    fn drop(&mut self) {
        if let Some(d) = self.0.take() {
            let p = d.path().to_path_buf();
            drop(d);
            let mut dirs = PRIVATE.lock().unwrap_or_else(|e| e.into_inner());
            dirs.retain(|x| x != &p);
        }
    }
}

/// Copy the run folder `run` (as it is, entry by entry: a link stays a link
/// and is refused by verification; a file with more than one name, or an
/// entry that is neither file, folder nor link, is refused here) and the
/// executable its record names.
pub fn acquire(run: &Path) -> Result<Acquired, String> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let private = Private(Some(tempfile::Builder::new().prefix(PRIVATE_PREFIX).tempdir().map_err(|e| format!("no private folder to acquire the run into: {e}"))?));
    register_private(private.path());
    std::fs::set_permissions(private.path(), std::fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
    let dir = private.path().join("run");
    let m = std::fs::symlink_metadata(run).map_err(|e| format!("{} cannot be read: {e}", run.display()))?;
    if !m.file_type().is_dir() {
        return Err(format!("{} is a link or not a folder: a run is a folder", run.display()));
    }
    fn copy_tree(from: &Path, to: &Path, rel: &Path) -> Result<(), String> {
        std::fs::create_dir(to).map_err(|e| e.to_string())?;
        let mut entries: Vec<_> = std::fs::read_dir(from).map_err(|e| format!("{} cannot be read: {e}", rel.display()))?.collect::<Result<_, _>>().map_err(|e| e.to_string())?;
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let (src, dst, r) = (e.path(), to.join(e.file_name()), rel.join(e.file_name()));
            let m = std::fs::symlink_metadata(&src).map_err(|e| format!("{} cannot be read: {e}", r.display()))?;
            let t = m.file_type();
            if t.is_dir() {
                copy_tree(&src, &dst, &r)?;
            } else if t.is_symlink() {
                let target = std::fs::read_link(&src).map_err(|e| e.to_string())?;
                std::os::unix::fs::symlink(target, &dst).map_err(|e| e.to_string())?;
            } else if t.is_file() {
                if m.nlink() > 1 {
                    return Err(format!("{} has {} names (a hard link, an alias of another file): every file of a run is a regular file named once", r.display(), m.nlink()));
                }
                copy_file(&src, &dst).map_err(|e| format!("{} cannot be copied: {e}", r.display()))?;
            } else {
                return Err(format!("{} in the run is a link or not a regular file: every file of a run is a regular file named once", r.display()));
            }
        }
        Ok(())
    }
    copy_tree(run, &dir, Path::new(""))?;
    // the executable the record names, read once and copied with its mode
    let text = std::fs::read_to_string(dir.join(RECORD)).map_err(|e| format!("{} has no readable {RECORD}: {e}", run.display()))?;
    let record: Value = serde_json::from_str(&text).map_err(|e| format!("{RECORD} is not JSON: {e}"))?;
    let named = PathBuf::from(record["build"]["executable"].as_str().ok_or("the record names no executable")?);
    let bin = private.path().join("bin");
    std::fs::create_dir(&bin).map_err(|e| e.to_string())?;
    let executable = bin.join(named.file_name().ok_or("the record's executable has no file name")?);
    copy_file(&named, &executable).map_err(|e| format!("the executable the tests ran, {}, cannot be read: {e}", named.display()))?;
    Ok(Acquired { dir, executable, _private: private })
}

const PRIVATE_PREFIX: &str = "butterfly-ingest-";

/// The private folders of this process: removed when it exits, also by
/// `std::process::exit`, which runs no destructor (a refusal ends so).
/// Only these: a folder this process did not make is never removed, whatever
/// its name, so one left by a killed ingest stays in the system's temporary
/// folder (review of 38edb03, P1).
static PRIVATE: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

extern "C" fn remove_private() {
    if let Ok(dirs) = PRIVATE.lock() {
        for d in dirs.iter() {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

fn register_private(dir: &Path) {
    let mut dirs = PRIVATE.lock().unwrap_or_else(|e| e.into_inner());
    if dirs.is_empty() {
        // SAFETY: registers a plain function with no arguments, once
        unsafe { libc::atexit(remove_private) };
    }
    dirs.push(dir.to_path_buf());
}

/// Copy one regular file by reading it once through a handle that does not
/// follow a link, keeping its permission bits.
fn copy_file(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut src = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(from)?;
    let m = src.metadata()?;
    if !m.file_type().is_file() {
        return Err(std::io::Error::other("not a regular file"));
    }
    let mut dst = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(to)?;
    std::io::copy(&mut src, &mut dst)?;
    std::fs::set_permissions(to, std::fs::Permissions::from_mode(m.permissions().mode() & 0o700))?;
    Ok(())
}

/// Verify the acquired copies, the run's and the executable's: never the
/// files in place, which can change after they are checked.
pub fn verify_acquired(a: &Acquired) -> Result<Verified, String> {
    verify_at(&a.dir, &a.executable)
}

fn verify_at(dir: &Path, executable_copy: &Path) -> Result<Verified, String> {
    let text = std::fs::read_to_string(dir.join(RECORD)).map_err(|e| format!("{} has no readable {RECORD}: {e}", dir.display()))?;
    let record: Value = serde_json::from_str(&text).map_err(|e| format!("{RECORD} is not JSON: {e}"))?;
    if record["schema"] != RECORD_SCHEMA {
        return Err(format!("{RECORD} is not a {RECORD_SCHEMA} record"));
    }
    let closure = record["closure_sha256"].as_str().ok_or("the record has no closure digest")?;
    let got = closure_of(&record);
    if got != closure {
        return Err(format!("the record was changed after the run closed (closure SHA-256 {got}, recorded {closure})"));
    }
    let run_id = record["run_id"].as_str().filter(|s| !s.is_empty()).ok_or("the record names no run")?.to_string();
    let digest = |key: &str| match &record[key] {
        Value::Null => Ok(None),
        Value::String(p) if is_plan_digest(p) => Ok(Some(p.clone())),
        other => Err(format!("the record's {key} is not a digest: {other}")),
    };
    let (plan, operation) = (digest("plan")?, digest("operation")?);
    // a planned run keeps the canonical operation approved, and it hashes
    // to the run's digest (Module 04 F2)
    let approved = match (&operation, record.get("approved_operation").unwrap_or(&Value::Null)) {
        (Some(d), a @ Value::Object(_)) => {
            let got = format!("sha256:{}", sha256_hex(a.to_string().as_bytes()));
            if &got != d {
                return Err("the run's approved operation does not hash to the operation it was collected under: it is not the operation approved; run butterfly init and collect again".to_string());
            }
            if a["schema"] != crate::init::OPERATION_SCHEMA {
                return Err(format!("the run's approved operation is of schema {}, not {}: collect again", a["schema"], crate::init::OPERATION_SCHEMA));
            }
            Some(a.clone())
        }
        (Some(_), _) => {
            return Err(
                "the run was collected under an operation init planned, and its record keeps no approved operation to check it against: it was collected by an earlier version of Butterfly; run butterfly init and collect again"
                    .to_string(),
            )
        }
        (None, Value::Null) => None,
        (None, _) => return Err("the record keeps an approved operation and names no operation digest".into()),
    };
    let analysis_build = record["build"]["analysis_build"].as_str().map(PathBuf::from);
    let build = PathBuf::from(record["build"]["dir"].as_str().ok_or("the record names no build")?);
    let exe_sha = record["build"]["executable_sha256"].as_str().ok_or("the record names no executable digest")?;
    let executable = PathBuf::from(record["build"]["executable"].as_str().ok_or("the record names no executable")?);
    let executable_copy = executable_copy.to_path_buf();
    match std::fs::read(&executable_copy) {
        Ok(b) if sha256_hex(&b) == exe_sha => {}
        Ok(_) => return Err(format!("{} is no longer the executable the tests ran: it was rebuilt after the run", executable.display())),
        Err(e) => return Err(format!("the executable the tests ran, {}, cannot be read: {e}", executable.display())),
    }
    let (results, results_sha256) = checked(dir, &record["results"], "the results")?;
    checked(dir, &record["coverage"]["profdata"], "the merged profile")?;
    let (export, export_sha256) = checked(dir, &record["coverage"]["export"], "the merged export")?;

    let execs = record["executions"].as_array().ok_or("the record lists no executions")?;
    let lines: Vec<Value> = std::fs::read_to_string(&results)
        .map_err(|e| e.to_string())?
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()
        .map_err(|e| format!("the results are not JSON Lines: {e}"))?;
    let Some((header, records)) = lines.split_first() else { return Err("the results are empty".into()) };
    if header["schema"] != RESULTS_SCHEMA || header["run_id"] != run_id.as_str() {
        return Err(format!("the results are not run {run_id}'s"));
    }
    if records.len() != execs.len() {
        return Err(format!("the results hold {} record(s) for {} execution(s)", records.len(), execs.len()));
    }
    let mut raw_profiles = Vec::new();
    let withheld: Vec<String> = match record["credit"]["withheld"].as_array() {
        Some(w) => w.iter().map(|x| x.as_str().map(str::to_string).ok_or("the record's withheld credit is not a list of reasons")).collect::<Result<_, _>>()?,
        None => return Err("the record does not say whether the run can be credited".into()),
    };
    // the tests collected, one registration per execution, in order, each
    // running the executable the record names
    let inventory = record["inventory"]
        .as_array()
        .ok_or("the record lists no inventory of the tests it collected: it was collected by an earlier version of Butterfly, which did not bind each execution to its test; collect again")?;
    if inventory.len() != execs.len() {
        return Err(format!("the record's inventory lists {} test(s) for {} execution(s)", inventory.len(), execs.len()));
    }
    let mut seen = BTreeSet::new();
    let mut executions = Vec::new();
    let mut regenerate: Vec<(String, Vec<PathBuf>, Value, Value)> = Vec::new();
    for (k, (x, r)) in execs.iter().zip(records).enumerate() {
        let id = x["id"].as_str().filter(|s| *s == format!("e{}", k + 1)).ok_or_else(|| format!("execution {} is out of order", k + 1))?.to_string();
        let test = x["test"].as_str().ok_or_else(|| format!("{id} names no test"))?.to_string();
        if !seen.insert(test.clone()) {
            return Err(format!("{test} is executed twice in one run"));
        }
        let listed = &inventory[k];
        if listed["test"] != test.as_str() || listed["command"][0] != executable.display().to_string().as_str() {
            return Err(format!("the record's inventory lists {} running {} where {id} ran {test} of {}", listed["test"], listed["command"][0], executable.display()));
        }
        if x["ctest"]["args"] != json!(selection(&test, &format!("executions/{id}/junit.xml"))) {
            return Err(format!("{id} was not run as the selection of {test} alone: CTest was given {}", x["ctest"]["args"]));
        }
        let exit = match &x["ctest"]["exit"] {
            Value::Null => None,
            v => Some(v.as_i64().and_then(|c| i32::try_from(c).ok()).ok_or_else(|| format!("{id}'s CTest exit status is not a number: {v}"))?),
        };
        let outcome = x["outcome"].as_str().unwrap_or_default();
        let message = x["message"].as_str();
        // the results carry the revision only of a run that can be credited
        let revision_ok = if withheld.is_empty() {
            r["build"]["revision"] == record["source"]["revision"] && r["build"].get("withheld").is_none()
        } else {
            r["build"].get("revision").is_none() && r["build"]["withheld"] == json!(withheld)
        };
        if r["test"] != test.as_str() || r["outcome"] != outcome || r["message"].as_str() != message || r["build"]["executable_sha256"] != exe_sha || !revision_ok {
            return Err(format!("the results' record {} is not what {id} ({test}) recorded", k + 1));
        }
        // every file of an execution lies in its own folder, and only there
        let own = format!("executions/{id}/");
        // the folder itself, not a link to another
        if std::fs::symlink_metadata(dir.join(own.trim_end_matches('/'))).map(|m| !m.file_type().is_dir()).unwrap_or(true) {
            return Err(format!("{own} is a link or not a folder: every execution's files lie in a folder of its own"));
        }
        let roles = [("junit", &x["junit"]), ("log", &x["log"]), ("profdata", &x["profdata"]), ("export", &x["export"])];
        let lists = ["profiles", "empty_profiles", "late_profiles"].map(|k| (k, x[k].as_array().map(Vec::as_slice).unwrap_or_default()));
        for (role, e) in roles.into_iter().chain(lists.iter().flat_map(|(k, l)| l.iter().map(move |e| (*k, e)))) {
            if let Some(p) = e["path"].as_str() {
                if !p.strip_prefix(&own).is_some_and(|rest| !rest.is_empty() && !rest.contains('/')) {
                    return Err(format!("{id}'s {role} {p} is not in {own}: every file of an execution lies in its own folder"));
                }
            }
        }
        let (junit, _) = checked(dir, &x["junit"], &format!("{id}'s JUnit report"))?;
        let xml = std::fs::read_to_string(&junit).map_err(|e| e.to_string())?;
        let (log_path, _) = checked(dir, &x["log"], &format!("{id}'s log"))?;
        let log_text = String::from_utf8_lossy(&std::fs::read(&log_path).map_err(|e| e.to_string())?).into_owned();
        let (decided, why, said) = judge(&xml, &test, exit, &log_text).map_err(|e| format!("{id}'s JUnit report cannot be used: {e}"))?;
        if decided != outcome || why.as_deref() != message {
            return Err(format!(
                "{id}'s JUnit report says {test} ended {said} and CTest exited {}, which comes to {decided}{}; the record says {outcome}{}",
                exit.map_or("by a signal".to_string(), |c| c.to_string()),
                why.map(|m| format!(" ({m})")).unwrap_or_default(),
                message.map(|m| format!(" ({m})")).unwrap_or_default()
            ));
        }
        let mut own_profiles = Vec::new();
        for p in x["profiles"].as_array().map(Vec::as_slice).unwrap_or_default() {
            let (path, sha) = checked(dir, p, &format!("{id}'s profile"))?;
            if sha == EMPTY_SHA256 {
                return Err(format!("{id}'s profile {} is empty: it is no profile, and nothing measured can come of it", path.display()));
            }
            own_profiles.push(path.clone());
            raw_profiles.push(path);
        }
        let late = x["late_profiles"].as_array().map(Vec::as_slice).unwrap_or_default();
        for p in late {
            checked(dir, p, &format!("{id}'s late profile"))?;
        }
        // a profile gone after its execution closed: in its folder, and gone
        let removed = x["removed_profiles"].as_array().map(Vec::as_slice).unwrap_or_default();
        for p in removed {
            let rel = p.as_str().ok_or_else(|| format!("{id}'s removed profiles are not a list of paths"))?;
            if !rel.strip_prefix(&own).is_some_and(|rest| !rest.is_empty() && !rest.contains('/')) {
                return Err(format!("{id}'s removed profile {rel} is not in {own}"));
            }
            if dir.join(rel).symlink_metadata().is_ok() {
                return Err(format!("{id}'s profile {rel} is recorded as removed, and is there"));
            }
        }
        let late_or_removed = !late.is_empty() || !removed.is_empty();
        for p in x["empty_profiles"].as_array().map(Vec::as_slice).unwrap_or_default() {
            let (path, sha) = checked(dir, p, &format!("{id}'s empty profile file"))?;
            if sha != EMPTY_SHA256 {
                return Err(format!("{id}'s profile file {} is recorded as empty, and is not", path.display()));
            }
        }
        // an execution that left an empty profile beside written ones is
        // incomplete: its profile data counts toward the run's, and no reach
        // is taken from it; a record saying otherwise is not this version's
        let (written, emptied) = (x["profiles"].as_array().is_some_and(|p| !p.is_empty()), x["empty_profiles"].as_array().is_some_and(|p| !p.is_empty()));
        let incomplete = (written && emptied) || late_or_removed;
        if x["incomplete"].as_bool().unwrap_or(false) != incomplete {
            return Err(format!("{id} is recorded as {}incomplete, and its profile files say otherwise", if incomplete { "not " } else { "" }));
        }
        if late_or_removed && !(x["profdata"].is_null() && x["export"].is_null()) {
            return Err(format!("{id} has a profile written, changed or removed after it closed, and its record keeps a measurement of it"));
        }
        let export = match (&x["profdata"], &x["export"], incomplete) {
            (Value::Null, Value::Null, false) if !written => None,
            (Value::Null, Value::Null, false) => return Err(format!("{id} wrote profiles, and its record keeps no measurement of them")),
            (Value::Null, Value::Null, true) if late_or_removed => None,
            (pd, Value::Null, true) if !pd.is_null() => {
                checked(dir, pd, &format!("{id}'s profile data"))?;
                None
            }
            (_, _, true) => return Err(format!("{id} left an empty profile beside written ones, and its record gives it a reach of its own")),
            (pd, ex, false) => {
                checked(dir, pd, &format!("{id}'s profile data"))?;
                let e = checked(dir, ex, &format!("{id}'s export"))?;
                if own_profiles.is_empty() {
                    return Err(format!("{id}'s export {} is retained with no raw profile it can be regenerated from", ex["path"].as_str().unwrap_or("?")));
                }
                Some(e)
            }
        };
        regenerate.push((id.clone(), own_profiles, x["profdata"].clone(), x["export"].clone()));
        executions.push(Execution { id, test, export, incomplete, late: !late.is_empty() });
    }
    let source_root = PathBuf::from(record["source"]["root"].as_str().unwrap_or_default());
    let symbols = |s: &Value, what: &str| -> Result<Option<(PathBuf, String)>, String> {
        match s {
            Value::Null => Ok(None),
            s => {
                let mut dwarf = None;
                for f in s["files"].as_array().map(Vec::as_slice).unwrap_or_default() {
                    let got = checked(dir, f, what)?;
                    if f["path"].as_str().is_some() && f["path"] == s["dwarf"] {
                        dwarf = Some(got);
                    }
                }
                Ok(Some(dwarf.ok_or(format!("the record's {what} names no DWARF file among its files"))?))
            }
        }
    };
    let dwarf = symbols(&record["symbols"], "the run's debug information")?;
    let analysis_dwarf = symbols(&record["analysis"]["symbols"], "debug information of the analysis build's executable")?;
    let analysis_executable_sha256 = record["analysis"]["executable_sha256"].as_str().map(str::to_string);
    let analysis_executable = record["analysis"]["executable"].as_str().map(PathBuf::from);
    let equivalence_unavailable = record["equivalence"]["unavailable"].as_str().map(str::to_string);
    let equivalence = match &record["equivalence"] {
        Value::Null => None,
        e if e["unavailable"].is_string() => None,
        e => Some(EquivalenceFiles {
            reference_steps: checked(dir, &e["reference_steps"], "the reference build's record of its steps")?.0,
            coverage_steps: checked(dir, &e["coverage_steps"], "the coverage build's record of its steps")?.0,
            reference_executable: checked(dir, &e["reference_executable"], "the reference executable")?.0,
        }),
    };
    undeclared(dir, &record)?;
    if let Some(a) = &approved {
        approved_selection(a, &record, inventory, &executions)?;
    }
    regenerated(dir, &record, &executable_copy, &regenerate)?;
    // which functions own the counters: a run that does not say is not
    // known to own them uniquely
    let ownership = match &record["ownership"] {
        o if o["shared_profile_names"].is_array() => o["shared_profile_names"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|n| n.as_str().map(str::to_string).ok_or("the record's shared profile names are not a list of names".to_string()))
            .collect::<Result<Vec<_>, _>>()
            .map(Ok)?,
        o => Err(o["unread"].as_str().map(str::to_string).unwrap_or_else(|| "the run records no reading of which functions own its counters".into())),
    };
    let diagnostic = (record["tools"]["diagnostic"] != false).then(|| record["tools"]["compiler_version"].as_str().unwrap_or("an unidentified compiler").to_string());
    // last: every specific refusal of the record and its files comes
    // first, and the receipt decides only whether a run that holds
    // together was ever published (I05.1, R5)
    published(dir, &record)?;
    Ok(Verified {
        run_id,
        plan,
        operation,
        analysis_build,
        build,
        results_sha256,
        export,
        export_sha256,
        executable,
        executable_sha256: exe_sha.to_string(),
        executable_copy,
        source_root,
        revision: record["source"]["revision"].as_str().map(str::to_string),
        clean: record["source"]["clean"] == true,
        diagnostic,
        dwarf,
        analysis_executable_sha256,
        analysis_dwarf,
        analysis_executable,
        equivalence,
        equivalence_unavailable,
        withheld,
        ownership,
        raw_profiles,
        llvm_profdata: record["tools"]["llvm_profdata"].as_str().map(PathBuf::from),
        compiler_version: record["tools"]["compiler_version"].as_str().map(str::to_string),
        governing: record["tool_dirs"]["governing"].as_str().map(PathBuf::from),
        executions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_name_matches_itself_alone() {
        assert_eq!(exactly("a.b(c)"), "^a\\.b\\(c\\)$");
        assert_eq!(exactly("plain_name"), "^plain_name$");
    }

    #[test]
    fn the_cache_gives_a_value_by_its_key_alone() {
        let c = "CMAKE_COMMAND:INTERNAL=/usr/bin/cmake\nCMAKE_C_COMPILER:FILEPATH=/c/clang\nCMAKE_C_COMPILER_AR:FILEPATH=/c/ar\n";
        assert_eq!(cache_value(c, "CMAKE_C_COMPILER").as_deref(), Some("/c/clang"));
        assert_eq!(cache_value(c, "CMAKE_COMMAND").as_deref(), Some("/usr/bin/cmake"));
        assert_eq!(cache_value(c, "CMAKE_CXX_COMPILER"), None);
    }

    #[test]
    fn a_report_must_hold_the_one_test_it_is_of() {
        let one = r#"<testsuite name="(empty)" tests="1" failures="0"><testcase name="t" classname="t" status="run"/></testsuite>"#;
        assert_eq!(one_outcome(one, "t"), Ok(("pass", None)));
        assert!(one_outcome(one, "u").unwrap_err().contains("not u"));
        let failed = r#"<testsuite name="(empty)" tests="1" failures="1"><testcase name="t" classname="t" status="fail"><failure message="Failed"/></testcase></testsuite>"#;
        assert_eq!(one_outcome(failed, "t"), Ok(("fail", Some("Failed".into()))));
        let skipped = r#"<testsuite name="(empty)" tests="1"><testcase name="t" classname="t" status="notrun"><skipped message="SKIP_RETURN_CODE=77"/></testcase></testsuite>"#;
        assert_eq!(one_outcome(skipped, "t"), Ok(("skip", Some("SKIP_RETURN_CODE=77".into()))));
        let two = r#"<testsuite name="s"><testcase name="t" classname="t"/><testcase name="u" classname="u"/></testsuite>"#;
        assert!(one_outcome(two, "t").unwrap_err().contains("2 tests, not one: a CTest fixture"));
    }

    /// Every compiler of a build is identified, not only the one recorded:
    /// Apple clang or gcc beside an LLVM clang, or two LLVM releases, make
    /// its runs diagnostic (self-review of 7acbd0c, P1-1); clang and
    /// clang++ of one release do not.
    #[cfg(unix)]
    #[test]
    fn every_compiler_of_a_build_is_identified() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let fake = |name: &str, body: &str| {
            let p = d.path().join(name);
            std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            p.to_string_lossy().into_owned()
        };
        let clang = fake("clang", "echo 'Homebrew clang version 23.1.7'");
        let clangxx = fake("clang++", "echo 'Homebrew clang version 23.1.7'");
        let apple = fake("apple", "echo 'Apple clang version 17.0.0 (clang-1700.0.13.5)'");
        let gcc = fake("gcc", "echo 'gcc (Ubuntu 13.2.0) 13.2.0'");
        let older = fake("clang-22", "echo 'Homebrew clang version 22.1.0'");
        assert_eq!(drivers_withheld(std::slice::from_ref(&clang)), None, "one compiler: identify_compiler's question");
        assert_eq!(drivers_withheld(&[clang.clone(), clangxx.clone()]), None, "clang and clang++ of one release");
        for (other, says) in [(&apple, "Apple clang"), (&gcc, "not identified as an LLVM clang"), (&older, "2 LLVM releases")] {
            let why = drivers_withheld(&[clangxx.clone(), other.clone()]).unwrap_or_default();
            assert!(why.contains(other.as_str()) && why.contains(says) && why.contains("diagnostic"), "{other}: {why}");
        }
    }

    /// One release however a distribution decorates it: Ubuntu's clang and
    /// its LLVM tools agree (self-review of 28ee0f9, P1-A).
    #[test]
    fn a_distribution_suffix_is_not_part_of_the_release() {
        assert_eq!(llvm_version("Ubuntu clang version 14.0.0-1ubuntu1.1").as_deref(), Some("14.0.0"));
        assert_eq!(llvm_version("Ubuntu LLVM version 14.0.0").as_deref(), Some("14.0.0"));
        assert_eq!(llvm_version("Homebrew clang version 23.1.7").as_deref(), Some("23.1.7"));
        assert_eq!(llvm_version("Homebrew LLVM version 23.1.7").as_deref(), Some("23.1.7"));
        assert_eq!(llvm_version("clang version 18.1.3 (1ubuntu1)").as_deref(), Some("18.1.3"));
        assert_eq!(llvm_version("clang version 23"), None);
        assert_eq!(llvm_version("no version here"), None);
    }

    /// A build that exports no compile commands has every compiler it names
    /// as its compilers, so a C and a C++ compiler of two toolchains are
    /// both identified (self-review of 28ee0f9, P2-A).
    #[test]
    fn without_compile_commands_every_named_compiler_counts() {
        let d = tempfile::tempdir().unwrap();
        let cache = "CMAKE_C_COMPILER:FILEPATH=/opt/l/clang\nCMAKE_CXX_COMPILER:FILEPATH=/usr/bin/clang++\n";
        assert_eq!(compiler_drivers(cache, d.path()), vec!["/opt/l/clang".to_string(), "/usr/bin/clang++".to_string()]);
        assert_eq!(compiler_of(cache, d.path()).as_deref(), Some("/opt/l/clang"), "the recorded compiler stays CMAKE_C_COMPILER");
    }

    /// A compile command's driver is its first word as a shell reads it:
    /// CMake quotes a compiler path with a space (self-review of 7acbd0c,
    /// P2-2).
    #[test]
    fn a_quoted_compiler_path_is_one_word() {
        assert_eq!(first_word("\"/opt/tool dir/clang\"    -arch arm64 -c a.c").as_deref(), Some("/opt/tool dir/clang"));
        assert_eq!(first_word("/opt/tool\\ dir/clang -c a.c").as_deref(), Some("/opt/tool dir/clang"));
        assert_eq!(first_word("'/opt/x y/clang++' -c a.cpp").as_deref(), Some("/opt/x y/clang++"));
        assert_eq!(first_word("/usr/bin/cc -c a.c").as_deref(), Some("/usr/bin/cc"));
        assert_eq!(first_word("   ").as_deref(), None);
        assert_eq!(first_word(r#""/opt/a\b/clang" -c"#).as_deref(), Some(r"/opt/a\b/clang"), "a backslash before an ordinary character stays in double quotes");
        assert_eq!(first_word(r#""/opt/a\"b/clang" -c"#).as_deref(), Some(r#"/opt/a"b/clang"#));
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("compile_commands.json"),
            r#"[{"command":"\"/opt/tool dir/clang\" -c a.c"},{"arguments":["/opt/l/clang++","-c","b.cpp"]},{"command":"\"/opt/tool dir/clang\" -c c.c"}]"#,
        )
        .unwrap();
        assert_eq!(compiler_drivers("", d.path()), vec!["/opt/l/clang++".to_string(), "/opt/tool dir/clang".to_string()]);
    }

    #[cfg(unix)]
    #[test]
    fn only_a_compiler_identified_as_an_llvm_clang_other_than_apples_is_eligible() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let fake = |name: &str, body: &str| {
            let p = d.path().join(name);
            std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            p.to_string_lossy().into_owned()
        };
        let llvm = fake("llvm", "echo 'Homebrew clang version 23.1.7'; echo 'Target: arm64-apple-darwin'");
        let (v, why) = identify_compiler(&llvm);
        assert_eq!((v.as_deref(), why), (Some("Homebrew clang version 23.1.7"), None), "identified: eligible");
        let apple = fake("apple", "echo 'Apple clang version 17.0.0 (clang-1700.0.13.5)'");
        let (v, why) = identify_compiler(&apple);
        assert!(v.is_some() && why.unwrap().contains("Apple clang version 17.0.0"), "identified as Apple's: diagnostic");
        for (cc, says) in [
            (String::new(), "names no C or C++ compiler"),
            (d.path().join("gone").to_string_lossy().into_owned(), "cannot be run to identify it"),
            (fake("fails", "echo 'clang version 23' ; exit 1"), "did not identify itself"),
            (fake("gcc", "echo 'gcc (Ubuntu 13.2.0) 13.2.0'"), "is not identified as an LLVM clang: it says \"gcc (Ubuntu 13.2.0) 13.2.0\""),
            (fake("silent", "true"), "it says \"nothing\""),
        ] {
            let (v, why) = identify_compiler(&cc);
            assert!(v.is_none(), "{cc}");
            let why = why.unwrap_or_else(|| panic!("{cc}: not identified, so withheld"));
            assert!(why.contains(says), "{cc}: {why}");
        }
    }

    #[test]
    fn publishing_never_replaces_what_is_at_the_name() {
        // an empty folder too, which a plain rename replaces
        let d = tempfile::tempdir().unwrap();
        let (run, there) = (d.path().join("run"), d.path().join("out"));
        std::fs::create_dir(&run).unwrap();
        std::fs::write(run.join("run-record.json"), "new").unwrap();
        std::fs::create_dir(&there).unwrap();
        assert!(rename_noreplace(&run, &there).is_err());
        assert!(run.join("run-record.json").is_file() && std::fs::read_dir(&there).unwrap().next().is_none(), "both left as they were");
        std::fs::remove_dir(&there).unwrap();
        std::fs::write(&there, "a file").unwrap();
        assert!(rename_noreplace(&run, &there).is_err());
        assert_eq!(std::fs::read_to_string(&there).unwrap(), "a file");
        std::fs::remove_file(&there).unwrap();
        rename_noreplace(&run, &there).unwrap();
        assert_eq!(std::fs::read_to_string(there.join("run-record.json")).unwrap(), "new");
    }

    #[test]
    fn an_outcome_needs_the_report_and_ctests_exit_to_agree() {
        // never a pass from an exit of 0 alone, nor from a report alone
        assert_eq!(decide("pass", None, Some(0)), ("pass", None));
        assert_eq!(decide("skip", Some("SKIP_RETURN_CODE=77".into()), Some(0)), ("skip", Some("SKIP_RETURN_CODE=77".into())));
        assert_eq!(decide("fail", Some("m".into()), Some(8)), ("fail", Some("m".into())));
        for (said, exit, says) in
            [("pass", Some(8), "CTest exited 8"), ("skip", Some(8), "CTest exited 8"), ("fail", Some(0), "CTest exited 0"), ("pass", None, "stopped by a signal")]
        {
            let (o, m) = decide(said, None, exit);
            assert_eq!(o, "error", "{said} {exit:?}");
            assert!(m.unwrap().contains(says), "{said} {exit:?}");
        }
    }

    /// T05.09 at the parser (Module 04 V1): the same exact name twice in
    /// one report, a failure and a pass, is refused in either order, never
    /// decided by the last one read.
    #[test]
    fn the_same_name_twice_is_refused_in_either_order() {
        let case = |status: &str, body: &str| format!("<testcase name=\"t\" classname=\"t\" status=\"{status}\">{body}</testcase>");
        let (fail, pass) = (case("fail", "<failure message=\"wrong\"/>"), case("run", ""));
        for cases in [format!("{fail}{pass}"), format!("{pass}{fail}")] {
            let xml = format!("<testsuite tests=\"2\" failures=\"1\">{cases}</testsuite>");
            assert!(one_outcome(&xml, "t").is_err(), "{xml}");
        }
    }

    #[test]
    fn a_closed_record_is_its_own_digest_without_the_digest() {
        let mut r = json!({ "schema": RECORD_SCHEMA, "run_id": "x", "executions": [] });
        r["closure_sha256"] = json!(closure_of(&r));
        let again: Value = serde_json::from_str(&serde_json::to_string_pretty(&r).unwrap()).unwrap();
        assert_eq!(closure_of(&again), r["closure_sha256"].as_str().unwrap());
        let mut changed = again.clone();
        changed["run_id"] = json!("y");
        assert_ne!(closure_of(&changed), r["closure_sha256"].as_str().unwrap());
    }
}

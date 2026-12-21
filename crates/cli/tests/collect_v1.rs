// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Module 04, collect each test: the V1 matrix, draft 2.1
//! (`module04-v1-freeze/BOUNDARY-AND-MATRIX-draft2.1.md` and
//! `variants-draft2.1.csv`), corrected after the review of the first draft
//! of these tests (`module04-v1-review-tests-draft1`).
//!
//! **Scoring.** Each test is one parent case or a few; each frozen variant
//! and each separately scored condition inside it is a [`Score`] row. A row
//! is `ok`, `FAIL` (the product did something else) or `NOT REACHED` (the
//! action under test never happened: a debug barrier the build lacks, or a
//! precondition that did not hold). Every row runs whatever the rows before
//! it did, and the table is printed before the test fails, so one early
//! failure hides nothing. Variants that change files get a fresh fixture or
//! a fresh run of their own; none restores a tree another variant reads.
//!
//! The rows `collect_each_test.rs` and `collect_sensor.rs` already cover as
//! frozen (TEST) stay there.
//!
//! **What the candidate adds** (draft 2.1, F1–F4, N1–N3):
//! - `size` on every file entry of the run record;
//! - `approved_operation` in the record: the canonical operation whose
//!   digest init printed (`sha256:` + SHA-256 of its compact JSON);
//! - `ingest --run DIR --operation sha256:…`, printed by init on the ingest
//!   command too;
//! - with trace not selected, no `case_versions` and no
//!   `procedure_versions` key in the results header;
//! - the checks before any CTest call, after the final listing and at
//!   close; regeneration of every export at ingest;
//! - N1 a CTest timeout named, N2 a CTest fixture named in the refusal, N3
//!   a disabled test a skip.
//!
//! **Debug-only barriers** (draft 2.1 decision 2): with
//! `BUTTERFLY_COLLECT_PAUSE=<point>` and `BUTTERFLY_COLLECT_PAUSE_DIR=<dir>`
//! a debug build of collect creates `<dir>/paused` at the point and waits
//! for `<dir>/resume`. Points: `entry` (after the entry snapshot, before
//! any CTest call), `listed` (after the final listing, before the first
//! launch), `after-e1` (after execution e1 closed). A release build ignores
//! both variables (`release_ignores_the_barrier_variables`, run with
//! `--release`). Absent on d5014e9: rows that need one are NOT REACHED
//! there, and scored on the candidate only.
//!
//! **Observation.** A recording `ctest` wrapper logs each call as `LIST`
//! (`--show-only`) or `EXEC`, and a process double's own calls as `DOUBLE`.
//! Each test body appends its argument to the file `SENSOR_MARKS` names. The
//! fault argument reaches controller.c line 11 and the nominal one line 13;
//! T06 adds a file of three markers of its own.

use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

// ------------------------------------------------------------ scoring

/// Why a row is not `ok`.
enum Miss {
    Fail(String),
    NotReached(String),
}

impl From<String> for Miss {
    fn from(s: String) -> Self {
        Miss::Fail(s)
    }
}

impl From<&str> for Miss {
    fn from(s: &str) -> Self {
        Miss::Fail(s.to_string())
    }
}

type R = Result<(), Miss>;

fn ensure(ok: bool, why: impl FnOnce() -> String) -> R {
    if ok {
        Ok(())
    } else {
        Err(Miss::Fail(why()))
    }
}

/// The rows of one test, each a frozen variant or a condition scored on
/// its own.
struct Score {
    test: &'static str,
    rows: Vec<(String, String)>,
}

impl Score {
    fn new(test: &'static str) -> Self {
        Score { test, rows: Vec::new() }
    }

    fn row(&mut self, name: &str, f: impl FnOnce() -> R) {
        let verdict = match catch_unwind(AssertUnwindSafe(f)) {
            Ok(Ok(())) => "ok".to_string(),
            Ok(Err(Miss::Fail(m))) => format!("FAIL: {m}"),
            Ok(Err(Miss::NotReached(m))) => format!("NOT REACHED: {m}"),
            Err(p) => {
                let m = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                format!("FAIL (panic): {m}")
            }
        };
        self.rows.push((name.to_string(), verdict));
    }

    fn finish(self) {
        let mut table = format!("\n{}\n", self.test);
        for (name, verdict) in &self.rows {
            let v: String = verdict.chars().take(1500).collect();
            table.push_str(&format!("  [{}] {name}: {v}\n", if verdict == "ok" { "ok" } else { "--" }));
        }
        eprintln!("{table}");
        let bad = self.rows.iter().filter(|(_, v)| v != "ok").count();
        assert_eq!(bad, 0, "{bad} of {} rows not ok:{table}", self.rows.len());
    }
}

// ------------------------------------------------------------ harness

fn bf_env(cwd: &Path, args: &[&str], env: &[(&str, &str)]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_butterfly")).current_dir(cwd).args(args).envs(env.iter().copied()).output().expect("run butterfly");
    (out.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// stdout alone, then the exit and stderr.
fn bf_split(cwd: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_butterfly")).current_dir(cwd).args(args).output().expect("run butterfly");
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

fn sh(cwd: &Path, prog: &str, args: &[&str]) {
    let out = Command::new(prog).current_dir(cwd).args(args).output().unwrap_or_else(|e| panic!("{prog}: {e}"));
    assert!(out.status.success(), "{prog} {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

fn git(p: &Path, args: &[&str]) {
    let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false", "-c", "init.defaultBranch=main"];
    all.extend(args);
    sh(p, "git", &all);
}

fn head(p: &Path) -> String {
    let o = Command::new("git").current_dir(p).args(["rev-parse", "HEAD"]).output().unwrap();
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

fn llvm() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("LLVM_BIN").map(PathBuf::from).into_iter().collect();
    dirs.extend(["/opt/homebrew/opt/llvm/bin", "/usr/local/opt/llvm/bin", "/usr/lib/llvm-18/bin", "/usr/lib/llvm-19/bin", "/usr/lib/llvm-20/bin"].map(PathBuf::from));
    dirs.into_iter().find(|d| ["clang", "llvm-profdata", "llvm-cov"].iter().all(|t| d.join(t).is_file()))
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let target = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &target);
        } else {
            std::fs::copy(e.path(), &target).unwrap();
        }
    }
}

/// Edit a file of the copy: `from` must be in it once.
fn edit(p: &Path, file: &str, from: &str, to: &str) {
    let path = p.join(file);
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.matches(from).count(), 1, "{file}: {from}");
    std::fs::write(&path, text.replace(from, to)).unwrap();
}

const NOMINAL: &str = "if (strcmp(argv[1], \"nominal\") == 0) return process_reading(42) == 1 ? 0 : 1;";
const FAULT: &str = "if (strcmp(argv[1], \"fault\") == 0) return process_reading(-1) == 0 ? 0 : 1;";
const TWO_TESTS: &str = "add_test(NAME accepts_valid_reading COMMAND sensor nominal)\nadd_test(NAME rejects_invalid_reading COMMAND sensor fault)";
const B_TEST: &str = "add_test(NAME rejects_invalid_reading COMMAND sensor fault)";
const A: &str = "accepts_valid_reading";
const B: &str = "rejects_invalid_reading";

/// The driver of fixture S, made to append its argument to the file
/// `SENSOR_MARKS` names before it does anything else.
fn with_marks(p: &Path) {
    edit(p, "driver.c", "#include <string.h>", "#include <string.h>\n#include <stdio.h>\n#include <stdlib.h>");
    edit(
        p,
        "driver.c",
        "    if (argc != 2) return 2;",
        "    if (argc != 2) return 2;\n    { const char *m = getenv(\"SENSOR_MARKS\"); FILE *f = m ? fopen(m, \"a\") : 0; if (f) { fprintf(f, \"%s\\n\", argv[1]); fclose(f); } }",
    );
}

struct Fx {
    p: PathBuf,
    llvm: PathBuf,
    marks: PathBuf,
}

/// Fixture S in a fresh folder named `dir` (spaces allowed), with marks,
/// changed by `change`, committed, configured with an LLVM clang for
/// coverage and built.
fn fixture(tag: &str, dir: &str, change: impl Fn(&Path)) -> Option<Fx> {
    let Some(llvm) = llvm() else {
        butterfly_testsupport::fixture_missing("an LLVM clang with llvm-profdata and llvm-cov (set LLVM_BIN)");
        return None;
    };
    if Command::new("cmake").arg("--version").output().map(|o| !o.status.success()).unwrap_or(true) {
        butterfly_testsupport::fixture_missing("cmake 3.21 or later");
        return None;
    }
    let d = butterfly_testsupport::scratch_dir(&format!("collect-v1-{tag}"));
    let p = d.join(dir);
    copy_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/sensor"), &p);
    std::fs::write(p.join(".gitignore"), "build/\nbuild2/\nout*/\n.out*\n*.json\n*.html\nplain/\nagg/\nprof/\n").unwrap();
    with_marks(&p);
    change(&p);
    git(&p, &["init", "-q"]);
    git(&p, &["add", "-A"]);
    git(&p, &["commit", "-qm", "sensor"]);
    configure(&p, &llvm, "build");
    sh(&p, "cmake", &["--build", "build"]);
    let marks = d.join("marks.txt");
    Some(Fx { p, llvm, marks })
}

fn fx(tag: &str, change: impl Fn(&Path)) -> Option<Fx> {
    fixture(tag, "sensor", change)
}

fn configure(p: &Path, llvm: &Path, build: &str) {
    let mut args = vec![
        "-S".to_string(),
        ".".into(),
        "-B".into(),
        build.into(),
        format!("-DCMAKE_C_COMPILER={}", llvm.join("clang").display()),
        "-DCMAKE_C_FLAGS=-fprofile-instr-generate -fcoverage-mapping -O0 -g".into(),
    ];
    if cfg!(target_os = "macos") {
        let out = Command::new("xcrun").arg("--show-sdk-path").output().unwrap();
        args.push(format!("-DCMAKE_OSX_SYSROOT={}", String::from_utf8_lossy(&out.stdout).trim()));
    }
    sh(p, "cmake", &args.iter().map(String::as_str).collect::<Vec<_>>());
}

fn args(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

impl Fx {
    fn root(&self) -> PathBuf {
        self.p.parent().unwrap().to_path_buf()
    }

    fn run(&self, a: &[&str]) -> (i32, String) {
        let marks = self.marks.display().to_string();
        bf_env(&self.p, a, &[("SENSOR_MARKS", &marks)])
    }

    /// `collect` into `out` with the fixture's configuration, plus `extra`.
    fn collect(&self, out: &str, extra: &[&str]) -> (i32, String) {
        let llvm = self.llvm.display().to_string();
        let mut a = vec!["collect", "--build", "build", "--out", out, "--config", "butterfly.toml", "--llvm-bin", &llvm];
        a.extend(extra);
        self.run(&a)
    }

    fn ingest(&self, run: &str, ev: &str, extra: &[&str]) -> (i32, String) {
        let mut a = vec!["ingest", "build", "--run", run, "--config", "butterfly.toml", "-o", ev];
        a.extend(extra);
        self.run(&a)
    }

    /// The arguments the test bodies were run with, in order, then cleared.
    fn take_marks(&self) -> Vec<String> {
        let m = std::fs::read_to_string(&self.marks).unwrap_or_default();
        let _ = std::fs::remove_file(&self.marks);
        m.lines().map(str::to_string).collect()
    }

    /// Put the recording ctest wrapper in front of the build's CTest; the
    /// log is returned. `double`, when given, is run for executing calls in
    /// place of the real CTest, with `$REAL` the real one and `$log` the
    /// log.
    fn wrap(&self, double: Option<&str>) -> PathBuf {
        let cache_p = self.p.join("build/CMakeCache.txt");
        let cache = std::fs::read_to_string(&cache_p).unwrap();
        let cmake = cache.lines().find_map(|l| l.strip_prefix("CMAKE_COMMAND:INTERNAL=")).unwrap().to_string();
        let tools = self.root().join("wrapped-tools");
        let real_dir =
            if cmake.contains("/wrapped-tools/") { std::fs::read_to_string(tools.join("real")).unwrap() } else { Path::new(&cmake).parent().unwrap().display().to_string() };
        std::fs::create_dir_all(&tools).unwrap();
        std::fs::write(tools.join("real"), &real_dir).unwrap();
        let log = self.root().join("ctest-calls.log");
        let _ = std::fs::remove_file(&log);
        let script = |name: &str, body: String| {
            use std::os::unix::fs::PermissionsExt;
            let f = tools.join(name);
            std::fs::write(&f, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        script("cmake", format!("exec '{real_dir}/cmake' \"$@\""));
        let exec = double.unwrap_or("exec \"$REAL\" \"$@\"");
        script(
            "ctest",
            format!(
                "log='{}'\nREAL='{real_dir}/ctest'\ncase \" $* \" in *--show-only*) echo \"LIST $*\" >> \"$log\"; exec \"$REAL\" \"$@\";; esac\necho \"EXEC $*\" >> \"$log\"\n{exec}",
                log.display()
            ),
        );
        let ours = tools.join("cmake").display().to_string();
        std::fs::write(&cache_p, cache.replace(&format!("CMAKE_COMMAND:INTERNAL={cmake}"), &format!("CMAKE_COMMAND:INTERNAL={ours}"))).unwrap();
        log
    }
}

/// A process double for the executing call of `test` alone: the others go
/// to the real CTest. `$j` is the JUnit path collect asked for.
fn double_for(test: &str, body: &str) -> String {
    format!(
        "j=''; prev=''\nfor a in \"$@\"; do [ \"$prev\" = --output-junit ] && j=\"$a\"; prev=\"$a\"; done\n\
         case \" $* \" in *'^{test}$'*) echo \"DOUBLE $*\" >> \"$log\"\n{body}\n;; *) exec \"$REAL\" \"$@\";; esac"
    )
}

/// A double body: the real CTest first when `real` (so the test runs and
/// writes its profile), then `xml` as the report, then `exit`.
fn report_body(real: bool, xml: &str, exit: i32) -> String {
    let run = if real { "\"$REAL\" \"$@\" >/dev/null 2>&1\n" } else { "" };
    format!("{run}cat > \"$j\" <<'XML'\n{xml}\nXML\nexit {exit}")
}

/// A one-test JUnit report as CTest writes it; `case` closes the test case.
fn suite(test: &str, counts: &str, case: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuite name=\"(empty)\" {counts}>\n<testcase name=\"{test}\" classname=\"{test}\" time=\"0.01\" {case}\n</testsuite>")
}

/// (listing calls, executing calls, double calls) in a wrapper log.
fn calls(log: &Path) -> (usize, usize, usize) {
    let t = std::fs::read_to_string(log).unwrap_or_default();
    let n = |k: &str| t.lines().filter(|l| l.starts_with(k)).count();
    (n("LIST "), n("EXEC "), n("DOUBLE "))
}

fn json(p: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))).unwrap()
}

fn write_json(p: &Path, v: &Value) {
    std::fs::write(p, serde_json::to_string_pretty(v).unwrap()).unwrap();
}

fn sha_hex(b: &[u8]) -> String {
    format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(b))
}

/// Re-close a run record: its closure digest recomputed over the record
/// without it, as collect computes it.
fn reclose(record_path: &Path) {
    let mut record = json(record_path);
    record.as_object_mut().unwrap().remove("closure_sha256");
    let closure = sha_hex(&serde_json::to_vec(&record).unwrap());
    record["closure_sha256"] = closure.into();
    write_json(record_path, &record);
}

/// The record's file entry set to the file's bytes as they are now.
fn redigest(run: &Path, entry: &mut Value) {
    let rel = entry["path"].as_str().unwrap().to_string();
    let bytes = std::fs::read(run.join(&rel)).unwrap();
    entry["sha256"] = sha_hex(&bytes).into();
    if entry.get("size").is_some() {
        entry["size"] = (bytes.len() as u64).into();
    }
}

/// Replace a file's bytes by writing beside it and renaming: a new file at
/// the same path, never an executable rewritten in place.
fn replace_file(path: &Path, bytes: &[u8]) {
    let tmp = path.with_extension("replacing");
    std::fs::write(&tmp, bytes).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path).map(|m| m.permissions().mode()).unwrap_or(0o644);
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode)).unwrap();
    }
    std::fs::rename(&tmp, path).unwrap();
}

/// Every file under `dir`, with its bytes.
fn tree(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push((p.clone(), std::fs::read(&p).unwrap()));
            }
        }
    }
    out.sort();
    out
}

/// The staging folder of a collection into `out` under `parent`, if any.
fn staging(parent: &Path, out: &str) -> Option<PathBuf> {
    let name = Path::new(out).file_name().unwrap().to_string_lossy().into_owned();
    let dir = parent.join(Path::new(out).parent().unwrap_or(Path::new("")));
    std::fs::read_dir(dir).ok()?.map(|e| e.unwrap().path()).find(|q| q.file_name().unwrap().to_string_lossy().starts_with(&format!(".{name}.partial-")))
}

/// Nothing was published at `out`, and nothing half made is left beside it.
fn nothing_published(p: &Path, out: &str) -> bool {
    !p.join(out).exists() && staging(p, out).is_none()
}

fn execution<'a>(record: &'a Value, test: &str) -> &'a Value {
    record["executions"].as_array().unwrap().iter().find(|x| x["test"] == test).unwrap_or_else(|| panic!("no execution of {test}: {record}"))
}

/// The lines of the file ending in `suffix` the evidence says `test`
/// reached, from its bound test run: `None` when it binds no run of it.
fn reach_in(ev: &Value, test: &str, suffix: &str) -> Option<BTreeSet<u32>> {
    let fid = ev["files"].as_array()?.iter().position(|f| f["path"].as_str().unwrap_or_default().ends_with(suffix))?;
    let t = ev["tests"].as_array()?.iter().find(|t| t["name"] == test && t["execution"].is_object())?;
    let mut lines = BTreeSet::new();
    for r in t["lines"][fid.to_string()].as_array().into_iter().flatten() {
        let (a, b) = (r[0].as_u64().unwrap() as u32, r[1].as_u64().unwrap() as u32);
        lines.extend(a..=b);
    }
    Some(lines)
}

fn reach(ev: &Value, test: &str) -> Option<BTreeSet<u32>> {
    reach_in(ev, test, "src/controller.c")
}

/// The evidence's count of a line of the file ending in `suffix`.
fn count(ev: &Value, suffix: &str, line: u32) -> Option<u64> {
    let f = ev["files"].as_array()?.iter().find(|f| f["path"].as_str().unwrap_or_default().ends_with(suffix))?;
    f["lines"][(line - 1) as usize]["count"].as_u64()
}

const SAFE_LINE: u32 = 11;
const ACTIVE_LINE: u32 = 13;

/// The test's reach holds its own marker and not the other's.
fn owns(ev: &Value, test: &str, fault: bool) -> R {
    let r = reach(ev, test).ok_or_else(|| format!("no bound run of {test}"))?;
    let (mine, other) = if fault { (SAFE_LINE, ACTIVE_LINE) } else { (ACTIVE_LINE, SAFE_LINE) };
    ensure(r.contains(&mine) && !r.contains(&other), || format!("{test}: reach {r:?}, expected line {mine} and not {other}"))
}

/// The header line of a run's results, as raw JSON text and parsed.
fn header(run: &Path) -> (String, Value) {
    let text = std::fs::read_to_string(run.join("results.jsonl")).unwrap();
    let first = text.lines().next().unwrap().to_string();
    let v = serde_json::from_str(&first).unwrap();
    (first, v)
}

/// `trace check --json` on the evidence, parsed: an Err when it gave no
/// report (a failed command is never a negative result).
fn trace(f: &Fx, ev: &str) -> Result<Value, Miss> {
    let (code, out, err) = bf_split(&f.p, &["trace", "check", "--evidence", ev, "--json"]);
    let rep: Value = serde_json::from_str(&out).map_err(|e| Miss::Fail(format!("trace check gave no report (exit {code}, {e}): {err}")))?;
    ensure(rep["obligations"].is_array() && rep["exit"].as_i64() == Some(code as i64), || format!("trace check: exit {code}, report {rep}"))?;
    Ok(rep)
}

/// The trace's execution of `test` in run `run`.
fn traced<'a>(rep: &'a Value, run: &str, test: &str) -> Option<&'a Value> {
    rep["executions"].as_array()?.iter().find(|x| x["run"] == run && x["test"] == test)
}

/// The outcome of the run obligation of a case or procedure.
fn run_obligation(rep: &Value, item: &str) -> String {
    rep["obligations"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|o| o["item"] == item && o["obligation"].as_str().unwrap_or_default().ends_with("-RUN"))
        .map(|o| o["outcome"].as_str().unwrap_or_default().to_string())
        .unwrap_or_else(|| "absent".into())
}

/// The trace's digests of the records now.
fn digests(f: &Fx) -> Value {
    let (code, out, err) = bf_split(&f.p, &["trace", "digests", "--json"]);
    assert_eq!(code, 0, "{err}");
    serde_json::from_str(&out).unwrap()
}

/// `s` holds one of the `|`-separated alternatives.
fn says(s: &str, alternatives: &str) -> bool {
    alternatives.split('|').any(|a| s.contains(a))
}

/// A planned collection: `init --preview` for `out`, and the collect and
/// ingest commands it prints, as argument lists without the program name.
struct Planned {
    operation: String,
    collect: Vec<String>,
    ingest: Option<Vec<String>>,
}

fn plan(f: &Fx, out: &str, trace: &str) -> Planned {
    let (code, said) = f.run(&["init", "--build", "build", "--out", out, "--trace", trace, "--preview"]);
    assert_eq!(code, 0, "init --preview: {said}");
    let next: Vec<&str> = said.lines().filter_map(|l| l.strip_prefix("next       ")).collect();
    let words = |c: &str| shell_words(c).into_iter().skip(1).collect::<Vec<String>>();
    let collect = words(next.iter().find(|l| l.starts_with("butterfly collect ")).unwrap_or_else(|| panic!("no collect command: {said}")));
    let operation = collect.iter().skip_while(|w| *w != "--operation").nth(1).unwrap_or_else(|| panic!("no --operation: {said}")).clone();
    let ingest = next.iter().find(|l| l.starts_with("butterfly ingest ")).map(|c| words(c));
    Planned { operation, collect, ingest }
}

/// The words of a printed command, quoted as `sh_quote` quotes them.
fn shell_words(cmd: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut w = String::new();
    let mut started = false;
    let mut chars = cmd.chars();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                started = true;
                for d in chars.by_ref() {
                    if d == '\'' {
                        break;
                    }
                    w.push(d);
                }
            }
            '\\' => {
                started = true;
                if let Some(d) = chars.next() {
                    w.push(d);
                }
            }
            ' ' => {
                if started {
                    words.push(std::mem::take(&mut w));
                    started = false;
                }
            }
            _ => {
                started = true;
                w.push(c);
            }
        }
    }
    if started {
        words.push(w);
    }
    words
}

/// Whether ingest takes `--operation` (F2). On d5014e9 it does not: a row
/// that is not about the pin is then measured with the existing interface,
/// never scored by an unknown-option error.
fn ingest_takes_operation() -> bool {
    let o = Command::new(env!("CARGO_BIN_EXE_butterfly")).args(["ingest", "--help"]).output().unwrap();
    String::from_utf8_lossy(&o.stdout).contains("--operation")
}

fn pin(op: &str) -> Vec<String> {
    if ingest_takes_operation() {
        vec!["--operation".into(), op.into()]
    } else {
        vec![]
    }
}

/// The digest of a canonical operation, as init computes it.
fn operation_digest(op: &Value) -> String {
    format!("sha256:{}", sha_hex(op.to_string().as_bytes()))
}

/// A planned run of the fixture's own, `../<name>`, and its evidence.
struct PRun {
    dir: String,
    op: String,
    ev: String,
    before: Vec<u8>,
}

fn planned_run(f: &Fx, name: &str) -> Result<PRun, Miss> {
    let dir = format!("../{name}");
    let pl = plan(f, &dir, "use");
    let (code, out) = f.run(&args(&pl.collect));
    ensure(code == 0, || format!("planned collect: {out}"))?;
    let ev = format!("{name}.json");
    let (code, out) = f.ingest(&dir, &ev, &args(&pin(&pl.operation)));
    ensure(code == 0, || format!("the unchanged run, with its approved digest: {out}"))?;
    let before = std::fs::read(f.p.join(&ev)).unwrap();
    Ok(PRun { dir, op: pl.operation, ev, before })
}

impl PRun {
    fn root(&self, f: &Fx) -> PathBuf {
        f.p.join(&self.dir)
    }

    fn record(&self, f: &Fx) -> PathBuf {
        self.root(f).join("run-record.json")
    }

    fn edit_record(&self, f: &Fx, change: impl FnOnce(&Path, &mut Value)) {
        let mut v = json(&self.record(f));
        change(&self.root(f), &mut v);
        write_json(&self.record(f), &v);
    }

    /// Ingest with `extra`: exit 3, each of `why` (alternatives split by
    /// `|`) named, the previous evidence unchanged.
    fn refused_with(&self, f: &Fx, extra: &[String], why: &[&str]) -> R {
        // the previous evidence, made unmistakable: an ingest that rewrote
        // the file, even with the same evidence, would show
        let sentinel = [self.before.as_slice(), b"\n previous evidence, kept\n"].concat();
        std::fs::write(f.p.join(&self.ev), &sentinel).unwrap();
        let (code, out) = f.ingest(&self.dir, &self.ev, &args(extra));
        let same = std::fs::read(f.p.join(&self.ev)).unwrap() == sentinel;
        ensure(code == 3 && same && why.iter().all(|w| says(&out, w)), || format!("exit {code}, evidence unchanged {same}, expected {why:?}: {out}"))
    }

    fn refused(&self, f: &Fx, why: &[&str]) -> R {
        self.refused_with(f, &pin(&self.op), why)
    }
}

/// Kills the child it holds when dropped: no collect outlives its test.
struct Reap(Option<Child>);

impl Drop for Reap {
    fn drop(&mut self) {
        if let Some(c) = self.0.as_mut() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// A collection run with `collect_args` and paused at `point`: `during`
/// runs while collect waits there, then collect resumes. NOT REACHED when
/// collect ends without pausing (a build with no barrier).
fn paused(f: &Fx, point: &str, collect_args: &[&str], during: impl FnOnce()) -> Result<(i32, String), Miss> {
    let dir = f.root().join(format!("pause-{point}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_butterfly"))
        .current_dir(&f.p)
        .args(collect_args)
        .env("SENSOR_MARKS", &f.marks)
        .env("BUTTERFLY_COLLECT_PAUSE", point)
        .env("BUTTERFLY_COLLECT_PAUSE_DIR", &dir)
        .stdout(Stdio::from(std::fs::File::create(dir.join("stdout")).unwrap()))
        .stderr(Stdio::from(std::fs::File::create(dir.join("stderr")).unwrap()))
        .spawn()
        .unwrap();
    let mut guard = Reap(Some(child));
    let start = Instant::now();
    while !dir.join("paused").exists() {
        if let Some(st) = guard.0.as_mut().unwrap().try_wait().unwrap() {
            guard.0 = None;
            return Err(Miss::NotReached(format!("collect ended ({st}) without pausing at {point}: {}", said(&dir))));
        }
        if start.elapsed() > Duration::from_secs(120) {
            return Err(Miss::Fail(format!("collect never paused at {point} in 120 s")));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    during();
    std::fs::write(dir.join("resume"), "").unwrap();
    let start = Instant::now();
    while guard.0.as_mut().unwrap().try_wait().unwrap().is_none() {
        if start.elapsed() > Duration::from_secs(300) {
            return Err(Miss::Fail(format!("collect did not end within 300 s of resuming at {point}")));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let st = guard.0.take().unwrap().wait().unwrap();
    Ok((st.code().unwrap_or(-1), said(&dir)))
}

/// What a paused collection wrote, stdout then stderr.
fn said(dir: &Path) -> String {
    format!("{}{}", std::fs::read_to_string(dir.join("stdout")).unwrap_or_default(), std::fs::read_to_string(dir.join("stderr")).unwrap_or_default())
}

/// The plain collect arguments into `out`, for [`paused`].
fn collect_args(f: &Fx, out: &str) -> Vec<String> {
    ["collect", "--build", "build", "--out", out, "--config", "butterfly.toml", "--llvm-bin"].iter().map(|s| s.to_string()).chain([f.llvm.display().to_string()]).collect()
}

/// A release build ignores the barrier variables. Run with `--release`;
/// a debug test build has the barriers by design.
#[test]
#[cfg_attr(debug_assertions, ignore = "the barriers exist in debug builds: run with cargo test --release")]
fn release_ignores_the_barrier_variables() {
    let Some(f) = fx("release-barrier", |_| {}) else { return };
    let dir = f.root().join("pause");
    std::fs::create_dir_all(&dir).unwrap();
    let llvm = f.llvm.display().to_string();
    let d = dir.display().to_string();
    let marks = f.marks.display().to_string();
    let (code, out) = bf_env(
        &f.p,
        &["collect", "--build", "build", "--out", "out", "--config", "butterfly.toml", "--llvm-bin", &llvm],
        &[("SENSOR_MARKS", &marks), ("BUTTERFLY_COLLECT_PAUSE", "entry"), ("BUTTERFLY_COLLECT_PAUSE_DIR", &d)],
    );
    assert_eq!(code, 0, "{out}");
    assert!(!dir.join("paused").exists());
}

// ------------------------------------------------------------ A · T01, COL-01, COL-02

/// T01 and COL-01 (EXTEND, draft 2.1 A4): stable IDs and observed bodies;
/// every file entry's digest; every file entry's size (RED on d5014e9,
/// scored apart); the results header's attempts and both nonempty version
/// maps equal to the trace's digests; each test's marker in its own reach;
/// the trace crediting both cases and the procedure from this run.
#[test]
fn t01_col01_inventory_sizes_markers_and_versions() {
    let Some(f) = fx("t01", |_| {}) else { return };
    let mut s = Score::new("T01 / COL-01");
    let (code, out) = f.collect("out", &[]);
    assert_eq!(code, 0, "{out}");
    let run = f.p.join("out");
    let record = json(&run.join("run-record.json"));
    let run_id = record["run_id"].as_str().unwrap().to_string();
    // every file entry of the record, with its role
    let mut entries: Vec<(String, Value)> = vec![
        ("results".into(), record["results"].clone()),
        ("suite profdata".into(), record["coverage"]["profdata"].clone()),
        ("suite export".into(), record["coverage"]["export"].clone()),
    ];
    for x in record["executions"].as_array().unwrap() {
        let id = x["id"].as_str().unwrap();
        for role in ["junit", "log", "profdata", "export"] {
            if !x[role].is_null() {
                entries.push((format!("{id} {role}"), x[role].clone()));
            }
        }
        for role in ["profiles", "empty_profiles"] {
            for e in x[role].as_array().unwrap() {
                entries.push((format!("{id} {role}"), e.clone()));
            }
        }
    }
    s.row("IDs e1/e2 in order, exact names, each body observed once", || {
        let ids: Vec<(&str, &str)> = record["executions"].as_array().unwrap().iter().map(|x| (x["id"].as_str().unwrap(), x["test"].as_str().unwrap())).collect();
        ensure(ids == [("e1", A), ("e2", B)], || format!("{ids:?}"))?;
        let m = f.take_marks();
        ensure(m == ["nominal", "fault"], || format!("{m:?}"))
    });
    s.row("every file entry's SHA-256 is its file's", || {
        for (role, e) in &entries {
            let b = std::fs::read(run.join(e["path"].as_str().unwrap())).unwrap();
            ensure(e["sha256"].as_str() == Some(sha_hex(&b).as_str()), || format!("{role}: {e}"))?;
        }
        Ok(())
    });
    s.row("every file entry carries its file's size (RED, F3)", || {
        for (role, e) in &entries {
            let len = std::fs::metadata(run.join(e["path"].as_str().unwrap())).unwrap().len();
            ensure(e["size"].as_u64() == Some(len), || format!("{role}: {e} (size {len})"))?;
        }
        Ok(())
    });
    s.row("header: attempts none-allowed, both version maps nonempty and equal to the trace's digests", || {
        let (_, h) = header(&run);
        let d = digests(&f);
        ensure(h["attempts"] == "none-allowed", || format!("{h}"))?;
        ensure(h["case_versions"] == d["case_versions"] && h["procedure_versions"] == d["procedure_versions"], || format!("header {h}, digests {d}"))?;
        ensure(h["case_versions"].as_object().is_some_and(|m| m.len() == 2) && h["procedure_versions"].as_object().is_some_and(|m| m.len() == 1), || {
            format!("two cases and one procedure: {h}")
        })
    });
    let (code, out) = f.ingest("out", "ev.json", &[]);
    assert_eq!(code, 0, "{out}");
    let ev = json(&f.p.join("ev.json"));
    s.row("each test's marker in its own reach only", || {
        owns(&ev, A, false)?;
        owns(&ev, B, true)
    });
    s.row("the trace credits both cases and the procedure from this run", || {
        let rep = trace(&f, "ev.json")?;
        for t in [A, B] {
            let x = traced(&rep, &run_id, t).ok_or_else(|| format!("no execution of {t} in {run_id}: {}", rep["executions"]))?;
            ensure(x["credit"] == "credited" && x["ended"] == "pass", || format!("{x}"))?;
        }
        for item in ["TC-SENSOR-N", "TC-SENSOR-R", "TP-SENSOR-01"] {
            let o = run_obligation(&rep, item);
            ensure(o == "satisfied", || format!("{item}: {o}"))?;
        }
        Ok(())
    });
    s.finish();
}

/// COL-01 control (draft 2.1 A4): trace selected with a valid empty set of
/// cases and procedures: both keys present as empty maps, the run read and
/// bound by the real reader, and no obligation or credit invented.
#[test]
fn col01_valid_empty_trace_inventory_gives_two_empty_maps() {
    let Some(f) = fx("col01-empty", |p| {
        std::fs::write(p.join("cases.yaml"), "test_cases: []\n").unwrap();
        std::fs::write(p.join("procedures.yaml"), "test_procedures: []\n").unwrap();
    }) else {
        return;
    };
    let mut s = Score::new("COL-01 valid empty inventory");
    let (code, out) = f.collect("out", &[]);
    assert_eq!(code, 0, "{out}");
    let run_id = json(&f.p.join("out/run-record.json"))["run_id"].as_str().unwrap().to_string();
    s.row("both keys present, each an empty map", || {
        let (raw, h) = header(&f.p.join("out"));
        ensure(h["case_versions"] == json!({}) && h["procedure_versions"] == json!({}), || raw)
    });
    let (code, out) = f.ingest("out", "ev.json", &[]);
    assert_eq!(code, 0, "{out}");
    s.row("the real reader reads and binds the run, and invents nothing", || {
        let rep = trace(&f, "ev.json")?;
        let r = rep["runs"].as_array().and_then(|r| r.iter().find(|r| r["id"] == run_id.as_str())).ok_or_else(|| format!("run {run_id} not read: {}", rep["runs"]))?;
        ensure(r.get("unbound").is_none_or(Value::is_null) && r["tests"] == 2, || format!("{r}"))?;
        ensure(rep["executions"].as_array().is_none_or(Vec::is_empty), || format!("no procedure, no execution: {}", rep["executions"]))?;
        let invented: Vec<&Value> = rep["obligations"].as_array().unwrap().iter().filter(|o| o["obligation"].as_str().unwrap_or_default().ends_with("-RUN")).collect();
        ensure(invented.is_empty(), || format!("{invented:?}"))
    });
    s.finish();
}

/// COL-02 (RED, F4): trace not selected (no configuration naming records):
/// both version keys absent from the raw header; the real reader reads the
/// run and credits nothing from it. The explicit-null control is
/// `results::tests::explicit_null_versions_are_refused`.
#[test]
fn col02_trace_off_omits_both_version_keys() {
    let Some(f) = fx("col02", |_| {}) else { return };
    let mut s = Score::new("COL-02 trace off");
    let llvm = f.llvm.display().to_string();
    let (code, out) = f.run(&["collect", "--build", "build", "--out", "out", "--llvm-bin", &llvm]);
    assert_eq!(code, 0, "{out}");
    let run_id = json(&f.p.join("out/run-record.json"))["run_id"].as_str().unwrap().to_string();
    s.row("no case_versions and no procedure_versions key (RED, F4)", || {
        let (raw, h) = header(&f.p.join("out"));
        ensure(h.get("case_versions").is_none() && h.get("procedure_versions").is_none(), || raw)
    });
    let (code, out) = f.run(&["ingest", "build", "--run", "out", "-o", "ev.json"]);
    assert_eq!(code, 0, "{out}");
    s.row("the real reader reads the run and credits no execution of it", || {
        let rep = trace(&f, "ev.json")?;
        ensure(rep["runs"].as_array().is_some_and(|r| r.iter().any(|r| r["id"] == run_id.as_str())), || format!("run {run_id} not read: {}", rep["runs"]))?;
        for t in [A, B] {
            let x = traced(&rep, &run_id, t).ok_or_else(|| format!("no execution of {t}: {}", rep["executions"]))?;
            ensure(x["credit"] != "credited", || format!("no versions, no credit: {x}"))?;
        }
        Ok(())
    });
    s.finish();
}

// ------------------------------------------------------------ B · approved inputs

/// COL-03 (RED, F1; variants "Before listing" and "Old operation").
#[test]
fn col03_a_case_changed_before_any_ctest_call_cancels_with_zero_calls() {
    let Some(f) = fx("col03", |_| {}) else { return };
    let mut s = Score::new("COL-03");
    let (code, out) = f.collect("prev", &[]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(f.take_marks(), ["nominal", "fault"], "the previous run's marks, drained");
    let prev = tree(&f.p.join("prev"));
    let log = f.wrap(None);
    let cases = f.p.join("cases.yaml");
    let kept = std::fs::read_to_string(&cases).unwrap();
    let semantic = kept.replacen("Check the active state with a valid reading", "Check the active state with a reading of 42", 1);
    assert_ne!(semantic, kept);

    s.row("before listing, planned: a case edited after approval gives zero calls of either kind, nothing published (RED)", || {
        let planned = plan(&f, "../planned-out", "use");
        std::fs::write(&cases, &semantic).unwrap();
        let _ = std::fs::remove_file(&log);
        let (code, out) = f.run(&args(&planned.collect));
        std::fs::write(&cases, &kept).unwrap();
        let marks = f.take_marks();
        let published = f.p.join("../planned-out").exists();
        let _ = std::fs::remove_dir_all(f.p.join("../planned-out"));
        ensure(code != 0 && calls(&log) == (0, 0, 0) && marks.is_empty() && !published, || {
            format!("exit {code}, calls {:?}, marks {marks:?}, published {published}: {out}", calls(&log))
        })?;
        ensure(out.contains("cases.yaml"), || format!("the changed record named: {out}"))?;
        ensure(tree(&f.p.join("prev")) == prev, || "the previous output changed".into())
    });
    s.row("old operation: an old-schema digest is refused before any CTest call, re-init advised (RED)", || {
        let fresh = plan(&f, "../current", "use");
        let (code, out) = f.run(&args(&fresh.collect));
        ensure(code == 0, || out.clone())?;
        f.take_marks();
        let op = json(&f.p.join("../current/run-record.json"))["approved_operation"].clone();
        if !op.is_object() {
            return Err(Miss::NotReached("the record keeps no canonical operation to derive an old one from (F2)".into()));
        }
        // the operation as d5014e9 wrote it: its own fields only, schema 1
        let mut old_op = json!({});
        for k in ["build", "out", "tests", "commands", "registered", "executable", "tools", "env", "llvm_bin", "config", "settings", "coverage_of"] {
            old_op[k] = op[k].clone();
        }
        old_op["schema"] = json!("butterfly-operation/1");
        ensure(op["schema"] != "butterfly-operation/1", || "the candidate's operation has a new schema version (D-M4-8)".into())?;
        // one unused destination for both digests: only the schema and the
        // new fields differ between the old payload and the approved one
        let again = plan(&f, "../old-out", "use");
        let out_value = Path::new(op["out"].as_str().unwrap()).parent().unwrap().join("old-out").display().to_string();
        let mut current = op.clone();
        current["out"] = json!(out_value);
        ensure(operation_digest(&current) == again.operation, || format!("the full current payload for ../old-out hashes to the approved digest: {current}"))?;
        old_op["out"] = json!(out_value);
        let old = operation_digest(&old_op);
        let stale: Vec<String> = again.collect.iter().map(|w| if *w == again.operation { old.clone() } else { w.clone() }).collect();
        let _ = std::fs::remove_file(&log);
        let (code, out) = f.run(&args(&stale));
        ensure(code != 0 && says(&out, "butterfly init") && calls(&log) == (0, 0, 0) && !f.p.join("../old-out").exists(), || {
            format!("exit {code}, calls {:?}: {out}", calls(&log))
        })?;
        // the unchanged command, with its approved digest, runs and ingests
        let (code, out) = f.run(&args(&again.collect));
        ensure(code == 0, || format!("the approved command: {out}"))?;
        f.take_marks();
        let (code, out) = f.ingest("../old-out", "old-out.json", &args(&pin(&again.operation)));
        ensure(code == 0, || out)
    });
    s.row("re-init prints one digest on collect and ingest", || {
        let fresh = plan(&f, "../printed-out", "use");
        let ingest = fresh.ingest.clone().ok_or_else(|| "init prints no ingest command".to_string())?;
        ensure(ingest.windows(2).any(|w| w[0] == "--operation" && w[1] == fresh.operation), || format!("ingest command {ingest:?}"))
    });
    s.row("control: a fresh plan runs (the logger active) and ingests with its digest", || {
        let fresh = plan(&f, "../planned-out", "use");
        let _ = std::fs::remove_file(&log);
        let (code, out) = f.run(&args(&fresh.collect));
        let (lists, execs, _) = calls(&log);
        ensure(code == 0 && lists > 0 && execs == 2, || format!("exit {code}, {lists} listing, {execs} executing: {out}"))?;
        let marks = f.take_marks();
        ensure(marks == ["nominal", "fault"], || format!("{marks:?}"))?;
        let (code, out) = f.ingest("../planned-out", "planned.json", &args(&pin(&fresh.operation)));
        ensure(code == 0, || out)
    });
    s.row("entry barrier, unplanned: a case edited at entry gives zero calls, nothing published", || {
        let _ = std::fs::remove_file(&log);
        let (code, out) = paused(&f, "entry", &args(&collect_args(&f, "out-entry")), || std::fs::write(&cases, &semantic).unwrap())?;
        std::fs::write(&cases, &kept).unwrap();
        let marks = f.take_marks();
        ensure(code != 0 && calls(&log) == (0, 0, 0) && marks.is_empty() && nothing_published(&f.p, "out-entry"), || {
            format!("exit {code}, calls {:?}, marks {marks:?}: {out}", calls(&log))
        })?;
        ensure(tree(&f.p.join("prev")) == prev, || "the previous output changed".into())
    });
    s.finish();
}

/// The checks every COL-04 diagnostic variant shares: published, the
/// original versions kept, the change named in the record's withheld
/// reasons, no result line with a revision, ingest saying diagnostic, and,
/// after the project is restored, no execution of this run credited.
fn diagnostic(f: &Fx, original: &Value, named: &str, code: i32, said: &str) -> R {
    ensure(code == 0, || format!("published as diagnostic: exit {code}: {said}"))?;
    let run = f.p.join("out");
    let record = json(&run.join("run-record.json"));
    let run_id = record["run_id"].as_str().unwrap().to_string();
    let (_, h) = header(&run);
    ensure(h["case_versions"] == original["case_versions"] && h["procedure_versions"] == original["procedure_versions"], || format!("the original versions: {h} vs {original}"))?;
    let withheld: Vec<String> = record["credit"]["withheld"].as_array().into_iter().flatten().map(|w| w.as_str().unwrap_or_default().to_string()).collect();
    ensure(withheld.iter().any(|w| says(w, named)), || format!("the change named ({named}): {withheld:?}"))?;
    let results = std::fs::read_to_string(run.join("results.jsonl")).unwrap();
    for line in results.lines().skip(1) {
        let b = &serde_json::from_str::<Value>(line).unwrap()["build"];
        ensure(b.get("revision").is_none() && b["withheld"] == record["credit"]["withheld"], || format!("no creditable revision: {line}"))?;
    }
    let (code, out) = f.ingest("out", "ev.json", &[]);
    ensure(code == 0 && out.contains("is diagnostic"), || format!("ingest: {out}"))?;
    let rep = trace(f, "ev.json")?;
    // this run is read, and bound to no build: its results carry no run
    // into the executions, so the run's own entry says it
    let r = rep["runs"].as_array().and_then(|r| r.iter().find(|r| r["id"] == run_id.as_str())).ok_or_else(|| format!("run {run_id} not read: {}", rep["runs"]))?;
    ensure(r["unbound"].is_string(), || format!("this run is bound to no build: {r}"))?;
    for t in [A, B] {
        let xs: Vec<&Value> = rep["executions"].as_array().into_iter().flatten().filter(|x| x["test"] == t).collect();
        ensure(!xs.is_empty() && xs.iter().all(|x| x["credit"] != "credited"), || format!("no credit for {t}: {xs:?}"))?;
    }
    Ok(())
}

/// COL-04 fixture: cases matched by a glob, so a new valid file matches.
fn col04_fixture(tag: &str) -> Option<Fx> {
    fx(&format!("col04-{tag}"), |p| edit(p, "butterfly.toml", "cases = [\"cases.yaml\"]", "cases = [\"cases*.yaml\"]"))
}

/// COL-04 (RED, F1; variants "Close" and "Source"). Each variant has a
/// fresh fixture and the one destination the configuration reads.
#[test]
fn col04_inputs_changed_during_the_run_give_a_named_diagnostic_and_no_credit() {
    let mut s = Score::new("COL-04");
    let Some(control) = col04_fixture("control") else { return };
    s.row("control: an unchanged clean run credits both cases and the procedure from that same run", || {
        let (code, out) = control.collect("out", &[]);
        ensure(code == 0, || out)?;
        let run_id = json(&control.p.join("out/run-record.json"))["run_id"].as_str().unwrap().to_string();
        let (code, out) = control.ingest("out", "ev.json", &[]);
        ensure(code == 0, || out)?;
        let rep = trace(&control, "ev.json")?;
        for t in [A, B] {
            let x = traced(&rep, &run_id, t).ok_or_else(|| format!("{t}: {}", rep["executions"]))?;
            ensure(x["credit"] == "credited", || format!("{x}"))?;
        }
        for item in ["TC-SENSOR-N", "TC-SENSOR-R", "TP-SENSOR-01"] {
            let o = run_obligation(&rep, item);
            ensure(o == "satisfied", || format!("{item}: {o}"))?;
        }
        Ok(())
    });
    drop(control);

    type Change = fn(&Fx);
    let variants: [(&str, &str, Change, Change); 5] = [
        (
            "changed, semantic (a new version digest)",
            "procedures.yaml",
            |f| edit(&f.p, "procedures.yaml", "Run nominal and fault separately", "Run nominal, then fault, separately"),
            |f| git(&f.p, &["checkout", "--", "procedures.yaml"]),
        ),
        (
            "changed, bytes only",
            "procedures.yaml",
            |f| {
                let p = f.p.join("procedures.yaml");
                let b = std::fs::read(&p).unwrap();
                std::fs::write(&p, [b.as_slice(), b"# a comment\n"].concat()).unwrap();
            },
            |f| git(&f.p, &["checkout", "--", "procedures.yaml"]),
        ),
        ("removed", "procedures.yaml", |f| std::fs::remove_file(f.p.join("procedures.yaml")).unwrap(), |f| git(&f.p, &["checkout", "--", "procedures.yaml"])),
        (
            "unreadable",
            "procedures.yaml",
            |f| {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(f.p.join("procedures.yaml"), std::fs::Permissions::from_mode(0o000)).unwrap()
            },
            |f| {
                use std::os::unix::fs::PermissionsExt;
                // permissions before bytes
                std::fs::set_permissions(f.p.join("procedures.yaml"), std::fs::Permissions::from_mode(0o644)).unwrap();
                git(&f.p, &["checkout", "--", "procedures.yaml"]);
            },
        ),
        (
            "newly matched (a valid new case file)",
            "cases-extra.yaml",
            |f| {
                let c = std::fs::read_to_string(f.p.join("cases.yaml")).unwrap();
                let one = &c[..c.find("  - id: TC-SENSOR-R").unwrap()];
                std::fs::write(f.p.join("cases-extra.yaml"), one.replace("TC-SENSOR-N", "TC-SENSOR-X")).unwrap();
            },
            |f| std::fs::remove_file(f.p.join("cases-extra.yaml")).unwrap(),
        ),
    ];
    for (k, (name, named, change, restore)) in variants.into_iter().enumerate() {
        s.row(&format!("close: {name} after e1 → diagnostic, original versions, change named, no credit (RED)"), || {
            if name == "unreadable" && String::from_utf8_lossy(&Command::new("id").arg("-u").output().unwrap().stdout).trim() == "0" {
                return Err(Miss::NotReached("running as root, a mode-000 file is still readable".into()));
            }
            let f = col04_fixture(&format!("v{k}")).unwrap();
            let original = digests(&f);
            if name.starts_with("changed, semantic") {
                // the precondition: this edit changes the procedure's version
                change(&f);
                let d = digests(&f);
                restore(&f);
                ensure(d["procedure_versions"] != original["procedure_versions"], || format!("the semantic edit changed no version: {d}"))?;
            }
            let (code, said) = paused(&f, "after-e1", &args(&collect_args(&f, "out")), || change(&f))?;
            restore(&f);
            ensure(!(name == "unreadable" && said.contains("empty")), || format!("an unreadable record is not reported as empty: {said}"))?;
            diagnostic(&f, &original, named, code, &said)
        });
    }
    s.row("source: the revision changed alone after e1 → no credit", || {
        let f = col04_fixture("revision").unwrap();
        let original = digests(&f);
        let (code, said) = paused(&f, "after-e1", &args(&collect_args(&f, "out")), || {
            std::fs::write(f.p.join("NOTES.md"), "n\n").unwrap();
            git(&f.p, &["add", "NOTES.md"]);
            git(&f.p, &["commit", "-qm", "notes"]);
        })?;
        diagnostic(&f, &original, "revision|commit", code, &said)
    });
    s.row("source: the tracked cleanliness changed alone after e1 → no credit", || {
        let f = col04_fixture("clean").unwrap();
        let original = digests(&f);
        let readme = f.p.join("README.md");
        let kept = std::fs::read(&readme).unwrap();
        let (code, said) = paused(&f, "after-e1", &args(&collect_args(&f, "out")), || std::fs::write(&readme, [kept.as_slice(), b"\nedit\n"].concat()).unwrap())?;
        std::fs::write(&readme, &kept).unwrap();
        diagnostic(&f, &original, "README.md|differed|clean", code, &said)
    });
    s.row("source: dirty at the start and at the end → no credit, even with the project restored", || {
        let f = col04_fixture("dirty").unwrap();
        let original = digests(&f);
        let readme = f.p.join("README.md");
        let kept = std::fs::read(&readme).unwrap();
        std::fs::write(&readme, [kept.as_slice(), b"\nedit\n"].concat()).unwrap();
        let (code, said) = f.collect("out", &[]);
        std::fs::write(&readme, &kept).unwrap();
        diagnostic(&f, &original, "differed", code, &said)
    });
    s.finish();
}

/// COL-10 (variants "Timing" and "Precedence"): executable bytes,
/// arguments and working directory, each changed alone, before listing
/// (planned: zero calls) and after the final listing (listing calls, zero
/// executions); bytes changed after e1 with input drift too: refused, the
/// previous output kept, e1 having run. Control: restored identity runs.
#[test]
fn col10_executable_arguments_or_folder_changed_before_or_during_the_run() {
    let Some(f) = fx("col10", |_| {}) else { return };
    let mut s = Score::new("COL-10");
    // a second executable with other bytes, built beside
    edit(&f.p, "driver.c", "return 2;\n}", "return 3;\n}");
    configure(&f.p, &f.llvm, "build2");
    sh(&f.p, "cmake", &["--build", "build2"]);
    git(&f.p, &["checkout", "--", "driver.c"]);
    let exe = f.p.join("build/sensor");
    let (orig, other) = (std::fs::read(&exe).unwrap(), std::fs::read(f.p.join("build2/sensor")).unwrap());
    assert_ne!(orig, other);
    let ctf = f.p.join("build/CTestTestfile.cmake");
    let kept_ctf = std::fs::read_to_string(&ctf).unwrap();
    let log = f.wrap(None);
    let (code, out) = f.collect("prev", &[]);
    assert_eq!(code, 0, "{out}");
    let prev = tree(&f.p.join("prev"));
    f.take_marks();
    let args_changed = kept_ctf.replacen("\"nominal\"", "\"fault\"", 1);
    assert_ne!(args_changed, kept_ctf);
    let cwd_changed = kept_ctf.replacen("_BACKTRACE_TRIPLES", "WORKING_DIRECTORY \"/tmp\" _BACKTRACE_TRIPLES", 1);
    assert_ne!(cwd_changed, kept_ctf);
    type Mutation<'a> = (&'a str, Box<dyn Fn() + 'a>);
    let mutations: Vec<Mutation> = vec![
        ("executable bytes", Box::new(|| replace_file(&exe, &other))),
        ("arguments", Box::new(|| std::fs::write(&ctf, &args_changed).unwrap())),
        ("working directory", Box::new(|| std::fs::write(&ctf, &cwd_changed).unwrap())),
    ];
    let restore = || {
        replace_file(&exe, &orig);
        std::fs::write(&ctf, &kept_ctf).unwrap();
    };
    for (k, (what, change)) in mutations.iter().enumerate() {
        s.row(&format!("before listing (planned, entry barrier): {what} → zero calls, nothing published"), || {
            let out = format!("../entry-{k}");
            let planned = plan(&f, &out, "skip");
            let _ = std::fs::remove_file(&log);
            let r = paused(&f, "entry", &args(&planned.collect), change);
            restore();
            let (code, said) = r?;
            let marks = f.take_marks();
            ensure(code != 0 && calls(&log) == (0, 0, 0) && marks.is_empty() && nothing_published(&f.p, &out), || {
                format!("exit {code}, calls {:?}, marks {marks:?}: {said}", calls(&log))
            })
        });
        s.row(&format!("before listing (unplanned, entry barrier): {what} → zero calls, nothing published (RED for bytes)"), || {
            let out = format!("out-entry-{k}");
            let _ = std::fs::remove_file(&log);
            let r = paused(&f, "entry", &args(&collect_args(&f, &out)), change);
            restore();
            let (code, said) = r?;
            let marks = f.take_marks();
            ensure(code != 0 && calls(&log) == (0, 0, 0) && marks.is_empty() && nothing_published(&f.p, &out), || {
                format!("exit {code}, calls {:?}, marks {marks:?}: {said}", calls(&log))
            })
        });
        s.row(&format!("after the final listing: {what} → listing observed, zero executions, nothing published"), || {
            let out = format!("out-listed-{k}");
            let _ = std::fs::remove_file(&log);
            let r = paused(&f, "listed", &args(&collect_args(&f, &out)), change);
            restore();
            let (code, said) = r?;
            let (lists, execs, _) = calls(&log);
            let marks = f.take_marks();
            ensure(code != 0 && lists > 0 && execs == 0 && marks.is_empty() && nothing_published(&f.p, &out), || {
                format!("exit {code}, {lists} listing, {execs} executing, marks {marks:?}: {said}")
            })
        });
    }
    s.row("precedence: bytes changed after e1, with a procedure changed too → refused naming the executable, previous output kept", || {
        let procedures = f.p.join("procedures.yaml");
        let kp = std::fs::read(&procedures).unwrap();
        let r = paused(&f, "after-e1", &args(&collect_args(&f, "out-during")), || {
            replace_file(&exe, &other);
            std::fs::write(&procedures, [kp.as_slice(), b"# drift\n"].concat()).unwrap();
        });
        restore();
        std::fs::write(&procedures, &kp).unwrap();
        let (code, said) = r?;
        let marks = f.take_marks();
        ensure(marks.first().map(String::as_str) == Some("nominal"), || format!("e1 ran before the change: {marks:?}"))?;
        let named = format!("{} changed while the tests ran", f.p.join("build/sensor").canonicalize().unwrap().display());
        ensure(code != 0 && said.contains(&named) && nothing_published(&f.p, "out-during"), || format!("exit {code}, expected {named:?}: {said}"))?;
        ensure(tree(&f.p.join("prev")) == prev, || "the previous output changed".into())
    });
    s.row("control: the restored identity runs", || {
        let (code, said) = f.collect("out-restored", &[]);
        ensure(code == 0, || said)
    });
    s.finish();
}

/// T03.6 (RED, F1, pause-only; variant "After final listing").
#[test]
fn t03_6_a_registration_changed_after_listing_launches_nothing() {
    let Some(f) = fx("t03-6", |_| {}) else { return };
    let mut s = Score::new("T03.6");
    let ctf = f.p.join("build/CTestTestfile.cmake");
    let kept = std::fs::read_to_string(&ctf).unwrap();
    let log = f.wrap(None);
    s.row("a registration added after listing: listing observed, zero launches, refused naming the registration", || {
        let r = paused(&f, "listed", &args(&collect_args(&f, "out-added")), || {
            std::fs::write(&ctf, format!("{kept}\nadd_test([=[added_late]=] \"{}\" \"nominal\")\n", f.p.join("build/sensor").display())).unwrap()
        });
        std::fs::write(&ctf, &kept).unwrap();
        let (code, out) = r?;
        let (lists, execs, _) = calls(&log);
        let marks = f.take_marks();
        ensure((1..=2).contains(&code) && lists > 0 && execs == 0 && marks.is_empty() && nothing_published(&f.p, "out-added"), || {
            format!("exit {code}, {lists} listing, {execs} executing: {out}")
        })?;
        ensure(says(&out, "regist"), || format!("the registration named: {out}"))
    });
    s.row("control: the same listing and registrations run each test once", || {
        let _ = std::fs::remove_file(&log);
        let (code, out) = paused(&f, "listed", &args(&collect_args(&f, "out-control")), || {})?;
        let marks = f.take_marks();
        ensure(code == 0 && calls(&log).1 == 2 && marks == ["nominal", "fault"], || format!("exit {code}, {:?}, {marks:?}: {out}", calls(&log)))
    });
    s.finish();
}

// ------------------------------------------------------------ B · outcomes

/// COL-05 and T05.06 (NEW, N1): a CTest timeout stays a failure and is
/// named, from CTest's own account; a test that prints the word itself and
/// fails is not called a timeout; an unselected test is neither run nor
/// recorded.
#[test]
fn col05_timeout_and_unselected_tests_keep_their_actual_status() {
    let Some(f) = fx("col05", |p| {
        edit(p, "driver.c", "#include <string.h>", "#include <string.h>\n#include <unistd.h>");
        edit(
            p,
            "driver.c",
            FAULT,
            &format!("{FAULT}\n    if (strcmp(argv[1], \"slow\") == 0) {{ process_reading(-1); sleep(30); return 0; }}\n    if (strcmp(argv[1], \"says\") == 0) {{ puts(\"***Timeout\"); return 1; }}"),
        );
        edit(
            p,
            "CMakeLists.txt",
            B_TEST,
            &format!(
                "{B_TEST}\nadd_test(NAME times_out COMMAND sensor slow)\nset_tests_properties(times_out PROPERTIES TIMEOUT 1)\nadd_test(NAME says_timeout COMMAND sensor says)"
            ),
        );
    }) else {
        return;
    };
    let mut s = Score::new("COL-05 / T05.06");
    let log = f.wrap(None);
    let (code, out) = f.collect("out", &["--test", A, "--test", "times_out", "--test", "says_timeout"]);
    assert_eq!(code, 0, "timeouts and failures are observations: {out}");
    let record = json(&f.p.join("out/run-record.json"));
    s.row("the timeout is a failure", || {
        let x = execution(&record, "times_out");
        ensure(x["outcome"] == "fail", || format!("{x}"))
    });
    s.row("the timeout is named, from CTest (N1)", || {
        let x = execution(&record, "times_out");
        ensure(x["message"].as_str().unwrap_or_default().to_lowercase().contains("timeout"), || format!("{x}"))
    });
    s.row("a test printing the word and failing is a failure not called a timeout", || {
        let x = execution(&record, "says_timeout");
        ensure(x["outcome"] == "fail" && !x["message"].as_str().unwrap_or_default().to_lowercase().contains("timeout"), || format!("{x}"))
    });
    s.row("the unselected test is neither run nor recorded", || {
        let recorded = record["executions"].as_array().unwrap().iter().any(|x| x["test"] == B);
        let marks = f.take_marks();
        ensure(!recorded && calls(&log).1 == 3 && !marks.contains(&"fault".to_string()), || format!("recorded {recorded}, calls {:?}, marks {marks:?}", calls(&log)))
    });
    s.finish();
}

/// T05.04 (NEW, N3): a disabled test is a skip with no execution of its
/// body claimed. An ordinary skip report with CTest exiting 8 stays an
/// error: only the explicit disabled status is recognised.
#[test]
fn t05_04_a_disabled_test_is_a_skip_and_an_ordinary_contradiction_is_not() {
    let mut s = Score::new("T05.04");
    s.row("a DISABLED test: skip, its body never run (N3)", || {
        let f = fx("t05-04", |p| edit(p, "CMakeLists.txt", B_TEST, &format!("{B_TEST}\nset_tests_properties({B} PROPERTIES DISABLED TRUE)"))).unwrap();
        let (code, out) = f.collect("out", &[]);
        ensure(code == 0, || out)?;
        let record = json(&f.p.join("out/run-record.json"));
        let x = execution(&record, B);
        let marks = f.take_marks();
        ensure(x["outcome"] == "skip" && !marks.contains(&"fault".to_string()), || format!("{x}, marks {marks:?}"))
    });
    s.row("an ordinary skip report with CTest exiting 8: error, not skip", || {
        let f = fx("t05-04-skip8", |_| {}).unwrap();
        let xml = suite(A, "tests=\"1\" skipped=\"1\"", "status=\"notrun\">\n<skipped message=\"skipped by the test\"/>\n</testcase>");
        let log = f.wrap(Some(&double_for(A, &report_body(true, &xml, 8))));
        let (code, out) = f.collect("out", &[]);
        ensure(code == 0 && calls(&log).2 == 1, || format!("{:?}: {out}", calls(&log)))?;
        let x = execution(&json(&f.p.join("out/run-record.json")), A).clone();
        ensure(x["outcome"] == "error" && says(x["message"].as_str().unwrap_or_default(), "exited 8"), || format!("{x}"))
    });
    s.finish();
}

/// T05.05, T05.07 and T05.08 at collect (NEW, process double with a real
/// profiled run and a valid peer): an error report is a failure with its
/// message; a failure report with exit 0 and a pass report with exit 8 are
/// errors with the discrepancy recorded. Never a pass; the run published.
#[test]
fn t05_05_t05_07_t05_08_reports_and_exits_are_recorded_as_they_disagree() {
    let mut s = Score::new("T05.05 / T05.07 / T05.08 at collect");
    let cases: [(&str, &str, i32, &str, &str); 3] = [
        ("T05.05 an error report", "tests=\"1\" errors=\"1\"", 8, "status=\"run\">\n<error message=\"crashed in setup\"/>\n</testcase>", "fail|crashed in setup"),
        ("T05.07 a failure report, CTest exit 0", "tests=\"1\" failures=\"1\"", 0, "status=\"fail\">\n<failure message=\"wrong\"/>\n</testcase>", "error|exited 0"),
        ("T05.08 a pass report, CTest exit 8", "tests=\"1\"", 8, "status=\"run\">\n</testcase>", "error|exited 8"),
    ];
    for (k, (name, counts, exit, case, expect)) in cases.into_iter().enumerate() {
        s.row(name, || {
            let f = fx(&format!("t05-r{k}"), |_| {}).unwrap();
            let log = f.wrap(Some(&double_for(A, &report_body(true, &suite(A, counts, case), exit))));
            let (code, out) = f.collect("out", &[]);
            ensure(code == 0 && calls(&log).2 == 1, || format!("published, the double called once: exit {code}, {:?}: {out}", calls(&log)))?;
            let record = json(&f.p.join("out/run-record.json"));
            let x = execution(&record, A);
            let (outcome, message) = expect.split_once('|').unwrap();
            ensure(x["outcome"] == outcome && says(x["message"].as_str().unwrap_or_default(), message), || format!("{x}"))?;
            let peer = execution(&record, B);
            ensure(peer["outcome"] == "pass" && !peer["export"].is_null(), || format!("the peer measured: {peer}"))
        });
    }
    s.finish();
}

/// T05.12, T05.13 and T05.16 (NEW, double): a malformed report, a report
/// with zero test cases, and a CTest that exits before the test with no
/// report, each beside a valid peer: refused for that reason, the double
/// observed, nothing published, the previous run intact.
#[test]
fn t05_12_t05_13_t05_16_unusable_reports_publish_nothing() {
    let mut s = Score::new("T05.12 / T05.13 / T05.16");
    let cases: [(&str, String, &str); 3] = [
        ("T05.12 malformed XML", report_body(true, "<testsuite><testcase name=", 0), "JUnit|junit|XML"),
        ("T05.13 zero test cases", report_body(true, "<?xml version=\"1.0\"?>\n<testsuite name=\"(empty)\" tests=\"0\"></testsuite>", 0), "reports no test"),
        ("T05.16 exit before the test, no report", "exit 1".to_string(), "JUnit|junit"),
    ];
    for (k, (name, body, why)) in cases.into_iter().enumerate() {
        s.row(name, || {
            let f = fx(&format!("t05-u{k}"), |_| {}).unwrap();
            let (code, out) = f.collect("prev", &[]);
            ensure(code == 0, || out)?;
            let prev = tree(&f.p.join("prev"));
            let log = f.wrap(Some(&double_for(A, &body)));
            let (code, out) = f.collect("out", &[]);
            ensure((1..=2).contains(&code) && calls(&log).2 == 1 && says(&out, why) && nothing_published(&f.p, "out"), || format!("exit {code}, {:?}: {out}", calls(&log)))?;
            ensure(tree(&f.p.join("prev")) == prev, || "the previous run changed".into())
        });
    }
    s.finish();
}

/// T05.11 (NEW, own control): aggregate evidence with no JUnit: no pass,
/// no per-test results.
#[test]
fn t05_11_aggregate_evidence_without_junit_has_no_per_test_results() {
    let Some(f) = fx("t05-11", |_| {}) else { return };
    let (code, out) = f.collect("out", &[]);
    assert_eq!(code, 0, "{out}");
    std::fs::create_dir_all(f.p.join("agg")).unwrap();
    std::fs::copy(f.p.join("out/coverage.json"), f.p.join("agg/coverage.json")).unwrap();
    let (code, out) = f.run(&["ingest", "--coverage", "agg/coverage.json", "--object", "build/sensor", "-o", "agg.json"]);
    assert_eq!(code, 0, "{out}");
    let ev = json(&f.p.join("agg.json"));
    assert!(ev["tests"].as_array().into_iter().flatten().all(|t| t["execution"].is_null()), "no per-test result: {}", ev["tests"]);
    assert!(count(&ev, "src/controller.c", SAFE_LINE).is_some_and(|c| c > 0), "the aggregate is measured");
}

/// T05.15 (EXTEND): a failed test with a valid profile keeps its measured
/// reach, and its trace execution is a failure, not credited.
#[test]
fn t05_15_a_failed_test_keeps_its_measured_reach() {
    let Some(f) = fx("t05-15", |p| edit(p, "driver.c", FAULT, "if (strcmp(argv[1], \"fault\") == 0) return process_reading(-1) == 1 ? 0 : 1;")) else { return };
    let mut s = Score::new("T05.15");
    let (code, out) = f.collect("out", &[]);
    assert_eq!(code, 0, "{out}");
    let run_id = json(&f.p.join("out/run-record.json"))["run_id"].as_str().unwrap().to_string();
    let (code, out) = f.ingest("out", "ev.json", &[]);
    assert_eq!(code, 0, "{out}");
    let ev = json(&f.p.join("ev.json"));
    s.row("its reach is measured", || owns(&ev, B, true));
    s.row("its trace execution is a failure, not credited", || {
        let rep = trace(&f, "ev.json")?;
        let x = traced(&rep, &run_id, B).ok_or_else(|| format!("{}", rep["executions"]))?;
        ensure(x["ended"] == "fail" && x["credit"] != "credited", || format!("{x}"))
    });
    s.finish();
}

// ------------------------------------------------------------ B · selection

/// COL-07 (NEW; variant "Destinations").
#[test]
fn col07_the_same_plan_twice_never_shares_or_replaces_a_run() {
    let Some(f) = fx("col07", |_| {}) else { return };
    let mut s = Score::new("COL-07");
    s.row("sequential: an existing output is refused and not replaced", || {
        let (code, out) = f.collect("out", &[]);
        ensure(code == 0, || out)?;
        let kept = tree(&f.p.join("out"));
        let (code, out) = f.collect("out", &[]);
        ensure(code != 0 && tree(&f.p.join("out")) == kept, || format!("exit {code}: {out}"))
    });
    s.row("concurrent, the approved command at one destination: one publishes, the other is refused, the winner ingests", || {
        let pl = plan(&f, "../same", "use");
        let spawn = || Command::new(env!("CARGO_BIN_EXE_butterfly")).current_dir(&f.p).args(&pl.collect).env("SENSOR_MARKS", &f.marks).output().unwrap();
        let (a, b) = std::thread::scope(|sc| {
            let a = sc.spawn(spawn);
            let b = sc.spawn(spawn);
            (a.join().unwrap(), b.join().unwrap())
        });
        let outs: Vec<(bool, String)> = [a, b].into_iter().map(|o| (o.status.success(), String::from_utf8_lossy(&o.stderr).into_owned())).collect();
        ensure(outs.iter().filter(|(ok, _)| *ok).count() == 1, || format!("{outs:?}"))?;
        let loser = &outs.iter().find(|(ok, _)| !ok).unwrap().1;
        ensure(says(loser, "nothing there was replaced|already exists"), || format!("the loser says why: {loser}"))?;
        ensure(staging(&f.root(), "same").is_none(), || "nothing half made is left".into())?;
        let (code, out) = f.ingest("../same", "same.json", &args(&pin(&pl.operation)));
        ensure(code == 0, || out)
    });
    s.row("two approved fresh destinations: distinct runs in disjoint folders; payloads differ only in the destination; digests differ and are the payloads' (RED, F2)", || {
        let one = plan(&f, "../dest-one", "skip");
        let two = plan(&f, "../dest-two", "skip");
        ensure(one.operation != two.operation, || "the destination is part of the operation".into())?;
        for pl in [&one, &two] {
            let (code, out) = f.run(&args(&pl.collect));
            ensure(code == 0, || out)?;
        }
        let (r1, r2) = (json(&f.p.join("../dest-one/run-record.json")), json(&f.p.join("../dest-two/run-record.json")));
        ensure(r1["run_id"] != r2["run_id"], || "distinct run IDs".into())?;
        let inodes = |d: &str| -> BTreeSet<u64> {
            use std::os::unix::fs::MetadataExt;
            tree(&f.p.join(d)).iter().map(|(p, _)| std::fs::metadata(p).unwrap().ino()).collect()
        };
        ensure(inodes("../dest-one").is_disjoint(&inodes("../dest-two")), || "no shared file".into())?;
        let (o1, o2) = (r1["approved_operation"].clone(), r2["approved_operation"].clone());
        ensure(o1.is_object() && o2.is_object(), || "the record keeps the canonical operation".into())?;
        ensure(operation_digest(&o1) == one.operation && operation_digest(&o2) == two.operation, || "each record's payload is the one approved".into())?;
        let strip = |o: &Value| {
            let mut o = o.clone();
            o.as_object_mut().unwrap().remove("out");
            o
        };
        ensure(strip(&o1) == strip(&o2), || format!("only the destination differs: {o1} vs {o2}"))
    });
    s.finish();
}

/// One execution's shape for COL-08: ID, name, outcome and the roles of
/// its files, digits of profile names masked.
type Shape = (String, String, String, Vec<String>);

/// COL-08 (NEW, CLI half; variant "CI parity"): fixture S in a folder with
/// spaces and in a plain folder: the same versions, outcomes, IDs and file
/// roles; each identity path the exact path of its own fixture, never
/// stripped.
#[test]
fn col08_a_folder_with_spaces_gives_the_same_versions_and_outcomes() {
    let Some(plain) = fx("col08-plain", |_| {}) else { return };
    let Some(spaced) = fixture("col08-spaced", "sensor with spaces", |_| {}) else { return };
    let mut s = Score::new("COL-08");
    let mut seen: Vec<(Value, Value, Vec<Shape>)> = Vec::new();
    for (label, f) in [("plain", &plain), ("spaces", &spaced)] {
        s.row(&format!("{label}: the identity paths are this fixture's exact paths"), || {
            let (code, out) = f.collect("out", &[]);
            ensure(code == 0, || out)?;
            let r = json(&f.p.join("out/run-record.json"));
            let root = f.p.canonicalize().unwrap();
            let expect = [
                ("source.root", r["source"]["root"].clone(), root.display().to_string()),
                ("build.dir", r["build"]["dir"].clone(), root.join("build").display().to_string()),
                ("build.executable", r["build"]["executable"].clone(), root.join("build/sensor").display().to_string()),
            ];
            for (field, got, want) in expect {
                ensure(got == want.as_str(), || format!("{field}: {got} vs {want}"))?;
            }
            let (code, out) = f.ingest("out", "ev.json", &[]);
            ensure(code == 0, || out)?;
            let ev = json(&f.p.join("ev.json"));
            ensure(ev["provenance"]["sourceRoot"] == root.display().to_string().as_str(), || format!("sourceRoot {}", ev["provenance"]["sourceRoot"]))?;
            let (_, h) = header(&f.p.join("out"));
            let shape: Vec<Shape> = r["executions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| {
                    let mut roles: Vec<String> = ["junit", "log", "profdata", "export"]
                        .iter()
                        .filter(|k| !x[**k].is_null())
                        .map(|k| x[*k]["path"].as_str().unwrap().replace(|c: char| c.is_ascii_digit(), "#"))
                        .collect();
                    roles.sort();
                    (x["id"].as_str().unwrap().into(), x["test"].as_str().unwrap().into(), x["outcome"].as_str().unwrap().into(), roles)
                })
                .collect();
            seen.push((h["case_versions"].clone(), h["procedure_versions"].clone(), shape));
            Ok(())
        });
    }
    s.row("the same versions, IDs, outcomes and file roles in both", || ensure(seen.len() == 2 && seen[0] == seen[1], || format!("{seen:?}")));
    s.finish();
}

/// COL-09, T03.2 and T03.3 (NEW, N2): a test that pulls in a CTest fixture
/// setup or cleanup is refused with zero test launches, and the message
/// names the fixture test and what it means for reach.
#[test]
fn col09_t03_2_t03_3_ctest_fixtures_are_refused_before_any_launch() {
    let mut s = Score::new("COL-09 / T03.2 / T03.3");
    for (tag, prop) in [("setup", "FIXTURES_SETUP"), ("cleanup", "FIXTURES_CLEANUP")] {
        let Some(f) = fx(&format!("col09-{tag}"), |p| {
            edit(
                p,
                "CMakeLists.txt",
                B_TEST,
                &format!("{B_TEST}\nadd_test(NAME prepare_bench COMMAND sensor nominal)\nset_tests_properties(prepare_bench PROPERTIES {prop} bench)\nset_tests_properties({B} PROPERTIES FIXTURES_REQUIRED bench)"),
            );
        }) else {
            return;
        };
        let log = f.wrap(None);
        let (code, out) = f.collect("out", &["--test", B]);
        s.row(&format!("{tag}: refused, zero test launches, nothing published"), || {
            let marks = f.take_marks();
            ensure(code != 0 && calls(&log).1 == 0 && marks.is_empty() && nothing_published(&f.p, "out"), || format!("exit {code}, {:?}, {marks:?}: {out}", calls(&log)))
        });
        s.row(&format!("{tag}: the message names the fixture test and the consequence for reach (N2)"), || {
            ensure(out.contains("prepare_bench") && says(&out, "fixture") && says(&out, "reach"), || out.clone())
        });
    }
    s.finish();
}

/// COL-11 (NEW; HALT for retry policies): no repeat or attempts option;
/// one is an unknown argument (exit 2) and runs nothing.
#[test]
fn col11_a_repeat_option_is_refused_and_runs_nothing() {
    let Some(f) = fx("col11", |_| {}) else { return };
    let log = f.wrap(None);
    for flag in [["--repeat", "until-pass:2"], ["--attempts", "2"]] {
        let (code, out) = f.collect("out", &flag);
        assert_eq!(code, 2, "{flag:?}: {out}");
        assert_eq!(calls(&log), (0, 0, 0), "{flag:?}");
        assert!(nothing_published(&f.p, "out"));
    }
}

// ------------------------------------------------------------ B · names

/// The NAMES pairs of PROCEDURE §3, exact bytes (T02.01–T02.10, and T02.11
/// of C, the 4096/4095-byte pair).
const PAIRS: [(&str, &str, &str); 11] = [
    ("T02.01", "requirements.normal", "requirementsXnormal"),
    ("T02.02", "x", "x_long"),
    ("T02.03", "a+(b)", "ab"),
    ("T02.04", "[a]^", "a"),
    ("T02.05", "x$|y", "y"),
    ("T02.06", "a b'c", "abc"),
    ("T02.07", "reading%2F1", "readingF1"),
    ("T02.08", "A", "a"),
    ("T02.09", "\u{e9}", "e\u{301}"),
    ("T02.10", "a/b", "ab"),
    ("T02.11", "", ""),
];

/// The `name` attribute of each test case of a JUnit report, unescaped
/// (never `classname`).
fn testcase_names(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in xml.split("<testcase").skip(1) {
        let tag = &part[..part.find('>').unwrap_or(part.len())];
        let mut rest = tag;
        while let Some(i) = rest.find("name=\"") {
            let before = rest[..i].chars().last();
            let after = &rest[i + 6..];
            let end = after.find('"').unwrap_or(after.len());
            if before.is_none_or(char::is_whitespace) {
                out.push(after[..end].replace("&quot;", "\"").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&"));
                break;
            }
            rest = &after[end..];
        }
    }
    out
}

/// T02.01–T02.11 (NEW): each pair collected, each name with its own
/// execution and JUnit test case of exactly that name, folders by ID only,
/// and its own marker in its own reach, never its partner's.
#[test]
fn t02_every_names_pair_is_collected_exactly_and_apart() {
    let Some(f) = fx("names", |p| {
        edit(p, "CMakeLists.txt", TWO_TESTS, "include(pair.cmake)");
        std::fs::write(p.join("pair.cmake"), format!("add_test(NAME [==[{A}]==] COMMAND sensor nominal)\nadd_test(NAME [==[{B}]==] COMMAND sensor fault)\n")).unwrap();
    }) else {
        return;
    };
    let mut s = Score::new("T02");
    let long = ("x".repeat(4096), "x".repeat(4095));
    for (k, (id, a, b)) in PAIRS.iter().enumerate() {
        let (a, b) = if *id == "T02.11" { (long.0.as_str(), long.1.as_str()) } else { (*a, *b) };
        s.row(&format!("{id} {:?} / {:?}", a.chars().take(24).collect::<String>(), b.chars().take(24).collect::<String>()), || {
            std::fs::write(f.p.join("pair.cmake"), format!("add_test(NAME [==[{a}]==] COMMAND sensor nominal)\nadd_test(NAME [==[{b}]==] COMMAND sensor fault)\n")).unwrap();
            git(&f.p, &["add", "-A"]);
            git(&f.p, &["commit", "-qm", id]);
            configure(&f.p, &f.llvm, "build");
            f.take_marks();
            let out = format!("out-{k}");
            let (code, said) = f.collect(&out, &[]);
            ensure(code == 0, || format!("not collected: {said}"))?;
            let run = f.p.join(&out);
            let record = json(&run.join("run-record.json"));
            let xs = record["executions"].as_array().unwrap();
            let names: Vec<&str> = xs.iter().map(|x| x["test"].as_str().unwrap()).collect();
            let ids: Vec<&str> = xs.iter().map(|x| x["id"].as_str().unwrap()).collect();
            let mut dirs: Vec<String> = std::fs::read_dir(run.join("executions")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            dirs.sort();
            ensure(names == [a, b] && ids == ["e1", "e2"] && dirs == ["e1", "e2"], || format!("names {names:?}, ids {ids:?}, folders {dirs:?}"))?;
            for x in xs {
                let n = x["test"].as_str().unwrap();
                let xml = std::fs::read_to_string(run.join(x["junit"]["path"].as_str().unwrap())).unwrap();
                let got = testcase_names(&xml);
                ensure(got == [n.to_string()], || format!("JUnit test case names {got:?} for {n:?}"))?;
            }
            let marks = f.take_marks();
            ensure(marks == ["nominal", "fault"], || format!("{marks:?}"))?;
            let ev = format!("ev-{k}.json");
            let (code, said) = f.ingest(&out, &ev, &[]);
            ensure(code == 0, || said)?;
            let e = json(&f.p.join(&ev));
            owns(&e, a, false)?;
            owns(&e, b, true)
        });
    }
    s.finish();
}

/// T03.4 (NEW): an unknown test, and a project with no tests: refused with
/// zero test launches.
#[test]
fn t03_4_zero_tests_selected_is_refused_before_any_launch() {
    let mut s = Score::new("T03.4");
    s.row("an unknown test", || {
        let f = fx("t03-4a", |_| {}).unwrap();
        let log = f.wrap(None);
        let (code, out) = f.collect("out", &["--test", "no_such_test"]);
        ensure(code != 0 && calls(&log).1 == 0 && nothing_published(&f.p, "out"), || out)
    });
    s.row("no tests registered", || {
        let f = fx("t03-4b", |p| edit(p, "CMakeLists.txt", TWO_TESTS, "")).unwrap();
        let log = f.wrap(None);
        let (code, out) = f.collect("out", &[]);
        ensure(code != 0 && calls(&log).1 == 0 && f.take_marks().is_empty() && nothing_published(&f.p, "out"), || out)
    });
    s.finish();
}

/// T03.7 and T03.8 (NEW): one name in two executables, and one name with
/// other arguments: refused as duplicate names, zero test launches.
#[test]
fn t03_7_t03_8_one_name_two_registrations_is_refused_before_any_launch() {
    let mut s = Score::new("T03.7 / T03.8");
    for (tag, extra) in [
        ("T03.7 two executables", format!("add_executable(sensor_bench ../driver.c ../src/controller.c)\nadd_test(NAME {A} COMMAND sensor_bench nominal)")),
        ("T03.8 other arguments", format!("add_test(NAME {A} COMMAND sensor fault)")),
    ] {
        s.row(tag, || {
            let f = fx(&tag[..5].replace('.', "-"), |p| {
                edit(p, "CMakeLists.txt", B_TEST, &format!("{B_TEST}\nadd_subdirectory(bench)"));
                std::fs::create_dir(p.join("bench")).unwrap();
                std::fs::write(p.join("bench/CMakeLists.txt"), &extra).unwrap();
            })
            .unwrap();
            let log = f.wrap(None);
            let (code, out) = f.collect("out", &[]);
            ensure(code != 0 && out.contains(&format!("tests named \"{A}\"")) && calls(&log).1 == 0 && f.take_marks().is_empty() && nothing_published(&f.p, "out"), || out)
        });
    }
    s.finish();
}

// ------------------------------------------------------------ B · record

type Edit = Box<dyn Fn(&Path, &mut Value)>;

/// T04 contradictions (NEW; T04.03 and T04.08 are below). Each edit on a
/// fresh planned run, tried stale (the closure named) and re-closed (its
/// own reason named); exit 3, previous evidence unchanged.
#[test]
fn t04_record_contradictions_are_refused_stale_and_reclosed() {
    let Some(f) = fx("t04", |_| {}) else { return };
    let mut s = Score::new("T04 contradictions");
    let edits: Vec<(&str, Edit, &[&str])> = vec![
        ("T04.01 duplicate ID", Box::new(|_, v| v["executions"][1]["id"] = "e1".into()), &["out of order"]),
        ("T04.02 duplicate name", Box::new(|_, v| v["executions"][1]["test"] = v["executions"][0]["test"].clone()), &["executed twice|twice in one run|rejects_invalid_reading"]),
        ("T04.04b outcome contradicts its JUnit and results", Box::new(|_, v| v["executions"][0]["outcome"] = "fail".into()), &["e1's|e1 (", "outcome|result|report|JUnit"]),
        (
            "T04.06 an extra test case in one JUnit",
            Box::new(|run, v| {
                let rel = v["executions"][0]["junit"]["path"].as_str().unwrap().to_string();
                let old = std::fs::read_to_string(run.join(&rel)).unwrap();
                std::fs::write(run.join(&rel), old.replacen("</testsuite>", "<testcase name=\"extra\" classname=\"extra\" status=\"run\"/>\n</testsuite>", 1)).unwrap();
                redigest(run, &mut v["executions"][0]["junit"]);
            }),
            &["e1's JUnit"],
        ),
        (
            "T04.07 name bytes differ",
            Box::new(|_, v| {
                v["executions"][0]["test"] = "accepts_valid_readinG".into();
                v["inventory"][0]["test"] = "accepts_valid_readinG".into();
            }),
            &["accepts_valid_readinG"],
        ),
        ("T04.09 a non-opaque ID", Box::new(|_, v| v["executions"][0]["id"] = "sensor".into()), &["out of order|sensor"]),
        (
            "T04.10 selection commands exchanged",
            Box::new(|_, v| {
                let (a, b) = (v["executions"][0]["ctest"]["args"].clone(), v["executions"][1]["ctest"]["args"].clone());
                v["executions"][0]["ctest"]["args"] = b;
                v["executions"][1]["ctest"]["args"] = a;
            }),
            &["selection"],
        ),
    ];
    for (k, (case, change, why)) in edits.iter().enumerate() {
        s.row(&format!("{case}, stale closure"), || {
            let r = planned_run(&f, &format!("s{k}"))?;
            r.edit_record(&f, |run, v| change(run, v));
            r.refused(&f, &["closure"])
        });
        s.row(&format!("{case}, re-closed"), || {
            let r = planned_run(&f, &format!("c{k}"))?;
            r.edit_record(&f, |run, v| change(run, v));
            reclose(&r.record(&f));
            r.refused(&f, why)
        });
    }
    // T05.07, T05.08, T05.09 at verify: re-closed contradictions
    let reclosed: Vec<(&str, Edit, &[&str])> = vec![
        (
            "T05.07 a pass record over a failure report with CTest exit 0, re-closed",
            Box::new(|run, v| {
                let rel = v["executions"][0]["junit"]["path"].as_str().unwrap().to_string();
                let old = std::fs::read_to_string(run.join(&rel)).unwrap();
                let failing = old.replacen("status=\"run\"", "status=\"fail\"", 1).replacen("failures=\"0\"", "failures=\"1\"", 1).replacen(
                    "<system-out>",
                    "<failure message=\"wrong\"/>\n\t\t<system-out>",
                    1,
                );
                std::fs::write(run.join(&rel), failing).unwrap();
                redigest(run, &mut v["executions"][0]["junit"]);
            }),
            &["e1's JUnit report says"],
        ),
        ("T05.08 a pass record over CTest exit 8, re-closed", Box::new(|_, v| v["executions"][1]["ctest"]["exit"] = 8.into()), &["e2's JUnit report says"]),
        ("T05.09 the same name twice, fail then pass, re-closed", Box::new(|run, v| twice(run, v, true)), &["reported more than once"]),
        ("T05.09 the same name twice, pass then fail, re-closed", Box::new(|run, v| twice(run, v, false)), &["reported more than once"]),
    ];
    for (k, (case, change, why)) in reclosed.iter().enumerate() {
        s.row(case, || {
            let r = planned_run(&f, &format!("x{k}"))?;
            r.edit_record(&f, |run, v| change(run, v));
            reclose(&r.record(&f));
            r.refused(&f, why)
        });
    }
    s.row("T04.04a any field with a stale closure", || {
        let r = planned_run(&f, "a")?;
        r.edit_record(&f, |_, v| v["run_id"] = "collect-0000000000000000".into());
        r.refused(&f, &["closure"])
    });
    s.finish();
}

/// e1's JUnit with its one test case twice under the same exact name, one
/// failing, coherent counts, in the order given.
fn twice(run: &Path, v: &mut Value, fail_first: bool) {
    let rel = v["executions"][0]["junit"]["path"].as_str().unwrap().to_string();
    let pass = format!("<testcase name=\"{A}\" classname=\"{A}\" time=\"0.01\" status=\"run\">\n</testcase>");
    let fail = format!("<testcase name=\"{A}\" classname=\"{A}\" time=\"0.01\" status=\"fail\">\n<failure message=\"wrong\"/>\n</testcase>");
    let cases = if fail_first { format!("{fail}\n{pass}") } else { format!("{pass}\n{fail}") };
    std::fs::write(
        run.join(&rel),
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuite name=\"(empty)\" tests=\"2\" failures=\"1\" disabled=\"0\" skipped=\"0\">\n{cases}\n</testsuite>\n"),
    )
    .unwrap();
    redigest(run, &mut v["executions"][0]["junit"]);
}

/// The run made to look as if only A ran: B out of the inventory, the
/// executions, the results and the files, and the run's coverage
/// regenerated from A's profiles. Err when the regeneration did not work.
fn shorten(run: &Path, v: &mut Value) -> R {
    let b = v["executions"][1]["test"].as_str().unwrap().to_string();
    v["executions"].as_array_mut().unwrap().truncate(1);
    v["inventory"].as_array_mut().unwrap().retain(|t| t["test"] != b.as_str());
    std::fs::remove_dir_all(run.join("executions/e2")).unwrap();
    let results = std::fs::read_to_string(run.join("results.jsonl")).unwrap();
    let kept: Vec<&str> = results.lines().filter(|l| !l.contains(&format!("\"test\":\"{b}\""))).collect();
    std::fs::write(run.join("results.jsonl"), kept.join("\n") + "\n").unwrap();
    redigest(run, &mut v["results"]);
    let profdata = v["tools"]["llvm_profdata"].as_str().unwrap().to_string();
    let cov = v["tools"]["llvm_cov"].as_str().unwrap().to_string();
    let exe = v["build"]["executable"].as_str().unwrap().to_string();
    let profiles: Vec<String> = v["executions"][0]["profiles"].as_array().unwrap().iter().map(|p| run.join(p["path"].as_str().unwrap()).display().to_string()).collect();
    let pd = run.join(v["coverage"]["profdata"]["path"].as_str().unwrap());
    let ex = run.join(v["coverage"]["export"]["path"].as_str().unwrap());
    let merged = Command::new(&profdata).arg("merge").arg("-sparse").args(&profiles).arg("-o").arg(&pd).output().unwrap();
    ensure(merged.status.success(), || format!("merge: {}", String::from_utf8_lossy(&merged.stderr)))?;
    let o = Command::new(&cov).args(["export", "-format=text", &format!("-instr-profile={}", pd.display()), &exe]).output().unwrap();
    let suite: Value = serde_json::from_slice(&o.stdout).map_err(|e| format!("export: {e}"))?;
    ensure(o.status.success() && suite["data"][0]["totals"]["lines"]["covered"].as_u64().is_some_and(|c| c > 0), || "an A-only suite export".into())?;
    std::fs::write(&ex, o.stdout).unwrap();
    redigest(run, &mut v["coverage"]["profdata"]);
    redigest(run, &mut v["coverage"]["export"]);
    Ok(())
}

fn strip_sizes(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.remove("size");
            m.values_mut().for_each(strip_sizes);
        }
        Value::Array(a) => a.iter_mut().for_each(strip_sizes),
        _ => {}
    }
}

/// T04.03 printing and the external pin (RED, F2; variant "External pin").
#[test]
fn t04_03_the_approved_digest_is_printed_and_required_at_ingest() {
    let Some(f) = fx("t04-03-pin", |_| {}) else { return };
    let mut s = Score::new("T04.03 external pin");
    s.row("init prints the same digest on collect and ingest", || {
        let pl = plan(&f, "../printed", "use");
        let ingest = pl.ingest.clone().ok_or_else(|| "no ingest command".to_string())?;
        ensure(ingest.windows(2).any(|w| w[0] == "--operation" && w[1] == pl.operation), || format!("{ingest:?}"))
    });
    s.row("a matching digest is accepted", || {
        ensure(ingest_takes_operation(), || "ingest takes no --operation".into())?;
        planned_run(&f, "match").map(|_| ())
    });
    s.row("a planned run ingested without its digest: exit 3, evidence unchanged", || {
        let r = planned_run(&f, "missing")?;
        r.refused_with(&f, &[], &["operation"])
    });
    s.row("a wrong digest: exit 3, evidence unchanged", || {
        let r = planned_run(&f, "wrong")?;
        r.refused_with(&f, &["--operation".into(), format!("sha256:{}", "1".repeat(64))], &["operation"])
    });
    s.row("a digest given for a run with no operation: exit 3", || {
        let (code, out) = f.collect("out-pinned", &[]);
        ensure(code == 0, || out)?;
        let (code, out) = f.ingest("out-pinned", "pinned.json", &["--operation", &format!("sha256:{}", "2".repeat(64))]);
        ensure(code == 3 && !f.p.join("pinned.json").exists(), || format!("exit {code}: {out}"))
    });
    s.row("the manual route: accepted, labelled", || {
        let (code, out) = f.collect("out-manual", &[]);
        ensure(code == 0, || out)?;
        let (code, out) = f.ingest("out-manual", "manual.json", &[]);
        ensure(code == 0 && out.contains("selection not independently approved"), || out)
    });
    s.finish();
}

/// T04.03 completeness (RED, F2; variant "Completeness"). The shortening
/// runs on d5014e9 too, with its existing ingest interface: its decision
/// there is the red witness.
#[test]
fn t04_03_a_shortened_planned_run_is_refused_against_the_approved_selection() {
    let Some(f) = fx("t04-03", |_| {}) else { return };
    let mut s = Score::new("T04.03 completeness");
    s.row("approved A+B, B removed and everything re-closed: exit 3 naming B, evidence unchanged", || {
        let r = planned_run(&f, "short")?;
        let mut v = json(&r.record(&f));
        shorten(&r.root(&f), &mut v)?;
        write_json(&r.record(&f), &v);
        reclose(&r.record(&f));
        r.refused(&f, &[B])
    });
    s.row("the canonical payload edited to A alone and the run shortened, the external digest the original: exit 3", || {
        let r = planned_run(&f, "payload")?;
        let mut v = json(&r.record(&f));
        ensure(v["approved_operation"].is_object(), || "the record keeps no canonical operation (F2)".into())?;
        shorten(&r.root(&f), &mut v)?;
        let op = &mut v["approved_operation"];
        op["tests"] = json!([A]);
        if let Some(c) = op["commands"].as_array_mut() {
            c.retain(|c| c["test"] == A);
        }
        write_json(&r.record(&f), &v);
        reclose(&r.record(&f));
        // B is now nowhere in the run: the payload no longer hashing to the
        // approved digest is what a correct refusal can name
        r.refused(&f, &["operation"])
    });
    s.row("an old planned record (no canonical payload, no sizes): refused, collect again", || {
        let r = planned_run(&f, "old")?;
        r.edit_record(&f, |_, v| {
            v.as_object_mut().unwrap().remove("approved_operation");
            strip_sizes(v);
        });
        reclose(&r.record(&f));
        r.refused(&f, &["collect again"])
    });
    s.row("control: an approved A-only run (a build registering A alone) passes", || {
        let g = fx("t04-03-only-a", |p| edit(p, "CMakeLists.txt", B_TEST, "")).unwrap();
        planned_run(&g, "only-a").map(|_| ())
    });
    s.row("control: a manual subset, B registered and unselected, is not missing B", || {
        let (code, out) = f.collect("out-subset", &["--test", A]);
        ensure(code == 0, || out)?;
        let (code, out) = f.ingest("out-subset", "subset.json", &[]);
        ensure(code == 0 && !out.contains(B), || out)
    });
    s.finish();
}

/// A2, T04.03 (from the review of 55551bc): the inventory has the right
/// names and count, but the command or working directory no longer matches
/// what init approved.
#[test]
fn t04_03_execution_identity_must_match_the_approved_operation() {
    let Some(f) = fx("t04-03-identity", |_| {}) else { return };
    let mut s = Score::new("T04.03 member identity");
    for (key, reason) in [("argument", "argument|command"), ("cwd", "working directory|cwd|folder")] {
        s.row(key, || {
            let r = planned_run(&f, &format!("identity-{key}"))?;
            let mut v = json(&r.record(&f));
            let i = &mut v["inventory"][0];
            ensure(i["test"] == A && i["command"][1] == "nominal", || format!("fixture: {i}"))?;
            let orig = i.clone();
            if key == "argument" {
                i["command"][1] = json!("fault");
            } else {
                i["cwd"] = json!(f.p.canonicalize().unwrap().display().to_string());
            }
            ensure(*i != orig, || "fixture did not change the inventory".into())?;
            write_json(&r.record(&f), &v);
            r.refused(&f, &["closure"])?;
            reclose(&r.record(&f));
            r.refused(&f, &[A, reason])
        });
    }
    s.finish();
}

/// Two regenerations of the run's suite export from its own raw profiles,
/// with its recorded tools: byte for byte equal to each other (the
/// equality rule's precondition on this host).
fn regenerates_deterministically(f: &Fx, run: &Path, v: &Value) -> R {
    let tools = &v["tools"];
    let profiles: Vec<String> = v["executions"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|x| x["profiles"].as_array().unwrap().iter().map(|p| run.join(p["path"].as_str().unwrap()).display().to_string()))
        .collect();
    let mut outs = Vec::new();
    for k in 0..2 {
        let pd = f.root().join(format!("regen-{k}.profdata"));
        let m = Command::new(tools["llvm_profdata"].as_str().unwrap()).arg("merge").arg("-sparse").args(&profiles).arg("-o").arg(&pd).output().unwrap();
        ensure(m.status.success(), || "merge".into())?;
        let o = Command::new(tools["llvm_cov"].as_str().unwrap())
            .args(["export", "-format=text", &format!("-instr-profile={}", pd.display()), v["build"]["executable"].as_str().unwrap()])
            .output()
            .unwrap();
        ensure(o.status.success(), || "export".into())?;
        outs.push(o.stdout);
    }
    ensure(outs[0] == outs[1], || "two regenerations differ on this host".into())
}

/// LLVM tool wrappers in a folder of the fixture's own, so that a tool can
/// be changed at its recorded path.
fn tool_dir(f: &Fx) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let d = f.root().join("llvm-tools");
    std::fs::create_dir_all(&d).unwrap();
    // every tool the governing directory supplies (Module 08 R5, H5):
    // ingest reads the run's objects with its llvm-objdump, and on macOS
    // its dsymutil and llvm-dwarfdump make and read the debug information
    let mut tools = vec!["llvm-profdata", "llvm-cov", "llvm-objdump"];
    if cfg!(target_os = "macos") {
        tools.extend(["dsymutil", "llvm-dwarfdump"]);
    }
    for t in tools {
        let p = d.join(t);
        std::fs::write(&p, format!("#!/bin/sh\nexec '{}' \"$@\"\n", f.llvm.join(t).display())).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    d
}

/// Move a file of the run to `to` (relative), the entry following it.
fn move_entry(run: &Path, entry: &mut Value, to: &str) {
    let from = entry["path"].as_str().unwrap().to_string();
    std::fs::create_dir_all(run.join(to).parent().unwrap()).unwrap();
    std::fs::rename(run.join(&from), run.join(to)).unwrap();
    entry["path"] = to.into();
}

/// The bare name of an execution's file in `role`.
fn file_name(v: &Value, k: usize, role: &str) -> String {
    let e = if role == "profiles" { &v["executions"][k]["profiles"][0] } else { &v["executions"][k][role] };
    e["path"].as_str().unwrap().rsplit('/').next().unwrap().to_string()
}

/// The suite export replaced: by e1's export, by itself plus a byte, or by
/// a legitimate LLVM export of the suite merged twice.
fn suite_edit(how: &'static str) -> Edit {
    Box::new(move |run: &Path, v: &mut Value| {
        let dst = run.join(v["coverage"]["export"]["path"].as_str().unwrap());
        let p0 = std::fs::read(&dst).unwrap();
        let bytes = match how {
            "e1" => std::fs::read(run.join(v["executions"][0]["export"]["path"].as_str().unwrap())).unwrap(),
            "whitespace" => [p0.clone(), vec![b' ']].concat(),
            _ => {
                let pd = run.join(v["coverage"]["profdata"]["path"].as_str().unwrap());
                let tmp = run.parent().unwrap().join("double.profdata");
                sh(run, v["tools"]["llvm_profdata"].as_str().unwrap(), &["merge", "-sparse", pd.to_str().unwrap(), pd.to_str().unwrap(), "-o", tmp.to_str().unwrap()]);
                let o = Command::new(v["tools"]["llvm_cov"].as_str().unwrap())
                    .args(["export", "-format=text", &format!("-instr-profile={}", tmp.display()), v["build"]["executable"].as_str().unwrap()])
                    .output()
                    .unwrap();
                assert!(o.status.success());
                o.stdout
            }
        };
        assert_ne!(bytes, p0);
        std::fs::write(&dst, &bytes).unwrap();
        redigest(run, &mut v["coverage"]["export"]);
    })
}

/// T04.08 (RED, F3; variants "After publication", "Regeneration",
/// "Tools"). Every variant on a fresh planned run whose unchanged ingest
/// passed; each edit alone.
#[test]
fn t04_08_measurement_ownership_is_proved_from_the_raw_profiles() {
    let Some(f) = fx("t04-08", |_| {}) else { return };
    let mut s = Score::new("T04.08");
    let mut reclosed: Vec<(String, Edit, Vec<&str>)> = Vec::new();
    // (i) each role of e1 filed under e2
    for role in ["profiles", "junit", "log", "profdata", "export"] {
        reclosed.push((
            format!("(i) e1's {role} filed under e2"),
            Box::new(move |run: &Path, v: &mut Value| {
                let name = file_name(v, 0, role);
                let e = if role == "profiles" { &mut v["executions"][0]["profiles"][0] } else { &mut v["executions"][0][role] };
                move_entry(run, e, &format!("executions/e2/moved-{name}"));
            }),
            vec!["executions/e2/moved-"],
        ));
    }
    reclosed.push((
        "(i) e1's log under e10".into(),
        Box::new(|run: &Path, v: &mut Value| move_entry(run, &mut v["executions"][0]["log"], "executions/e10/ctest.log")),
        vec!["executions/e10/ctest.log"],
    ));
    // (ii)
    reclosed.push((
        "(ii) one profile listed twice".into(),
        Box::new(|_: &Path, v: &mut Value| {
            let p = v["executions"][0]["profiles"][0].clone();
            v["executions"][0]["profiles"].as_array_mut().unwrap().push(p);
        }),
        vec!["twice"],
    ));
    reclosed.push(("(ii) one file in two roles".into(), Box::new(|_: &Path, v: &mut Value| v["executions"][0]["log"] = v["executions"][0]["junit"].clone()), vec!["twice"]));
    // (iii) an alias, the measurement untouched
    reclosed.push((
        "(iii) a hard-linked alias: e1's log is e2's log by inode".into(),
        Box::new(|run: &Path, v: &mut Value| {
            let (l1, l2) = (run.join(v["executions"][0]["log"]["path"].as_str().unwrap()), run.join(v["executions"][1]["log"]["path"].as_str().unwrap()));
            std::fs::remove_file(&l1).unwrap();
            std::fs::hard_link(&l2, &l1).unwrap();
            redigest(run, &mut v["executions"][0]["log"]);
        }),
        vec!["executions/e1/", "link|alias|same file|inode"],
    ));
    reclosed.push((
        "(iii) a symlink: e1's log a link to e2's log".into(),
        Box::new(|run: &Path, v: &mut Value| {
            let (l1, l2) = (run.join(v["executions"][0]["log"]["path"].as_str().unwrap()), run.join(v["executions"][1]["log"]["path"].as_str().unwrap()));
            std::fs::remove_file(&l1).unwrap();
            std::os::unix::fs::symlink(&l2, &l1).unwrap();
            redigest(run, &mut v["executions"][0]["log"]);
        }),
        vec!["executions/e1/", "link|regular"],
    ));
    // (iv)
    reclosed.push((
        "(iv) e2's export retained with no raw profile".into(),
        Box::new(|run: &Path, v: &mut Value| {
            for p in v["executions"][1]["profiles"].as_array().unwrap().clone() {
                std::fs::remove_file(run.join(p["path"].as_str().unwrap())).unwrap();
            }
            v["executions"][1]["profiles"] = json!([]);
        }),
        vec!["e2's|e2 (", "profile"],
    ));
    // (v) regeneration
    reclosed.push((
        "(v) the two exports exchanged under their own paths".into(),
        Box::new(|run: &Path, v: &mut Value| {
            let (a, b) = (run.join(v["executions"][0]["export"]["path"].as_str().unwrap()), run.join(v["executions"][1]["export"]["path"].as_str().unwrap()));
            let (xa, xb) = (std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap());
            std::fs::write(&a, xb).unwrap();
            std::fs::write(&b, xa).unwrap();
            redigest(run, &mut v["executions"][0]["export"]);
            redigest(run, &mut v["executions"][1]["export"]);
        }),
        vec!["export", "differ|regenerat|match|not attributed"],
    ));
    reclosed.push(("(v) the suite export replaced by e1's export".into(), suite_edit("e1"), vec!["export", "differ|regenerat|match|not attributed"]));
    reclosed.push(("(v) the suite export with one byte of whitespace added".into(), suite_edit("whitespace"), vec!["export", "differ|regenerat|match|not attributed"]));
    reclosed.push((
        "(v) the suite export a legitimate LLVM export of the suite merged twice (doubled counts)".into(),
        suite_edit("double"),
        vec!["export", "differ|regenerat|match|not attributed"],
    ));
    // tools
    reclosed.push((
        "tools: llvm-cov missing at its recorded path".into(),
        Box::new(|_: &Path, v: &mut Value| v["tools"]["llvm_cov"] = "/nonexistent/llvm-cov".into()),
        vec!["llvm-cov"],
    ));
    reclosed.push((
        "tools: llvm-profdata recorded as an incompatible program".into(),
        Box::new(|_: &Path, v: &mut Value| v["tools"]["llvm_profdata"] = "/bin/echo".into()),
        vec!["llvm-profdata"],
    ));

    s.row("precondition: two regenerations of the suite are byte for byte equal on this host", || {
        let r = planned_run(&f, "regen")?;
        regenerates_deterministically(&f, &r.root(&f), &json(&r.record(&f)))
    });
    for (k, (case, change, why)) in reclosed.iter().enumerate() {
        s.row(case, || {
            let r = planned_run(&f, &format!("r{k}"))?;
            r.edit_record(&f, |run, v| change(run, v));
            reclose(&r.record(&f));
            r.refused(&f, why)
        });
    }
    // after publication: stale, each its own run
    type Stale = fn(&Path, &Value);
    let stale: [(&str, Stale); 3] = [
        ("after publication: a profile added", |run, v| {
            let rel = v["executions"][0]["profiles"][0]["path"].as_str().unwrap();
            std::fs::copy(run.join(rel), run.join("executions/e1/late.profraw")).unwrap();
        }),
        ("after publication: a profile deleted", |run, v| std::fs::remove_file(run.join(v["executions"][0]["profiles"][0]["path"].as_str().unwrap())).unwrap()),
        ("after publication: a profile rewritten", |run, v| {
            let p = run.join(v["executions"][0]["profiles"][0]["path"].as_str().unwrap());
            let mut b = std::fs::read(&p).unwrap();
            let n = b.len();
            b[n - 1] ^= 1;
            std::fs::write(&p, b).unwrap();
        }),
    ];
    for (k, (case, change)) in stale.into_iter().enumerate() {
        s.row(case, || {
            let r = planned_run(&f, &format!("p{k}"))?;
            change(&r.root(&f), &json(&r.record(&f)));
            r.refused(&f, &["executions/e1/"])
        });
    }
    s.row("tools: llvm-cov changed in place at its recorded path", || {
        let g = fx("t04-08-tool", |_| {}).unwrap();
        let tools = tool_dir(&g);
        let t = tools.display().to_string();
        let (code, out) = g.run(&["collect", "--build", "build", "--out", "out", "--config", "butterfly.toml", "--llvm-bin", &t]);
        ensure(code == 0, || out)?;
        let (code, out) = g.ingest("out", "ev.json", &[]);
        ensure(code == 0, || out)?;
        let before = std::fs::read(g.p.join("ev.json")).unwrap();
        let cov = tools.join("llvm-cov");
        let text = std::fs::read_to_string(&cov).unwrap();
        std::fs::write(&cov, text.replace("#!/bin/sh\n", "#!/bin/sh\n# changed\n")).unwrap();
        let (code, out) = g.ingest("out", "ev.json", &[]);
        ensure(code == 3 && out.contains("llvm-cov") && std::fs::read(g.p.join("ev.json")).unwrap() == before, || format!("exit {code}: {out}"))
    });
    s.row("e2's empty profile filed under e1 (an empty-profile fixture)", || {
        let g = fx("t04-08-empty", forking).unwrap();
        let r = planned_run(&g, "empty")?;
        let v = json(&r.record(&g));
        ensure(v["executions"][1]["empty_profiles"].as_array().is_some_and(|a| !a.is_empty()), || "e2 left no empty profile".into())?;
        r.edit_record(&g, |run, v| {
            let name = v["executions"][1]["empty_profiles"][0]["path"].as_str().unwrap().rsplit('/').next().unwrap().to_string();
            move_entry(run, &mut v["executions"][1]["empty_profiles"][0], &format!("executions/e1/moved-{name}"));
        });
        reclose(&r.record(&g));
        r.refused(&g, &["executions/e1/moved-"])
    });
    s.row("control: two executions with equal raw profile bytes pass", || {
        let g = fx("t04-08-equal", |p| edit(p, "CMakeLists.txt", B_TEST, &format!("add_test(NAME {B} COMMAND sensor nominal)"))).unwrap();
        let r = planned_run(&g, "equal")?;
        let run = r.root(&g);
        let mut v = json(&r.record(&g));
        // e2's raw profile made a copy of e1's bytes, as one deterministic
        // program run twice could write, and e2's products made from it
        let p1 = run.join(v["executions"][0]["profiles"][0]["path"].as_str().unwrap());
        let p2 = run.join(v["executions"][1]["profiles"][0]["path"].as_str().unwrap());
        std::fs::write(&p2, std::fs::read(&p1).unwrap()).unwrap();
        for role in ["profdata", "export"] {
            let a = run.join(v["executions"][0][role]["path"].as_str().unwrap());
            let b = run.join(v["executions"][1][role]["path"].as_str().unwrap());
            std::fs::write(&b, std::fs::read(&a).unwrap()).unwrap();
        }
        redigest(&run, &mut v["executions"][1]["profiles"][0]);
        redigest(&run, &mut v["executions"][1]["profdata"]);
        redigest(&run, &mut v["executions"][1]["export"]);
        // and the suite from the two equal profiles
        let pd = run.join(v["coverage"]["profdata"]["path"].as_str().unwrap());
        sh(&run, v["tools"]["llvm_profdata"].as_str().unwrap(), &["merge", "-sparse", p1.to_str().unwrap(), p2.to_str().unwrap(), "-o", pd.to_str().unwrap()]);
        let o = Command::new(v["tools"]["llvm_cov"].as_str().unwrap())
            .args(["export", "-format=text", &format!("-instr-profile={}", pd.display()), v["build"]["executable"].as_str().unwrap()])
            .output()
            .unwrap();
        std::fs::write(run.join(v["coverage"]["export"]["path"].as_str().unwrap()), o.stdout).unwrap();
        redigest(&run, &mut v["coverage"]["profdata"]);
        redigest(&run, &mut v["coverage"]["export"]);
        ensure(std::fs::read(&p1).unwrap() == std::fs::read(&p2).unwrap(), || "equal raw bytes".into())?;
        write_json(&r.record(&g), &v);
        reclose(&r.record(&g));
        std::fs::write(g.p.join(&r.ev), &r.before).unwrap();
        let (code, out) = g.ingest(&r.dir, &r.ev, &args(&pin(&r.op)));
        ensure(code == 0, || format!("equal bytes in two executions are allowed: {out}"))
    });
    s.finish();
}

/// The fault test starts a child process -- the program again, so that it
/// writes a profile of its own -- and then ends by exec, leaving its own
/// profile empty.
fn forking(p: &Path) {
    edit(p, "driver.c", "#include <string.h>", "#include <string.h>\n#include <unistd.h>\n#include <sys/wait.h>");
    let fault = "if (strcmp(argv[1], \"reach\") == 0) return process_reading(-1) == 0 ? 0 : 1;\n    \
                 if (strcmp(argv[1], \"fault\") == 0) { pid_t c = fork(); if (c == 0) { execl(argv[0], argv[0], \"reach\", (char *)0); _exit(9); } \
                 int s; waitpid(c, &s, 0); execlp(\"true\", \"true\", (char *)0); return 1; }";
    edit(p, "driver.c", FAULT, fault);
}

// ------------------------------------------------------------ B · order, aggregate

/// T07 (NEW; variant "Order"). A listing-only reorder: a fresh map, each
/// test's own reach. A closed run reordered against its map: refused. With
/// the destination and the wrapper held fixed, a changed registration
/// requires a re-plan, launching nothing.
#[test]
fn t07_a_listing_reorder_rebuilds_the_map_and_changed_registrations_need_a_replan() {
    let Some(f) = fx("t07", |_| {}) else { return };
    let mut s = Score::new("T07");
    let reverse = "exec python3 -c 'import json,subprocess,sys; o=subprocess.run(sys.argv[1:],capture_output=True); d=json.loads(o.stdout); d[\"tests\"].reverse(); print(json.dumps(d))' \"$REAL\" \"$@\"";
    let log = f.wrap(None);
    let tools = f.root().join("wrapped-tools");
    let ctest = std::fs::read_to_string(tools.join("ctest")).unwrap();
    std::fs::write(tools.join("ctest"), ctest.replace("echo \"LIST $*\" >> \"$log\"; exec \"$REAL\" \"$@\";;", &format!("echo \"LIST $*\" >> \"$log\"; {reverse};;"))).unwrap();
    s.row("listing B,A: a fresh map e1=B, e2=A, each test's own reach", || {
        let pl = plan(&f, "../run", "skip");
        let (code, out) = f.run(&args(&pl.collect));
        ensure(code == 0 && calls(&log).0 > 0, || out)?;
        let marks = f.take_marks();
        ensure(marks == ["fault", "nominal"], || format!("{marks:?}"))?;
        let record = json(&f.p.join("../run/run-record.json"));
        let order: Vec<(&str, &str)> = record["executions"].as_array().unwrap().iter().map(|x| (x["id"].as_str().unwrap(), x["test"].as_str().unwrap())).collect();
        ensure(order == [("e1", B), ("e2", A)], || format!("{order:?}"))?;
        let (code, out) = f.ingest("../run", "ev.json", &args(&pin(&pl.operation)));
        ensure(code == 0, || out)?;
        let ev = json(&f.p.join("ev.json"));
        owns(&ev, A, false)?;
        owns(&ev, B, true)
    });
    s.row("a closed run reordered against its own map: refused", || {
        let pl = plan(&f, "../run-r", "skip");
        let (code, out) = f.run(&args(&pl.collect));
        ensure(code == 0, || out)?;
        f.take_marks();
        let rec = f.p.join("../run-r/run-record.json");
        let mut v = json(&rec);
        v["executions"].as_array_mut().unwrap().swap(0, 1);
        write_json(&rec, &v);
        reclose(&rec);
        let (code, out) = f.ingest("../run-r", "ev-r.json", &args(&pin(&pl.operation)));
        ensure(code == 3, || out)
    });
    s.row("a changed registration, destination and wrapper fixed: re-plan required, nothing launched", || {
        let pl = plan(&f, "../run3", "skip");
        let ctf = f.p.join("build/CTestTestfile.cmake");
        let kept = std::fs::read_to_string(&ctf).unwrap();
        std::fs::write(&ctf, format!("{kept}\nadd_test([=[also_nominal]=] \"{}\" \"nominal\")\n", f.p.join("build/sensor").display())).unwrap();
        let _ = std::fs::remove_file(&log);
        let (code, out) = f.run(&args(&pl.collect));
        std::fs::write(&ctf, &kept).unwrap();
        let marks = f.take_marks();
        ensure(code != 0 && says(&out, "butterfly init") && calls(&log).1 == 0 && marks.is_empty() && !f.p.join("../run3").exists(), || {
            format!("exit {code}, {:?}, {marks:?}: {out}", calls(&log))
        })?;
        ensure(f.p.join("../run/run-record.json").is_file(), || "the earlier run is kept".into())
    });
    s.finish();
}

/// T08 (NEW, own control): CTest's own suite JUnit with a valid bound
/// manifest, and aggregate coverage only: the two bound outcomes credited,
/// the aggregate markers measured, no individual reach, no inferred miss.
/// Negative control: the same report without its manifest is unbound.
#[test]
fn t08_a_bound_suite_with_aggregate_coverage_gives_no_individual_reach() {
    let Some(f) = fx("t08", |p| {
        let procedures = std::fs::read_to_string(p.join("procedures.yaml")).unwrap();
        // a JUnit test's identity is classname::name, CTest writing both
        let procedures = procedures
            .replace("adapter: generic", "adapter: junit")
            .replace(&format!("id: {A} }}"), &format!("id: \"{A}::{A}\" }}"))
            .replace(&format!("id: {B} }}"), &format!("id: \"{B}::{B}\" }}"));
        std::fs::write(p.join("procedures.yaml"), procedures).unwrap();
        edit(p, "butterfly.toml", "generic = [\"out/results.jsonl\"]", "junit = [{ report = \"plain/junit.xml\", manifest = \"plain/run.json\" }]");
    }) else {
        return;
    };
    let mut s = Score::new("T08");
    // the suite run as CTest runs it, profiles to one folder
    let ctest = std::fs::read_to_string(f.p.join("build/CMakeCache.txt")).unwrap().lines().find_map(|l| l.strip_prefix("CMAKE_CTEST_COMMAND:INTERNAL=")).unwrap().to_string();
    std::fs::create_dir_all(f.p.join("plain")).unwrap();
    std::fs::create_dir_all(f.p.join("prof")).unwrap();
    let o = Command::new(&ctest)
        .current_dir(f.p.join("build"))
        .args(["--output-junit", f.p.join("plain/junit.xml").to_str().unwrap()])
        .env("LLVM_PROFILE_FILE", f.p.join("prof/%p.profraw"))
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
    let profiles: Vec<PathBuf> = std::fs::read_dir(f.p.join("prof")).unwrap().map(|e| e.unwrap().path()).collect();
    std::fs::create_dir_all(f.p.join("agg")).unwrap();
    let pd = f.p.join("agg/suite.profdata");
    let m = Command::new(f.llvm.join("llvm-profdata")).arg("merge").arg("-sparse").args(&profiles).arg("-o").arg(&pd).output().unwrap();
    assert!(m.status.success());
    let x = Command::new(f.llvm.join("llvm-cov")).args(["export", "-format=text", &format!("-instr-profile={}", pd.display()), "build/sensor"]).current_dir(&f.p).output().unwrap();
    std::fs::write(f.p.join("agg/coverage.json"), x.stdout).unwrap();
    if cfg!(target_os = "macos") {
        sh(&f.p, "dsymutil", &["build/sensor"]);
    }
    let (code, out) = f.run(&["ingest", "--coverage", "agg/coverage.json", "--object", "build/sensor", "-o", "agg.json"]);
    assert_eq!(code, 0, "{out}");
    let ev = json(&f.p.join("agg.json"));

    s.row("negative control: the report without its manifest is unbound, nothing credited", || {
        let rep = trace(&f, "agg.json")?;
        let r = &rep["runs"][0];
        ensure(r["unbound"].is_string(), || format!("{r}"))?;
        ensure(rep["executions"].as_array().into_iter().flatten().all(|x| x["credit"] != "credited"), || format!("{}", rep["executions"]))
    });
    // the manifest: this report, this executable, this revision, the
    // records' versions now
    let Ok(unbound) = trace(&f, "agg.json") else { panic!("trace check gave no report without the manifest") };
    let mut manifest = digests(&f);
    manifest["schema"] = json!("butterfly-run/1");
    manifest["run_id"] = json!("ci-1");
    manifest["junit_sha256"] = unbound["runs"][0]["sha256"].clone();
    manifest["executable_sha256"] = json!(sha_hex(&std::fs::read(f.p.join("build/sensor")).unwrap()));
    manifest["revision"] = json!(head(&f.p));
    manifest["attempts"] = json!("all");
    std::fs::write(f.p.join("plain/run.json"), manifest.to_string()).unwrap();
    s.row("bound: both outcomes credited from run ci-1", || {
        let rep = trace(&f, "agg.json")?;
        let r = &rep["runs"][0];
        ensure(r.get("unbound").is_none_or(Value::is_null), || format!("{r}"))?;
        for t in [format!("{A}::{A}"), format!("{B}::{B}")] {
            let x = traced(&rep, "ci-1", &t).ok_or_else(|| format!("{t}: {}", rep["executions"]))?;
            ensure(x["ended"] == "pass" && x["credit"] == "credited", || format!("{x}"))?;
        }
        Ok(())
    });
    s.row("the aggregate measures both markers", || {
        ensure(count(&ev, "src/controller.c", SAFE_LINE).is_some_and(|c| c > 0) && count(&ev, "src/controller.c", ACTIVE_LINE).is_some_and(|c| c > 0), || {
            "both markers counted".into()
        })
    });
    s.row("no individual reach", || ensure(reach(&ev, A).is_none() && reach(&ev, B).is_none(), || format!("{}", ev["tests"])));
    s.row("no inferred miss, in the trace or the claims", || {
        let (_, text) = f.run(&["trace", "check", "--evidence", "agg.json"]);
        ensure(!text.contains("test-does-not-reach"), || text.clone())?;
        let (c, said) = f.run(&["requirements", "claims/after.yaml", "-o", "req.json"]);
        ensure(c == 0, || said)?;
        let (_, claims) = f.run(&["claims", "agg.json", "--requirements", "req.json"]);
        ensure(!claims.contains("test-does-not-reach") && claims.contains("no-per-test-data"), || claims)
    });
    s.finish();
}

// ------------------------------------------------------------ C · T06

/// A file of three markers, each function on a line of its own.
const MARKERS: &str = "int mark_a(void) { return 1; }\nint mark_b(void) { return 2; }\nint mark_peer(void) { return 3; }\n";
const MARK_A: u32 = 1;
const MARK_B: u32 = 2;
const MARK_PEER: u32 = 3;

/// T06 fixture: the nominal test reaches marker A and starts a second
/// measured process (the program again) that reaches marker B, and waits
/// for it; the fault test, the peer, reaches only the peer marker.
fn two_writers(p: &Path) {
    std::fs::write(p.join("src/markers.c"), MARKERS).unwrap();
    edit(p, "CMakeLists.txt", "add_executable(sensor driver.c src/controller.c)", "add_executable(sensor driver.c src/controller.c src/markers.c)");
    edit(p, "driver.c", "#include <string.h>", "#include <string.h>\n#include <unistd.h>\n#include <sys/wait.h>\nint mark_a(void); int mark_b(void); int mark_peer(void);");
    edit(
        p,
        "driver.c",
        NOMINAL,
        "if (strcmp(argv[1], \"child\") == 0) return mark_b() == 2 ? 0 : 1;\n    \
         if (strcmp(argv[1], \"nominal\") == 0) { mark_a(); pid_t c = fork(); if (c == 0) { execl(argv[0], argv[0], \"child\", (char *)0); _exit(9); } \
         int s; waitpid(c, &s, 0); return process_reading(42) == 1 && WIFEXITED(s) && WEXITSTATUS(s) == 0 ? 0 : 1; }",
    );
    edit(p, "driver.c", FAULT, "if (strcmp(argv[1], \"fault\") == 0) { mark_peer(); return process_reading(-1) == 0 ? 0 : 1; }");
}

/// T06 two writers (NEW; variant "Two writers"), sizes apart (RED, F3).
#[test]
fn t06_two_writers_in_one_test() {
    let Some(f) = fx("t06", two_writers) else { return };
    let mut s = Score::new("T06 two writers");
    let (code, out) = f.collect("out", &[]);
    assert_eq!(code, 0, "{out}");
    let record = json(&f.p.join("out/run-record.json"));
    let x = execution(&record, A).clone();
    s.row("two verified profiles at distinct paths in e1's folder", || {
        let ps = x["profiles"].as_array().unwrap();
        let paths: BTreeSet<&str> = ps.iter().map(|e| e["path"].as_str().unwrap()).collect();
        ensure(ps.len() == 2 && paths.len() == 2 && paths.iter().all(|p| p.starts_with("executions/e1/")), || format!("{x}"))?;
        for e in ps {
            let b = std::fs::read(f.p.join("out").join(e["path"].as_str().unwrap())).unwrap();
            ensure(e["sha256"].as_str() == Some(sha_hex(&b).as_str()), || format!("{e}"))?;
        }
        Ok(())
    });
    s.row("each with its size (RED, F3)", || {
        for e in x["profiles"].as_array().unwrap() {
            let len = std::fs::metadata(f.p.join("out").join(e["path"].as_str().unwrap())).unwrap().len();
            ensure(e["size"].as_u64() == Some(len), || format!("{e}"))?;
        }
        Ok(())
    });
    let (code, out) = f.ingest("out", "ev.json", &[]);
    assert_eq!(code, 0, "{out}");
    let ev = json(&f.p.join("ev.json"));
    s.row("the test's reach holds both writers' markers and not the peer's", || {
        let r = reach_in(&ev, A, "src/markers.c").ok_or("no reach")?;
        ensure(r.contains(&MARK_A) && r.contains(&MARK_B) && !r.contains(&MARK_PEER), || format!("{r:?}"))
    });
    s.row("the peer's reach holds its own marker and neither writer's", || {
        let r = reach_in(&ev, B, "src/markers.c").ok_or("no reach")?;
        ensure(r.contains(&MARK_PEER) && !r.contains(&MARK_A) && !r.contains(&MARK_B), || format!("{r:?}"))
    });
    s.finish();
}

/// The before document names A for both requirements. With measurement,
/// A misses the fault line. Without it, neither claim can be decided.
fn no_definite_miss(f: &Fx, ev: &str, test: &str) -> R {
    let (code, out) = f.run(&["requirements", "claims/before.yaml", "-o", "late-claims.json"]);
    ensure(code == 0, || out)?;
    let (code, stdout, stderr) = bf_split(&f.p, &["claims", ev, "--requirements", "late-claims.json", "--json"]);
    ensure(code == 0, || format!("claims exit {code}: {stderr} {stdout}"))?;
    let rep: Value = serde_json::from_str(&stdout).map_err(|e| format!("claims JSON: {e}"))?;
    ensure(rep["agreed"] == json!([]) && rep["disagreements"] == json!([]), || format!("{rep}"))?;
    let rows = rep["notChecked"].as_array().ok_or("missing notChecked")?;
    ensure(rows.len() == 2, || format!("{rep}"))?;
    for id in ["LLR-SENSOR-01", "LLR-SENSOR-02"] {
        ensure(rows.iter().any(|x| x["requirement"] == id && x["claimed"] == test && x["kind"] == "test-reach-not-measured"), || format!("{rep}"))?;
    }
    Ok(())
}

/// A valid profile of the program's fault path, written now at `to`.
fn fault_profile(f: &Fx, to: &Path) {
    let o = Command::new(f.p.join("build/sensor")).arg("fault").env("LLVM_PROFILE_FILE", to).env("SENSOR_MARKS", "/dev/null").output().unwrap();
    assert!(o.status.success() && to.is_file());
}

/// The one raw profile in a staged execution folder.
fn staged_profile(e1: &Path) -> PathBuf {
    std::fs::read_dir(e1).unwrap().map(|e| e.unwrap().path()).find(|q| q.extension().is_some_and(|x| x == "profraw")).unwrap()
}

/// T06 late writers (RED, F3; variant "Late writers"; pause-only). The
/// late file is a valid profile of the fault path, so a suite that took it
/// in would count the safe-state line once more than the on-time run.
#[test]
fn t06_late_writers_leave_the_execution_incomplete_and_the_aggregate_stable() {
    let mut s = Score::new("T06 late writers");
    let Some(f) = fx("t06-late", |_| {}) else { return };
    // the on-time counts, from an ordinary run
    let (code, out) = f.collect("out-control", &[]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = f.ingest("out-control", "control.json", &[]);
    assert_eq!(code, 0, "{out}");
    let control = json(&f.p.join("control.json"));
    let lines = |ev: &Value| (count(ev, "src/controller.c", SAFE_LINE), count(ev, "src/controller.c", ACTIVE_LINE));
    // A3: only stable on-time profiles count. A late new file leaves A's and
    // B's own profiles; a rewrite of e1's only profile leaves B's alone
    let both = lines(&control);
    let (code, out) = f.collect("out-b-only", &["--test", B]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = f.ingest("out-b-only", "b-only.json", &[]);
    assert_eq!(code, 0, "{out}");
    let b_only = lines(&json(&f.p.join("b-only.json")));
    assert_ne!(both, b_only, "the two stable subsets are told apart on this host");
    f.take_marks();
    for (name, rewrite) in [("a new file", false), ("a same-name rewrite", true)] {
        s.row(&format!("{name} after e1 closed: e1 incomplete, no reach, the peer measured, the aggregate the stable subset only, labelled, no miss inferred"), || {
            let out = format!("out-{}", if rewrite { "rewrite" } else { "new" });
            let (code, said) = paused(&f, "after-e1", &args(&collect_args(&f, &out)), || {
                let e1 = staging(&f.p, &out).unwrap().join("executions/e1");
                let target = if rewrite { staged_profile(&e1) } else { e1.join("999999.profraw") };
                let tmp = f.root().join("late.profraw");
                fault_profile(&f, &tmp);
                std::fs::copy(&tmp, &target).unwrap();
            })?;
            ensure(code == 0, || format!("published: {said}"))?;
            let rr = json(&f.p.join(&out).join("run-record.json"));
            let e1 = execution(&rr, A);
            ensure(e1["incomplete"] == true && e1["export"].is_null(), || format!("{e1}"))?;
            let ev_name = format!("{out}.json");
            let (code, said) = f.ingest(&out, &ev_name, &[]);
            ensure(code == 0, || said.clone())?;
            let ev = json(&f.p.join(&ev_name));
            ensure(reach(&ev, A).is_none(), || "no individual reach for e1".into())?;
            owns(&ev, B, true)?;
            // neither the replaced input nor the late bytes count
            let stable = if rewrite { b_only } else { both };
            let c = lines(&ev);
            ensure(c == stable, || format!("the stable subset's counts {stable:?}, got {c:?}"))?;
            ensure(ev["provenance"]["unmeasuredExecutions"].to_string().contains("e1") || said.contains("incomplete"), || format!("labelled incomplete: {said}"))?;
            no_definite_miss(&f, &ev_name, A)
        });
    }
    s.row("no stable profile left (a one-test run's only profile rewritten): M3, exit 1, nothing published", || {
        let (code, said) = paused(&f, "after-e1", &args(&[collect_args(&f, "out-m3"), vec!["--test".into(), A.into()]].concat()), || {
            let e1 = staging(&f.p, "out-m3").unwrap().join("executions/e1");
            let tmp = f.root().join("late-m3.profraw");
            fault_profile(&f, &tmp);
            std::fs::copy(&tmp, staged_profile(&e1)).unwrap();
        })?;
        ensure(code == 1 && nothing_published(&f.p, "out-m3"), || format!("exit {code}: {said}"))
    });
    s.row("a writer still active when e1 closed, writing before publication: e1 not certified, the peer measured (pause-only)", || {
        // the nominal test leaves a measured child behind, detached from
        // CTest's pipes; it says it is ready, and writes its profile -- the
        // parent's own file, as LLVM names it before the fork -- only when told
        let g = fx("t06-active", |p| {
            edit(p, "driver.c", "#include <string.h>", "#include <string.h>\n#include <unistd.h>\n#include <fcntl.h>");
            edit(
                p,
                "driver.c",
                NOMINAL,
                "if (strcmp(argv[1], \"nominal\") == 0) { const char *m = getenv(\"SENSOR_MARKS\"); pid_t c = fork(); \
                 if (c == 0) { int n = open(\"/dev/null\", O_RDWR); dup2(n, 0); dup2(n, 1); dup2(n, 2); char pf[4096], go[4096]; \
                 snprintf(pf, sizeof pf, \"%s.child\", m ? m : \"/dev/null\"); snprintf(go, sizeof go, \"%s.go\", m ? m : \"/dev/null\"); \
                 FILE *w = fopen(pf, \"w\"); if (w) { fprintf(w, \"%d\", (int)getpid()); fclose(w); } \
                 for (int i = 0; i < 2400 && access(go, F_OK) != 0; i++) usleep(50000); process_reading(-1); exit(0); } \
                 return process_reading(42) == 1 ? 0 : 1; }",
            );
        })
        .unwrap();
        let child = PathBuf::from(format!("{}.child", g.marks.display()));
        let go = PathBuf::from(format!("{}.go", g.marks.display()));
        let alive = |pid: &str| !pid.is_empty() && Command::new("kill").args(["-0", pid]).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
        let mut seen: Result<(), String> = Err("the pause was never reached".into());
        let mut pid = String::new();
        let r = paused(&g, "after-e1", &args(&collect_args(&g, "out")), || {
            seen = (|| {
                // bounded: the ready signal, then the profile's actual change
                let start = Instant::now();
                while !std::fs::read_to_string(&child).is_ok_and(|t| !t.trim().is_empty()) {
                    if start.elapsed() > Duration::from_secs(30) {
                        return Err("no ready signal from the child".to_string());
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                pid = std::fs::read_to_string(&child).unwrap().trim().to_string();
                if !alive(&pid) {
                    return Err("the child was not alive when e1 closed".into());
                }
                let e1 = staging(&g.p, "out").ok_or("no staging folder")?.join("executions/e1");
                let profile = staged_profile(&e1);
                let before = std::fs::read(&profile).unwrap();
                std::fs::write(&go, "").unwrap();
                let start = Instant::now();
                while std::fs::read(&profile).unwrap_or_default() == before || alive(&pid) {
                    if start.elapsed() > Duration::from_secs(60) {
                        return Err("the child's write never changed e1's profile".into());
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                Ok(())
            })();
        });
        // a child left alive by a failed row is stopped; an exited one is
        // never signalled
        if alive(&pid) {
            let _ = Command::new("kill").args(["-9", &pid]).stderr(Stdio::null()).status();
        }
        let (code, said) = r?;
        seen?;
        ensure(code == 0, || said.clone())?;
        let rr = json(&g.p.join("out/run-record.json"));
        let e1 = execution(&rr, A);
        ensure(e1["incomplete"] == true && e1["export"].is_null(), || format!("not certified: {e1}"))?;
        let (code, said) = g.ingest("out", "ev.json", &[]);
        ensure(code == 0, || said)?;
        let ev = json(&g.p.join("ev.json"));
        ensure(reach(&ev, A).is_none(), || "no individual reach for e1".into())?;
        owns(&ev, B, true)?;
        ensure(lines(&ev) == b_only, || format!("after the late append only B is stable: {:?}", lines(&ev)))?;
        ensure(ev["provenance"]["unmeasuredExecutions"].as_array().is_some_and(|xs| xs.iter().any(|x| x["execution"] == "e1" && x["test"] == A)), || {
            format!("{}", ev["provenance"]["unmeasuredExecutions"])
        })?;
        ensure(ev["provenance"]["caveats"].as_array().is_some_and(|xs| xs.iter().any(|x| x.as_str().is_some_and(|c| c.starts_with("INCOMPLETE COVERAGE:")))), || {
            format!("{}", ev["provenance"]["caveats"])
        })?;
        no_definite_miss(&g, "ev.json", A)
    });
    s.finish();
}

// ------------------------------------------------------------ regressions
//
// From the self-review of the implementation (module04-v1-impl/SELF-REVIEW.md):
// plain tests, outside the frozen matrix and its 148 scored rows.

/// P1-1: the approved operation binds the executable by digest. A run of
/// another executable, re-closed under an approved payload whose digest is
/// the external pin, is refused; and no refusal prints the run's digest.
#[test]
fn regression_an_approved_operation_binds_the_executable_digest() {
    let Some(f) = fx("reg-exe", |_| {}) else { return };
    let r1 = planned_run(&f, "p1").unwrap_or_else(|_| panic!("planned run"));
    let (code, out) = f.ingest(&r1.dir, &r1.ev, &[]);
    assert_eq!(code, 3, "{out}");
    assert!(!out.contains(&r1.op), "the expected digest is never read from the run: {out}");
    let approved = json(&r1.record(&f))["approved_operation"].clone();
    edit(&f.p, "driver.c", "#include <string.h>", "#include <string.h>\nint probe_extra(void) { return 7; }");
    git(&f.p, &["commit", "-qam", "rebuild"]);
    sh(&f.p, "cmake", &["--build", "build"]);
    let (code, out) = f.collect("out-other", &[]);
    assert_eq!(code, 0, "{out}");
    let rec = f.p.join("out-other/run-record.json");
    let mut v = json(&rec);
    v["operation"] = json!(r1.op.clone());
    v["approved_operation"] = approved;
    write_json(&rec, &v);
    reclose(&rec);
    let (code, out) = f.ingest("out-other", "other.json", &["--operation", &r1.op]);
    assert_eq!(code, 3, "{out}");
    assert!(out.contains("executable") && out.contains("not the approved one"), "{out}");
    assert!(!f.p.join("other.json").exists());
}

/// P1-2: a registration CTest includes, changed after e1, is seen at close:
/// the run is a diagnostic and binds no execution.
#[test]
fn regression_a_ctest_include_changed_during_the_run_credits_nothing() {
    let Some(f) = fx("reg-include", |p| {
        edit(
            p,
            "CMakeLists.txt",
            TWO_TESTS,
            "file(WRITE ${CMAKE_BINARY_DIR}/extra.cmake \"add_test(accepts_valid_reading ${CMAKE_BINARY_DIR}/sensor nominal)\\nadd_test(rejects_invalid_reading ${CMAKE_BINARY_DIR}/sensor fault)\\n\")\nset_property(DIRECTORY APPEND PROPERTY TEST_INCLUDE_FILES ${CMAKE_BINARY_DIR}/extra.cmake)",
        )
    }) else {
        return;
    };
    let extra = f.p.join("build/extra.cmake");
    let (code, said) = paused(&f, "after-e1", &args(&collect_args(&f, "out-inc")), || {
        let t = std::fs::read_to_string(&extra).unwrap();
        std::fs::write(&extra, t.replace("sensor fault", "sensor nominal")).unwrap();
    })
    .unwrap_or_else(|_| panic!("the after-e1 barrier"));
    if code != 0 {
        assert!(nothing_published(&f.p, "out-inc"), "{said}");
        return;
    }
    let rr = json(&f.p.join("out-inc/run-record.json"));
    let withheld = rr["credit"]["withheld"].to_string();
    assert!(withheld.contains("extra.cmake") || withheld.contains("registers changed"), "{withheld}");
    let (code, out) = f.ingest("out-inc", "inc.json", &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("is diagnostic"), "{out}");
    let ev = json(&f.p.join("inc.json"));
    assert!(reach(&ev, A).is_none() && reach(&ev, B).is_none(), "no execution bound: {}", ev["tests"]);
}

/// P2-1: a profile removed after its execution closed: the run is published,
/// that execution incomplete with the removal recorded, and it verifies.
#[test]
fn regression_a_profile_removed_after_close_is_recorded_and_verifies() {
    let Some(f) = fx("reg-removed", |_| {}) else { return };
    let (code, said) = paused(&f, "after-e1", &args(&collect_args(&f, "out-rm")), || {
        let e1 = staging(&f.p, "out-rm").unwrap().join("executions/e1");
        std::fs::remove_file(staged_profile(&e1)).unwrap();
    })
    .unwrap_or_else(|_| panic!("the after-e1 barrier"));
    assert_eq!(code, 0, "{said}");
    let rr = json(&f.p.join("out-rm/run-record.json"));
    let e1 = execution(&rr, A);
    assert!(e1["incomplete"] == true && e1["export"].is_null() && e1["removed_profiles"].as_array().is_some_and(|r| r.len() == 1), "{e1}");
    let (code, out) = f.ingest("out-rm", "rm.json", &[]);
    assert_eq!(code, 0, "{out}");
    let ev = json(&f.p.join("rm.json"));
    assert!(reach(&ev, A).is_none(), "no reach for e1");
    owns(&ev, B, true).unwrap_or_else(|_| panic!("the peer measured"));
}

#[test]
fn reviewer_dynamic() {
    let f=fx("rev-dynamic",|p|{
        edit(p,"CMakeLists.txt",TWO_TESTS,r#"file(WRITE ${CMAKE_BINARY_DIR}/extra.cmake "if(DEFINED ENV{LLVM_PROFILE_FILE})\nadd_test(accepts_valid_reading ${CMAKE_BINARY_DIR}/sensor fault)\nelse()\nadd_test(accepts_valid_reading ${CMAKE_BINARY_DIR}/sensor nominal)\nendif()\nadd_test(rejects_invalid_reading ${CMAKE_BINARY_DIR}/sensor fault)\n")
set_property(DIRECTORY APPEND PROPERTY TEST_INCLUDE_FILES ${CMAKE_BINARY_DIR}/extra.cmake)"#)
    }).unwrap();

    let (code, out) = f.collect("out", &[]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(f.take_marks(), ["fault", "fault"]);
    reviewer_no_credit(&f, "out", &[]);
}

fn reviewer_no_credit(f: &Fx, dir: &str, extra: &[&str]) {
    let (code, out) = f.ingest(dir, "ev.json", extra);
    assert_eq!(code, 0, "{out}");
    let ev = json(&f.p.join("ev.json"));
    assert!(reach(&ev, A).is_none() && reach(&ev, B).is_none(), "{out}");
    let r = json(&f.p.join(dir).join("run-record.json"));
    assert!(r["credit"]["withheld"].as_array().is_some_and(|w| !w.is_empty()));
    let results = std::fs::read_to_string(f.p.join(dir).join("results.jsonl")).unwrap();
    for line in results.lines().skip(1) {
        let v: Value = serde_json::from_str(line).unwrap();
        assert!(v["build"]["revision"].is_null(), "{v}");
    }
    if dir == "out" {
        let rep = trace(f, "ev.json").unwrap_or_else(|_| panic!("trace"));
        // a diagnostic run is bound to no build: its executions carry no
        // run, so they are found by test, as COL-04's diagnostic check does
        let run = rep["runs"].as_array().and_then(|rs| rs.iter().find(|x| x["id"] == r["run_id"])).unwrap_or_else(|| panic!("run not read: {}", rep["runs"]));
        assert!(run["unbound"].is_string(), "{run}");
        for name in [A, B] {
            let xs: Vec<&Value> = rep["executions"].as_array().into_iter().flatten().filter(|x| x["test"] == name).collect();
            assert!(!xs.is_empty() && xs.iter().all(|x| x["credit"] != "credited"), "{xs:?}");
        }
    }
}

#[cfg(debug_assertions)]
fn reviewer_entry(revision: bool) {
    let f = fx(if revision { "rev-head" } else { "rev-clean" }, |_| {}).unwrap();
    if !revision {
        edit(&f.p, "src/controller.c", "value < 0", "value == -1");
    }
    let (code, out) = paused(&f, "entry", &args(&collect_args(&f, "out")), || {
        if revision {
            git(&f.p, &["commit", "--allow-empty", "-qm", "revision only"]);
        } else {
            git(&f.p, &["checkout", "--", "src/controller.c"]);
        }
    })
    .unwrap_or_else(|_| panic!("entry barrier"));
    assert_eq!(code, 0, "{out}");
    assert_eq!(f.take_marks(), ["nominal", "fault"]);
    reviewer_no_credit(&f, "out", &[]);
}

#[test]
#[cfg(debug_assertions)]
fn reviewer_entry_dirty() {
    reviewer_entry(false)
}
#[test]
#[cfg(debug_assertions)]
fn reviewer_entry_revision() {
    reviewer_entry(true)
}

#[test]
#[cfg(debug_assertions)]
fn reviewer_tool() {
    let f = fx("rev-ctest", |_| {}).unwrap();
    f.wrap(None);
    let w = f.root().join("wrapped-tools/ctest");
    let pl = plan(&f, "../planned", "use");
    let (code, msg) = paused(&f, "after-e1", &args(&pl.collect), || {
        let s = std::fs::read_to_string(&w).unwrap();
        std::fs::write(&w, format!("{s}\n# Example wrapper update\n")).unwrap();
    })
    .unwrap_or_else(|_| panic!("pause"));
    assert_eq!(code, 0, "{msg}");
    let rec = json(&f.p.join("../planned/run-record.json"));
    let tool = rec["approved_operation"]["tools"].as_array().unwrap().iter().find(|x| x["tool"] == "ctest").unwrap();
    assert_ne!(tool["sha256"], sha_hex(&std::fs::read(w).unwrap()));
    assert!(msg.contains("ctest"), "name the changed tool: {msg}");
    reviewer_no_credit(&f, "../planned", &["--operation", &pl.operation]);
}

// Use the real CTest for all calls. A deterministic callback immediately
// before the closing listing simulates a concurrent writer in this window.
fn reviewer_close(tag: &str, action: &str) {
    let f = fx(tag, |_| {}).unwrap();
    let selected: &[&str] = if tag == "rev-replace" { &["--test", B] } else { &[] };
    let (c, o) = f.collect("out-ref", selected);
    assert_eq!(c, 0, "{o}");
    let (c, o) = f.ingest("out-ref", "ref.json", &[]);
    assert_eq!(c, 0, "{o}");
    let control = json(&f.p.join("ref.json"));
    f.take_marks();
    let log = f.wrap(None);
    let w = f.root().join("wrapped-tools/ctest");
    let s = std::fs::read_to_string(&w).unwrap();
    let inject = format!(
        r#"if [ "$(grep -c '^EXEC ' "$log")" = 2 ]; then
for file in "$PWD"/../.out.partial-*/executions/e1/*.profraw; do
[ -f "$file" ] || exit 92
{action} || exit 93
echo "callback done" >>"$log"
done
fi
"#
    );
    std::fs::write(w, s.replace("case \" $* \"", &format!("{inject}case \" $* \""))).unwrap();
    let (code, out) = f.collect("out", &[]);
    assert_eq!(std::fs::read_to_string(log).unwrap().matches("callback done").count(), 1);
    assert_eq!(f.take_marks(), ["nominal", "fault"]);
    if tag == "rev-exe" {
        assert!(code != 0 && nothing_published(&f.p, "out") && out.contains("sensor"), "{out}");
        return;
    }
    assert_eq!(code, 0, "{out}");
    let (code, msg) = f.ingest("out", "ev.json", &[]);
    assert_eq!(code, 0, "{msg}");
    let ev = json(&f.p.join("ev.json"));
    let r = json(&f.p.join("out/run-record.json"));
    let x = execution(&r, A);
    assert!(x["incomplete"] == true && x["export"].is_null() && reach(&ev, A).is_none(), "{x}");
    owns(&ev, B, true).unwrap_or_else(|_| panic!("peer"));
    for line in [ACTIVE_LINE, SAFE_LINE] {
        assert_eq!(count(&ev, "src/controller.c", line), count(&control, "src/controller.c", line));
    }
    no_definite_miss(&f, "ev.json", A).unwrap_or_else(|_| panic!("inferred miss"));
}
#[test]
fn reviewer_close_exe() {
    reviewer_close("rev-exe", r#"echo changed >> "$PWD/sensor""#)
}
#[test]
fn reviewer_close_new() {
    reviewer_close("rev-new", r#"cp "$file" "$(dirname "$file")/late.profraw""#)
}
#[test]
fn reviewer_close_replace() {
    reviewer_close("rev-replace", r#"cp "$file" "$file.tmp" && mv "$file.tmp" "$file""#)
}

#[test]
fn reviewer_missing() {
    let f = fx("rev-old", |_| {}).unwrap();
    let r = planned_run(&f, "old").unwrap_or_else(|_| panic!("plan"));
    r.edit_record(&f, |_, v| {
        v.as_object_mut().unwrap().remove("approved_operation");
        strip_sizes(v);
    });
    reclose(&r.record(&f));
    let (code, msg) = f.ingest(&r.dir, &r.ev, &[]);
    assert!(code == 3 && msg.contains("collect again") && !msg.contains(&r.op), "{msg}");
    assert_eq!(std::fs::read(f.p.join(&r.ev)).unwrap(), r.before);
}

#[test]
fn reviewer_status() {
    let f = fx("rev-status", |p| {
        edit(
            p,
            "CMakeLists.txt",
            TWO_TESTS,
            &format!(
                r#"{TWO_TESTS}
add_test(NAME "regression ***Timeout" COMMAND sensor invalid)
add_test(NAME "Not Run (Disabled)" COMMAND sensor skip)
set_tests_properties("Not Run (Disabled)" PROPERTIES SKIP_RETURN_CODE 2)"#
            ),
        );
    })
    .unwrap();
    let (code, out) = f.collect("out", &[]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(f.take_marks(), ["nominal", "fault", "invalid", "skip"]);
    let r = json(&f.p.join("out/run-record.json"));
    let a = execution(&r, "regression ***Timeout");
    let b = execution(&r, "Not Run (Disabled)");
    assert!(a["outcome"] == "fail" && b["outcome"] == "skip");
    assert!(!a["message"].to_string().contains("CTest stopped") && !b["message"].to_string().contains("body was not run"), "{} {}", a["message"], b["message"]);
    let (code, msg) = f.ingest("out", "ev.json", &[]);
    assert_eq!(code, 0, "{msg}");
}

// A3 also applies while Butterfly produces the suite export. The existing
// tool_dir wrapper forwards every command and provides a one-shot barrier.
// The writer changes a profile or executable in the test sandbox, never an export.
fn r2_suite_window(tag: &str, action: &str) {
    let f = fx(tag, |_| {}).unwrap();
    let select: &[&str] = if tag == "replace" { &["--test", B] } else { &[] };
    let (code, msg) = f.collect("out-control", select);
    assert_eq!(code, 0, "{msg}");
    let (code, msg) = f.ingest("out-control", "control.json", &[]);
    assert_eq!(code, 0, "{msg}");
    let control = json(&f.p.join("control.json"));
    f.take_marks();
    let tools = tool_dir(&f);
    let cov = tools.join("llvm-cov");
    let done = f.root().join("one-shot");
    let script = std::fs::read_to_string(&cov).unwrap();
    let gate = format!(
        r#"donefile='{}'
case "$*" in
  *".out.partial-"*"/executions/"*) ;;
  *".out.partial-"*"/coverage.profdata"*)
    if [ ! -e "$donefile" ]; then
      for file in .out.partial-*/executions/e1/*.profraw; do
        [ -f "$file" ] || exit 82
        ls -i "$file" >"$donefile"
        {action} || exit 83
        ls -i "$file" >>"$donefile"
      done
    fi ;;
esac
"#,
        done.display()
    );
    std::fs::write(&cov, script.replacen("exec ", &format!("{gate}exec "), 1)).unwrap();
    let (code, out) = f.run(&["collect", "--build", "build", "--out", "out", "--config", "butterfly.toml", "--llvm-bin", tools.to_str().unwrap()]);
    assert_eq!(f.take_marks(), ["nominal", "fault"], "{out}");
    assert!(done.is_file(), "suite barrier missed: {out}");
    eprintln!("{tag} callback {}", std::fs::read_to_string(done).unwrap());
    if tag == "exe" {
        assert!(code != 0 && nothing_published(&f.p, "out") && out.contains("sensor"), "{out}");
        return;
    }
    assert_eq!(code, 0, "{out}");
    let r = json(&f.p.join("out/run-record.json"));
    let ei = execution(&r, A);
    let (code, out) = f.ingest("out", "ev.json", &[]);
    assert_eq!(code, 0, "{out}");
    let ev = json(&f.p.join("ev.json"));
    eprintln!("{tag} incomplete={} A={:?} B={:?}", ei["incomplete"], reach(&ev, A), reach(&ev, B));
    for line in [ACTIVE_LINE, SAFE_LINE] {
        assert_eq!(count(&ev, "src/controller.c", line), count(&control, "src/controller.c", line), "aggregate line {line}");
    }
    owns(&ev, B, true).unwrap_or_else(|_| panic!("peer missing"));
    if tag == "control" {
        owns(&ev, A, false).unwrap_or_else(|_| panic!("nominal missing"));
        return;
    }
    assert!(ei["incomplete"] == true && ei["export"].is_null() && reach(&ev, A).is_none(), "A3: {ei}");
    no_definite_miss(&f, "ev.json", A).unwrap_or_else(|_| panic!("inferred miss"));
}
#[test]
fn r2_exe() {
    r2_suite_window("exe", r#"echo changed >> build/sensor"#)
}
#[test]
fn r2_control() {
    r2_suite_window("control", ":")
}
#[test]
fn r2_replace() {
    r2_suite_window("replace", r#"cp "$file" "$file.tmp" && mv "$file.tmp" "$file""#)
}
#[test]
fn r2_add() {
    r2_suite_window("add", r#"cp "$file" "$(dirname "$file")/late.profraw""#)
}

#[test]
fn r2_timeout_message() {
    let f = fx("nested-output", |p| {
        edit(
            p,
            "driver.c",
            FAULT,
            &format!(
                r#"{FAULT}
    if (strcmp(argv[1], "nested")==0) {{ puts("1/1 Test #1: nested ........***Timeout 0.01 sec"); return 1; }}"#
            ),
        );
        edit(p, "CMakeLists.txt", B_TEST, &format!("{B_TEST}\nadd_test(NAME nested COMMAND sensor nested)"));
    })
    .unwrap();
    let (code, out) = bf_env(&f.p, &args(&collect_args(&f, "out")), &[("CTEST_OUTPUT_ON_FAILURE", "1")]);
    assert_eq!(code, 0, "{out}");
    let r = json(&f.p.join("out/run-record.json"));
    let x = execution(&r, "nested");
    let log = std::fs::read_to_string(f.p.join("out").join(x["log"]["path"].as_str().unwrap())).unwrap();
    eprintln!("{log}\nresult={}", x["message"]);
    assert_eq!(x["outcome"], "fail");
    assert!(!x["message"].to_string().contains("CTest stopped"), "no timeout");
}

// On the last preflight listing, simulate a regeneration that changes
// only a test property (same name, command and cwd). Leave it changed.
#[test]
fn r2_registration_prelaunch() {
    let f = fx("rev-prelaunch", |_| {}).unwrap();
    let log = f.wrap(None);
    let w = f.root().join("wrapped-tools/ctest");
    let s = std::fs::read_to_string(&w).unwrap();
    let inject = r#"if [ "$*" = "--show-only=json-v1" ] && [ "$(grep -c '^LIST --show-only=json-v1$' "$log")" = 1 ] && ! grep -q '^EXEC ' "$log"; then
  echo 'set_tests_properties(accepts_valid_reading PROPERTIES WILL_FAIL TRUE)' >> CTestTestfile.cmake
  echo 'property changed' >> "$log"
fi
"#;
    std::fs::write(&w, s.replace("case \" $* \"", &format!("{inject}case \" $* \""))).unwrap();
    let pl = plan(&f, "../planned", "use");
    let (code, said) = f.run(&args(&pl.collect));
    let history = std::fs::read_to_string(&log).unwrap();
    let marks = f.take_marks();
    eprintln!("code={code} marks={marks:?}\n{history}\n{said}");
    assert!(history.contains("property changed"), "prelaunch callback not reached");
    assert!(code != 0 && calls(&log).1 == 0 && marks.is_empty() && !f.root().join("planned").exists());
}

/// Module 08 H5 (review of 02296f4, P1): a run is read with the LLVM tools it
/// was approved and collected with. The same directory by another path is
/// the same tools; any other directory named with `--llvm-bin` is refused
/// before its reader runs, both directories named, earlier evidence intact.
#[test]
fn h5_ingest_reads_a_run_only_with_its_governing_tools() {
    use std::os::unix::fs::PermissionsExt;
    let Some(f) = fx("h5-reader", |_| {}) else { return };
    let (code, out) = f.run(&["collect", "--build", "build", "--out", "out", "--config", "butterfly.toml", "--llvm-bin", f.llvm.to_str().unwrap()]);
    assert_eq!(code, 0, "{out}");
    // 1. omitted: the governing directory
    let (code, out) = f.ingest("out", "ev.json", &[]);
    assert_eq!(code, 0, "omitted: {out}");
    let first = std::fs::read(f.p.join("ev.json")).unwrap();
    // 2. the governing directory through a symlink: the same tools
    let link = f.root().join("llvm-link");
    std::os::unix::fs::symlink(&f.llvm, &link).unwrap();
    let (code, out) = f.ingest("out", "ev-link.json", &["--llvm-bin", link.to_str().unwrap()]);
    assert_eq!(code, 0, "symlink: {out}");
    let (a, b) = (json(&f.p.join("ev.json")), json(&f.p.join("ev-link.json")));
    for line in [ACTIVE_LINE, SAFE_LINE] {
        assert_eq!(count(&b, "src/controller.c", line), count(&a, "src/controller.c", line), "symlink: the same result, line {line}");
    }
    for t in [A, B] {
        assert_eq!(reach(&b, t).is_some(), reach(&a, t).is_some(), "symlink: {t} bound alike");
    }
    // 3. a foreign directory: refused before its reader runs
    let foreign = f.root().join("foreign-llvm");
    std::fs::create_dir_all(&foreign).unwrap();
    let ran = f.root().join("foreign-ran");
    for t in ["llvm-profdata", "llvm-cov", "llvm-objdump", "dsymutil", "llvm-dwarfdump"] {
        let p = foreign.join(t);
        std::fs::write(&p, format!("#!/bin/sh\necho {t} >> '{}'\nexec '{}' \"$@\"\n", ran.display(), f.llvm.join(t).display())).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let (code, out) = f.ingest("out", "ev.json", &["--llvm-bin", foreign.to_str().unwrap()]);
    assert_eq!(code, 3, "foreign: {out}");
    assert!(out.contains(&foreign.display().to_string()) && out.contains(&f.llvm.display().to_string()), "foreign: both directories named: {out}");
    assert!(!ran.exists(), "foreign: a tool of it ran: {}", std::fs::read_to_string(&ran).unwrap_or_default());
    assert_eq!(std::fs::read(f.p.join("ev.json")).unwrap(), first, "foreign: the earlier evidence is untouched");
}

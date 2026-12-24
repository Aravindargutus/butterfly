// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Module 05, validate the run: the V1 matrix, draft 1.2
//! (`module05-v1-freeze/BOUNDARY-AND-MATRIX-draft1.2.md`), categories A
//! (mandatory) and B (important), corrected after the independent review
//! of draft 1.1 (`SELF-REVIEW-draft1.1.md`), and in the mandatory rows the
//! review of 38edb03 (`module05-v1-review-A-38edb03/REVIEW.md`) found weak:
//! BIND-01/02, BIND-20/21, I12, I05.1, V01/V03, V04.04, V04.10, and the F1
//! cleanup.
//!
//! **Not claimed here.** The HALT rows of the matrix §3 (I07, I11, V04.12,
//! V12, V04.13, V04.15, V04.19, V04.21) have no test: they are outside the
//! supported boundary, and nothing here may be read as covering them.
//!
//! Rows marked CARRIED in the matrix stay in the tests named there and are
//! not repeated here. Every row here is TEST (the behaviour exists, this pins
//! it), RED (the feature F* of the matrix §6 does not exist yet, so the row
//! fails or is NOT REACHED until it does) or DECIDE (the frozen Module 03/04
//! behaviour, asserted as kept).
//!
//! The harness (fixture S, scoring, the pause protocol) is the one of
//! `collect_v1.rs`, copied so that frozen file stays unchanged. The pause
//! helper is general: `BUTTERFLY_COLLECT_PAUSE` for collect, and
//! `BUTTERFLY_INGEST_PAUSE=record|acquired|verified|before-write` for ingest
//! (matrix §2.2), both with `BUTTERFLY_COLLECT_PAUSE_DIR`.

use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

mod common;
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

/// How long one butterfly command may take: a command that blocks (on a
/// FIFO, say) fails its row instead of hanging the suite.
const BOUND: Duration = Duration::from_secs(300);

/// butterfly with `args` in `cwd`, bounded by [`BOUND`]: the exit (-2 when
/// it was stopped at the bound), stdout and stderr.
fn bf_bounded(cwd: &Path, args: &[&str], env: &[(&str, &str)]) -> (i32, String, String) {
    let tmp = tempfile::tempdir().expect("a folder for the command's output");
    let (o, e) = (tmp.path().join("out"), tmp.path().join("err"));
    let mut child = Command::new(env!("CARGO_BIN_EXE_butterfly"))
        .current_dir(cwd)
        .args(args)
        .envs(env.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::from(std::fs::File::create(&o).unwrap()))
        .stderr(Stdio::from(std::fs::File::create(&e).unwrap()))
        .spawn()
        .expect("run butterfly");
    let start = Instant::now();
    let code = loop {
        if let Some(st) = child.try_wait().unwrap() {
            break st.code().unwrap_or(-1);
        }
        if start.elapsed() > BOUND {
            let _ = child.kill();
            let _ = child.wait();
            break -2;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let read = |p: &Path| String::from_utf8_lossy(&std::fs::read(p).unwrap_or_default()).into_owned();
    let mut err = read(&e);
    if code == -2 {
        err.push_str(&format!("\n(stopped after {} s: {args:?})", BOUND.as_secs()));
    }
    (code, read(&o), err)
}

fn bf_env(cwd: &Path, args: &[&str], env: &[(&str, &str)]) -> (i32, String) {
    let (code, out, err) = bf_bounded(cwd, args, env);
    (code, format!("{out}{err}"))
}

/// stdout alone, then the exit and stderr.
fn bf_split(cwd: &Path, args: &[&str]) -> (i32, String, String) {
    bf_bounded(cwd, args, &[])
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

const TWO_TESTS: &str = "add_test(NAME accepts_valid_reading COMMAND sensor nominal)\nadd_test(NAME rejects_invalid_reading COMMAND sensor fault)";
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

/// A passed test's scratch folder is removed; a failed one's is kept to be
/// looked at (the table names what to look for).
impl Drop for Fx {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(self.root());
        }
    }
}

/// Fixture S in a fresh folder named `dir` (spaces allowed), with marks,
/// changed by `change`, committed, configured with an LLVM clang for
/// coverage and built.
fn fixture(tag: &str, dir: &str, change: impl Fn(&Path)) -> Option<Fx> {
    let f = fixture_configured(tag, dir, change)?;
    sh(&f.p, "cmake", &["--build", "build"]);
    Some(f)
}

/// Fixture S configured and not built.
fn fixture_configured(tag: &str, dir: &str, change: impl Fn(&Path)) -> Option<Fx> {
    let Some(llvm) = llvm() else {
        butterfly_testsupport::fixture_missing("an LLVM clang with llvm-profdata and llvm-cov (set LLVM_BIN)");
        return None;
    };
    if Command::new("cmake").arg("--version").output().map(|o| !o.status.success()).unwrap_or(true) {
        butterfly_testsupport::fixture_missing("cmake 3.21 or later");
        return None;
    }
    let d = butterfly_testsupport::scratch_dir(&format!("validate-v1-{tag}"));
    let p = d.join(dir);
    copy_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/sensor"), &p);
    std::fs::write(p.join(".gitignore"), "build/\nbuild2/\nout*/\n.out*\n*.json\n*.html\nplain/\nagg/\nprof/\nnamed/\n/diag.toml\n").unwrap();
    with_marks(&p);
    change(&p);
    git(&p, &["init", "-q"]);
    git(&p, &["add", "-A"]);
    git(&p, &["commit", "-qm", "sensor"]);
    configure(&p, &llvm, "build");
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

/// `s` holds one of the `|`-separated alternatives.
fn says(s: &str, alternatives: &str) -> bool {
    alternatives.split('|').any(|a| s.contains(a))
}

/// A planned collection: `init --preview` for `out`, and the collect and
/// ingest commands it prints, as argument lists without the program name.
struct Planned {
    collect: Vec<String>,
    ingest: Option<Vec<String>>,
}

fn plan(f: &Fx, out: &str, trace: &str) -> Planned {
    let (code, said) = f.run(&["init", "--build", "build", "--out", out, "--trace", trace, "--preview"]);
    assert_eq!(code, 0, "init --preview: {said}");
    let next: Vec<&str> = said.lines().filter_map(|l| l.strip_prefix("next       ")).collect();
    let words = |c: &str| shell_words(c).into_iter().skip(1).collect::<Vec<String>>();
    let collect = words(next.iter().find(|l| l.starts_with("butterfly collect ")).unwrap_or_else(|| panic!("no collect command: {said}")));
    assert!(collect.iter().any(|w| w == "--operation"), "no --operation: {said}");
    let ingest = next.iter().find(|l| l.starts_with("butterfly ingest ")).map(|c| words(c));
    Planned { collect, ingest }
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

/// The one raw profile in a staged execution folder.
fn staged_profile(e1: &Path) -> PathBuf {
    std::fs::read_dir(e1).unwrap().map(|e| e.unwrap().path()).find(|q| q.extension().is_some_and(|x| x == "profraw")).unwrap()
}

/// Kills the child it holds when dropped: no butterfly outlives its test.
struct Reap(Option<Child>);

impl Drop for Reap {
    fn drop(&mut self) {
        if let Some(c) = self.0.as_mut() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// What a paused command wrote, stdout then stderr.
fn said(dir: &Path) -> String {
    format!("{}{}", std::fs::read_to_string(dir.join("stdout")).unwrap_or_default(), std::fs::read_to_string(dir.join("stderr")).unwrap_or_default())
}

/// What a debug barrier does once the command waits there.
enum AtPause<'a> {
    /// run this, then let the command resume
    Resume(Box<dyn FnOnce() + 'a>),
    /// kill the command there, as an interruption would
    Kill,
}

/// butterfly run with `args`, with `var` (`BUTTERFLY_COLLECT_PAUSE` or
/// `BUTTERFLY_INGEST_PAUSE`) naming `point`. Returns the exit code (-1 when
/// killed) and what it said. NOT REACHED when it ends without pausing.
fn at_pause(f: &Fx, var: &str, point: &str, args: &[&str], what: AtPause) -> Result<(i32, String), Miss> {
    let dir = f.root().join(format!("pause-{}-{point}", var.to_lowercase()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_butterfly"))
        .current_dir(&f.p)
        .args(args)
        .env("SENSOR_MARKS", &f.marks)
        .env(var, point)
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
            return Err(Miss::NotReached(format!("{} ended ({st}) without pausing at {var}={point}: {}", args[0], said(&dir))));
        }
        if start.elapsed() > Duration::from_secs(120) {
            return Err(Miss::Fail(format!("never paused at {var}={point} in 120 s")));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    match what {
        AtPause::Kill => {
            let mut c = guard.0.take().unwrap();
            c.kill().unwrap();
            c.wait().unwrap();
            return Ok((-1, said(&dir)));
        }
        AtPause::Resume(during) => during(),
    }
    std::fs::write(dir.join("resume"), "").unwrap();
    let start = Instant::now();
    while guard.0.as_mut().unwrap().try_wait().unwrap().is_none() {
        if start.elapsed() > Duration::from_secs(300) {
            return Err(Miss::Fail(format!("did not end within 300 s of resuming at {point}")));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let st = guard.0.take().unwrap().wait().unwrap();
    Ok((st.code().unwrap_or(-1), said(&dir)))
}

/// The plain collect arguments into `out`.
fn collect_args(f: &Fx, out: &str) -> Vec<String> {
    ["collect", "--build", "build", "--out", out, "--config", "butterfly.toml", "--llvm-bin"].iter().map(|s| s.to_string()).chain([f.llvm.display().to_string()]).collect()
}

/// The plain ingest arguments of run `run` into `ev`.
fn ingest_args(run: &str, ev: &str) -> Vec<String> {
    ["ingest", "build", "--run", run, "--config", "butterfly.toml", "-o", ev].iter().map(|s| s.to_string()).collect()
}

/// A fixture with one ordinary run `out`, ingested into `ev.json`: the
/// earlier evidence every refusal must leave byte-identical.
fn with_run(tag: &str, change: impl Fn(&Path)) -> Option<(Fx, Vec<u8>)> {
    let f = fx(tag, change)?;
    let (code, out) = f.collect("out", &[]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = f.ingest("out", "ev.json", &[]);
    assert_eq!(code, 0, "{out}");
    let before = std::fs::read(f.p.join("ev.json")).unwrap();
    f.take_marks();
    Some((f, before))
}

/// R1: ingest of `run` into the earlier evidence `ev.json` is refused
/// whole: exit 3, the offending file or field named (one of `named`, `|`
/// alternatives), and the earlier evidence byte-identical. Asked twice: a
/// replay of a contaminated run is refused too. And into a fresh
/// destination: refused, and nothing written there for a gate to pass on.
fn refused_whole(f: &Fx, run: &str, before: &[u8], named: &str) -> R {
    let ev = f.p.join("ev.json");
    let r = (|| {
        for attempt in ["first", "replay"] {
            let (code, out) = f.ingest(run, "ev.json", &[]);
            ensure(code == 3, || format!("{attempt}: exit {code}, not 3: {out}"))?;
            ensure(says(&out, named), || format!("{attempt}: does not name {named}: {out}"))?;
            ensure(std::fs::read(&ev).unwrap() == before, || format!("{attempt}: the earlier evidence changed"))?;
        }
        let _ = std::fs::remove_file(f.p.join("ev-fresh.json"));
        let (code, out) = f.ingest(run, "ev-fresh.json", &[]);
        ensure(code == 3 && says(&out, named), || format!("into a fresh destination: exit {code}: {out}"))?;
        ensure(!f.p.join("ev-fresh.json").exists(), || "into a fresh destination: evidence was written, which a gate could pass on".into())
    })();
    // a row that failed must not leave its evidence for the next row
    std::fs::write(&ev, before).unwrap();
    r
}

/// The run's record, edited and re-closed: a consistent rewrite of the
/// record alone (its digests then name the files as they now are only
/// where `edit` updates them).
fn edit_reclosed(run: &Path, edit: impl FnOnce(&Path, &mut Value)) {
    let rec = run.join("run-record.json");
    let mut v = json(&rec);
    edit(run, &mut v);
    write_json(&rec, &v);
    reclose(&rec);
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

/// The run's first profile of execution `k`, as a path.
fn profile_of(run: &Path, k: usize) -> PathBuf {
    run.join(json(&run.join("run-record.json"))["executions"][k]["profiles"][0]["path"].as_str().unwrap())
}

/// The evidence's caveats, joined: what the viewer shows as the run's
/// status.
fn caveats(ev: &Value) -> String {
    ev["provenance"]["caveats"]
        .as_array()
        .map(|c| c.iter().map(|x| x.as_str().map(str::to_string).unwrap_or_else(|| x.to_string())).collect::<Vec<_>>().join(" | "))
        .unwrap_or_default()
}

// ------------------------------------------------------------------ R1

/// BIND-03, BIND-06, I04.13 (TEST): bytes of an earlier run of the same
/// build put into a later run. Each is refused whole and named.
#[test]
fn bind03_bind06_i04_13_bytes_from_another_run_are_refused_whole() {
    let mut s = Score::new("R1 another run's bytes");
    let Some(f) = fx("other-run", |_| {}) else { return };
    // the earlier run, then the run under test and its evidence
    let (code, out) = f.collect("out-old", &[]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = f.collect("out", &[]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = f.ingest("out", "ev.json", &[]);
    assert_eq!(code, 0, "{out}");
    f.take_marks();
    let before = std::fs::read(f.p.join("ev.json")).unwrap();
    let fresh = |name: &str| {
        let to = format!("out-{name}");
        copy_dir(&f.p.join("out"), &f.p.join(&to));
        to
    };
    // two runs of one test on one build count the same, and their raw
    // profiles still differ (header bytes the address layout sets, I09):
    // only the profile digest tells the earlier run's from this one's
    s.row("BIND-03: e1's profile replaced by e1's profile of the earlier run of the same build (the same counts, other bytes)", || {
        let run = fresh("bind03");
        let old = std::fs::read(profile_of(&f.p.join("out-old"), 0)).unwrap();
        let mine = profile_of(&f.p.join(&run), 0);
        ensure(std::fs::read(&mine).unwrap() != old, || "precondition: the bytes put in differ".into())?;
        ensure(std::fs::read(f.p.join("out-old/executions/e1/coverage.json")).unwrap() == std::fs::read(f.p.join(&run).join("executions/e1/coverage.json")).unwrap(), || {
            "precondition: the two runs' e1 exports are equal, so only the profile digest can tell them apart".into()
        })?;
        replace_file(&mine, &old);
        refused_whole(&f, &run, &before, "executions/e1|e1's profile")
    });
    s.row("I04.13: the same-name profile substituted from another run (the file moved in under this run's name)", || {
        let run = fresh("i0413");
        let mine = profile_of(&f.p.join(&run), 1);
        let other = profile_of(&f.p.join("out-old"), 0);
        ensure(std::fs::read(&mine).unwrap() != std::fs::read(&other).unwrap(), || "precondition: the bytes put in differ".into())?;
        std::fs::remove_file(&mine).unwrap();
        std::fs::copy(other, &mine).unwrap();
        refused_whole(&f, &run, &before, "executions/e2|e2's profile")
    });
    s.row("BIND-06: the correct results file of another run attached to this run", || {
        let run = fresh("bind06");
        std::fs::copy(f.p.join("out-old/results.jsonl"), f.p.join(&run).join("results.jsonl")).unwrap();
        refused_whole(&f, &run, &before, "results.jsonl|the results")
    });
    s.finish();
}

/// The sensor built again at the same commit with `-O1`, in `build2`:
/// another executable, with other code and other coverage mapping.
fn other_executable(f: &Fx) -> Vec<u8> {
    let b2 = f.p.join("build2/sensor");
    if !b2.is_file() {
        let mut a = vec!["-S".to_string(), ".".into(), "-B".into(), "build2".into(), format!("-DCMAKE_C_COMPILER={}", f.llvm.join("clang").display())];
        a.push("-DCMAKE_C_FLAGS=-fprofile-instr-generate -fcoverage-mapping -O1 -g".into());
        if cfg!(target_os = "macos") {
            let o = Command::new("xcrun").arg("--show-sdk-path").output().unwrap();
            a.push(format!("-DCMAKE_OSX_SYSROOT={}", String::from_utf8_lossy(&o.stdout).trim()));
        }
        sh(&f.p, "cmake", &args(&a));
        sh(&f.p, "cmake", &["--build", "build2"]);
    }
    std::fs::read(b2).unwrap()
}

/// BIND-10 (TEST): another executable built from the same commit is not
/// the one the tests ran.
#[test]
fn bind10_another_executable_at_the_same_commit_is_refused() {
    let mut s = Score::new("BIND-10");
    let Some((f, before)) = with_run("same-commit", |_| {}) else { return };
    let other = other_executable(&f);
    s.row("precondition: the second executable's bytes differ", || ensure(other != std::fs::read(f.p.join("build/sensor")).unwrap(), || "same bytes".into()));
    s.row("ingest of the run with the other executable as its object: exit 3, named, earlier evidence unchanged", || {
        let (code, out) = f.run(&["ingest", "build2", "--run", "out", "--config", "butterfly.toml", "--object", "build2/sensor", "-o", "ev.json"]);
        ensure(code == 3 && says(&out, "is not the executable the tests ran"), || format!("exit {code}: {out}"))?;
        ensure(std::fs::read(f.p.join("ev.json")).unwrap() == before, || "the earlier evidence changed".into())
    });
    s.row("in place: build/sensor replaced by the other executable's bytes: refused whole, replayed, and into a fresh destination", || {
        let exe = f.p.join("build/sensor");
        let original = std::fs::read(&exe).unwrap();
        replace_file(&exe, &other);
        let r = refused_whole(&f, "out", &before, "build/sensor|sensor");
        replace_file(&exe, &original);
        r
    });
    s.finish();
}

/// I04.02, I04.03, I04.06, I04.24 (TEST), I04.09 (RED F2), I04.10 FIFO
/// (TEST), BIND-15 stale form (TEST), I04.17 earlier evidence (TEST).
#[test]
fn i04_record_and_inventory_defects_are_refused_whole_and_named() {
    let mut s = Score::new("R1 record and inventory");
    let Some((f, before)) = with_run("inventory", |_| {}) else { return };
    let n = std::cell::Cell::new(0);
    let fresh = || {
        n.set(n.get() + 1);
        let to = format!("out-{}", n.get());
        copy_dir(&f.p.join("out"), &f.p.join(&to));
        to
    };
    s.row("I04.02: an unclosed record (no closure digest)", || {
        let run = fresh();
        let rec = f.p.join(&run).join("run-record.json");
        let mut v = json(&rec);
        v.as_object_mut().unwrap().remove("closure_sha256");
        write_json(&rec, &v);
        refused_whole(&f, &run, &before, "closure")
    });
    s.row("I04.03: a truncated record", || {
        let run = fresh();
        let rec = f.p.join(&run).join("run-record.json");
        let b = std::fs::read(&rec).unwrap();
        std::fs::write(&rec, &b[..b.len() / 2]).unwrap();
        refused_whole(&f, &run, &before, "run-record.json")
    });
    s.row("I04.24: an unknown record schema (re-closed)", || {
        let run = fresh();
        edit_reclosed(&f.p.join(&run), |_, v| v["schema"] = "butterfly-collection/99".into());
        refused_whole(&f, &run, &before, "run-record.json|schema|butterfly-collection")
    });
    s.row("I04.06: a listed file's length changed under its name (the JUnit report, one byte added)", || {
        let run = fresh();
        let junit = f.p.join(&run).join("executions/e1/junit.xml");
        let mut b = std::fs::read(&junit).unwrap();
        b.push(b'\n');
        replace_file(&junit, &b);
        refused_whole(&f, &run, &before, "executions/e1/junit.xml|e1's JUnit")
    });
    s.row("I04.09: an empty extra folder in the run (RED F2)", || {
        let run = fresh();
        std::fs::create_dir(f.p.join(&run).join("executions/e9")).unwrap();
        refused_whole(&f, &run, &before, "executions/e9")
    });
    s.row("I04.09: a link to a folder in the run (RED F2)", || {
        let run = fresh();
        std::fs::create_dir_all(f.p.join("link-target")).unwrap();
        std::os::unix::fs::symlink(f.p.join("link-target"), f.p.join(&run).join("extra")).unwrap();
        refused_whole(&f, &run, &before, "extra")
    });
    s.row("F2 control: a run with its declared folders (executions/, and symbols/ where the platform has them) ingests", || {
        let run = fresh();
        let (code, out) = f.ingest(&run, "ev-declared.json", &[]);
        ensure(code == 0, || out)
    });
    s.row("I04.20 (D2): a run with no operation ingests on the labelled manual route, and the label is shown", || {
        let run = fresh();
        let (code, out) = f.ingest(&run, "ev-manual.json", &[]);
        ensure(code == 0 && says(&out, "selection not independently approved"), || out)
    });
    s.row("I04.10: an unlisted non-regular entry (a FIFO) in a profile folder", || {
        let run = fresh();
        let fifo = f.p.join(&run).join("executions/e1/pipe.profraw");
        let ok = Command::new("mkfifo").arg(&fifo).status().unwrap().success();
        ensure(ok, || "mkfifo failed".into())?;
        refused_whole(&f, &run, &before, "pipe.profraw")
    });
    s.row("BIND-15 (stale form): only a version map in the results changed", || {
        let run = fresh();
        let results = f.p.join(&run).join("results.jsonl");
        let text = std::fs::read_to_string(&results).unwrap();
        let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
        let mut h: Value = serde_json::from_str(&lines[0]).unwrap();
        h["case_versions"]["TC-SENSOR-N"] = "0000000000000000000000000000000000000000000000000000000000000000".into();
        lines[0] = serde_json::to_string(&h).unwrap();
        std::fs::write(&results, lines.join("\n") + "\n").unwrap();
        refused_whole(&f, &run, &before, "results")
    });
    s.row("I04.17: the executable rebuilt after the run: refused, earlier evidence unchanged", || {
        let run = fresh();
        edit(&f.p, "src/controller.c", "value < 0", "value < 0 /* rebuilt */");
        sh(&f.p, "cmake", &["--build", "build"]);
        let r = refused_whole(&f, &run, &before, "rebuilt|no longer the executable");
        git(&f.p, &["checkout", "--", "src/controller.c"]);
        sh(&f.p, "cmake", &["--build", "build"]);
        r
    });
    s.finish();
}

/// BIND-01, BIND-02 (CARRIED + TEST): the contaminated run is refused, and
/// so is its replay; and nothing of it reaches trace, claims or the gate:
/// their answers on the evidence are the same before and after.
#[test]
fn bind01_bind02_a_contaminated_run_and_its_replay_are_refused() {
    let mut s = Score::new("BIND-01/02 replay");
    let Some((f, before)) = with_run("replay", |_| {}) else { return };
    let run = json(&f.p.join("out/run-record.json"))["run_id"].as_str().unwrap().to_string();
    let answered = consumers(&f, "ev.json");
    s.row("control: on the run's own evidence trace credits both tests of this run, claims agrees with LLR-SENSOR-02 only, the gate passes", || {
        let a = answered.as_ref().map_err(|e| Miss::Fail(e.clone()))?;
        ensure(a["credited"] == json!([[run, A], [run, B]]), || format!("trace: {}", a["credited"]))?;
        ensure(a["claimsExit"] == 3 && a["agreed"] == json!(["LLR-SENSOR-02"]), || format!("claims: {a}"))?;
        ensure(a["disagreements"].as_array().is_some_and(|d| d.len() == 1 && d[0]["requirement"] == "LLR-SENSOR-01"), || format!("claims: {a}"))?;
        ensure(a["gateExit"] == 0 && a["gate"]["passed"] == true, || format!("gate: {a}"))
    });
    s.row("negative control: on a file that is not there the consumers give no answer, which fails this check", || {
        ensure(consumers(&f, "missing-on-purpose.json").is_err(), || "a missing file passed as an answer".into())
    });
    s.row("BIND-01: the two raw profiles exchanged", || {
        copy_dir(&f.p.join("out"), &f.p.join("out-x"));
        let (a, b) = (profile_of(&f.p.join("out-x"), 0), profile_of(&f.p.join("out-x"), 1));
        let (ba, bb) = (std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap());
        replace_file(&a, &bb);
        replace_file(&b, &ba);
        refused_whole(&f, "out-x", &before, "executions/e1|e1's profile")
    });
    s.row("BIND-02: the fault profile overwritten with the nominal bytes", || {
        copy_dir(&f.p.join("out"), &f.p.join("out-o"));
        let nominal = std::fs::read(profile_of(&f.p.join("out-o"), 0)).unwrap();
        replace_file(&profile_of(&f.p.join("out-o"), 1), &nominal);
        refused_whole(&f, "out-o", &before, "executions/e2|e2's profile")
    });
    s.row("BIND-01/02 replay: trace, claims and the gate answer on the evidence exactly as before the contaminated runs were offered, for the same run", || {
        let before = answered.as_ref().map_err(|e| Miss::Fail(e.clone()))?;
        let now = consumers(&f, "ev.json").map_err(Miss::Fail)?;
        ensure(&now == before, || format!("before:\n{before}\nafter:\n{now}"))
    });
    s.finish();
}

/// What trace, claims and the gate answer on the evidence `ev`, parsed:
/// the executions trace credits (run, test), claims' agreements and
/// disagreements, and the gate's verdict at a 50 % line floor. An Err when
/// any of them, or the requirement conversion, gives no answer: a failed
/// command is never an unchanged one.
fn consumers(f: &Fx, ev: &str) -> Result<Value, String> {
    let (c, out) = f.run(&["requirements", "claims/before.yaml", "-o", "replay-req.json"]);
    if c != 0 {
        return Err(format!("requirements: exit {c}: {out}"));
    }
    let rep = trace(f, ev).map_err(|m| match m {
        Miss::Fail(e) | Miss::NotReached(e) => e,
    })?;
    let mut credited: Vec<(String, String)> = rep["executions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|x| x["credit"] == "credited")
        .map(|x| (x["run"].as_str().unwrap_or_default().to_string(), x["test"].as_str().unwrap_or_default().to_string()))
        .collect();
    credited.sort();
    let (cc, cout, cerr) = bf_split(&f.p, &["claims", ev, "--requirements", "replay-req.json", "--json"]);
    let claims: Value = serde_json::from_str(&cout).map_err(|e| format!("claims gave no report (exit {cc}, {e}): {cerr}"))?;
    if !claims["agreed"].is_array() {
        return Err(format!("claims: {claims}"));
    }
    let (gc, gout, gerr) = bf_split(&f.p, &["check", ev, "--min-lines", "50", "--json"]);
    let gate: Value = serde_json::from_str(&gout).map_err(|e| format!("the gate gave no verdict (exit {gc}, {e}): {gerr}"))?;
    Ok(json!({
        "traceExit": rep["exit"],
        "credited": credited,
        "obligations": rep["obligations"],
        "claimsExit": cc,
        "agreed": claims["agreed"],
        "disagreements": claims["disagreements"],
        "gateExit": gc,
        "gate": gate,
    }))
}

// ------------------------------------------------------------------ R2

/// The reach of both tests and the counts of the two tagged lines.
type Measured = (Option<BTreeSet<u32>>, Option<BTreeSet<u32>>, Option<u64>, Option<u64>);

fn measured(ev: &Value) -> Measured {
    (reach(ev, A), reach(ev, B), count(ev, "src/controller.c", SAFE_LINE), count(ev, "src/controller.c", ACTIVE_LINE))
}

/// I01: what the evidence says it analysed is what the record names: the
/// executable and the merged export, by digest.
fn inputs_are_the_records(ev: &Value, rec: &Value) -> R {
    let input = |role: &str| ev["provenance"]["inputs"].as_array().into_iter().flatten().find(|i| i["role"] == role).map(|i| i["sha256"].clone());
    ensure(input("object") == Some(rec["build"]["executable_sha256"].clone()), || {
        format!("object analysed {:?}, the record's {}", input("object"), rec["build"]["executable_sha256"])
    })?;
    ensure(input("coverage-json") == Some(rec["coverage"]["export"]["sha256"].clone()), || {
        format!("export read {:?}, the record's {}", input("coverage-json"), rec["coverage"]["export"]["sha256"])
    })
}

/// The evidence's execution links, by test: run, execution, results digest
/// and outcome, as ingest bound them.
fn executions(ev: &Value) -> Vec<(String, Value)> {
    let mut v: Vec<(String, Value)> = ev["tests"].as_array().into_iter().flatten().map(|t| (t["name"].as_str().unwrap_or_default().to_string(), t["execution"].clone())).collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

/// A fresh copy `out-{tag}` of the planned run `out` (operation `op`), ingested into `ev-{tag}.json`
/// with `change` made to the copy at the ingest barrier `point`: the exit,
/// what ingest said, and the evidence (null when none was written).
fn changed_at<'a>(f: &'a Fx, op: &str, point: &str, tag: &str, change: impl FnOnce(&Path) + 'a) -> Result<(i32, String, Value), Miss> {
    let run = format!("out-{tag}");
    copy_dir(&f.p.join("out"), &f.p.join(&run));
    let ev = format!("ev-{tag}.json");
    let mut a = ingest_args(&run, &ev);
    a.extend(["--operation".to_string(), op.to_string()]);
    let r = f.p.join(&run);
    let (code, said) = at_pause(f, "BUTTERFLY_INGEST_PAUSE", point, &args(&a), AtPause::Resume(Box::new(move || change(&r))))?;
    let ev = f.p.join(&ev);
    Ok((code, said, if code == 0 && ev.is_file() { json(&ev) } else { Value::Null }))
}

/// BIND-11, I06, I01 (F1, implemented in 7988a12), I04.12 ingest side
/// (G1→G2), and the G5–G8 transitions. Ingest uses only the bytes it
/// acquired and verified: a run file, the executable or the run's debug
/// information replaced after acquisition changes nothing analysed; the
/// output replaced before the write is replaced whole.
#[test]
fn bind11_i06_i01_ingest_uses_only_the_bytes_it_verified() {
    let mut s = Score::new("R2 acquired bytes");
    let Some(f) = fx("acquire", |_| {}) else { return };
    // I01 on a planned run (independent review of 7165f90, P2-2): the
    // operation init printed, collected under and given to ingest
    let pl = plan(&f, "out", "use");
    let op = pl.collect.iter().skip_while(|w| *w != "--operation").nth(1).cloned().expect("the planned collect names its operation");
    let (code, out) = f.run(&args(&pl.collect));
    assert_eq!(code, 0, "{out}");
    let (code, said0) = f.ingest("out", "ev.json", &["--operation", &op]);
    assert_eq!(code, 0, "{said0}");
    f.take_marks();
    let ev0 = json(&f.p.join("ev.json"));
    let control = measured(&ev0);
    let control_x = executions(&ev0);
    let rec = json(&f.p.join("out/run-record.json"));
    s.row("I01: the planned run's evidence links each test to its own execution of this run ID, ingest reports the operation, and the results carry the version map", || {
        let run = rec["run_id"].as_str().unwrap_or_default();
        ensure(rec["operation"] == op.as_str() && says(&said0, &format!("operation: {op}")), || format!("the operation is not reported: {said0}"))?;
        let ids: BTreeSet<String> = control_x.iter().map(|(_, x)| x["execution"].as_str().unwrap_or_default().to_string()).collect();
        ensure(control_x.len() == 2 && control_x.iter().all(|(_, x)| x["run"] == run) && ids == BTreeSet::from(["e1".to_string(), "e2".to_string()]), || format!("{control_x:?}"))?;
        let header: Value = serde_json::from_str(std::fs::read_to_string(f.p.join("out/results.jsonl")).unwrap().lines().next().unwrap_or("null")).unwrap_or(Value::Null);
        ensure(header["case_versions"].as_object().is_some_and(|m| !m.is_empty()), || format!("no version map in the results: {header}"))
    });
    let exe = f.p.join("build/sensor");
    let original = std::fs::read(&exe).unwrap();
    let other = other_executable(&f);
    let (code, out) = f.collect("out-b", &["--test", B]);
    assert_eq!(code, 0, "{out}");
    f.take_marks();
    s.row("precondition: the other executable's bytes and the other run's coverage differ", || {
        ensure(other != original, || "same executable bytes".into())?;
        ensure(std::fs::read(f.p.join("out-b/coverage.json")).unwrap() != std::fs::read(f.p.join("out/coverage.json")).unwrap(), || "same coverage".into())
    });
    // what a writer could put in: another run's coverage, the other
    // test's profile, and its export
    let swap_run = |run: &Path| {
        std::fs::copy(f.p.join("out-b/coverage.json"), run.join("coverage.json")).unwrap();
        let e2 = std::fs::read(profile_of(run, 1)).unwrap();
        replace_file(&profile_of(run, 0), &e2);
        let x2 = std::fs::read(run.join("executions/e2/coverage.json")).unwrap();
        replace_file(&run.join("executions/e1/coverage.json"), &x2);
        // and the verdicts: an outcome in the results, a JUnit failure count
        let results = std::fs::read_to_string(run.join("results.jsonl")).unwrap();
        replace_file(&run.join("results.jsonl"), results.replacen("\"outcome\":\"pass\"", "\"outcome\":\"fail\"", 1).as_bytes());
        let junit = std::fs::read_to_string(run.join("executions/e1/junit.xml")).unwrap();
        replace_file(&run.join("executions/e1/junit.xml"), junit.replacen("failures=\"0\"", "failures=\"1\"", 1).as_bytes());
    };
    s.row("precondition: the swap changes the results' outcome and the JUnit verdict", || {
        let t = f.p.join("out-swap-check");
        copy_dir(&f.p.join("out"), &t);
        swap_run(&t);
        for file in ["results.jsonl", "executions/e1/junit.xml"] {
            ensure(std::fs::read(t.join(file)).unwrap() != std::fs::read(f.p.join("out").join(file)).unwrap(), || format!("{file} unchanged by the swap"))?;
        }
        Ok(())
    });
    let untouched = |(code, said, ev): (i32, String, Value)| -> R {
        ensure(code == 0, || format!("exit {code}: {said}"))?;
        ensure(says(&said, "acquired"), || format!("I01: ingest does not say it verified acquired copies: {said}"))?;
        ensure(measured(&ev) == control, || format!("not the untouched run's measurement: {said}"))?;
        ensure(executions(&ev) == control_x, || format!("not the untouched run's execution links and verdicts: {:?}", executions(&ev)))?;
        ensure(says(&said, &format!("operation: {op}")), || format!("the operation is not reported: {said}"))?;
        inputs_are_the_records(&ev, &rec)
    };
    s.row("I06: run files replaced at acquired: the untouched run's evidence, its inputs the record's", || untouched(changed_at(&f, &op, "acquired", "i06", swap_run)?));
    s.row("BIND-11: run files replaced at verified: the untouched run's evidence, its inputs the record's", || untouched(changed_at(&f, &op, "verified", "bind11", swap_run)?));
    s.row("I06: the executable replaced by another executable (other mapping) at acquired: the untouched run's evidence", || {
        let r = changed_at(&f, &op, "acquired", "exe", |_| replace_file(&exe, &other));
        replace_file(&exe, &original);
        untouched(r?)
    });
    s.row("G5–G7: the executable and the run's debug information replaced at verified: the untouched run's evidence", || {
        let r = changed_at(&f, &op, "verified", "exe-dwarf", |run| {
            replace_file(&exe, &other);
            for (p, _) in tree(&run.join("symbols")) {
                replace_file(&p, b"not the debug information");
            }
        });
        replace_file(&exe, &original);
        untouched(r?)
    });
    s.row("G7→G8: the output replaced at before-write: the output is this run's evidence, whole", || {
        std::fs::write(f.p.join("ev-bw.json"), b"earlier").unwrap();
        let mut a = ingest_args("out", "ev-bw.json");
        a.extend(["--operation".to_string(), op.clone()]);
        let target = f.p.join("ev-bw.json");
        let (code, said) =
            at_pause(&f, "BUTTERFLY_INGEST_PAUSE", "before-write", &args(&a), AtPause::Resume(Box::new(|| std::fs::write(&target, b"replaced while paused").unwrap())))?;
        ensure(code == 0, || said.clone())?;
        let ev: Value = serde_json::from_slice(&std::fs::read(&target).unwrap()).map_err(|e| format!("the output is not whole evidence: {e}"))?;
        ensure(measured(&ev) == control && executions(&ev) == control_x, || said)?;
        inputs_are_the_records(&ev, &rec)
    });
    s.row("I04.12 (ingest side, G1→G2): a profile changed after the record is read, before acquisition: exit 3, named, nothing written", || {
        let (code, said, _) = changed_at(&f, &op, "record", "rec", |run| {
            let e2 = std::fs::read(profile_of(run, 1)).unwrap();
            replace_file(&profile_of(run, 0), &e2);
        })?;
        ensure(code == 3 && says(&said, "executions/e1|e1's profile") && !f.p.join("ev-rec.json").exists(), || format!("exit {code}: {said}"))
    });
    s.finish();
}

// ------------------------------------------------------------------ R5

/// I01, F1 (review of 38edb03, P1): ingest removes its own private copies
/// and nothing else. A lookalike folder in the same temporary folder -- the
/// private prefix, the PID of a process that has ended, an earlier report
/// inside -- is left whole after a successful ingest and after a refused
/// one, and no copy of ingest's own is left beside it.
#[test]
fn f1_ingest_removes_only_its_own_private_copies() {
    let mut s = Score::new("F1 cleanup");
    let Some((f, before)) = with_run("cleanup", |_| {}) else { return };
    let tmp = f.root().join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let mut ended = Command::new("true").spawn().unwrap();
    let pid = ended.id();
    ended.wait().unwrap();
    let look = tmp.join(format!("butterfly-ingest-{pid}-review-output"));
    std::fs::create_dir_all(look.join("report")).unwrap();
    std::fs::write(look.join("report/index.html"), "<p>an earlier report</p>").unwrap();
    std::fs::write(look.join("evidence.json"), &before).unwrap();
    let listing = |d: &Path| -> Vec<(PathBuf, Vec<u8>)> {
        let mut v = tree(d);
        let mut stack = vec![d.to_path_buf()];
        while let Some(x) = stack.pop() {
            for e in std::fs::read_dir(&x).into_iter().flatten().flatten() {
                if e.path().is_dir() {
                    v.push((e.path(), b"<folder>".to_vec()));
                    stack.push(e.path());
                }
            }
        }
        v.sort();
        v
    };
    let kept = listing(&tmp);
    copy_dir(&f.p.join("out"), &f.p.join("out-incomplete"));
    std::fs::remove_file(f.p.join("out-incomplete/results.jsonl")).unwrap();
    let t = tmp.display().to_string();
    s.row("positive control: paused at acquired, ingest's own private copy is in the temporary folder given, mode 0700", || {
        use std::os::unix::fs::PermissionsExt;
        let dir = f.root().join("pause-tmp");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let a = ingest_args("out", "ev-paused.json");
        let mut child = Command::new(env!("CARGO_BIN_EXE_butterfly"))
            .current_dir(&f.p)
            .args(&a)
            .env("TMPDIR", &tmp)
            .env("BUTTERFLY_INGEST_PAUSE", "acquired")
            .env("BUTTERFLY_COLLECT_PAUSE_DIR", &dir)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let start = Instant::now();
        while !dir.join("paused").exists() && start.elapsed() < Duration::from_secs(120) && child.try_wait().unwrap().is_none() {
            std::thread::sleep(Duration::from_millis(20));
        }
        let mine: Vec<PathBuf> = std::fs::read_dir(&tmp)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p != &look && p.file_name().unwrap().to_string_lossy().starts_with("butterfly-ingest-"))
            .collect();
        let modes: Vec<u32> = mine.iter().map(|p| std::fs::metadata(p).unwrap().permissions().mode() & 0o777).collect();
        std::fs::write(dir.join("resume"), "").unwrap();
        let st = child.wait().unwrap();
        ensure(dir.join("paused").exists(), || "never paused at acquired".into())?;
        ensure(mine.len() == 1 && modes == [0o700], || format!("ingest's copies in the folder given: {mine:?} {modes:?}"))?;
        ensure(st.success(), || format!("{st}"))?;
        ensure(listing(&tmp) == kept, || "the copy was left after the resumed ingest ended".into())
    });
    for (case, run, want) in [("a successful ingest", "out", 0), ("a refused ingest (a recorded file missing)", "out-incomplete", 3)] {
        s.row(&format!("{case}: the lookalike folder byte-identical, no private copy left"), || {
            let a = ingest_args(run, &format!("ev-{run}.json"));
            let (code, said) = bf_env(&f.p, &args(&a), &[("TMPDIR", &t)]);
            ensure(code == want, || format!("exit {code}, not {want}: {said}"))?;
            let now = listing(&tmp);
            ensure(now == kept, || format!("the temporary folder changed: {:?}", now.iter().map(|(p, _)| p).collect::<Vec<_>>()))
        });
    }
    s.finish();
}

/// The names in the project folder: what an interrupted command left.
fn names(p: &Path) -> BTreeSet<String> {
    std::fs::read_dir(p).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect()
}

/// I05.2, I05.3, I05.4 (F0 barriers, with F1): ingest killed at each of its
/// points: nothing published, the earlier evidence identical, and the next
/// ingest succeeds. The points are step boundaries: I05.3 ("after the first
/// artifact") is bracketed by `record` and `acquired`, I05.4 ("after the
/// first test") by `acquired` and `verified` (matrix §2.2).
#[test]
fn i05_an_interrupted_ingest_publishes_nothing() {
    let mut s = Score::new("I05 interrupted ingest");
    let Some((f, before)) = with_run("interrupt", |_| {}) else { return };
    for (case, point) in
        [("I05.3 (before the snapshot)", "record"), ("I05.3/I05.4 (snapshot taken)", "acquired"), ("I05.4 (validated)", "verified"), ("I05.2 (before the publish)", "before-write")]
    {
        s.row(&format!("{case}: killed at {point}: earlier evidence identical, nothing new in the project, the next ingest succeeds"), || {
            let left = names(&f.p);
            let a = ingest_args("out", "ev.json");
            let (code, said) = at_pause(&f, "BUTTERFLY_INGEST_PAUSE", point, &args(&a), AtPause::Kill)?;
            ensure(code == -1, || format!("not killed: {said}"))?;
            ensure(std::fs::read(f.p.join("ev.json")).unwrap() == before, || "the earlier evidence changed".into())?;
            ensure(names(&f.p) == left, || format!("left behind: {:?}", names(&f.p).difference(&left).collect::<Vec<_>>()))?;
            let (code, out) = f.ingest("out", &format!("ev-after-{point}.json"), &[]);
            ensure(code == 0, || out)
        });
    }
    s.finish();
}

/// The injection's own announcement: a build that has it always prints
/// `injected write failure: <file> after <n> bytes` when it injects (matrix
/// §2.2, F0). NOT REACHED only when it is absent: once it is there, a run
/// that goes on to succeed swallowed the failure, and fails. The failure
/// must be part-way (n > 0), and the refusal must name `file` in a line of
/// its own, not only in the announcement (independent review of 7165f90,
/// P2-3).
fn injected(code: i32, said: &str, file: &str) -> R {
    let Some(line) = said.lines().find(|l| l.contains("injected write failure") && l.contains(file)) else {
        return Err(Miss::NotReached(format!("the build has no injected write failure of {file} (exit {code}): {said}")));
    };
    ensure(code != 0, || format!("the injected failure was swallowed: exit 0: {said}"))?;
    let n: u64 = line
        .split(" after ")
        .nth(1)
        .and_then(|r| r.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .ok_or_else(|| format!("the failure says not after how many bytes: {line}"))?;
    ensure(n > 0, || format!("the failure came before any byte was written: {line}"))?;
    ensure(said.lines().any(|l| !l.contains("injected write failure") && l.contains(file)), || format!("no refusal names {file}: {said}"))
}

/// I12 (RED F5), G8: a write that fails part-way names the file, publishes
/// nothing, leaves the earlier run and evidence as they were, and a retry
/// into a fresh destination succeeds with this run while the earlier bytes
/// stay. Failures are injected by the debug-only
/// `BUTTERFLY_COLLECT_FAIL_WRITE` and `BUTTERFLY_INGEST_FAIL_WRITE`, which
/// fail after the first non-empty part of the write (NOT REACHED until they
/// exist). An output that cannot be opened is a real failure, of opening
/// only.
#[test]
fn i12_a_failed_write_names_the_file_and_publishes_nothing() {
    let mut s = Score::new("I12 failed writes");
    let Some((f, before)) = with_run("write-fail", |_| {}) else { return };
    let earlier = tree(&f.p.join("out"));
    let marks = f.marks.display().to_string();
    for (what, file) in [("results", "results.jsonl"), ("record", "run-record.json")] {
        s.row(&format!("collect: writing {file} fails part-way: named, nothing published, the earlier run unchanged; a retry succeeds"), || {
            let out = format!("out-fail-{what}");
            let a = collect_args(&f, &out);
            let (code, said) = bf_env(&f.p, &args(&a), &[("SENSOR_MARKS", &marks), ("BUTTERFLY_COLLECT_FAIL_WRITE", what)]);
            injected(code, &said, file)?;
            ensure(says(&said, "nothing was published|Nothing was published"), || said.clone())?;
            ensure(nothing_published(&f.p, &out), || "something was left".into())?;
            ensure(tree(&f.p.join("out")) == earlier, || "the earlier run changed".into())?;
            let (code, said) = f.collect(&format!("{out}-retry"), &[]);
            f.take_marks();
            ensure(code == 0 && f.p.join(format!("{out}-retry/run-record.json")).is_file(), || format!("the retry: exit {code}: {said}"))?;
            ensure(tree(&f.p.join("out")) == earlier, || "the earlier run changed after the retry".into())?;
            ensure(std::fs::read(f.p.join("ev.json")).unwrap() == before, || "the earlier evidence changed".into())
        });
    }
    // earlier evidence of another run: distinguishable from what the failed
    // write would have published
    let (code, out) = f.collect("out-old", &[]);
    assert_eq!(code, 0, "{out}");
    f.take_marks();
    let (code, out) = f.ingest("out-old", "ev-inj.json", &[]);
    assert_eq!(code, 0, "{out}");
    let old = std::fs::read(f.p.join("ev-inj.json")).unwrap();
    let old_run = json(&f.p.join("out-old/run-record.json"))["run_id"].as_str().unwrap().to_string();
    let run = json(&f.p.join("out/run-record.json"))["run_id"].as_str().unwrap().to_string();
    assert_ne!(old_run, run);
    s.row(
        "ingest (G8): writing the evidence fails part-way: the output named, the earlier evidence (another run) identical, no partial file; a retry into a fresh file is this run",
        || {
            let left = names(&f.p);
            let a = ingest_args("out", "ev-inj.json");
            let (code, said) = bf_env(&f.p, &args(&a), &[("BUTTERFLY_INGEST_FAIL_WRITE", "evidence")]);
            let r = injected(code, &said, "ev-inj.json");
            if code == 0 {
                std::fs::write(f.p.join("ev-inj.json"), &old).unwrap();
            }
            r?;
            ensure(std::fs::read(f.p.join("ev-inj.json")).unwrap() == old, || "the earlier evidence changed".into())?;
            ensure(names(&f.p) == left, || format!("left behind: {:?}", names(&f.p).difference(&left).collect::<Vec<_>>()))?;
            let (code, said) = f.ingest("out", "ev-retry.json", &[]);
            ensure(code == 0, || format!("the retry: {said}"))?;
            let ev = json(&f.p.join("ev-retry.json"));
            ensure([A, B].iter().all(|t| link(&ev, t).is_some_and(|(r, _)| r == run)), || format!("the retry is not this run: {}", ev["tests"]))?;
            ensure(std::fs::read(f.p.join("ev-inj.json")).unwrap() == old, || "the earlier evidence changed after the retry".into())
        },
    );
    s.row("ingest: the output cannot be opened (a read-only folder; a failure to open, not part-way): the output named, the earlier evidence identical", || {
        use std::os::unix::fs::PermissionsExt;
        let ro = f.p.join("ro");
        std::fs::create_dir_all(&ro).unwrap();
        std::fs::write(ro.join("ev.json"), &old).unwrap();
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
        let (code, said) = f.ingest("out", "ro/ev.json", &[]);
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();
        ensure(code != 0 && says(&said, "ro/ev.json"), || format!("exit {code}: {said}"))?;
        ensure(std::fs::read(ro.join("ev.json")).unwrap() == old, || "the earlier evidence changed".into())
    });
    s.finish();
}

/// I13 (RED F6) and I05.1 (CARRIED + RED F12, F0 `sealed`): a planted
/// profile, and a collection killed before it published (C3→C5 and
/// C4→C5), beside an earlier run and evidence that must stay as they were.
#[test]
fn i13_i05_1_a_planted_profile_and_an_unfinished_collection() {
    let mut s = Score::new("I13 / I05.1");
    let Some((f, before)) = with_run("planted", |_| {}) else { return };
    let earlier = tree(&f.p.join("out"));
    let unchanged = || -> R {
        ensure(std::fs::read(f.p.join("ev.json")).unwrap() == before, || "the earlier evidence changed".into())?;
        ensure(tree(&f.p.join("out")) == earlier, || "the earlier run changed".into())
    };
    s.row("I13: a profile put in e2's folder before e2 starts: refused, the file named, nothing published", || {
        let a = collect_args(&f, "out-i13");
        let (code, said) = at_pause(
            &f,
            "BUTTERFLY_COLLECT_PAUSE",
            "after-e1",
            &args(&a),
            AtPause::Resume(Box::new(|| {
                let st = staging(&f.p, "out-i13").unwrap();
                std::fs::create_dir_all(st.join("executions/e2")).unwrap();
                std::fs::copy(staged_profile(&st.join("executions/e1")), st.join("executions/e2/old.profraw")).unwrap();
            })),
        )?;
        ensure(code != 0 && says(&said, "old.profraw|executions/e2") && nothing_published(&f.p, "out-i13"), || format!("exit {code}: {said}"))?;
        unchanged()
    });
    f.take_marks();
    // a kill at `point`: the leftover is named unfinished by the next
    // collect and refused by ingest, and the earlier run and evidence stay
    let killed = |point: &str, out: &str, sealed: bool| -> R {
        let a = collect_args(&f, out);
        let (code, said) = at_pause(&f, "BUTTERFLY_COLLECT_PAUSE", point, &args(&a), AtPause::Kill)?;
        ensure(code == -1, || said.clone())?;
        f.take_marks();
        let left = staging(&f.p, out).ok_or("the kill left no unfinished folder")?;
        ensure(!f.p.join(out).exists(), || "a run was published".into())?;
        if sealed {
            ensure(left.join("run-record.json").is_file(), || "precondition: the record was sealed before the kill".into())?;
        }
        let name = left.file_name().unwrap().to_string_lossy().into_owned();
        let (code, said) = f.ingest(&left.display().to_string(), "ev-left.json", &[]);
        ensure(code == 3 && says(&said, "unfinished") && !f.p.join("ev-left.json").exists(), || format!("ingest of {name}: exit {code}: {said}"))?;
        unchanged()?;
        // the restart into the same output (independent review of 7165f90,
        // P2-4): a fresh run is published, nothing of the leftover in it,
        // and the leftover stays, named
        let left_ids: BTreeSet<String> = tree(&left).into_iter().map(|(_, b)| sha_hex(&b)).collect();
        let left_run =
            std::fs::read(left.join("run-record.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v["run_id"].as_str().map(str::to_string));
        let (code, said) = f.collect(out, &[]);
        let marks = f.take_marks();
        ensure(code == 0 && says(&said, &name) && says(&said, "unfinished"), || format!("exit {code}: the leftover {name} is not named as unfinished: {said}"))?;
        // the restart ran each test exactly once (re-review of c5f8269, P2)
        ensure(marks == ["nominal", "fault"], || format!("the restart's test bodies: {marks:?}"))?;
        let rec = f.p.join(out).join("run-record.json");
        ensure(rec.is_file(), || "the restart published no run".into())?;
        let run = json(&rec)["run_id"].as_str().unwrap_or_default().to_string();
        ensure(!run.is_empty(), || "the restarted run has no ID".into())?;
        ensure(left_run.as_deref() != Some(run.as_str()), || "the restart published the leftover's run".into())?;
        let profiles = profile_digests(&f.p.join(out));
        ensure(!profiles.is_empty(), || "the restarted run records no profile".into())?;
        ensure(profiles.iter().all(|d| !left_ids.contains(d)), || "the published run holds a profile of the leftover".into())?;
        // and it is a usable run: ingested into a fresh destination, each
        // test linked to its own execution of this ID
        let ev = format!("ev-{out}-restart.json");
        let (code, said) = f.ingest(out, &ev, &[]);
        ensure(code == 0, || format!("the restarted run does not ingest: exit {code}: {said}"))?;
        let e = json(&f.p.join(&ev));
        for (t, x) in [(A, "e1"), (B, "e2")] {
            ensure(link(&e, t) == Some((run.clone(), x.to_string())), || format!("{t} is not linked to {run}/{x}: {:?}", link(&e, t)))?;
        }
        ensure(left.is_dir(), || "the leftover was consumed".into())?;
        unchanged()
    };
    s.row("I05.1 (C3): collect killed after e1: the leftover is named unfinished, ingest refuses it as unfinished, a restart into the same output publishes a fresh run, the earlier run and evidence identical", || {
        killed("after-e1", "out-killed", false)
    });
    s.row("I05.1 (C4→C5): collect killed after the record is sealed, before it is published: the same", || killed("sealed", "out-sealed", true));
    // the publication receipt (review of d27eee8, P1; the reviewer's
    // receipt probe): a completed run moved or copied keeps its receipt; a
    // collection killed between the rename and the receipt is no run under
    // any name, nor with another run's receipt; and a retry whose output
    // folder is replaced by that leftover before its receipt neither
    // receipts the leftover nor claims success
    let id = |dir: &Path| json(&dir.join("run-record.json"))["run_id"].as_str().unwrap_or_default().to_string();
    // a folder's files by their path inside it, so a moved folder compares
    let rel = |dir: &Path| tree(dir).into_iter().map(|(p, b)| (p.strip_prefix(dir).unwrap().to_path_buf(), b)).collect::<Vec<_>>();
    s.row("I05.1 (receipt): a published run copied and moved for review is ingested with its own links", || {
        let ok = id(&f.p.join("out"));
        copy_dir(&f.p.join("out"), &f.p.join("out-moved"));
        let (c, msg) = f.ingest("out-moved", "ev-moved.json", &[]);
        ensure(c == 0, || msg.clone())?;
        let e = json(&f.p.join("ev-moved.json"));
        ensure([A, B].iter().all(|t| link(&e, t).is_some_and(|(r, _)| r == ok)), || format!("{:?} {:?}", link(&e, A), link(&e, B)))?;
        unchanged()
    });
    let refused = |folder: &str| -> R {
        let (code, reason) = f.ingest(folder, "ev.json", &[]);
        ensure(code == 3 && says(&reason, "unfinished"), || format!("{folder}: exit {code}: {reason}"))?;
        unchanged()
    };
    s.row(
        "I05.1 (C5, renamed→receipt): killed after the rename, before the receipt: refused as unfinished moved, copied, and with another run's receipt; a retry whose output is replaced by it at the same point fails, writes no receipt into it, and it stays refused and byte-identical; a plain retry publishes and ingests under its own ID",
        || {
            let a = collect_args(&f, "out-retry");
            let (c, said) = at_pause(&f, "BUTTERFLY_COLLECT_PAUSE", "renamed", &args(&a), AtPause::Kill)?;
            ensure(c == -1, || said.clone())?;
            f.take_marks();
            let retry = f.p.join("out-retry");
            let interrupted = id(&retry);
            ensure(!interrupted.is_empty() && !retry.join("published.json").exists(), || "precondition: renamed, no receipt".into())?;
            std::fs::rename(&retry, f.p.join("out-before")).unwrap();
            copy_dir(&f.p.join("out-before"), &f.p.join("out-copy-left"));
            refused("out-before")?;
            refused("out-copy-left")?;
            std::fs::copy(f.p.join("out/published.json"), f.p.join("out-copy-left/published.json")).unwrap();
            refused("out-copy-left")?;
            let before = rel(&f.p.join("out-before"));
            let (c, msg) = at_pause(
                &f,
                "BUTTERFLY_COLLECT_PAUSE",
                "renamed",
                &args(&a),
                AtPause::Resume(Box::new(|| {
                    std::fs::rename(&retry, f.p.join("out-new")).unwrap();
                    std::fs::rename(f.p.join("out-before"), &retry).unwrap();
                })),
            )?;
            f.take_marks();
            ensure(c != 0 && says(&msg, "no longer the folder"), || format!("the retry claimed success over a replaced folder: exit {c}: {msg}"))?;
            ensure(!retry.join("published.json").exists() && rel(&retry) == before, || "the leftover was written to".into())?;
            ensure(id(&retry) == interrupted, || "precondition: the leftover is at the output".into())?;
            refused("out-retry")?;
            // a plain retry into a fresh output
            let (c, said) = f.collect("out-retry2", &[]);
            f.take_marks();
            ensure(c == 0, || said.clone())?;
            let run = id(&f.p.join("out-retry2"));
            ensure(run != interrupted, || "the retry is the leftover's run".into())?;
            let (c, said) = f.ingest("out-retry2", "ev-retry2.json", &[]);
            ensure(c == 0, || said.clone())?;
            let e = json(&f.p.join("ev-retry2.json"));
            ensure([A, B].iter().all(|t| link(&e, t).is_some_and(|(r, _)| r == run)), || format!("{:?} {:?}", link(&e, A), link(&e, B)))?;
            unchanged()
        },
    );
    s.finish();
}

/// I14 (RED F7): the open record, written before the first test (F7 writes
/// it before the `listed` barrier), holds the pre-run identities; the
/// closed record names its digest; a change to it during the run (C2→C4)
/// or after (C5→G1) is refused.
#[test]
fn i14_the_open_record_precedes_the_first_test_and_binds_the_closed_one() {
    let mut s = Score::new("I14 open record");
    let Some(f) = fx("open-record", |_| {}) else { return };
    let opened = std::cell::RefCell::new(None::<(Vec<u8>, Vec<String>)>);
    let a = collect_args(&f, "out");
    let r = at_pause(
        &f,
        "BUTTERFLY_COLLECT_PAUSE",
        "listed",
        &args(&a),
        AtPause::Resume(Box::new(|| {
            let st = staging(&f.p, "out");
            let bytes = st.and_then(|st| std::fs::read(st.join("run-record.open.json")).ok());
            *opened.borrow_mut() = bytes.map(|b| (b, f.take_marks()));
        })),
    );
    s.row("the collection ran", move || {
        let (code, said) = r?;
        ensure(code == 0, || said)
    });
    let rec = f.p.join("out/run-record.json");
    s.row("before test 1: run-record.open.json holds schema, run ID, revision, cleanliness, executable digest and operation, and no test has run", || {
        let o = opened.borrow();
        let (b, marks) = o.as_ref().ok_or("no open record in the staging folder before test 1")?;
        ensure(marks.is_empty(), || format!("a test ran before the open record: {marks:?}"))?;
        let v: Value = serde_json::from_slice(b).map_err(|e| format!("not JSON: {e}"))?;
        for k in ["schema", "run_id", "source", "build", "operation"] {
            ensure(v.get(k).is_some(), || format!("no {k}: {v}"))?;
        }
        ensure(v["source"].get("revision").is_some() && v["source"].get("clean").is_some(), || format!("{v}"))?;
        let exe = sha_hex(&std::fs::read(f.p.join("build/sensor")).unwrap());
        ensure(v["build"]["executable_sha256"] == exe.as_str(), || format!("the open record's executable digest is not build/sensor's ({exe}): {v}"))
    });
    s.row("the closed record names the open record's digest and closes over it, and both agree on run ID, revision and executable", || {
        let o = opened.borrow();
        let (b, _) = o.as_ref().ok_or("no open record")?;
        let c = json(&rec);
        let v: Value = serde_json::from_slice(b).unwrap();
        ensure(c["opened_sha256"] == sha_hex(b) && f.p.join("out/run-record.open.json").is_file(), || format!("{}", c["opened_sha256"]))?;
        let mut body = c.clone();
        body.as_object_mut().unwrap().remove("closure_sha256");
        ensure(c["closure_sha256"] == sha_hex(&serde_json::to_vec(&body).unwrap()), || "the closure digest does not cover the record as written".into())?;
        ensure(c["run_id"] == v["run_id"] && c["source"]["revision"] == v["source"]["revision"] && c["build"]["executable_sha256"] == v["build"]["executable_sha256"], || {
            "open and closed records disagree".into()
        })
    });
    s.row("C5→G1: the open record changed after the run closed: ingest refuses, naming it", || {
        let open = f.p.join("out/run-record.open.json");
        ensure(open.is_file(), || "the run has no open record".into())?;
        let (code, out) = f.ingest("out", "ev.json", &[]);
        ensure(code == 0, || out)?;
        let before = std::fs::read(f.p.join("ev.json")).unwrap();
        let mut v = json(&open);
        v["note"] = "changed".into();
        write_json(&open, &v);
        refused_whole(&f, "out", &before, "run-record.open.json|open record")
    });
    f.take_marks();
    s.row("C2→C4: the open record changed during the run (after e1): collect publishes nothing and names it", || {
        let a = collect_args(&f, "out-c2");
        let (code, said) = at_pause(
            &f,
            "BUTTERFLY_COLLECT_PAUSE",
            "after-e1",
            &args(&a),
            AtPause::Resume(Box::new(|| {
                let Some(open) = staging(&f.p, "out-c2").map(|st| st.join("run-record.open.json")).filter(|p| p.is_file()) else { return };
                let mut v = json(&open);
                v["note"] = "changed during the run".into();
                write_json(&open, &v);
            })),
        )?;
        ensure(code != 0 && says(&said, "run-record.open.json|open record") && nothing_published(&f.p, "out-c2"), || format!("exit {code}: {said}"))
    });
    s.finish();
}

/// The executable's binary ID (the GNU build ID on Linux), as llvm-readelf
/// prints it; None where there is none (Mach-O profiles carry none).
fn build_id(f: &Fx) -> Option<Vec<u8>> {
    let o = Command::new(f.llvm.join("llvm-readelf")).args(["-n", "build/sensor"]).current_dir(&f.p).output().ok()?;
    let text = String::from_utf8_lossy(&o.stdout);
    let hex = text.lines().find_map(|l| l.trim().strip_prefix("Build ID: "))?.trim().to_string();
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok()).collect()
}

/// I04.21 (RED F9): a profile whose binary ID is not the executable's, in a
/// record re-closed to match it, is refused whole and named. Where profiles
/// carry no binary ID (macOS), NOT REACHED, and said.
#[test]
fn i04_21_a_profile_of_another_binary_id_is_refused() {
    let mut s = Score::new("I04.21");
    let Some((f, before)) = with_run("binary-id", |_| {}) else { return };
    s.row("e1's profile carries another binary ID (record re-closed): exit 3, named, earlier evidence unchanged", || {
        let id = build_id(&f).ok_or_else(|| Miss::NotReached("the executable has no binary ID on this platform (Mach-O): the Linux lane runs this row".into()))?;
        copy_dir(&f.p.join("out"), &f.p.join("out-id"));
        let run = f.p.join("out-id");
        let p = profile_of(&run, 0);
        let mut b = std::fs::read(&p).unwrap();
        let at = b.windows(id.len()).position(|w| w == id.as_slice()).ok_or_else(|| Miss::NotReached("the profile does not carry the binary ID".into()))?;
        b[at] ^= 0xff;
        replace_file(&p, &b);
        edit_reclosed(&run, |r, v| redigest(r, &mut v["executions"][0]["profiles"][0]));
        refused_whole(&f, "out-id", &before, "binary ID|executions/e1|e1's profile")
    });
    s.finish();
}

// ------------------------------------------------------------------ R4

/// One collection of fixture S changed by `after` (run after it is built
/// and committed): its record, what ingest said and the evidence. A setup
/// that fails is NOT REACHED for the row it serves, never a panic that
/// takes the rows after it.
fn collected(tag: &str, after: impl FnOnce(&Fx)) -> Result<(Fx, Value, String, Value), Miss> {
    let f = fx(tag, |_| {}).ok_or_else(|| Miss::NotReached("no fixture".into()))?;
    after(&f);
    let (code, out) = f.collect("out", &[]);
    if code != 0 {
        return Err(Miss::NotReached(format!("setup: collect exited {code}: {out}")));
    }
    let rec = json(&f.p.join("out/run-record.json"));
    let (code, said) = f.ingest("out", "ev.json", &[]);
    if code != 0 {
        return Err(Miss::NotReached(format!("setup: ingest exited {code}: {said}")));
    }
    let ev = json(&f.p.join("ev.json"));
    f.take_marks();
    Ok((f, rec, said, ev))
}

/// `c` as the report page can hold it: JSON-escaped (the evidence it
/// embeds) or HTML-escaped (its text).
fn in_page(html: &str, c: &str) -> bool {
    let j = serde_json::to_string(c).unwrap();
    let h = c.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;");
    html.contains(&j[1..j.len() - 1]) || html.contains(&h)
}

/// R4: the run is diagnostic, says so at ingest, and names `what` in its
/// record, the evidence's caveats (what the viewer shows), the trace and
/// the report. The report always embeds the sources' paths, so what is
/// looked for there is the caveat that names `what`, not the name alone.
fn diagnostic_naming(f: &Fx, rec: &Value, said: &str, ev: &Value, what: &str) -> R {
    let withheld = rec["credit"]["withheld"].to_string();
    ensure(says(&withheld, what), || format!("the record does not name {what}: {withheld}"))?;
    diagnostic_shown(f, rec["run_id"].as_str().unwrap_or_default(), said, ev, what)
}

/// The run `run` is shown diagnostic for `what` (review of 38edb03, P2):
/// at ingest, in the evidence's caveats and the report, and in the trace,
/// which must read this run and give it the explicit unbound state, with
/// each of the two tests present and not credited. A failed or empty trace
/// fails.
fn diagnostic_shown(f: &Fx, run: &str, said: &str, ev: &Value, what: &str) -> R {
    ensure(says(said, "is diagnostic"), || format!("ingest: {said}"))?;
    ensure(reach(ev, A).is_none() && reach(ev, B).is_none(), || "a test of a diagnostic run has reach".into())?;
    let named: Vec<String> = ev["provenance"]["caveats"].as_array().into_iter().flatten().filter_map(|c| c.as_str()).filter(|c| says(c, what)).map(str::to_string).collect();
    ensure(!named.is_empty(), || format!("the evidence's caveats do not name {what}: {}", caveats(ev)))?;
    let rep = trace(f, "ev.json")?;
    let r = rep["runs"].as_array().and_then(|rs| rs.iter().find(|x| x["id"] == run)).ok_or_else(|| format!("the trace did not read run {run}: {}", rep["runs"]))?;
    ensure(r["unbound"].is_string(), || format!("the trace binds the diagnostic run: {r}"))?;
    for t in [A, B] {
        let xs: Vec<&Value> = rep["executions"].as_array().into_iter().flatten().filter(|x| x["test"] == t).collect();
        ensure(!xs.is_empty(), || format!("the trace has no execution of {t}: {}", rep["executions"]))?;
        ensure(xs.iter().all(|x| x["credit"] != "credited"), || format!("trace credits {t}"))?;
    }
    let (c, out) = f.run(&["requirements", "claims/before.yaml", "-o", "diag-req.json"]);
    ensure(c == 0, || out)?;
    let (cc, cout, cerr) = bf_split(&f.p, &["claims", "ev.json", "--requirements", "diag-req.json", "--json"]);
    let claims: Value = serde_json::from_str(&cout).map_err(|e| format!("claims gave no report (exit {cc}, {e}): {cerr}"))?;
    ensure(claims["agreed"].as_array().is_some_and(Vec::is_empty), || format!("claims agree on a diagnostic run: {claims}"))?;
    let (code, out) = f.run(&["report", "ev.json", "-o", "report.html"]);
    ensure(code == 0, || out)?;
    let html = std::fs::read_to_string(f.p.join("report.html")).unwrap();
    ensure(named.iter().any(|c| in_page(&html, c)), || format!("the report does not show the caveat naming {what}: {named:?}"))
}

/// init's warning, before any build, that the configuration is not
/// committed.
const COMMIT_FIRST: &str = "commit it before collecting";

/// V04.01, V04.06, V04.11 (RED F3), V04.02, V04.03 (RED F13: the reason
/// names the changed path; today it says only that the sources differed
/// from the commit), V04.05, V04.08, V06 (TEST), V04.04 everywhere
/// (CARRIED + TEST), V04.17 (TEST, else F13), V05 and F3 controls (TEST),
/// and init's warning before the build for V04.01–03 (TEST).
#[test]
fn v04_a_run_without_committed_sources_and_configuration_is_diagnostic_everywhere() {
    let mut s = Score::new("R4 revision and cleanliness");
    type Case = (&'static str, &'static str, Box<dyn Fn(&Fx)>, &'static str);
    let cases: Vec<Case> = vec![
        (
            "V04.01",
            "untracked configuration",
            Box::new(|f: &Fx| {
                git(&f.p, &["rm", "--cached", "-q", "butterfly.toml"]);
                git(&f.p, &["commit", "-qm", "untrack the configuration"]);
            }),
            "butterfly.toml",
        ),
        (
            "V04.02",
            "unstaged configuration",
            Box::new(|f: &Fx| {
                std::fs::write(f.p.join("butterfly.toml"), std::fs::read_to_string(f.p.join("butterfly.toml")).unwrap() + "# local\n").unwrap();
            }),
            "butterfly.toml",
        ),
        (
            "V04.03",
            "staged configuration",
            Box::new(|f: &Fx| {
                std::fs::write(f.p.join("butterfly.toml"), std::fs::read_to_string(f.p.join("butterfly.toml")).unwrap() + "# local\n").unwrap();
                git(&f.p, &["add", "butterfly.toml"]);
            }),
            "butterfly.toml",
        ),
        ("V04.04", "edited controller (everywhere a status is shown)", Box::new(|f: &Fx| edit(&f.p, "src/controller.c", "value < 0", "value < 0 /* edited */")), "controller.c"),
        (
            "V04.04",
            "edited and rebuilt, not committed",
            Box::new(|f: &Fx| {
                edit(&f.p, "src/controller.c", "value < 0", "value < 0 /* edited, rebuilt */");
                sh(&f.p, "cmake", &["--build", "build"]);
            }),
            "differed from commit|src/controller.c",
        ),
        (
            "V04.05",
            "staged source change",
            Box::new(|f: &Fx| {
                edit(&f.p, "src/controller.c", "value < 0", "value < 0 /* staged */");
                git(&f.p, &["add", "src/controller.c"]);
            }),
            "controller.c",
        ),
        ("V04.06", "untracked source file", Box::new(|f: &Fx| std::fs::write(f.p.join("src/extra.c"), "int extra(void) { return 0; }\n").unwrap()), "src/extra.c"),
        ("V04.08", "no Git metadata", Box::new(|f: &Fx| std::fs::remove_dir_all(f.p.join(".git")).unwrap()), "not in a Git repository"),
        (
            "V04.11",
            "untracked non-ignored build output",
            Box::new(|f: &Fx| {
                let gi = std::fs::read_to_string(f.p.join(".gitignore")).unwrap().replace("build/\n", "");
                std::fs::write(f.p.join(".gitignore"), gi).unwrap();
                git(&f.p, &["commit", "-qam", "stop ignoring build"]);
            }),
            "build/",
        ),
        (
            "V06",
            "a tracked file inside an ignored folder, edited",
            Box::new(|f: &Fx| {
                std::fs::create_dir_all(f.p.join("gen")).unwrap();
                std::fs::write(f.p.join("gen/tracked.h"), "#define GEN 1\n").unwrap();
                git(&f.p, &["add", "-f", "gen/tracked.h"]);
                std::fs::write(f.p.join(".gitignore"), std::fs::read_to_string(f.p.join(".gitignore")).unwrap() + "gen/\n").unwrap();
                git(&f.p, &["commit", "-qam", "a tracked file in an ignored folder"]);
                std::fs::write(f.p.join("gen/tracked.h"), "#define GEN 2\n").unwrap();
            }),
            // V06 asks only that ownership wins: the run is diagnostic
            "differed from commit|gen/tracked.h",
        ),
    ];
    for (id, what, after, named) in cases {
        let tag = format!("v-{}", id.to_lowercase().replace('.', "-"));
        let extra = if id == "V04.11" { " and says to ignore or remove it" } else { "" };
        let setup = collected(&tag, |f| after(f));
        s.row(&format!("{id}: {what}: diagnostic, named in the record, at ingest, in the caveats, the trace and the report{extra}"), || {
            let (f, rec, said, ev) = setup.as_ref().map_err(|m| {
                Miss::NotReached(format!(
                    "setup: {}",
                    match m {
                        Miss::Fail(t) | Miss::NotReached(t) => t,
                    }
                ))
            })?;
            diagnostic_naming(f, rec, said, ev, named)?;
            if id == "V04.11" {
                ensure(says(&rec["credit"]["withheld"].to_string(), ".gitignore|ignore it|remove it"), || format!("{}", rec["credit"]["withheld"]))?;
            }
            Ok(())
        });
        if ["V04.01", "V04.02", "V04.03"].contains(&id) {
            s.row(&format!("{id}: init warns before the build that the configuration must be committed first"), || {
                let (f, ..) = setup.as_ref().map_err(|_| Miss::NotReached("setup failed".into()))?;
                let (_, said) = f.run(&["init", "--build", "build", "--out", "out-warn", "--trace", "use", "--preview"]);
                ensure(says(&said, COMMIT_FIRST), || said)
            });
        }
    }
    s.row("V04.10: the sources committed after the run (the run is of the previous revision): diagnostic at ingest, in the caveats, the trace and the report; no reach", || {
        let f = fx("v-04-10", |_| {}).ok_or_else(|| Miss::NotReached("no fixture".into()))?;
        let (code, out) = f.collect("out", &[]);
        ensure(code == 0, || out)?;
        let rec = json(&f.p.join("out/run-record.json"));
        edit(&f.p, "src/controller.c", "value < 0", "value < 0 /* committed after the run */");
        git(&f.p, &["commit", "-qam", "a later revision"]);
        let (code, said) = f.ingest("out", "ev.json", &[]);
        ensure(code == 0, || format!("exit {code}: {said}"))?;
        let ev = json(&f.p.join("ev.json"));
        diagnostic_shown(&f, rec["run_id"].as_str().unwrap_or_default(), &said, &ev, "the sources are at commit")
    });
    s.row("V04.17: a source edited after the run, before the import: diagnostic at ingest, the file named, no reach", || {
        let f = fx("v-04-17", |_| {}).ok_or_else(|| Miss::NotReached("no fixture".into()))?;
        let (code, out) = f.collect("out", &[]);
        ensure(code == 0, || out)?;
        edit(&f.p, "src/controller.c", "value < 0", "value < 0 /* edited after the run */");
        let (code, said) = f.ingest("out", "ev.json", &[]);
        ensure(code == 0 || code == 3, || said.clone())?;
        if code == 0 {
            let ev = json(&f.p.join("ev.json"));
            ensure(reach(&ev, A).is_none() && reach(&ev, B).is_none(), || "reach from sources edited after the run".into())?;
        }
        ensure(says(&said, "src/controller.c|controller.c"), || format!("the file is not named: {said}"))
    });
    s.row("V05 control: only ignored outputs change during the build and the tests: eligible, both tests reach", || {
        let (_, rec, said, ev) = collected("v05", |f| std::fs::write(f.p.join("build/generated.txt"), "made by the build\n").unwrap())?;
        ensure(rec["credit"]["withheld"] == json!([]) && !says(&said, "is diagnostic") && reach(&ev, A).is_some() && reach(&ev, B).is_some(), || {
            format!("{}: {said}", rec["credit"]["withheld"])
        })
    });
    s.row("F3 control: an untracked source file that is ignored: eligible, both tests reach", || {
        let (_, rec, said, ev) = collected("f3-ignored", |f| {
            std::fs::write(f.p.join(".gitignore"), std::fs::read_to_string(f.p.join(".gitignore")).unwrap() + "src/scratch.c\n").unwrap();
            git(&f.p, &["commit", "-qam", "ignore a scratch source"]);
            std::fs::write(f.p.join("src/scratch.c"), "int scratch(void) { return 0; }\n").unwrap();
        })?;
        ensure(rec["credit"]["withheld"] == json!([]) && !says(&said, "is diagnostic") && reach(&ev, A).is_some() && reach(&ev, B).is_some(), || {
            format!("{}: {said}", rec["credit"]["withheld"])
        })
    });
    s.finish();
}

/// V04.09 (TEST): the Git metadata gone after the run: the revision cannot
/// be established at ingest, nothing is credited, and it says why.
#[test]
fn v04_09_an_unknown_revision_at_ingest_credits_nothing() {
    let mut s = Score::new("V04.09");
    let Some(f) = fx("unknown-rev", |_| {}) else { return };
    let (code, out) = f.collect("out", &[]);
    assert_eq!(code, 0, "{out}");
    std::fs::rename(f.p.join(".git"), f.p.join("git-away")).unwrap();
    s.row("ingest after the Git metadata is gone: no reach, and the reason names the revision", || {
        let (code, said) = f.ingest("out", "ev.json", &[]);
        ensure(code == 0 || code == 3, || said.clone())?;
        if code == 0 {
            let ev = json(&f.p.join("ev.json"));
            ensure(reach(&ev, A).is_none() && reach(&ev, B).is_none(), || "reach without a known revision".into())?;
        }
        ensure(says(&said, "revision|commit is not known|not established"), || said)
    });
    std::fs::rename(f.p.join("git-away"), f.p.join(".git")).unwrap();
    s.finish();
}

/// The lines of `text` from the first holding `heading` to the next blank
/// line: one block of a report.
fn block<'a>(text: &'a str, heading: &str) -> Option<Vec<&'a str>> {
    let mut lines = text.lines().skip_while(|l| !l.contains(heading));
    let first = lines.next()?;
    Some(std::iter::once(first).chain(lines.take_while(|l| !l.trim().is_empty())).collect())
}

/// V04.22 (RED F10): `butterfly.toml` rewritten after the run: trace check
/// on the earlier evidence says the project changed, naming the file in
/// that block, and credits nothing tied to the version. The sensor
/// fixture's trace already exits 3 on ordinary gaps, so the block is what
/// is scored, against a control taken before the rewrite.
#[test]
fn v04_22_a_configuration_rewritten_after_the_run_is_a_project_change() {
    let mut s = Score::new("V04.22");
    let Some((f, _)) = with_run("config-rewritten", |_| {}) else { return };
    let check = || {
        let (code, out, err) = bf_split(&f.p, &["trace", "check", "--evidence", "ev.json"]);
        (code, format!("{out}{err}"))
    };
    s.row("control: before the rewrite, no project change is reported, and the run's tests are credited", || {
        let (_, all) = check();
        ensure(!says(&all, "Project changes detected"), || all)?;
        let rep = trace(&f, "ev.json")?;
        ensure(rep["executions"].as_array().into_iter().flatten().any(|x| x["credit"] == "credited"), || format!("{}", rep["executions"]))
    });
    std::fs::write(f.p.join("butterfly.toml"), std::fs::read_to_string(f.p.join("butterfly.toml")).unwrap() + "# rewritten by a plan\n").unwrap();
    git(&f.p, &["commit", "-qam", "the plan rewrote the configuration"]);
    s.row("after the rewrite: the Project changes detected block names butterfly.toml", || {
        let (code, all) = check();
        let b = block(&all, "Project changes detected").ok_or_else(|| format!("exit {code}, no project change reported: {all}"))?;
        ensure(b.iter().any(|l| l.contains("butterfly.toml")), || format!("the block does not name butterfly.toml: {b:?}"))
    });
    s.row("after the rewrite: no execution is credited (no version-tied credit)", || {
        let rep = trace(&f, "ev.json")?;
        ensure(rep["executions"].as_array().into_iter().flatten().all(|x| x["credit"] != "credited"), || format!("{}", rep["executions"]))
    });
    s.finish();
}

/// The `next` commands init printed.
fn next_commands(said: &str) -> Vec<String> {
    said.lines().filter_map(|l| l.strip_prefix("next       ")).map(str::to_string).collect()
}

/// init's configuration digest, printed by a preview.
fn config_digest(said: &str) -> Option<String> {
    said.lines().find_map(|l| l.strip_prefix("configuration ")).map(|d| d.trim().to_string()).filter(|d| d.starts_with("sha256:") && d.len() == 71)
}

/// The JSON files in the project folder, with their bytes.
fn json_files(p: &Path) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<(String, Vec<u8>)> = std::fs::read_dir(p)
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap()))
        .collect();
    v.sort();
    v
}

/// V01 (TEST warning, RED F4 approval), V03 (TEST), V02 (TEST), V07 (TEST):
/// the configuration flow through init, followed across the commit (review
/// of 38edb03, P1). The project starts with no butterfly.toml and is not
/// built. init warns before anything is built or run, the save is
/// approved, the project is built; no ordinary collection is offered, the
/// diagnostic one is approved separately, run and imported: no credit.
/// Then the configuration is committed outside Butterfly, rediscovered,
/// approved, rebuilt and collected: both tests credited at the new
/// revision under another run ID, while the diagnostic run, reopened, still
/// has none. Butterfly never commits.
#[test]
fn v01_v03_v02_v07_an_uncommitted_configuration_through_init() {
    let mut s = Score::new("V01 V03 V02 V07");
    let Some(f) = fixture_configured("init-config", "sensor", |p| std::fs::remove_file(p.join("butterfly.toml")).unwrap()) else { return };
    let head0 = head(&f.p);
    let records = ["--trace", "use", "--requirements", "requirements.yaml", "--cases", "cases.yaml", "--procedures", "procedures.yaml", "--level", "C"];
    let init = |out: &str, extra: &[&str]| {
        let mut a = vec!["init", "--build", "build", "--out", out];
        a.extend(records);
        a.extend(extra);
        f.run(&a)
    };
    let (code, said) = init("out", &["--preview"]);
    s.row("V01: before anything is built or run, init (preview, exit 0) proposes butterfly.toml and warns it must be committed first", || {
        ensure(code == 0 && says(&said, "create     butterfly.toml") && says(&said, COMMIT_FIRST), || format!("exit {code}: {said}"))?;
        ensure(!f.p.join("build/sensor").exists() && f.take_marks().is_empty(), || "something was built or run before the warning".into())
    });
    let digest = config_digest(&said);
    s.row("V01: the save approved: butterfly.toml written, untracked, nothing committed, nothing built or run", || {
        let d = digest.clone().ok_or_else(|| format!("no configuration digest: {said}"))?;
        let (code, out) = init("out", &["--approve-config", &d]);
        ensure(code == 0 && f.p.join("butterfly.toml").is_file(), || format!("exit {code}: {out}"))?;
        let status = Command::new("git").args(["status", "--porcelain", "--", "butterfly.toml"]).current_dir(&f.p).output().unwrap();
        ensure(head(&f.p) == head0 && String::from_utf8_lossy(&status.stdout).starts_with("??"), || "a commit was made, or the configuration was added".into())?;
        ensure(!f.p.join("build/sensor").exists() && f.take_marks().is_empty(), || "something was built or run".into())
    });
    if !f.p.join("butterfly.toml").is_file() {
        // the rows below need the saved configuration
        std::fs::copy(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/sensor/butterfly.toml"), f.p.join("butterfly.toml")).unwrap();
    }
    sh(&f.p, "cmake", &["--build", "build"]);
    // V02's earlier diagnostic run: a tracked file the build does not read,
    // changed and not committed, so the executable stays the one the run used
    std::fs::write(f.p.join("NOTES.txt"), "notes\n").unwrap();
    git(&f.p, &["add", "NOTES.txt"]);
    git(&f.p, &["commit", "-qm", "notes"]);
    let head1 = head(&f.p);
    std::fs::write(f.p.join("NOTES.txt"), "notes, edited\n").unwrap();
    let (code, out) = f.collect("out-v02", &[]);
    assert_eq!(code, 0, "{out}");
    git(&f.p, &["checkout", "--", "NOTES.txt"]);
    f.take_marks();
    s.row("V01: built, the configuration still uncommitted: the preview succeeds and offers no ordinary collection", || {
        let (code, said) = init("out-diag", &["--preview"]);
        ensure(code == 0, || format!("exit {code}: {said}"))?;
        ensure(!next_commands(&said).iter().any(|c| c.starts_with("butterfly collect ")), || format!("a collection is offered without a separate approval: {said}"))
    });
    // the diagnostic run: its trace reads its own results, through a copy of
    // the configuration the checkout ignores
    std::fs::write(f.p.join("diag.toml"), std::fs::read_to_string(f.p.join("butterfly.toml")).unwrap().replace("out/results.jsonl", "out-diag/results.jsonl")).unwrap();
    let diag_run = std::cell::RefCell::new(None::<String>);
    let diag_shown = |ev: &str| -> R {
        let run = diag_run.borrow().clone().ok_or_else(|| Miss::NotReached("no diagnostic run was made".into()))?;
        let e = json(&f.p.join(ev));
        ensure(reach(&e, A).is_none() && reach(&e, B).is_none(), || format!("{ev}: a test of the diagnostic run has reach"))?;
        let (tc, tout, terr) = bf_split(&f.p, &["trace", "check", "--config", "diag.toml", "--evidence", ev, "--json"]);
        let rep: Value = serde_json::from_str(&tout).map_err(|e| format!("trace gave no report (exit {tc}, {e}): {terr}"))?;
        let r = rep["runs"].as_array().and_then(|rs| rs.iter().find(|x| x["id"] == run.as_str())).ok_or_else(|| format!("the trace did not read run {run}: {}", rep["runs"]))?;
        ensure(r["unbound"].is_string(), || format!("{r}"))?;
        for t in [A, B] {
            let xs: Vec<&Value> = rep["executions"].as_array().into_iter().flatten().filter(|x| x["test"] == t).collect();
            ensure(!xs.is_empty() && xs.iter().all(|x| x["credit"] != "credited"), || format!("{t}: {xs:?}"))?;
        }
        let (c, out) = f.run(&["requirements", "claims/before.yaml", "-o", "v01-req.json"]);
        ensure(c == 0, || out)?;
        let (cc, cout, cerr) = bf_split(&f.p, &["claims", ev, "--requirements", "v01-req.json", "--json"]);
        let claims: Value = serde_json::from_str(&cout).map_err(|e| format!("claims gave no report (exit {cc}, {e}): {cerr}"))?;
        ensure(claims["agreed"].as_array().is_some_and(Vec::is_empty), || format!("claims agree on the diagnostic run: {claims}"))
    };
    s.row(
        "V01: approved separately as diagnostic (--diagnostic): offered, run, diagnostic naming butterfly.toml, imported with no reach, no credit and no claims agreement",
        || {
            let (code, said) = init("out-diag", &["--preview", "--diagnostic"]);
            ensure(code == 0, || said.clone())?;
            let collect = next_commands(&said).into_iter().find(|c| c.starts_with("butterfly collect ")).ok_or_else(|| format!("no collection offered: {said}"))?;
            let words: Vec<String> = shell_words(&collect).into_iter().skip(1).collect();
            let (code, out) = f.run(&args(&words));
            f.take_marks();
            ensure(code == 0 && f.p.join("out-diag/run-record.json").is_file(), || format!("the offered collection made no run: {out}"))?;
            let rec = json(&f.p.join("out-diag/run-record.json"));
            ensure(says(&rec["credit"]["withheld"].to_string(), "butterfly.toml"), || format!("{}", rec["credit"]["withheld"]))?;
            let (code, said) = f.ingest("out-diag", "ev-diag.json", &[]);
            ensure(code == 0 && says(&said, "is diagnostic"), || format!("exit {code}: {said}"))?;
            *diag_run.borrow_mut() = rec["run_id"].as_str().map(str::to_string);
            diag_shown("ev-diag.json")
        },
    );
    s.row("V01: Butterfly committed nothing", || {
        let status = Command::new("git").args(["status", "--porcelain", "--", "butterfly.toml"]).current_dir(&f.p).output().unwrap();
        ensure(head(&f.p) == head1 && String::from_utf8_lossy(&status.stdout).starts_with("??"), || "a commit was made, or the configuration was added".into())
    });
    git(&f.p, &["add", "butterfly.toml"]);
    git(&f.p, &["commit", "-qm", "commit the reviewed configuration"]);
    let head2 = head(&f.p);
    // the fixture's [trace.results] reads out/results.jsonl: the planned run
    // is `out`
    s.row("V03: committed outside Butterfly, rediscovered, approved, rebuilt and collected: eligible at the new revision, both tests credited (the ID differs from the diagnostic run's: scored in the reopened row)", || {
        let pl = plan(&f, "out", "use");
        sh(&f.p, "cmake", &["--build", "build"]);
        let (code, out) = f.run(&args(&pl.collect));
        f.take_marks();
        ensure(code == 0, || out)?;
        let rec = json(&f.p.join("out/run-record.json"));
        ensure(rec["credit"]["withheld"] == json!([]), || format!("{}", rec["credit"]["withheld"]))?;
        ensure(rec.to_string().contains(&head2), || format!("the run does not record revision {head2}"))?;
        let run = rec["run_id"].as_str().unwrap().to_string();
        if let Some(d) = diag_run.borrow().as_ref() {
            ensure(&run != d, || "the run has the diagnostic run's ID".into())?;
        }
        let ing = pl.ingest.clone().ok_or("init printed no ingest command")?;
        let (code, out) = f.run(&args(&ing));
        ensure(code == 0 && !says(&out, "is diagnostic"), || out)?;
        let ev = ing.iter().skip_while(|w| *w != "-o").nth(1).cloned().ok_or("the ingest command names no -o")?;
        let rep = trace(&f, &ev)?;
        for t in [A, B] {
            let x = traced(&rep, &run, t).ok_or_else(|| format!("{t} not traced: {}", rep["executions"]))?;
            ensure(x["credit"] == "credited", || format!("{x}"))?;
        }
        Ok(())
    });
    s.row("V01/V03: the original diagnostic run, reopened after the commit, keeps its ID and still has no credit", || {
        let run = diag_run.borrow().clone().ok_or_else(|| Miss::NotReached("no diagnostic run was made".into()))?;
        ensure(json(&f.p.join("out-diag/run-record.json"))["run_id"] == run.as_str(), || "the diagnostic run's ID changed".into())?;
        diag_shown("ev-diag.json")?;
        let (code, said) = f.ingest("out-diag", "ev-diag-again.json", &[]);
        ensure(code == 0 && says(&said, "is diagnostic"), || format!("exit {code}: {said}"))?;
        diag_shown("ev-diag-again.json")
    });
    s.row("V02: the earlier diagnostic run keeps its own identity and, imported after the commit, stays diagnostic and says why", || {
        let d = json(&f.p.join("out-v02/run-record.json"));
        let clean = f.p.join("out/run-record.json");
        if clean.is_file() {
            ensure(d["run_id"] != json(&clean)["run_id"], || "the two runs share an identity".into())?;
        }
        let (code, out) = f.ingest("out-v02", "ev-v02.json", &[]);
        ensure(code == 0 && says(&out, "is diagnostic") && says(&out, "differed from commit"), || out)?;
        let ev = json(&f.p.join("ev-v02.json"));
        ensure(reach(&ev, A).is_none() && reach(&ev, B).is_none(), || "the earlier diagnostic run gained reach".into())
    });
    s.row("V07: the configuration changed and init applied (not a preview): no import or promotion of the earlier runs; it asks to commit", || {
        let before = json_files(&f.p);
        let runs = [tree(&f.p.join("out")), tree(&f.p.join("out-v02"))];
        std::fs::write(f.p.join("butterfly.toml"), std::fs::read_to_string(f.p.join("butterfly.toml")).unwrap() + "# changed\n").unwrap();
        let (_, said) = f.run(&["init", "--build", "build", "--out", "out-v07", "--trace", "use"]);
        ensure(says(&said, COMMIT_FIRST), || format!("does not ask to commit: {said}"))?;
        let after = json_files(&f.p);
        ensure(after == before, || format!("evidence was written or changed: {:?}", after.iter().map(|(n, _)| n).collect::<Vec<_>>()))?;
        ensure([tree(&f.p.join("out")), tree(&f.p.join("out-v02"))] == runs && !f.p.join("out-v07").exists(), || "a run was changed or made".into())
    });
    s.finish();
}

/// V08 (DECIDE D7, then TEST): requirements not selected (trace skipped: no
/// `--config`) while valid requirement files and source tags exist. Today
/// ingest derives requirement rows from source tags whatever was selected;
/// D7 proposes that with trace skipped no requirement result is shown.
#[test]
fn v08_requirements_not_selected_show_no_requirement_result() {
    let mut s = Score::new("V08");
    let Some(f) = fx("no-reqs", |_| {}) else { return };
    let llvm = f.llvm.display().to_string();
    let (code, out) = f.run(&["collect", "--build", "build", "--out", "out", "--llvm-bin", &llvm]);
    assert_eq!(code, 0, "{out}");
    let (code, said) = f.run(&["ingest", "build", "--run", "out", "-o", "ev.json"]);
    assert_eq!(code, 0, "{said}");
    let ev = json(&f.p.join("ev.json"));
    let (code, out) = f.run(&["report", "ev.json", "-o", "report.html"]);
    assert_eq!(code, 0, "{out}");
    let html = std::fs::read_to_string(f.p.join("report.html")).unwrap();
    s.row("coverage and both tests' results are there, in the evidence and on the report", || {
        ensure(reach(&ev, A).is_some() && reach(&ev, B).is_some(), || said.clone())?;
        ensure(html.contains(A) && html.contains(B), || "the report does not show the tests".into())
    });
    s.row("ingest prints no requirement rows", || ensure(!said.contains("LLR-SENSOR") && !said.lines().any(|l| l.starts_with("reqs ")), || said.clone()));
    s.row("the report shows no requirement ID", || ensure(!html.contains("LLR-SENSOR-01") && !html.contains("LLR-SENSOR-02"), || "the report shows a requirement".into()));
    s.row("claims has nothing to agree with: no agreement is reported", || {
        let (code, stdout, stderr) = bf_split(&f.p, &["claims", "ev.json", "--json"]);
        let rep: Value = serde_json::from_str(&stdout).unwrap_or(Value::Null);
        ensure(rep["agreed"].as_array().is_none_or(|a| a.is_empty()), || format!("claims exit {code}: {stdout}{stderr}"))
    });
    s.finish();
}

/// BIND-22 (TEST): on the bound sensor run, only a case's expected result
/// changed: the result is historical, the case's own obligation says
/// stale, nothing current is satisfied.
#[test]
fn bind22_a_changed_expected_result_makes_the_bound_result_stale() {
    let mut s = Score::new("BIND-22");
    let Some((f, _)) = with_run("expected-changed", |_| {}) else { return };
    let own = |rep: &Value| -> Vec<Value> { rep["obligations"].as_array().into_iter().flatten().filter(|o| o["item"] == "TC-SENSOR-N").cloned().collect() };
    s.row("control: TC-SENSOR-N satisfied before the change, nothing of it stale", || {
        let rep = trace(&f, "ev.json")?;
        ensure(run_obligation(&rep, "TC-SENSOR-N") == "satisfied", || run_obligation(&rep, "TC-SENSOR-N"))?;
        ensure(!own(&rep).iter().any(|o| o.to_string().contains("stale")), || format!("{:?}", own(&rep)))
    });
    edit(&f.p, "cases.yaml", "expected: ACTIVE (1)", "expected: ACTIVE (2)");
    s.row("after the change: TC-SENSOR-N not satisfied, and its own obligation says the result is stale", || {
        let rep = trace(&f, "ev.json")?;
        ensure(run_obligation(&rep, "TC-SENSOR-N") != "satisfied", || "still satisfied".into())?;
        ensure(own(&rep).iter().any(|o| o.to_string().contains("stale")), || format!("{:?}", own(&rep)))
    });
    s.finish();
}

/// The evidence's execution of `test`: its run and execution ID.
fn link(ev: &Value, test: &str) -> Option<(String, String)> {
    let t = ev["tests"].as_array()?.iter().find(|t| t["name"] == test)?;
    Some((t["execution"]["run"].as_str()?.to_string(), t["execution"]["execution"].as_str()?.to_string()))
}

/// The raw profiles of a run, by digest.
fn profile_digests(run: &Path) -> BTreeSet<String> {
    let rec = json(&run.join("run-record.json"));
    rec["executions"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|x| x["profiles"].as_array().cloned().unwrap_or_default())
        .filter_map(|p| p["sha256"].as_str().map(str::to_string))
        .collect()
}

/// BIND-20 (review of 38edb03, P2) and BIND-21: a saved evidence file of
/// the old, name-only kind -- per-test exports matched to tests by name
/// alone, here exchanged -- reopened without a new ingest. Its
/// observations stay, but nothing attributes them: trace credits neither
/// test, claims agrees with nothing, and neither the evidence the viewer
/// serves nor the report says the exports were attributed. BIND-21: on a
/// bound run a measured zero (A never reaches line 11, whose file A's
/// export measured) is distinct from a missing measurement (no linked
/// execution).
#[test]
fn bind20_bind21_name_only_evidence_reopened_attributes_nothing() {
    let mut s = Score::new("BIND-20 / BIND-21");
    let Some((f, _)) = with_run("legacy", |_| {}) else { return };
    let ev = json(&f.p.join("ev.json"));
    s.row("BIND-21: on the bound run A's export measured line 11 as not reached (0), B's as reached, and the file's count is B's", || {
        let (a, b) = (reach(&ev, A).ok_or("A is not bound")?, reach(&ev, B).ok_or("B is not bound")?);
        ensure(!a.is_empty() && !a.contains(&SAFE_LINE), || format!("A: {a:?}"))?;
        ensure(b.contains(&SAFE_LINE), || format!("B: {b:?}"))?;
        ensure(count(&ev, "src/controller.c", SAFE_LINE).is_some_and(|n| n > 0), || "line 11 has no count".into())
    });
    let named = f.p.join("named");
    std::fs::create_dir_all(&named).unwrap();
    std::fs::copy(f.p.join("out/executions/e2/coverage.json"), named.join(format!("{A}.json"))).unwrap();
    std::fs::copy(f.p.join("out/executions/e1/coverage.json"), named.join(format!("{B}.json"))).unwrap();
    let (code, out) = f.run(&["ingest", "build", "--coverage", "out/coverage.json", "--tests", "named", "--config", "butterfly.toml", "-o", "legacy.json"]);
    assert_eq!(code, 0, "{out}");
    let pinned = std::fs::read(f.p.join("legacy.json")).unwrap();
    let legacy = json(&f.p.join("legacy.json"));
    s.row("BIND-21 / BIND-20: the name-only file keeps both tests' observations, and links neither to an execution (a missing measurement)", || {
        let tests = legacy["tests"].as_array().ok_or("no tests")?;
        for t in [A, B] {
            let x = tests.iter().find(|x| x["name"] == t).ok_or_else(|| format!("{t} dropped"))?;
            ensure(x["lines"].as_object().is_some_and(|l| !l.is_empty()), || format!("{t}'s observations dropped: {x}"))?;
            ensure(x.get("execution").is_none_or(Value::is_null), || format!("{t} is linked: {x}"))?;
        }
        Ok(())
    });
    s.row("BIND-20 trace: the run is read, unbound, and neither test is credited", || {
        let rep = trace(&f, "legacy.json")?;
        let runs = rep["runs"].as_array().ok_or_else(|| format!("{rep}"))?;
        ensure(!runs.is_empty() && runs.iter().all(|r| r["unbound"].is_string()), || format!("{}", rep["runs"]))?;
        for t in [A, B] {
            let xs: Vec<&Value> = rep["executions"].as_array().into_iter().flatten().filter(|x| x["test"] == t).collect();
            ensure(!xs.is_empty() && xs.iter().all(|x| x["credit"] != "credited"), || format!("{t}: {xs:?}"))?;
        }
        Ok(())
    });
    s.row("BIND-20 claims: nothing agrees on the strength of a name; both requirements not checked", || {
        let (c, out) = f.run(&["requirements", "claims/before.yaml", "-o", "legacy-req.json"]);
        ensure(c == 0, || out)?;
        let (cc, cout, cerr) = bf_split(&f.p, &["claims", "legacy.json", "--requirements", "legacy-req.json", "--json"]);
        let rep: Value = serde_json::from_str(&cout).map_err(|e| format!("claims gave no report (exit {cc}, {e}): {cerr}"))?;
        ensure(rep["agreed"].as_array().is_some_and(Vec::is_empty) && rep["notChecked"].as_array().is_some_and(|n| n.len() == 2), || format!("{rep}"))
    });
    s.row("BIND-20 report: made, and it does not say the name-only exports were attributed", || {
        let (code, out) = f.run(&["report", "legacy.json", "-o", "legacy.html"]);
        ensure(code == 0, || out)?;
        let html = std::fs::read_to_string(f.p.join("legacy.html")).unwrap();
        ensure(!html.contains("export(s) attributed"), || "the report says the name-only exports were attributed (F14)".into())?;
        ensure(in_page(&html, "not bound"), || "the report does not say the name-only exports are not bound (F14)".into())
    });
    s.row("BIND-20 viewer data: the evidence served has the observations, no execution link, and no caveat saying they were attributed", || {
        let mut srv = common::serve(Command::new(env!("CARGO_BIN_EXE_butterfly")).current_dir(&f.p).args(["serve", "legacy.json"]));
        let (code, body) = common::get(&mut srv, "/api/evidence");
        srv.stop();
        ensure(code == 200, || format!("{code}: {body}"))?;
        let v: Value = serde_json::from_str(&body).map_err(|e| format!("{e}: {body}"))?;
        let tests = v["tests"].as_array().ok_or_else(|| format!("no tests served: {body}"))?;
        ensure(tests.len() == 2 && tests.iter().all(|x| x.get("execution").is_none_or(Value::is_null) && x["lines"].as_object().is_some_and(|l| !l.is_empty())), || {
            format!("{tests:?}")
        })?;
        ensure(!caveats(&v).contains("export(s) attributed") && caveats(&v).contains("not bound"), || {
            format!("the served caveats do not say the exports are not bound (F14): {}", caveats(&v))
        })
    });
    s.row("BIND-20: the saved file was only read: byte-identical", || ensure(std::fs::read(f.p.join("legacy.json")).unwrap() == pinned, || "legacy.json changed".into()));
    // evidence written before F14 (re-review of c5f8269, P2): the same file
    // with the exact caveat the earlier writer put in. Fixing the writer
    // alone must not leave such a file showing the old claim.
    const OLD: &str = "per-test attribution: 2 of 2 export(s) attributed.";
    let mut old = legacy.clone();
    let cav = old["provenance"]["caveats"].as_array_mut().expect("caveats");
    cav.retain(|c| !c.as_str().is_some_and(|c| c.starts_with("per-test attribution")));
    cav.push(OLD.into());
    write_json(&f.p.join("legacy-old.json"), &old);
    let old_bytes = std::fs::read(f.p.join("legacy-old.json")).unwrap();
    s.row("BIND-20 pre-F14 file: the report says the exports are not bound and never shows the old attribution claim", || {
        let (code, out) = f.run(&["report", "legacy-old.json", "-o", "legacy-old.html"]);
        ensure(code == 0, || out)?;
        let html = std::fs::read_to_string(f.p.join("legacy-old.html")).unwrap();
        ensure(!in_page(&html, OLD) && !html.contains("export(s) attributed"), || "the report shows the old attribution claim (F14)".into())?;
        ensure(in_page(&html, "not bound"), || "the report does not say the exports are not bound (F14)".into())
    });
    s.row("BIND-20 pre-F14 file: the served evidence keeps the observations, says not bound, and drops the old claim", || {
        let mut srv = common::serve(Command::new(env!("CARGO_BIN_EXE_butterfly")).current_dir(&f.p).args(["serve", "legacy-old.json"]));
        let (code, body) = common::get(&mut srv, "/api/evidence");
        srv.stop();
        ensure(code == 200, || format!("{code}: {body}"))?;
        let v: Value = serde_json::from_str(&body).map_err(|e| format!("{e}: {body}"))?;
        let tests = v["tests"].as_array().ok_or_else(|| format!("no tests served: {body}"))?;
        ensure(tests.len() == 2 && tests.iter().all(|x| x.get("execution").is_none_or(Value::is_null) && x["lines"].as_object().is_some_and(|l| !l.is_empty())), || {
            format!("{tests:?}")
        })?;
        ensure(!caveats(&v).contains("export(s) attributed") && caveats(&v).contains("not bound"), || format!("served caveats (F14): {}", caveats(&v)))
    });
    s.row("BIND-20 pre-F14 file: trace credits neither test, claims agrees with nothing, and the file is unchanged", || {
        let rep = trace(&f, "legacy-old.json")?;
        for t in [A, B] {
            let xs: Vec<&Value> = rep["executions"].as_array().into_iter().flatten().filter(|x| x["test"] == t).collect();
            ensure(!xs.is_empty() && xs.iter().all(|x| x["credit"] != "credited"), || format!("{t}: {xs:?}"))?;
        }
        let (cc, cout, cerr) = bf_split(&f.p, &["claims", "legacy-old.json", "--requirements", "legacy-req.json", "--json"]);
        let rep: Value = serde_json::from_str(&cout).map_err(|e| format!("claims gave no report (exit {cc}, {e}): {cerr}"))?;
        ensure(rep["agreed"].as_array().is_some_and(Vec::is_empty), || format!("{rep}"))?;
        ensure(std::fs::read(f.p.join("legacy-old.json")).unwrap() == old_bytes, || "legacy-old.json changed".into())
    });
    s.finish();
}

/// BIND-18, I09, I02 (TEST): equal bytes and simultaneous collections are
/// not copying.
#[test]
fn bind18_i09_i02_equal_bytes_and_simultaneous_runs_are_each_their_own() {
    let mut s = Score::new("BIND-18 I09 I02");
    let twin = |p: &Path| edit(p, "CMakeLists.txt", TWO_TESTS, "add_test(NAME accepts_valid_reading COMMAND sensor nominal)\nadd_test(NAME accepts_again COMMAND sensor nominal)");
    let Some(f) = fx("twins", twin) else { return };
    let (code, out) = f.collect("out", &[]);
    assert_eq!(code, 0, "{out}");
    f.take_marks();
    // Two processes never write byte-identical raw profiles here: the
    // header holds addresses that ASLR moves. The equal bytes are made:
    // one execution's profile given the other's bytes, of the same test
    // body, and the record re-closed consistently, as a deterministic
    // toolchain would have written it.
    s.row("BIND-18: two executions with byte-identical profiles: both ingested, each credited through its own execution", || {
        let run = f.p.join("out");
        let e1 = std::fs::read(profile_of(&run, 0)).unwrap();
        replace_file(&profile_of(&run, 1), &e1);
        edit_reclosed(&run, |r, v| redigest(r, &mut v["executions"][1]["profiles"][0]));
        ensure(std::fs::read(profile_of(&run, 1)).unwrap() == e1, || "precondition: equal bytes".into())?;
        let (code, out) = f.ingest("out", "ev.json", &[]);
        ensure(code == 0, || out.clone())?;
        let ev = json(&f.p.join("ev.json"));
        ensure(reach(&ev, A).is_some() && reach(&ev, A) == reach(&ev, "accepts_again"), || out.clone())?;
        let (a, b) = (link(&ev, A).ok_or("A is not linked")?, link(&ev, "accepts_again").ok_or("accepts_again is not linked")?);
        ensure(a.0 == b.0 && a.1 == "e1" && b.1 == "e2", || format!("{a:?} {b:?}"))
    });
    s.row("I09: a separate run with the same profile bytes: ingested on its own, bound to its own run", || {
        let (code, out) = f.collect("out2", &[]);
        ensure(code == 0, || out)?;
        f.take_marks();
        let run2 = f.p.join("out2");
        let e1 = std::fs::read(profile_of(&f.p.join("out"), 0)).unwrap();
        replace_file(&profile_of(&run2, 0), &e1);
        edit_reclosed(&run2, |r, v| redigest(r, &mut v["executions"][0]["profiles"][0]));
        ensure(std::fs::read(profile_of(&run2, 0)).unwrap() == e1, || "precondition".into())?;
        let (code, out) = f.ingest("out2", "ev2.json", &[]);
        ensure(code == 0, || out.clone())?;
        let ev = json(&f.p.join("ev2.json"));
        let id2 = json(&run2.join("run-record.json"))["run_id"].as_str().unwrap().to_string();
        let l = link(&ev, A).ok_or("A is not linked")?;
        ensure(reach(&ev, A).is_some() && l.0 == id2, || format!("{l:?}, out2 is {id2}: {out}"))
    });
    s.row("I02: two collections launched together: distinct folders, run IDs and profiles, four executions run, both ingest", || {
        let spawn = |out: &str| {
            Command::new(env!("CARGO_BIN_EXE_butterfly"))
                .current_dir(&f.p)
                .args(collect_args(&f, out))
                .env("SENSOR_MARKS", &f.marks)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap()
        };
        let (mut x, mut y) = (spawn("out-c1"), spawn("out-c2"));
        ensure(x.wait().unwrap().success() && y.wait().unwrap().success(), || "a collection failed".into())?;
        let marks = f.take_marks();
        ensure(marks.len() == 4, || format!("{marks:?}"))?;
        let (r1, r2) = (json(&f.p.join("out-c1/run-record.json")), json(&f.p.join("out-c2/run-record.json")));
        ensure(r1["run_id"] != r2["run_id"], || "one run ID".into())?;
        let (p1, p2) = (profile_digests(&f.p.join("out-c1")), profile_digests(&f.p.join("out-c2")));
        ensure(p1.len() == 2 && p2.len() == 2 && p1.is_disjoint(&p2), || format!("{p1:?} {p2:?}"))?;
        for (run, ev) in [("out-c1", "c1.json"), ("out-c2", "c2.json")] {
            let (code, out) = f.ingest(run, ev, &[]);
            ensure(code == 0, || out)?;
        }
        Ok(())
    });
    s.finish();
}

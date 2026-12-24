// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Module 08, verify on target hosts: the V1 matrix, draft 1.2
//! (`module08-v1-freeze/BOUNDARY-AND-MATRIX-draft1.2.md`), the seven
//! A · Mandatory rows, with the review of the investigation
//! (`module08-review-eb3b049/REVIEW.md`): every exit and the operation
//! digest asserted, the configuration saved through an approved `init` and
//! committed, the compiler of each language checked, and the governing tool
//! directory frozen.
//!
//! The same file runs on every host. On macOS it scores H01.1.1.1 (C),
//! H01.1.1.2 (C++) and MAC-01..03; on Linux H01.2.1.1 and H01.2.1.2, and
//! the MAC rows are n/a. Where `BUTTERFLY_HOST_GATE=1` (the hosted jobs) the
//! host row also requires the case's own release: macOS 15 arm64, or
//! Ubuntu 22.04 x86_64.
//!
//! Every butterfly command runs with an emptied environment (HOME, TMPDIR)
//! and a PATH of cmake, ctest, git and the system only: no Monarch, Rust
//! toolchain or project helper. Draft 1.1: the independent test review of
//! d9135bd (4 P1, 9 P2) applied; H5 added (ingest's llvm-objdump).
//!
//! RED until the features of the matrix §6 exist: H1 (MAC-01 image and tool
//! facts), H2 (MAC-02, Apple clang labelled diagnostic in the plan), H3
//! (MAC-03, the governing tool directory), H4 (H01, "verified
//! configuration: none"), H5 (H01, ingest reads objects with the governing
//! directory's llvm-objdump, not a Rust toolchain's).

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::Command;

// ------------------------------------------------------------ scoring

#[derive(Debug)]
enum Miss {
    Fail(String),
    NotApplicable(String),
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

struct Score {
    rows: Vec<(String, String)>,
}

impl Score {
    fn row(&mut self, name: &str, f: impl FnOnce() -> R) {
        let verdict = match catch_unwind(AssertUnwindSafe(f)) {
            Ok(Ok(())) => "ok".to_string(),
            Ok(Err(Miss::Fail(m))) => format!("FAIL: {m}"),
            Ok(Err(Miss::NotApplicable(m))) => format!("n/a: {m}"),
            Err(p) => format!("FAIL (panic): {}", p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()),
        };
        self.rows.push((name.to_string(), verdict));
    }

    fn finish(self) {
        let mut table = String::from("\nhosts_v1\n");
        for (name, verdict) in &self.rows {
            let v: String = verdict.chars().take(2000).collect();
            let mark = if verdict == "ok" {
                "ok"
            } else if verdict.starts_with("n/a") {
                "na"
            } else {
                "--"
            };
            table.push_str(&format!("  [{mark}] {name}: {v}\n"));
        }
        eprintln!("{table}");
        let bad = self.rows.iter().filter(|(_, v)| v != "ok" && !v.starts_with("n/a")).count();
        assert_eq!(bad, 0, "{bad} of {} rows not ok:{table}", self.rows.len());
    }
}

// ------------------------------------------------------------ harness

const MAC: bool = cfg!(target_os = "macos");

fn run(cwd: &Path, prog: &str, args: &[&str], env: &[(&str, String)]) -> (i32, String) {
    let mut c = Command::new(prog);
    c.current_dir(cwd).args(args);
    for (k, v) in env {
        c.env(k, v);
    }
    let o = c.output().unwrap_or_else(|e| panic!("{prog}: {e}"));
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
}

fn which(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(name)).find(|p| p.is_file())
}

/// A folder holding only cmake, ctest and git (links to the real ones):
/// with /usr/bin and /bin, the whole PATH every butterfly command gets.
/// Nothing of Rust, Monarch or a project helper is on it.
fn bare_path() -> String {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    let dir = DIR.get_or_init(|| {
        let d = std::fs::canonicalize(butterfly_testsupport::scratch_dir("hosts-path")).unwrap();
        for t in ["cmake", "ctest", "git"] {
            if let Some(real) = which(t) {
                std::os::unix::fs::symlink(real, d.join(t)).unwrap();
            }
        }
        d
    });
    format!("{}:/usr/bin:/bin", dir.display())
}

/// butterfly with an emptied environment: HOME, TMPDIR, the bare PATH, and
/// `env`.
fn bf(cwd: &Path, args: &[&str], env: &[(&str, String)]) -> (i32, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_butterfly"));
    c.current_dir(cwd).args(args).env_clear().env("PATH", bare_path());
    for k in ["HOME", "TMPDIR"] {
        if let Some(v) = std::env::var_os(k) {
            c.env(k, v);
        }
    }
    for (k, v) in env {
        c.env(k, v);
    }
    let o = c.output().expect("run butterfly");
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
}

fn sh(cwd: &Path, prog: &str, args: &[&str]) -> String {
    let (c, out) = run(cwd, prog, args, &[]);
    assert_eq!(c, 0, "{prog} {args:?}: {out}");
    out.trim().to_string()
}

/// The host's LLVM: `LLVM_BIN`, else Homebrew's, else the newest
/// /usr/lib/llvm-N/bin; with clang, clang++, llvm-profdata and llvm-cov.
fn llvm() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("LLVM_BIN").map(PathBuf::from).into_iter().collect();
    dirs.extend(["/opt/homebrew/opt/llvm/bin", "/usr/local/opt/llvm/bin"].map(PathBuf::from));
    let mut distro: Vec<PathBuf> = std::fs::read_dir("/usr/lib")
        .map(|r| r.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("llvm-"))).map(|p| p.join("bin")).collect())
        .unwrap_or_default();
    distro.sort();
    dirs.extend(distro.into_iter().rev());
    dirs.into_iter().find(|d| ["clang", "clang++", "llvm-profdata", "llvm-cov"].iter().all(|t| d.join(t).is_file()))
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let p = e.path();
        if p.is_dir() {
            copy_dir(&p, &to.join(e.file_name()));
        } else {
            std::fs::copy(&p, to.join(e.file_name())).unwrap();
        }
    }
}

fn json(p: &Path) -> Value {
    std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
}

fn sha(p: &Path) -> String {
    format!("{:x}", Sha256::digest(std::fs::read(p).unwrap_or_default()))
}

fn canon(p: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(p).ok()
}

fn line<'a>(out: &'a str, prefix: &str) -> Option<&'a str> {
    out.lines().find_map(|l| l.strip_prefix(prefix)).map(str::trim)
}

/// A full `sha256:` digest at the start of the line after `prefix`.
fn digest_after(out: &str, prefix: &str) -> Option<String> {
    let rest = line(out, prefix)?;
    let d = rest.split_whitespace().next()?.trim_matches('\'');
    (d.len() == 71 && d.starts_with("sha256:")).then(|| d.to_string())
}

/// What one full flow did: each step's exit and output, in order.
#[derive(Default)]
struct Flow {
    p: PathBuf,
    cov: PathBuf,
    head: String,
    steps: Vec<(&'static str, i32, String)>,
    /// The collection init planned: its operation digest, if any.
    operation: Option<String>,
    preview_wrote: bool,
}

impl Flow {
    fn out(&self, step: &str) -> &str {
        self.steps.iter().find(|(s, _, _)| *s == step).map(|(_, _, o)| o.as_str()).unwrap_or("")
    }

    /// Every step of the full flow ran and exited 0: else the first that
    /// did not, or the first that never ran, named.
    fn all_ok(&self) -> R {
        if let Some((s, c, o)) = self.steps.iter().find(|(_, c, _)| *c != 0) {
            return Err(Miss::Fail(format!("{s} exited {c}: {o}")));
        }
        let ran: Vec<&str> = self.steps.iter().map(|(s, _, _)| *s).collect();
        let mut want = vec!["configure", "build", "init preview", "init save", "init rediscover", "prepare", "init plan", "collect", "ingest"];
        // a plan that withholds the collection, then the one approved with
        // --diagnostic (the Module 05 rule): one more step
        if ran.contains(&"init diagnostic") {
            want.insert(7, "init diagnostic");
        }
        ensure(ran == want, || format!("the flow stopped early: ran {ran:?}"))
    }
}

impl Flow {
    /// The flow ran whole as an assessed collection: every step exited 0,
    /// the plan printed an operation digest, and no --diagnostic plan was
    /// taken. Every H01 row needs it, so each row is scored on its own.
    fn assessed(&self) -> R {
        self.all_ok()?;
        ensure(self.operation.is_some() && !self.steps.iter().any(|s| s.0 == "init diagnostic"), || format!("not an assessed collection: {}", self.out("init plan")))
    }
}

const TRACE: [&str; 10] = ["--trace", "use", "--requirements", "requirements.yaml", "--cases", "cases.yaml", "--procedures", "procedures.yaml", "--level", "C"];

/// The sensor, from an approved save of its configuration to an ingested
/// run: configure and build a plain Debug analysis build with `cc_dir`'s
/// compilers; `init --preview` (it writes nothing), then apply with
/// `--approve-config`; commit butterfly.toml; `init` again (rediscover)
/// and run the `prepare` it prints; `init --build <the coverage build
/// prepare names>` for the collection plan; run the collect command it
/// prints, exactly; ingest, with the plan's operation if it has one. Every
/// step is recorded with its exit; the flow stops at the first that fails.
fn flow(tag: &str, lang: &str, cc_dir: &Path, env: &[(&str, String)]) -> Flow {
    let f = flow_steps(tag, lang, cc_dir, env);
    // every step's exit and output beside the project, uploaded by the
    // hosted job whether the rows pass or not
    let log: String = f.steps.iter().map(|(s, c, o)| format!("==== {s} (exit {c})\n{o}\n")).collect();
    if let Some(d) = f.p.parent() {
        let _ = std::fs::write(d.join("steps.log"), log);
    }
    f
}

fn flow_steps(tag: &str, lang: &str, cc_dir: &Path, env: &[(&str, String)]) -> Flow {
    let d = std::fs::canonicalize(butterfly_testsupport::scratch_dir(&format!("hosts-{tag}"))).unwrap();
    let p = d.join("sensor");
    copy_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/sensor"), &p);
    std::fs::remove_file(p.join("butterfly.toml")).unwrap();
    std::fs::write(p.join(".gitignore"), "build/\nout/\n*.json\n").unwrap();
    let git = |args: &[&str]| {
        let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"];
        all.extend(args);
        sh(&p, "git", &all)
    };
    git(&["init", "-q"]);
    git(&["add", "-A"]);
    git(&["commit", "-qm", "sensor"]);
    let mut f = Flow { p: p.clone(), ..Default::default() };
    let mut cfg: Vec<String> =
        ["-S", ".", "-B", "build", "-G", "Unix Makefiles", "-DCMAKE_BUILD_TYPE=Debug", "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON"].iter().map(|s| s.to_string()).collect();
    cfg.push(format!("-DSENSOR_CXX={}", if lang == "c++" { "ON" } else { "OFF" }));
    cfg.push(format!("-DCMAKE_C_COMPILER={}", cc_dir.join("clang").display()));
    if lang == "c++" {
        cfg.push(format!("-DCMAKE_CXX_COMPILER={}", cc_dir.join("clang++").display()));
    }
    if MAC {
        cfg.push(format!("-DCMAKE_OSX_SYSROOT={}", sh(&p, "xcrun", &["--show-sdk-path"])));
    }
    let (c, o) = run(&p, "cmake", &cfg.iter().map(String::as_str).collect::<Vec<_>>(), &[]);
    f.steps.push(("configure", c, o));
    let (c, o) = run(&p, "cmake", &["--build", "build"], &[]);
    f.steps.push(("build", c, o));
    if f.steps.iter().any(|s| s.1 != 0) {
        return f;
    }
    let init: Vec<&str> = [&["init", "--non-interactive"][..], &TRACE[..]].concat();
    let (c, o) = bf(&p, &[&init[..], &["--preview"]].concat(), env);
    let config = digest_after(&o, "configuration ");
    f.preview_wrote = p.join("butterfly.toml").exists();
    f.steps.push(("init preview", if config.is_none() && c == 0 { 1 } else { c }, o));
    let Some(config) = config else { return f };
    let (c, o) = bf(&p, &[&init[..], &["--approve-config", &config]].concat(), env);
    let saved = c == 0 && o.lines().any(|l| l.starts_with("created    butterfly.toml")) && p.join("butterfly.toml").is_file();
    f.steps.push(("init save", if saved { 0 } else { c.max(1) }, o));
    if !saved {
        return f;
    }
    git(&["add", "butterfly.toml"]);
    git(&["commit", "-qm", "butterfly configuration"]);
    f.head = sh(&p, "git", &["rev-parse", "HEAD"]);
    let (c, o) = bf(&p, &init, env);
    let seed = o.lines().find(|l| l.starts_with("next       butterfly prepare")).and_then(|l| l.split('\'').nth(1)).map(str::to_string);
    f.steps.push(("init rediscover", if seed.is_none() && c == 0 { 1 } else { c }, o));
    let Some(seed) = seed else { return f };
    let (c, o) = bf(&p, &["prepare", "--analysis-build", "build", "--seed", &seed], env);
    let cov = o.lines().find_map(|l| l.strip_prefix("prepared   ")).and_then(|l| l.split(" from ").next()).map(PathBuf::from);
    f.steps.push(("prepare", if cov.is_none() && c == 0 { 1 } else { c }, o));
    let Some(cov) = cov else { return f };
    f.cov = cov;
    let covs = f.cov.display().to_string();
    let (c, o) = bf(&p, &[&init[..], &["--build", &covs, "--out", "out"]].concat(), env);
    f.operation = digest_after(&o, "operation  ");
    let cmd = o.lines().find_map(|l| l.strip_prefix("command    butterfly ")).map(shell_words);
    // A plan that offers no collection, no operation, and says how to run
    // one as a diagnostic: init again with --diagnostic, as Module 05's
    // rule has it; the command that plan prints is the one run.
    let withheld = cmd.is_none() && c == 0 && f.operation.is_none() && o.contains("--diagnostic");
    let (c, cmd) = if withheld {
        f.steps.push(("init plan", c, o));
        let (c, o) = bf(&p, &[&init[..], &["--build", &covs, "--out", "out", "--diagnostic"]].concat(), env);
        let cmd = o.lines().find_map(|l| l.strip_prefix("command    butterfly ")).map(shell_words);
        f.steps.push(("init diagnostic", if cmd.is_none() && c == 0 { 1 } else { c }, o));
        (c, cmd)
    } else {
        f.steps.push(("init plan", if cmd.is_none() && c == 0 { 1 } else { c }, o));
        (c, cmd)
    };
    let Some(argv) = cmd else { return f };
    if c != 0 {
        return f;
    }
    let (c, o) = bf(&p, &argv.iter().map(String::as_str).collect::<Vec<_>>(), env);
    f.steps.push(("collect", c, o));
    if c != 0 {
        return f;
    }
    let mut ingest = vec!["ingest", "--run", "out", "-o", "evidence.json"];
    if let Some(op) = &f.operation {
        ingest.extend(["--operation", op.as_str()]);
    }
    let (c, o) = bf(&p, &ingest, env);
    f.steps.push(("ingest", c, o));
    f
}

/// A printed command line split as a POSIX shell would split it: single
/// quotes only, as init prints them.
fn shell_words(s: &str) -> Vec<String> {
    let (mut out, mut cur, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
    for ch in s.chars() {
        match ch {
            '\'' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => {
                cur.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(cur);
    }
    out
}

// ------------------------------------------------------------ reading

const NOMINAL: &str = "accepts_valid_reading";
const FAULT: &str = "rejects_invalid_reading";

fn reached(ev: &Value, test: &str) -> Vec<u64> {
    let Some(file) = ev["files"].as_array().and_then(|a| a.iter().find(|f| f["path"].as_str().is_some_and(|p| p.ends_with("src/controller.c")))).and_then(|f| f["id"].as_u64())
    else {
        return Vec::new();
    };
    let Some(t) = ev["tests"].as_array().and_then(|a| a.iter().find(|t| t["name"] == test)) else { return Vec::new() };
    t["lines"][file.to_string()].as_array().map(|a| a.iter().flat_map(|r| r[0].as_u64().unwrap_or(1)..=r[1].as_u64().unwrap_or(0)).collect()).unwrap_or_default()
}

/// A UUID as compared: upper case, no dashes.
fn norm(u: &str) -> String {
    u.chars().filter(|c| *c != '-').collect::<String>().to_uppercase()
}

/// The UUID and architecture of a single-architecture Mach-O file, read
/// independently of Butterfly and of LLVM: `otool -l` (LC_UUID) and
/// `lipo -archs`.
fn macho_id(p: &Path) -> Option<(String, String)> {
    let (c, out) = run(Path::new("/"), "otool", &["-l", &p.display().to_string()], &[]);
    let uuids: Vec<&str> = out.lines().filter_map(|l| l.trim().strip_prefix("uuid ")).collect();
    let (c2, archs) = run(Path::new("/"), "lipo", &["-archs", &p.display().to_string()], &[]);
    let archs: Vec<&str> = archs.split_whitespace().collect();
    (c == 0 && c2 == 0 && uuids.len() == 1 && archs.len() == 1).then(|| (norm(uuids[0]), archs[0].to_string()))
}

/// The version query a tool answers on every supported LLVM: llvm-profdata
/// only through a subcommand (LLVM 14's has no top-level `--version`: it
/// exits 1, "Unknown command!"); every other tool, `--version`.
fn version_args(tool: &Path) -> &'static [&'static str] {
    if tool.file_name().is_some_and(|n| n.to_string_lossy().starts_with("llvm-profdata")) {
        &["show", "--version"]
    } else {
        &["--version"]
    }
}

/// The first line of the tool's version query that says a version; empty
/// when the query does not exit 0, whatever it printed.
fn version_of(tool: &Path) -> String {
    let (code, out) = run(Path::new("/"), &tool.display().to_string(), version_args(tool), &[]);
    if code != 0 {
        return String::new();
    }
    out.lines().map(str::trim).find(|l| l.to_lowercase().contains("version")).unwrap_or("").to_string()
}

/// The release in a `--version` text: the first `N.N.N` after "version ".
fn release(text: &str) -> Option<String> {
    let rest = &text[text.find("version ")? + 8..];
    let r: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    (r.split('.').count() == 3 && r.split('.').all(|p| !p.is_empty())).then_some(r)
}

/// The LLVM each hosted case is frozen at: macOS 15 with Homebrew LLVM
/// 23.1.x, the exact release recorded (H01.1.x; the case named 23.1.7,
/// which Homebrew no longer installs: matrix draft 1.2 D4); Ubuntu 22.04
/// with its own matched Clang, the distribution's LLVM 14 (H01.2.x,
/// `/usr/lib/llvm-14`).
const MAC_LLVM_SERIES: &str = "23.1.";
const UBUNTU_LLVM_MAJOR: &str = "14";

/// The tool entry of the approved operation whose path is literally `p`.
fn tool_at<'a>(record: &'a Value, p: &Path) -> Option<&'a Value> {
    record["approved_operation"]["tools"].as_array()?.iter().find(|t| t["path"] == p.display().to_string().as_str())
}

/// The first word of every compile command of the coverage build.
fn compile_drivers(cov: &Path) -> Vec<String> {
    let cc = json(&cov.join("compile_commands.json"));
    cc.as_array()
        .map(|a| a.iter().filter_map(|c| c["command"].as_str().and_then(|s| s.split_whitespace().next()).or_else(|| c["arguments"][0].as_str()).map(str::to_string)).collect())
        .unwrap_or_default()
}

/// Every test of the evidence bound to none of its executions.
fn none_bound(ev: &Value) -> R {
    let tests = ev["tests"].as_array().cloned().unwrap_or_default();
    ensure(tests.len() == 2, || format!("{} tests in the evidence", tests.len()))?;
    ensure(tests.iter().all(|t| t.get("execution").is_none_or(Value::is_null)), || "a test is bound".into())
}

/// A plan labelled diagnostic before collection, by Module 05's rule: the
/// plain plan offers no collect command and no operation, has a line (not
/// the tool table) for which `reason` holds, and says to run init again
/// with --diagnostic; that plan's collect command carries --diagnostic and
/// it plans no operation either.
fn diagnostic_plan(f: &Flow, reason: impl Fn(&str) -> bool) -> R {
    let plain = f.out("init plan");
    ensure(f.operation.is_none() && !plain.lines().any(|l| l.starts_with("command    butterfly collect")), || format!("the plan offers an assessed collection: {plain}"))?;
    ensure(plain.lines().any(|l| !l.starts_with("tool ") && reason(l)), || format!("no line of the plan gives the reason: {plain}"))?;
    ensure(plain.contains("run init again with --diagnostic"), || format!("the plan does not say how to collect as a diagnostic: {plain}"))?;
    let diag = f.out("init diagnostic");
    let argv = diag.lines().find_map(|l| l.strip_prefix("command    butterfly ")).map(shell_words).unwrap_or_default();
    ensure(argv.first().is_some_and(|a| a == "collect") && argv.iter().any(|a| a == "--diagnostic") && digest_after(diag, "operation  ").is_none(), || {
        format!("the --diagnostic plan: {diag}")
    })
}

/// Every tool path the run record names (its tools, its approved tools and
/// its tool directories): none an Apple one.
fn no_apple_tool(r: &Value) -> R {
    let mut paths: Vec<String> = r["approved_operation"]["tools"].as_array().map(|a| a.iter().filter_map(|t| t["path"].as_str().map(str::to_string)).collect()).unwrap_or_default();
    for k in ["tools", "tool_dirs"] {
        if let Some(o) = r[k].as_object() {
            paths.extend(o.values().filter_map(|v| v.as_str().map(str::to_string)));
        }
    }
    let apple =
        paths.iter().find(|p| p.contains("/Xcode") || p.contains("CommandLineTools") || p.contains("xcrun") || p.starts_with("/usr/bin/") || p.starts_with("/Library/Developer"));
    ensure(apple.is_none(), || format!("the record names an Apple tool: {apple:?}"))
}

/// One change to the evidence's external tools, for the control row.
type ToolsChange = Box<dyn Fn(&mut Vec<Value>)>;

/// What the evidence saved for the image: `transferred`, the analysis
/// build's image with equivalence proven and its digest; else the coverage
/// build's image, equivalence unavailable with the documented macOS C++
/// limit named. The analysis executable is named either way.
fn saved_image(ev: &Value, f: &Flow, transferred: bool) -> R {
    let image = f.p.join("build/sensor");
    let be = &ev["provenance"]["buildEquivalence"];
    let saved = ev["image"]["path"].as_str().and_then(|x| canon(Path::new(x)));
    ensure(be["analysisExecutable"].as_str().and_then(|x| canon(Path::new(x))) == canon(&image), || format!("analysisExecutable {}", be["analysisExecutable"]))?;
    if transferred {
        ensure(be["status"] == "proven" && be["analysisExecutableSha256"] == sha(&image).as_str(), || {
            format!("buildEquivalence {} {}", be["status"], be["analysisExecutableSha256"])
        })?;
        ensure(saved.is_some() && saved == canon(&image), || format!("the evidence's image is {}, not {}", ev["image"]["path"], image.display()))
    } else {
        let named = be["findings"].as_array().is_some_and(|a| a.iter().any(|x| x.as_str().is_some_and(|x| x.contains("C++ on macOS is not proven in this version"))));
        ensure(be["status"] == "unavailable" && named, || format!("buildEquivalence {be}"))?;
        ensure(saved.is_some() && saved == canon(&f.cov.join("sensor")), || format!("the evidence's image is {}, not the coverage build's", ev["image"]["path"]))
    }
}

/// The external tools the evidence says ingest used: exactly one
/// llvm-objdump, the governing directory's (`llvm`); every other tool, git
/// aside, from that directory; none from a Rust toolchain.
fn tools_used(ev: &Value, llvm: &Path) -> R {
    let tools = ev["provenance"]["externalTools"].as_array().ok_or("the evidence lists no external tools")?;
    let objdump: Vec<&Value> = tools.iter().filter(|t| t["name"] == "llvm-objdump").collect();
    let want = llvm.join("llvm-objdump");
    let at = |t: &Value| t["path"].as_str().is_some_and(|x| Path::new(x) == want || canon(Path::new(x)).is_some_and(|c| Some(c) == canon(&want)));
    ensure(objdump.len() == 1 && at(objdump[0]), || format!("ingest's llvm-objdump is {objdump:?}, not {}", want.display()))?;
    let gov = canon(llvm);
    for t in tools {
        let p = PathBuf::from(t["path"].as_str().unwrap_or(""));
        ensure(!p.components().any(|c| c.as_os_str() == ".rustup" || c.as_os_str() == "rustlib"), || format!("{} is a Rust toolchain's: {}", t["name"], p.display()))?;
        let ok = t["name"] == "git" || p.parent() == Some(llvm) || (gov.is_some() && canon(p.parent().unwrap_or(Path::new(""))) == gov);
        ensure(ok, || format!("{} came from {}, not {}", t["name"], p.display(), llvm.display()))?;
    }
    Ok(())
}

/// The binding of one ingested run: the flow ran whole; two tests, both
/// passed; controller 9/9; the inverse reach of lines 11 and 13; each test
/// linked to its own execution of this run; the evidence of the committed
/// clean revision, not diagnostic.
fn binding(f: &Flow) -> R {
    f.assessed()?;
    ensure(!f.preview_wrote, || "the preview wrote butterfly.toml".into())?;
    ensure(f.operation.is_some(), || format!("an assessed plan printed no operation digest: {}", f.out("init plan")))?;
    ensure(f.out("collect").lines().any(|l| l == "outcomes   2 pass, 0 fail, 0 error, 0 skip"), || f.out("collect").to_string())?;
    let r = json(&f.p.join("out/run-record.json"));
    let run_id = r["run_id"].as_str().filter(|s| !s.is_empty()).ok_or("the record names no run")?;
    ensure(r["tools"]["diagnostic"] == false, || format!("the run is diagnostic: {}", r["tools"]))?;
    let results = std::fs::read_to_string(f.p.join("out/results.jsonl")).unwrap_or_default();
    let outcomes: Vec<Value> = results.lines().skip(1).filter_map(|l| serde_json::from_str(l).ok()).collect();
    ensure(outcomes.len() == 2 && outcomes.iter().all(|o| o["outcome"] == "pass"), || format!("results: {results}"))?;
    let ev = json(&f.p.join("evidence.json"));
    let ctl = ev["files"].as_array().and_then(|a| a.iter().find(|x| x["path"].as_str().is_some_and(|p| p.ends_with("src/controller.c")))).cloned().unwrap_or_default();
    ensure(ctl["linesCovered"] == 9 && ctl["linesTotal"] == 9, || format!("controller {}/{}", ctl["linesCovered"], ctl["linesTotal"]))?;
    let (n, fl) = (reached(&ev, NOMINAL), reached(&ev, FAULT));
    ensure(!n.contains(&11) && n.contains(&13) && fl.contains(&11) && !fl.contains(&13), || format!("reach: nominal {n:?}, fault {fl:?}"))?;
    let tests = ev["tests"].as_array().cloned().unwrap_or_default();
    ensure(tests.len() == 2, || format!("{} tests", tests.len()))?;
    for t in &tests {
        ensure(t["execution"]["run"] == run_id && t["execution"]["test"] == t["name"], || format!("not linked to its execution: {t}"))?;
    }
    let src = &ev["provenance"]["sourceRevision"];
    ensure(src["id"]["revision"] == f.head.as_str() && src["state"] == "clean", || format!("the evidence is not of committed clean {}: {src}", f.head))?;
    // on macOS the run's own dSYM, written by the approved dsymutil
    ensure(!MAC || f.p.join("out/symbols/sensor.dSYM").is_dir(), || "the run holds no dSYM of its own".into())
}

#[test]
fn module08_mandatory_rows() {
    let Some(llvm) = llvm() else {
        butterfly_testsupport::fixture_missing("an LLVM clang and clang++ with llvm-profdata and llvm-cov (set LLVM_BIN)");
        return;
    };
    if which("cmake").is_none() {
        butterfly_testsupport::fixture_missing("cmake 3.21 or later");
        return;
    }
    let mut score = Score { rows: Vec::new() };
    let gate = std::env::var("BUTTERFLY_HOST_GATE").is_ok_and(|v| v == "1");
    let id = |lang: &str| match (MAC, lang) {
        (true, "c") => "H01.1.1.1",
        (true, _) => "H01.1.1.2",
        (false, "c") => "H01.2.1.1",
        (false, _) => "H01.2.1.2",
    };
    let llvm_version = version_of(&llvm.join("clang"));
    let flows: Vec<(&str, Flow)> = ["c", "c++"].iter().map(|l| (*l, flow(if *l == "c" { "c" } else { "cxx" }, l, &llvm, &[]))).collect();

    for (lang, f) in &flows {
        let id = id(lang);
        score.row(
            &format!(
                "{id} host: Unix Makefiles; every compile of the coverage build by {}; {llvm_version}, matched by llvm-profdata and llvm-cov; nothing of Rust or Monarch on the commands' PATH{}",
                if *lang == "c" { "clang" } else { "clang++" },
                if gate { "; the case's release and the host's own LLVM at its frozen release" } else { "" }
            ),
            || {
                f.assessed()?;
                let cache = std::fs::read_to_string(f.p.join("build/CMakeCache.txt")).unwrap_or_default();
                ensure(cache.contains("CMAKE_GENERATOR:INTERNAL=Unix Makefiles"), || "the generator is not Unix Makefiles".into())?;
                let want = llvm.join(if *lang == "c" { "clang" } else { "clang++" });
                let drivers = compile_drivers(&f.cov);
                ensure(!drivers.is_empty(), || "no compile commands in the coverage build".into())?;
                for d in &drivers {
                    ensure(Path::new(d) == want || canon(Path::new(d)) == canon(&want) && Path::new(d).file_name() == want.file_name(), || {
                        format!("compiled by {d}, not {}", want.display())
                    })?;
                }
                let rel = |t: &str| release(&version_of(&llvm.join(t)));
                let (cc, pd, cv) = (rel(if *lang == "c" { "clang" } else { "clang++" }), rel("llvm-profdata"), rel("llvm-cov"));
                ensure(cc.is_some() && cc == pd && cc == cv, || format!("the compiler and its LLVM are not matched: clang {cc:?}, llvm-profdata {pd:?}, llvm-cov {cv:?}"))?;
                for t in ["cargo", "rustc", "rustup", "monarch"] {
                    ensure(std::env::split_paths(&bare_path()).all(|d| !d.join(t).exists()), || format!("{t} is on the commands' PATH"))?;
                }
                if gate {
                    let arch = sh(Path::new("/"), "uname", &["-m"]);
                    if MAC {
                        let v = sh(Path::new("/"), "sw_vers", &["-productVersion"]);
                        ensure(v.starts_with("15.") && arch == "arm64", || format!("macOS {v} {arch}, not 15 arm64"))?;
                        ensure(llvm.starts_with("/opt/homebrew"), || format!("{} is not Homebrew's LLVM", llvm.display()))?;
                        ensure(cc.as_deref().is_some_and(|v| v.starts_with(MAC_LLVM_SERIES)), || format!("LLVM {cc:?}, not the frozen {MAC_LLVM_SERIES}x"))?;
                    } else {
                        let os = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
                        ensure(os.contains("VERSION_ID=\"22.04\"") && arch == "x86_64", || format!("{arch}: {os}"))?;
                        ensure(llvm == Path::new(&format!("/usr/lib/llvm-{UBUNTU_LLVM_MAJOR}/bin")), || format!("{} is not the distribution's LLVM {UBUNTU_LLVM_MAJOR}", llvm.display()))?;
                        ensure(cc.as_deref().is_some_and(|v| v.split('.').next() == Some(UBUNTU_LLVM_MAJOR)), || format!("LLVM {cc:?}, not {UBUNTU_LLVM_MAJOR}"))?;
                    }
                }
                Ok(())
            },
        );
        score.row(&format!("{id} binding: from the approved save (preview writes nothing, the save creates butterfly.toml, committed), every step exits 0, an operation digest is planned, both tests pass, controller 9/9, line 11 reached 0/1 nominal and 1/1 fault (line 13 inversely), each test bound to its execution, the evidence of the committed clean revision, not diagnostic"), || binding(f));
        score.row(
            &format!(
                "{id} image: {}",
                if *lang == "c" || !MAC {
                    "the coverage is transferred to the analysis build's image (equivalence proven)"
                } else {
                    "the coverage stays on the coverage build's image, with the documented macOS C++ limit named (Module 03 U9; issue #43)"
                }
            ),
            || {
                f.assessed()?;
                let analysis = f.out("ingest").lines().find(|l| l.starts_with("analysis :")).unwrap_or("").to_string();
                let image = f.p.join("build/sensor").display().to_string();
                // what the evidence saved, not only what ingest printed
                saved_image(&json(&f.p.join("evidence.json")), f, *lang == "c" || !MAC)?;
                if *lang == "c" || !MAC {
                    ensure(analysis.contains(&format!("the coverage is transferred to {image}")), || f.out("ingest").to_string())
                } else {
                    ensure(analysis.contains("the coverage is NOT transferred") && f.out("ingest").contains("C++ on macOS is not proven in this version"), || {
                        f.out("ingest").to_string()
                    })
                }
            },
        );
        score.row(
            &format!("{id} (RED, H4): the preview and the plan say the verified configuration is none (no qualification credit); the record has verified_configuration null"),
            || {
                f.assessed()?;
                let says = |o: &str| o.lines().any(|l| l.starts_with("verified   none:") && l.contains("no qualification credit"));
                ensure(says(f.out("init plan")) && says(f.out("init preview")), || format!("no \"verified   none:\" line: {}", f.out("init plan")))?;
                let r = json(&f.p.join("out/run-record.json"));
                ensure(r.get("verified_configuration") == Some(&Value::Null), || format!("verified_configuration {:?}", r.get("verified_configuration")))
            },
        );
        score.row(&format!("{id} (RED, H1+H5) identity: the record names the tested butterfly (SHA-256 of this binary) and the evidence its clean commit; ingest used exactly one llvm-objdump, the governing LLVM directory's; every other external tool (git aside) is that directory's, none a Rust toolchain's"), || {
            f.assessed()?;
            // every part scored, so the state of H5 shows while H1 is red
            let r = json(&f.p.join("out/run-record.json"));
            let me = Path::new(env!("CARGO_BIN_EXE_butterfly"));
            let ev = json(&f.p.join("evidence.json"));
            let repo = sh(Path::new(env!("CARGO_MANIFEST_DIR")), "git", &["rev-parse", "HEAD"]);
            let parts = [
                ("H1 binary", ensure(r["butterfly"]["sha256"] == sha(me).as_str(), || format!("record butterfly {}", r["butterfly"]))),
                ("commit", ensure(ev["provenance"]["toolCommit"] == repo.as_str() && ev["provenance"]["toolDirty"] == false, || format!("toolCommit {} (dirty {}), not clean {repo}", ev["provenance"]["toolCommit"], ev["provenance"]["toolDirty"]))),
                ("H5 tools", tools_used(&ev, &llvm)),
            ];
            let failed: Vec<String> = parts.into_iter().filter_map(|(what, r)| match r {
                Err(Miss::Fail(m)) => Some(format!("{what}: {m}")),
                _ => None,
            }).collect();
            ensure(failed.is_empty(), || failed.join(" | "))
        });
    }

    // The evidence checks of the image and identity rows, shown to refuse
    // tampered evidence: each made from a flow's real evidence, changed in
    // one place only.
    score.row("control: a version query that exits non-zero gives no version; the image and identity rows' evidence checks accept the true evidence and refuse a moved image, a flipped equivalence status, a changed analysis digest, and a removed, doubled, Rust-toolchain or foreign-directory llvm-objdump", || {
        for (lang, f) in &flows {
            f.assessed()?;
            let transferred = *lang == "c" || !MAC;
            let ev = json(&f.p.join("evidence.json"));
            saved_image(&ev, f, transferred).map_err(|e| format!("{lang}: the true evidence is refused: {e:?}"))?;
            let other = if transferred { f.cov.join("sensor") } else { f.p.join("build/sensor") };
            let mutants: [(&str, &str, Value); 3] = [
                ("a moved image", "/image/path", Value::from(other.display().to_string())),
                ("a flipped status", "/provenance/buildEquivalence/status", Value::from(if transferred { "unavailable" } else { "proven" })),
                ("a changed analysis digest", "/provenance/buildEquivalence/analysisExecutableSha256", Value::from("0".repeat(64))),
            ];
            for (what, at, v) in mutants {
                // the digest is checked only where the coverage is transferred
                if !transferred && at.ends_with("Sha256") {
                    continue;
                }
                let mut m = ev.clone();
                *m.pointer_mut(at).ok_or_else(|| format!("{lang}: no {at}"))? = v;
                ensure(saved_image(&m, f, transferred).is_err(), || format!("{lang}: {what} passes the image row"))?;
            }
        }
        // the version query: a tool that prints a version but exits 1 has
        // none; the same text with exit 0 is read
        let fake = canon(&butterfly_testsupport::scratch_dir("hosts-version")).ok_or("no scratch")?;
        for (name, code, want) in [("llvm-profdata", 1, ""), ("llvm-cov", 0, "LLVM version 23.1.7")] {
            let tool = fake.join(name);
            std::fs::write(&tool, format!("#!/bin/sh\necho 'LLVM version 23.1.7'\nexit {code}\n")).map_err(|e| e.to_string())?;
            std::fs::set_permissions(&tool, std::os::unix::fs::PermissionsExt::from_mode(0o755)).map_err(|e| e.to_string())?;
            ensure(version_of(&tool) == want, || format!("{name} exiting {code}: version read {:?}", version_of(&tool)))?;
        }
        let ev = json(&flows[0].1.p.join("evidence.json"));
        let mut good = ev.clone();
        let tools = good.pointer_mut("/provenance/externalTools").and_then(Value::as_array_mut).ok_or("no externalTools")?;
        let i = tools.iter().position(|t| t["name"] == "llvm-objdump").ok_or("the evidence names no llvm-objdump")?;
        tools[i]["path"] = Value::from(llvm.join("llvm-objdump").display().to_string());
        tools_used(&good, &llvm).map_err(|e| format!("the governing llvm-objdump is refused: {e:?}"))?;
        let rustup = std::env::var("HOME").unwrap_or_default() + "/.rustup/toolchains/x/lib/rustlib/aarch64-apple-darwin/bin/llvm-objdump";
        let changes: [(&str, ToolsChange); 4] = [
            ("removed", Box::new(move |t: &mut Vec<Value>| {
                t.remove(i);
            })),
            ("doubled", Box::new(move |t: &mut Vec<Value>| t.push(t[i].clone()))),
            ("a Rust toolchain's", Box::new(move |t: &mut Vec<Value>| t[i]["path"] = Value::from(rustup.clone()))),
            ("from another directory", Box::new(move |t: &mut Vec<Value>| t[i]["path"] = Value::from("/usr/local/bin/llvm-objdump"))),
        ];
        for (what, change) in changes {
            let mut m = good.clone();
            change(m.pointer_mut("/provenance/externalTools").and_then(Value::as_array_mut).ok_or("no externalTools")?);
            ensure(tools_used(&m, &llvm).is_err(), || format!("an llvm-objdump {what} passes the identity row"))?;
        }
        Ok(())
    });

    let mac_only = |what: &str| -> R { Err(Miss::NotApplicable(format!("{what} is a macOS case"))) };
    score.row("MAC-01 (RED, H1): for C and C++, the run records path (as compiled), version and SHA-256 of the compiler that compiled the language, dsymutil and llvm-dwarfdump, the governing tool directory, and path, SHA-256, UUID and architecture of each image and its companion, each equal to an independent read (otool, lipo, --version); the source clean", || {
        if !MAC {
            return mac_only("MAC-01");
        }
        for (lang, f) in &flows {
            f.assessed()?;
            let r = json(&f.p.join("out/run-record.json"));
            let src = &json(&f.p.join("evidence.json"))["provenance"]["sourceRevision"];
            ensure(src["state"] == "clean" && src["id"]["revision"] == f.head.as_str(), || format!("{lang}: source {src}"))?;
            let compiler = PathBuf::from(compile_drivers(&f.cov).first().cloned().unwrap_or_default());
            // the compiler by the path each compile used, literally (clang
            // and clang++ resolve to one file); the readers by role, at the
            // governing directory however the record spells the path
            let t = tool_at(&r, &compiler).filter(|t| t["tool"] == "compiler").ok_or_else(|| format!("{lang}: the compiler {} is not among the approved tools by that path", compiler.display()))?;
            let mut found = vec![("compiler", t.clone(), compiler)];
            for role in ["dsymutil", "llvm-dwarfdump"] {
                let t = r["approved_operation"]["tools"].as_array().and_then(|a| a.iter().find(|t| t["tool"] == role)).ok_or_else(|| format!("{lang}: no approved {role}"))?;
                let at = PathBuf::from(t["path"].as_str().unwrap_or(""));
                ensure(canon(&at).is_some() && canon(&at) == canon(&llvm.join(role)), || format!("{lang}: the approved {role} is {}, not {}'s", at.display(), llvm.display()))?;
                found.push((role, t.clone(), at));
            }
            for (role, t, path) in found {
                let v = version_of(&path);
                ensure(t["sha256"] == sha(&path).as_str() && !v.is_empty() && t["version"] == v.as_str(), || format!("{lang} {role}: {t}, version read {v:?}"))?;
            }
            ensure(r["tool_dirs"]["governing"].as_str().and_then(|x| canon(Path::new(x))) == canon(&llvm), || format!("{lang}: tool_dirs {}", r["tool_dirs"]))?;
            let images = r["images"].as_array().ok_or_else(|| format!("{lang}: the record has no images"))?;
            for (role, exe, dir) in [("executable", f.cov.join("sensor"), "symbols"), ("analysis-executable", f.p.join("build/sensor"), "analysis-symbols")] {
                let i = images.iter().find(|i| i["role"] == role).ok_or_else(|| format!("{lang}: no {role} image"))?;
                let (u, a) = macho_id(&exe).ok_or_else(|| format!("otool/lipo read no single UUID of {}", exe.display()))?;
                ensure(i["path"].as_str().and_then(|x| canon(Path::new(x))) == canon(&exe) && i["sha256"] == sha(&exe).as_str() && norm(i["uuid"].as_str().unwrap_or("")) == u && i["arch"] == a.as_str(), || format!("{lang} {role}: recorded {i}, read {u} {a}"))?;
                let comp = &i["companion"];
                let rel = format!("{dir}/sensor.dSYM/Contents/Resources/DWARF/sensor");
                ensure(comp["dwarf"] == rel.as_str(), || format!("{lang} {role} companion at {}, not {rel}", comp["dwarf"]))?;
                let (cu, ca) = macho_id(&f.p.join("out").join(&rel)).ok_or_else(|| format!("no UUID read of {rel}"))?;
                ensure(norm(comp["uuid"].as_str().unwrap_or("")) == cu && comp["arch"] == ca.as_str() && cu == u && ca == a, || format!("{lang} {role} companion: {comp}, read {cu} {ca}"))?;
            }
        }
        Ok(())
    });

    // MAC-02: Apple's clang and its matched Apple tools
    let a = MAC.then(|| run(Path::new("/"), "/usr/bin/clang", &["--version"], &[]).1.starts_with("Apple clang").then(|| flow("apple", "c", Path::new("/usr/bin"), &[])));
    score.row("MAC-02 (RED, H2): Apple clang: the plan is labelled diagnostic before collection (init exits 0 offering no collection and no operation, Apple clang named as the reason, run init again with --diagnostic; that plan's collect carries --diagnostic); collect withholds it; ingest binds no test and the trace credits none; the committed clean revision still recorded", || {
        let f = match &a {
            None => return mac_only("MAC-02"),
            Some(None) => return Err(Miss::Fail("this Mac has no Apple clang at /usr/bin/clang: the case cannot run".into())),
            Some(Some(f)) => f,
        };
        diagnostic_plan(f, |l| l.contains("Apple clang") && l.contains("diagnostic"))?;
        f.all_ok()?;
        ensure(f.out("collect").lines().any(|l| l.starts_with("withheld") && l.contains("Apple clang")), || f.out("collect").to_string())?;
        let ev = json(&f.p.join("evidence.json"));
        none_bound(&ev)?;
        let (_, out) = bf(&f.p, &["trace", "check", "--evidence", "evidence.json", "--json"], &[]);
        let rep: Value = serde_json::from_str(&out).unwrap_or(Value::Null);
        ensure(rep["executions"].as_array().is_some_and(|x| x.iter().all(|e| e["credit"] != "credited")), || format!("the trace credits a diagnostic run: {out}"))?;
        let src = &ev["provenance"]["sourceRevision"];
        ensure(src["id"]["revision"] == f.head.as_str() && src["state"] == "clean", || format!("{src}"))
    });

    // MAC-03: the governing tool directory lacks a matched reader. It is
    // collect's: --llvm-bin, else LLVM_BIN, else the LLVM directory beside
    // the compiler. Its dsymutil and llvm-dwarfdump are the only ones an
    // assessed run uses: no xcrun, no Xcode, no PATH dwarfdump.
    let without = |tag: &str, missing: &str| -> Result<(PathBuf, Flow), String> {
        let real = canon(&llvm.join("clang")).ok_or("no clang")?;
        let base = canon(&butterfly_testsupport::scratch_dir(&format!("hosts-llvm-{tag}"))).ok_or("no scratch")?;
        let bin = base.join("bin");
        std::fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
        let lib = real.parent().and_then(Path::parent).ok_or("no lib")?.join("lib");
        std::os::unix::fs::symlink(&lib, base.join("lib")).map_err(|e| e.to_string())?;
        for e in std::fs::read_dir(real.parent().ok_or("no bin")?).map_err(|e| e.to_string())? {
            let e = e.map_err(|e| e.to_string())?;
            let n = e.file_name();
            if n == missing {
                continue;
            }
            if n == "clang" || n == "clang++" || Some(n.as_os_str()) == real.file_name() {
                std::fs::copy(canon(&e.path()).ok_or("unreadable")?, bin.join(&n)).map_err(|e| e.to_string())?;
            } else {
                std::os::unix::fs::symlink(e.path(), bin.join(&n)).map_err(|e| e.to_string())?;
            }
        }
        Ok((bin.clone(), flow(&format!("no-{tag}"), "c", &bin, &[])))
    };
    let refused = |gov: &Path, compiler_dir: &Path, f: &Flow, missing: &str| -> R {
        let g = gov.display().to_string();
        diagnostic_plan(f, |l| l.contains(missing) && l.contains(&g))
            .map_err(|e| Miss::Fail(format!("the plan does not say, before collection, that {missing} is missing from {g}: {e:?}")))?;
        let plans = format!("{}\n{}", f.out("init plan"), f.out("init diagnostic"));
        let outside = plans
            .lines()
            .filter(|l| l.starts_with("tool ") && ["llvm-profdata", "llvm-cov", "llvm-dwarfdump", "dsymutil"].iter().any(|t| l.split_whitespace().nth(1) == Some(t)))
            .find(|l| !l.contains(&g))
            .map(str::to_string);
        ensure(outside.is_none(), || format!("the plan uses a tool outside {g}: {outside:?}"))?;
        f.all_ok()?;
        let r = json(&f.p.join("out/run-record.json"));
        ensure(r["tools"]["diagnostic"] == true, || format!("tools {}", r["tools"]))?;
        ensure(
            r["tool_dirs"]["governing"].as_str().and_then(|x| canon(Path::new(x))) == canon(gov)
                && r["tool_dirs"]["compiler"].as_str().and_then(|x| canon(Path::new(x))) == canon(compiler_dir),
            || format!("tool_dirs {}", r["tool_dirs"]),
        )?;
        no_apple_tool(&r)?;
        none_bound(&json(&f.p.join("evidence.json")))
    };
    let d = MAC.then(|| without("dsymutil", "dsymutil"));
    score.row("MAC-03 (RED, H3) dsymutil absent from the governing directory (the compiler's own): one plan line names dsymutil and that directory before collection; diagnostic plan; no tool outside it; both directories recorded; no Apple tool approved; ingest binds no reach", || match &d {
        None => mac_only("MAC-03"),
        Some(Err(e)) => Err(Miss::Fail(format!("the fixture could not be made: {e}"))),
        Some(Ok((dir, f))) => refused(dir, dir, f, "dsymutil"),
    });
    let w = MAC.then(|| without("dwarfdump", "llvm-dwarfdump"));
    score.row("MAC-03 (RED, H3) llvm-dwarfdump absent from the governing directory: the same, and no PATH dwarfdump", || match &w {
        None => mac_only("MAC-03"),
        Some(Err(e)) => Err(Miss::Fail(format!("the fixture could not be made: {e}"))),
        Some(Ok((dir, f))) => refused(dir, dir, f, "llvm-dwarfdump"),
    });
    let sel = MAC.then(|| -> Result<(PathBuf, Flow), String> {
        let dir = canon(&butterfly_testsupport::scratch_dir("hosts-llvm-selected")).ok_or("no scratch")?;
        for e in std::fs::read_dir(&llvm).map_err(|e| e.to_string())? {
            let e = e.map_err(|e| e.to_string())?;
            if e.file_name() != "dsymutil" {
                std::os::unix::fs::symlink(e.path(), dir.join(e.file_name())).map_err(|e| e.to_string())?;
            }
        }
        Ok((dir.clone(), flow("selected", "c", &llvm, &[("LLVM_BIN", dir.display().to_string())])))
    });
    score.row("MAC-03 (RED, H3) LLVM_BIN selects a directory without dsymutil while the compiler's own has one: the selected directory governs (recorded as governing, the compiler's recorded apart), the same refusal", || match &sel {
        None => mac_only("MAC-03"),
        Some(Err(e)) => Err(Miss::Fail(format!("the fixture could not be made: {e}"))),
        Some(Ok((dir, f))) => refused(dir, &llvm, f, "dsymutil"),
    });
    let (_, c) = &flows[0];
    score.row("MAC-03 companion: a closed run whose collected dSYM is removed, or whose DWARF is replaced by another build's, is refused at ingest (exit 3) naming that file as missing or changed, the evidence unchanged; a missing dSYM beside the executable is recovered by the approved dsymutil (binding row: the run holds its own)", || {
        if !MAC {
            return mac_only("MAC-03");
        }
        c.assessed()?;
        flows[1].1.assessed()?;
        let op = c.operation.clone().ok_or("no operation")?;
        let dwarf_rel = "symbols/sensor.dSYM/Contents/Resources/DWARF/sensor";
        for what in ["removed", "replaced"] {
            let run = c.p.join(format!("out-{what}"));
            copy_dir(&c.p.join("out"), &run);
            if what == "removed" {
                std::fs::remove_dir_all(run.join("symbols")).map_err(|e| e.to_string())?;
            } else {
                std::fs::copy(flows[1].1.p.join("out").join(dwarf_rel), run.join(dwarf_rel)).map_err(|e| e.to_string())?;
            }
            let before = std::fs::read(c.p.join("evidence.json")).unwrap_or_default();
            let (code, out) = bf(&c.p, &["ingest", "--run", run.to_str().unwrap(), "-o", "evidence.json", "--operation", &op], &[]);
            let named = out.lines().any(|l| l.contains("symbols/sensor.dSYM") && (l.contains("missing") || l.contains("cannot be read") || l.contains("changed") || l.contains("SHA-256") || l.contains("digest")));
            ensure(code == 3 && named, || format!("{what}: exit {code}: {out}"))?;
            ensure(std::fs::read(c.p.join("evidence.json")).unwrap_or_default() == before, || format!("{what}: the evidence changed"))?;
        }
        Ok(())
    });
    score.finish();
}

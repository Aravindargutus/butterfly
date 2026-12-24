// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `butterfly init`: approving setup (Module 02, the 11 mandatory cases
//! A01, A02.1, A02.3, A04, A07.1, A08.1, A09.01, A09.02, A10, A11 and
//! A24; BF-SETUP-005, -006, -007, -009, -017, -025, -026, -029, -030,
//! -034, -036, -037).
//!
//! Fixture S is a C project made with `init --starter c --sample-tests
//! --ignore-file`, built with an LLVM clang and coverage in its ignored
//! `build/`, and committed. The approval in the terminal is answered
//! through a pseudo-terminal, as an engineer answers it. Every case needs
//! cmake and an LLVM clang (LLVM_BIN).

use serde_json::Value;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const BF: &str = env!("CARGO_BIN_EXE_butterfly");

fn bf(cwd: &Path, args: &[&str]) -> (i32, String) {
    let out = Command::new(BF).current_dir(cwd).args(args).stdin(Stdio::null()).output().expect("run butterfly");
    (out.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn llvm() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("LLVM_BIN").map(PathBuf::from).into_iter().collect();
    dirs.extend(["/opt/homebrew/opt/llvm/bin", "/usr/local/opt/llvm/bin", "/usr/lib/llvm-18/bin", "/usr/lib/llvm-19/bin", "/usr/lib/llvm-20/bin"].map(PathBuf::from));
    dirs.into_iter().find(|d| ["clang", "llvm-profdata", "llvm-cov"].iter().all(|t| d.join(t).is_file()))
}

fn line(out: &str, prefix: &str) -> String {
    out.lines().find_map(|l| l.strip_prefix(prefix)).map(|d| d.trim().to_string()).unwrap_or_else(|| panic!("no {prefix:?} line: {out}"))
}

fn git(p: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(p)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false", "-c", "init.defaultBranch=main"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Every path under `d` but Git's and the build's, with its bytes, mode
/// and modification time.
fn snapshot(d: &Path) -> BTreeMap<String, String> {
    use std::os::unix::fs::MetadataExt;
    let mut all = BTreeMap::new();
    let mut todo = vec![d.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let p = e.path();
            let rel = p.strip_prefix(d).unwrap().display().to_string();
            if rel == ".git" || rel == "build" {
                continue;
            }
            let m = std::fs::symlink_metadata(&p).unwrap();
            let what = if m.is_dir() {
                todo.push(p.clone());
                "dir".to_string()
            } else {
                format!("file {:x?}", std::fs::read(&p).unwrap())
            };
            all.insert(rel, format!("{what} mode {:o} mtime {}.{}", m.mode(), m.mtime(), m.mtime_nsec()));
        }
    }
    all
}

/// Fixture S in `t`: the project `proj`, built in its ignored `build/` and
/// committed; `None` without the tools.
fn project(t: &Path) -> Option<PathBuf> {
    let Some(llvm) = llvm() else {
        butterfly_testsupport::fixture_missing("an LLVM clang with llvm-profdata and llvm-cov (set LLVM_BIN)");
        return None;
    };
    if Command::new("cmake").arg("--version").output().map(|o| !o.status.success()).unwrap_or(true) {
        butterfly_testsupport::fixture_missing("cmake 3.21 or later");
        return None;
    }
    let args = ["init", "proj", "--starter", "c", "--sample-tests", "--ignore-file"];
    let (_, preview) = bf(t, &[&args[..], &["--preview"]].concat());
    let (code, out) = bf(t, &[&args[..], &["--approve-config", &line(&preview, "configuration ")]].concat());
    assert_eq!(code, 0, "{out}");
    let p = std::fs::canonicalize(t.join("proj")).unwrap();
    cmake_build(&p, &llvm);
    git(&p, &["init", "-q"]);
    git(&p, &["add", "-A"]);
    git(&p, &["commit", "-qm", "starter"]);
    Some(p)
}

/// The project configured and built in `build/` with the LLVM clang and
/// coverage.
fn cmake_build(p: &Path, llvm: &Path) {
    let mut cmake = vec![
        "-S".to_string(),
        ".".into(),
        "-B".into(),
        "build".into(),
        format!("-DCMAKE_C_COMPILER={}", llvm.join("clang").display()),
        "-DCMAKE_C_FLAGS=-fprofile-instr-generate -fcoverage-mapping -O0 -g".into(),
    ];
    if cfg!(target_os = "macos") {
        let out = Command::new("xcrun").arg("--show-sdk-path").output().unwrap();
        cmake.push(format!("-DCMAKE_OSX_SYSROOT={}", String::from_utf8_lossy(&out.stdout).trim()));
    }
    for a in [cmake, vec!["--build".into(), "build".into()]] {
        let o = Command::new("cmake").current_dir(p).args(&a).output().unwrap();
        assert!(o.status.success(), "cmake {a:?}: {}", String::from_utf8_lossy(&o.stderr));
    }
}

/// The setup every case approves, or not: collection into a folder beside
/// the project, and the cases template, which is a write to approve.
const SETUP: [&str; 9] = ["init", "--build", "build", "--out", "../proj-out", "--trace", "templates", "--template", "cases"];

/// `init` in a pseudo-terminal: what it prints, and what is typed to it.
struct Pty {
    input: std::fs::File,
    rx: std::sync::mpsc::Receiver<Vec<u8>>,
    child: std::process::Child,
    seen: String,
    /// The terminal's other end, held until the output is read: on macOS
    /// what is not yet read is lost once the last holder closes it.
    slave: Option<std::os::fd::OwnedFd>,
}

impl Pty {
    fn spawn(cwd: &Path, args: &[&str], env: &[(&str, &Path)]) -> Pty {
        use std::os::fd::{FromRawFd, OwnedFd};
        let (mut m, mut s) = (0, 0);
        // SAFETY: openpty writes two new descriptors, each owned below.
        let r = unsafe { libc::openpty(&mut m, &mut s, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) };
        assert_eq!(r, 0, "openpty: {}", std::io::Error::last_os_error());
        // SAFETY: fresh descriptors from openpty, owned once each.
        let (master, slave) = unsafe { (std::fs::File::from_raw_fd(m), OwnedFd::from_raw_fd(s)) };
        let child = {
            let mut c = Command::new(BF);
            c.current_dir(cwd).args(args);
            c.stdin(Stdio::from(slave.try_clone().unwrap())).stdout(Stdio::from(slave.try_clone().unwrap())).stderr(Stdio::from(slave.try_clone().unwrap()));
            for (k, v) in env {
                c.env(k, v);
            }
            c.spawn().unwrap()
        };
        let mut reader = master.try_clone().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        Pty { input: master, rx, child, seen: String::new(), slave: Some(slave) }
    }

    fn wait_for(&mut self, what: &str) {
        let until = Instant::now() + Duration::from_secs(120);
        while !self.seen.contains(what) {
            match self.rx.recv_timeout(until.saturating_duration_since(Instant::now()).min(Duration::from_millis(200))) {
                Ok(b) => self.seen += &String::from_utf8_lossy(&b),
                Err(_) if Instant::now() < until => {}
                Err(_) => panic!("no {what:?} within 120 s: {}", self.seen),
            }
        }
    }

    fn send(&mut self, s: &str) {
        self.input.write_all(s.as_bytes()).unwrap();
    }

    fn finish(mut self) -> (i32, String) {
        let status = self.child.wait().unwrap();
        // the program has ended; what it wrote is read until nothing more
        // comes, and only then is the terminal closed
        while let Ok(b) = self.rx.recv_timeout(Duration::from_millis(500)) {
            self.seen += &String::from_utf8_lossy(&b);
        }
        drop(self.slave.take());
        (status.code().unwrap_or(-1), self.seen.replace("\r\n", "\n"))
    }
}

const PROMPT: &str = "type yes to apply: ";

fn plan_digest(out: &str) -> String {
    let d = line(out, "plan          ");
    assert!(d.starts_with("sha256:") && d.len() == 71, "a full plan digest: {d}");
    d
}

#[test]
fn a01_the_whole_plan_is_shown_and_only_the_approved_setup_is_applied() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path()) else { return };
    let commits = git(&p, &["rev-list", "--count", "HEAD"]);
    let before = snapshot(&p);
    let (code, preview) = bf(&p, &[&SETUP[..], &["--preview"]].concat());
    assert_eq!(code, 0, "{preview}");
    assert_eq!(snapshot(&p), before, "a preview writes nothing");
    let config = line(&preview, "configuration ");
    let plan = plan_digest(&preview);
    assert!(config.starts_with("sha256:") && config.len() == 71, "{preview}");
    // scope, inputs, writes, the command, the folder it runs in, the
    // environment it reads, and the tools, each by its digest
    for want in ["project    ", "source     commit ", "build      build (CMake, 3 registered test(s))", "out        ../proj-out (collect creates it)"] {
        assert!(preview.contains(want), "{want}: {preview}");
    }
    let mut roles = vec!["compiler", "ctest", "llvm-profdata", "llvm-cov"];
    if cfg!(target_os = "macos") {
        roles.extend(["llvm-dwarfdump", "dsymutil"]);
    }
    assert!(preview.contains("target     build/proj_sample_tests (SHA-256 "), "the executable, by its bytes: {preview}");
    assert!(preview.contains("compiled   2 source(s) and 1 header(s) of the project, each bound by its bytes"), "{preview}");
    for role in roles {
        assert!(preview.lines().any(|l| l.starts_with(&format!("tool       {role} ")) && l.contains("(SHA-256 ")), "{role}: {preview}");
    }
    let op = line(&preview, "operation  ").split(' ').next().unwrap().to_string();
    assert!(op.starts_with("sha256:") && op.len() == 71, "{preview}");
    assert!(preview.contains(&format!("command    butterfly collect --build build --out ../proj-out --operation {op} --plan <this plan's digest, once applied>")), "{preview}");
    assert!(
        preview.contains(&format!("next       butterfly collect --build build --out ../proj-out --operation {op}\n")),
        "a preview names no plan in the command: it approved nothing: {preview}"
    );
    assert!(preview.contains(&format!("  in       {}\n", p.display())) && preview.contains("  env      LLVM_BIN"), "{preview}");
    let creates = line(&preview, "  creates  ");
    assert!(!creates.contains("SHA-256") && !creates.contains("sha256"), "no digest is invented for what does not exist yet: {creates}");
    assert!(preview.contains("create     verification/cases/cases.yaml.in   (") && preview.contains("sha256 "), "{preview}");

    let (code, out) = bf(&p, &[&SETUP[..], &["--approve-config", &config]].concat());
    assert_eq!(code, 0, "{out}");
    assert_eq!(line(&out, "applied    "), plan, "what is applied is the plan shown");
    let after = snapshot(&p);
    let added: Vec<&String> = after.keys().filter(|k| !before.contains_key(*k)).collect();
    assert_eq!(added, ["verification", "verification/cases", "verification/cases/cases.yaml.in"], "only the approved writes");
    assert!(before.iter().all(|(k, v)| after.get(k) == Some(v)), "nothing else touched");
    assert_eq!(git(&p, &["rev-list", "--count", "HEAD"]), commits, "no commit by init");
    assert!(out.contains(&format!("next       butterfly collect --build build --out ../proj-out --operation {op} --plan {plan}\n")), "{out}");
}

/// Review of 0bc1acf, P1 (A01, A09): another build of the executable at
/// the same path, put there while the engineer reads the plan.
#[test]
fn a01_r_an_executable_replaced_at_the_prompt_is_named_and_nothing_is_written() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path()) else { return };
    let exe = p.join("build/proj_sample_tests");
    let original = std::fs::read(&exe).unwrap();
    let mut pty = Pty::spawn(&p, &SETUP, &[]);
    pty.wait_for(PROMPT);
    // other bytes at the same path; the build's own files untouched
    std::fs::write(&exe, [original.as_slice(), b"\0"].concat()).unwrap();
    let before = snapshot(&p);
    pty.send("yes\n");
    let (code, out) = pty.finish();
    assert_eq!(code, 2, "{out}");
    assert!(out.lines().any(|l| l.starts_with("changed    file build/proj_sample_tests: was a file, SHA-256 ")), "the executable is named: {out}");
    assert!(out.contains("nothing was written"), "{out}");
    assert_eq!(snapshot(&p), before);
    assert!(!p.join("verification").exists());
    // the same bytes again: the plan stands as it was
    std::fs::write(&exe, &original).unwrap();
    let mut pty = Pty::spawn(&p, &SETUP, &[]);
    pty.wait_for(PROMPT);
    pty.send("yes\n");
    let (code, out) = pty.finish();
    assert_eq!(code, 0, "{out}");
    // an executable that cannot be read is refused, not planned around
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o111)).unwrap();
    if std::fs::read(&exe).is_err() {
        let (code, out) = bf(&p, &["init", "--build", "build", "--out", "../proj-out-2", "--preview"]);
        assert_eq!(code, 2, "{out}");
        assert!(out.contains("refused    the executable the tests run, build/proj_sample_tests, cannot be read ("), "{out}");
    }
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn a02_1_declining_at_the_prompt_writes_nothing_and_says_so() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path()) else { return };
    let before = snapshot(&p);
    let mut pty = Pty::spawn(&p, &SETUP, &[]);
    pty.wait_for(PROMPT);
    pty.send("no\n");
    let (code, out) = pty.finish();
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("not applied: nothing was written"), "{out}");
    assert_eq!(snapshot(&p), before);
}

#[test]
fn a02_3_end_of_input_at_the_prompt_writes_nothing_and_says_so() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path()) else { return };
    let before = snapshot(&p);
    let mut pty = Pty::spawn(&p, &SETUP, &[]);
    pty.wait_for(PROMPT);
    pty.send("\u{4}");
    let (code, out) = pty.finish();
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("no answer: nothing was written"), "{out}");
    assert_eq!(snapshot(&p), before);
}

#[test]
fn a04_the_same_setup_again_asks_nothing_and_touches_nothing() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path()) else { return };
    let (_, preview) = bf(&p, &[&SETUP[..], &["--preview"]].concat());
    let (code, out) = bf(&p, &[&SETUP[..], &["--approve-config", &line(&preview, "configuration ")]].concat());
    assert_eq!(code, 0, "{out}");
    let before = snapshot(&p);
    let mut pty = Pty::spawn(&p, &SETUP, &[]);
    let (code, out) = {
        // nothing is asked: the run ends without a prompt
        pty.wait_for("nothing to write");
        pty.finish()
    };
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains(PROMPT) && !out.contains("configuration sha256:"), "no confirmation: {out}");
    assert_eq!(snapshot(&p), before, "no rewrite, no modification time changed");
}

#[test]
fn a07_1_a_run_folder_git_would_see_is_refused_with_an_eligible_one_offered() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path()) else { return };
    std::fs::create_dir(p.join("docs")).unwrap();
    std::fs::write(p.join("docs/notes.md"), "tracked\n").unwrap();
    git(&p, &["add", "-A"]);
    git(&p, &["commit", "-qm", "docs"]);
    let before = snapshot(&p);
    for out in ["docs", "runs", "docs/run"] {
        let (code, said) = bf(&p, &["init", "--build", "build", "--out", out, "--trace", "skip"]);
        assert_eq!(code, 2, "{out}: {said}");
        let refused = line(&said, "refused    ");
        assert!(refused.contains("An eligible folder is ../proj-out: give --out ../proj-out"), "{out}: {said}");
        assert!(said.contains("nothing was written"), "{out}: {said}");
    }
    assert_eq!(snapshot(&p), before, "no ignore file edited, nothing written");
    // the folder offered is one setup accepts
    let (code, said) = bf(&p, &["init", "--build", "build", "--out", "../proj-out", "--trace", "skip", "--preview"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("out        ../proj-out (collect creates it)"), "{said}");
}

#[test]
fn a08_1_an_empty_ignored_folder_gets_a_new_run_folder_inside_it() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path()) else { return };
    std::fs::create_dir(p.join("out")).unwrap();
    let before = snapshot(&p);
    let args = ["init", "--build", "build", "--out", "out", "--trace", "skip"];
    let (code, said) = bf(&p, &[&args[..], &["--preview"]].concat());
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("out        out/run-1 (a new run folder in the empty folder out; collect creates it)"), "{said}");
    assert_eq!(snapshot(&p), before, "no write before approval");
    // and the run goes there
    let next: Vec<&str> = said.lines().filter_map(|l| l.strip_prefix("next       ")).collect();
    // a preview approved nothing, so its command names no plan
    assert!(next[0].starts_with("butterfly collect --build build --out out/run-1 --operation sha256:") && !next[0].contains("--plan"), "{said}");
    let collect: Vec<String> = shell_words(next[0]);
    let o = Command::new(BF).current_dir(&p).args(&collect[1..]).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(p.join("out/run-1/run-record.json").is_file());
}

/// The words of a printed command, quoted as `sh_quote` quotes them.
fn shell_words(cmd: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let (mut quoted, mut any) = (false, false);
    for c in cmd.chars() {
        match c {
            '\'' => {
                quoted = !quoted;
                any = true;
            }
            ' ' if !quoted => {
                if any || !cur.is_empty() {
                    words.push(std::mem::take(&mut cur));
                }
                any = false;
            }
            _ => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        words.push(cur);
    }
    words
}

#[test]
fn a09_01_a_source_changed_at_the_prompt_is_named_and_nothing_runs() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path()) else { return };
    let mut pty = Pty::spawn(&p, &SETUP, &[]);
    pty.wait_for(PROMPT);
    let src = p.join("src/proj_lib.c");
    std::fs::write(&src, std::fs::read_to_string(&src).unwrap() + "/* changed after the preview */\n").unwrap();
    let before = snapshot(&p);
    pty.send("yes\n");
    let (code, out) = pty.finish();
    assert_eq!(code, 2, "{out}");
    assert!(out.lines().any(|l| l.starts_with("changed    source src/proj_lib.c: was unchanged since the commit, now modified (M)")), "the changed input is named: {out}");
    assert!(out.contains("refused    the project changed since the plan was made: nothing was written and nothing approved stands"), "{out}");
    assert_eq!(snapshot(&p), before, "no operation");
    assert!(!p.join("verification").exists());
}

/// Review of 0bc1acf, P2 (A09.01): a compiled source Git does not list --
/// ignored, or in a project with no commit yet -- is bound by its bytes.
#[test]
fn a09_01_r_a_compiled_source_git_does_not_list_is_bound_by_its_bytes() {
    for case in ["ignored", "no commit yet"] {
        let t = tempfile::tempdir().unwrap();
        let Some(p) = project(t.path()) else { return };
        if case == "ignored" {
            let gi = p.join(".gitignore");
            std::fs::write(&gi, std::fs::read_to_string(&gi).unwrap() + "/src/proj_lib.c\n").unwrap();
            git(&p, &["rm", "-q", "--cached", "src/proj_lib.c"]);
            git(&p, &["commit", "-qam", "ignore the source"]);
            assert_eq!(git(&p, &["status", "--porcelain"]), "", "{case}: git lists nothing");
        } else {
            std::fs::remove_dir_all(p.join(".git")).unwrap();
            git(&p, &["init", "-q"]);
        }
        for (file, what) in [("src/proj_lib.c", "source"), ("include/proj_lib.h", "header")] {
            let mut pty = Pty::spawn(&p, &SETUP, &[]);
            pty.wait_for(PROMPT);
            let f = p.join(file);
            let was = std::fs::read(&f).unwrap();
            std::fs::write(&f, [was.as_slice(), b"/* changed at the prompt */\n"].concat()).unwrap();
            let before = snapshot(&p);
            pty.send("yes\n");
            let (code, out) = pty.finish();
            assert_eq!(code, 2, "{case}, {what}: {out}");
            assert!(out.lines().any(|l| l.starts_with(&format!("changed    file {file}: was a file, SHA-256 "))), "{case}, {what} named: {out}");
            assert_eq!(snapshot(&p), before, "{case}, {what}: nothing written");
            std::fs::write(&f, was).unwrap();
        }
    }
}

#[test]
fn a09_02_a_tool_replaced_at_the_prompt_is_named_and_nothing_runs() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path()) else { return };
    // the LLVM tools collect is to use, as copies the test can replace
    let tools = t.path().join("tools");
    std::fs::create_dir(&tools).unwrap();
    let llvm = llvm().unwrap();
    let copy = |tool: &str| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::copy(llvm.join(tool), tools.join(tool)).unwrap();
        std::fs::set_permissions(tools.join(tool), std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    // the governing directory supplies every LLVM tool collect runs: on
    // macOS a reader missing from it makes the run a diagnostic and no
    // collection is offered (Module 08 R5, H3)
    for tool in ["llvm-profdata", "llvm-cov"].into_iter().chain(if cfg!(target_os = "macos") { vec!["dsymutil", "llvm-dwarfdump"] } else { vec![] }) {
        copy(tool);
    }
    let mut pty = Pty::spawn(&p, &SETUP, &[("LLVM_BIN", &tools)]);
    pty.wait_for(PROMPT);
    assert!(pty.seen.contains(&format!("  env      LLVM_BIN={}", tools.display())), "{}", pty.seen);
    // the same tool, the same version, other bytes
    let mut bytes = std::fs::read(tools.join("llvm-profdata")).unwrap();
    bytes.push(0);
    std::fs::write(tools.join("llvm-profdata"), bytes).unwrap();
    let before = snapshot(&p);
    pty.send("yes\n");
    let (code, out) = pty.finish();
    assert_eq!(code, 2, "{out}");
    assert!(out.lines().any(|l| l.starts_with(&format!("changed    tool llvm-profdata: was {}/llvm-profdata, SHA-256 ", tools.display()))), "{out}");
    assert!(out.contains("nothing was written"), "{out}");
    assert_eq!(snapshot(&p), before);

    // review of 0bc1acf, P2: on macOS the symbol tools collect runs are
    // bound too, and so is which of them it would choose
    if !cfg!(target_os = "macos") {
        return;
    }
    copy("llvm-profdata");
    // the dsymutil approved removed at the prompt: a change of which
    // dsymutil runs (there is no fallback to Xcode's since Module 08 R5)
    let mut pty = Pty::spawn(&p, &SETUP, &[("LLVM_BIN", &tools)]);
    pty.wait_for(PROMPT);
    std::fs::remove_file(tools.join("dsymutil")).unwrap();
    let before = snapshot(&p);
    pty.send("yes\n");
    let (code, out) = pty.finish();
    assert_eq!(code, 2, "a change of which dsymutil runs: {out}");
    assert!(out.lines().any(|l| l.starts_with(&format!("changed    tool dsymutil: was {}/dsymutil, SHA-256 ", tools.display()))), "{out}");
    assert_eq!(snapshot(&p), before, "dsymutil removed: nothing written");
    copy("dsymutil");
    for tool in ["llvm-dwarfdump", "dsymutil"] {
        let mut pty = Pty::spawn(&p, &SETUP, &[("LLVM_BIN", &tools)]);
        pty.wait_for(PROMPT);
        let mut bytes = std::fs::read(tools.join(tool)).unwrap();
        bytes.push(0);
        std::fs::write(tools.join(tool), bytes).unwrap();
        let before = snapshot(&p);
        pty.send("yes\n");
        let (code, out) = pty.finish();
        assert_eq!(code, 2, "{tool}: {out}");
        assert!(out.lines().any(|l| l.starts_with(&format!("changed    tool {tool}: was {}/{tool}, SHA-256 ", tools.display()))), "{tool}: {out}");
        assert_eq!(snapshot(&p), before, "{tool}: nothing written");
        copy(tool);
    }
}

#[test]
fn a10_after_a_refusal_a_fresh_plan_is_read_and_only_it_is_applied() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path()) else { return };
    let (_, first) = bf(&p, &[&SETUP[..], &["--preview"]].concat());
    let refused = plan_digest(&first);
    let mut pty = Pty::spawn(&p, &SETUP, &[]);
    pty.wait_for(PROMPT);
    let src = p.join("src/proj_lib.c");
    std::fs::write(&src, std::fs::read_to_string(&src).unwrap() + "/* changed */\n").unwrap();
    pty.send("yes\n");
    let (code, out) = pty.finish();
    assert_eq!(code, 2, "{out}");
    // a complete recheck: everything read again, a new plan shown, and
    // only that plan applied
    let mut pty = Pty::spawn(&p, &SETUP, &[]);
    pty.wait_for(PROMPT);
    let fresh = plan_digest(&pty.seen.replace("\r\n", "\n"));
    assert_ne!(fresh, refused, "the plan is the project as it is now");
    assert!(pty.seen.contains("and 1 path(s) changed since it (git status)"), "{}", pty.seen);
    pty.send("yes\n");
    let (code, out) = pty.finish();
    assert_eq!(code, 0, "{out}");
    assert_eq!(line(&out, "applied    "), fresh);
    assert!(p.join("verification/cases/cases.yaml.in").is_file());
}

#[test]
fn a11_without_a_terminal_or_an_approval_the_plan_is_shown_and_nothing_happens() {
    // exit 2, as BF-SETUP-026 and -020 say: CI cannot read an unapplied
    // plan as success. The matrix's "exit 0" for A11 is recorded as a
    // conflict with them, decided for exit 2
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path()) else { return };
    let before = snapshot(&p);
    let (code, out) = bf(&p, &[&SETUP[..], &["--non-interactive"]].concat());
    assert_eq!(code, 2, "{out}");
    plan_digest(&out);
    assert!(line(&out, "configuration ").len() == 71, "{out}");
    assert!(!out.contains(PROMPT), "no prompt: {out}");
    assert!(out.contains("refused    no approval: give --approve-config sha256:"), "{out}");
    assert_eq!(snapshot(&p), before, "no side effects");
}

#[test]
fn a24_the_run_the_plan_approves_records_the_plan_and_its_evidence_carries_it() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path()) else { return };
    let (_, preview) = bf(&p, &[&SETUP[..], &["--preview"]].concat());
    assert!(!t.path().join("proj-out").exists());
    let (code, out) = bf(&p, &[&SETUP[..], &["--approve-config", &line(&preview, "configuration ")]].concat());
    assert_eq!(code, 0, "{out}");
    let plan = line(&out, "applied    ");
    let op = line(&out, "operation  ").split(' ').next().unwrap().to_string();
    git(&p, &["add", "-A"]);
    git(&p, &["commit", "-qm", "setup"]);
    let next: Vec<&str> = out.lines().filter_map(|l| l.strip_prefix("next       ")).collect();
    assert_eq!(next[0], format!("butterfly collect --build build --out ../proj-out --operation {op} --plan {plan}"));
    for cmd in &next[..2] {
        let words = shell_words(cmd);
        let o = Command::new(BF).current_dir(&p).args(&words[1..]).output().unwrap();
        assert!(o.status.success(), "{cmd}: {}", String::from_utf8_lossy(&o.stderr));
    }
    // a run record of its own: a fresh run, the plan that approved it, and
    // every file it created with the digest it has now that it exists
    let record: Value = serde_json::from_str(&std::fs::read_to_string(t.path().join("proj-out/run-record.json")).unwrap()).unwrap();
    assert_eq!(record["plan"], plan.as_str());
    assert_eq!(record["operation"], op.as_str());
    assert!(record["run_id"].as_str().unwrap().starts_with("collect-"));
    let execs = record["executions"].as_array().unwrap();
    assert_eq!(execs.len(), 3);
    for e in execs {
        assert_eq!(e["junit"]["sha256"].as_str().unwrap().len(), 64, "{e}");
    }
    let evidence: Value = serde_json::from_str(&std::fs::read_to_string(p.join("evidence.json")).unwrap()).unwrap();
    assert_eq!(evidence["provenance"]["setupPlan"], plan.as_str(), "the evidence names the plan");
    assert_eq!(evidence["provenance"]["setupOperation"], op.as_str(), "and the operation checked");
    // a digest that is not one is refused before anything runs, and a plan
    // alone, which collect cannot check, is not taken as an approval
    for args in [&["--operation", "sha256:abc"][..], &["--plan", plan.as_str()][..]] {
        let o = Command::new(BF).current_dir(&p).args(["collect", "--build", "build", "--out", "../other"]).args(args).output().unwrap();
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(!o.status.success() && (err.contains("not a digest") || err.contains("is given with the --operation")), "{args:?}: {err}");
        assert!(!t.path().join("other").exists());
    }
}

/// Review of 0bc1acf, P1 (A24): what is collected under a plan is the
/// collection it showed. A test registered after approval, or another
/// build of the executable, runs nothing under it.
#[test]
fn a24_r_a_collection_other_than_the_one_planned_runs_nothing() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path()) else { return };
    let (_, preview) = bf(&p, &[&SETUP[..], &["--preview"]].concat());
    let (code, out) = bf(&p, &[&SETUP[..], &["--approve-config", &line(&preview, "configuration ")]].concat());
    assert_eq!(code, 0, "{out}");
    git(&p, &["add", "-A"]);
    git(&p, &["commit", "-qm", "setup"]);
    let printed = out.lines().find_map(|l| l.strip_prefix("next       butterfly collect ")).unwrap().to_string();
    let words = shell_words(&format!("collect {printed}"));
    let run = || Command::new(BF).current_dir(&p).args(&words).output().unwrap();

    // a fourth test, registered after approval; the checkout is unchanged
    let ctest = p.join("build/CTestTestfile.cmake");
    let registered = std::fs::read_to_string(&ctest).unwrap();
    let exe = p.join("build/proj_sample_tests");
    std::fs::write(&ctest, format!("{registered}add_test([=[sample_again]=] \"{}\" \"in_range\")\n", exe.display())).unwrap();
    assert_eq!(git(&p, &["status", "--porcelain"]), "");
    let o = run();
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(!o.status.success(), "{err}");
    assert!(err.contains("this is not the collection init planned") && err.contains("sample_again") && err.contains("Nothing was run"), "{err}");
    assert!(!t.path().join("proj-out").exists(), "no test ran");
    std::fs::write(&ctest, &registered).unwrap();

    // another build of the executable at the same path
    let original = std::fs::read(&exe).unwrap();
    std::fs::write(&exe, [original.as_slice(), b"\0"].concat()).unwrap();
    let o = run();
    assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains("this is not the collection init planned"), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(!t.path().join("proj-out").exists());
    std::fs::write(&exe, &original).unwrap();

    // the collection as planned runs
    let o = run();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));

    // a plan with nothing to write approves nothing: its command names no
    // plan, and the operation it prints is still checked
    let (code, again) = bf(&p, &["init", "--build", "build", "--out", "../proj-out-2", "--trace", "templates", "--template", "cases"]);
    assert_eq!(code, 0, "{again}");
    assert!(again.contains("nothing to write"), "{again}");
    let cmd = again.lines().find_map(|l| l.strip_prefix("next       butterfly collect ")).unwrap();
    assert!(cmd.contains(" --operation sha256:") && !cmd.contains("--plan"), "{cmd}");
    assert!(!again.contains("nothing to approve: the collect command names it"), "{again}");
}

/// Review of 5932207, P1 (A24): what a CTest file registers or how it runs
/// a test, when it is known only to CTest (an `include`, as CMake's
/// TEST_INCLUDE_FILES writes), is not checked and not claimed: the plan
/// says so and offers a manual collection. A working directory the file
/// states is part of the operation.
#[test]
fn a24_r2_how_each_test_runs_is_checked_or_not_claimed() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path()) else { return };
    let ctest = p.join("build/CTestTestfile.cmake");
    let registered = std::fs::read_to_string(&ctest).unwrap();
    let first = registered.lines().find_map(|l| l.strip_prefix("add_test([=[")).and_then(|l| l.split_once("]=]")).unwrap().0.to_string();
    let elsewhere = t.path().join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    let op = |out: &str| line(out, "operation  ").split(' ').next().unwrap().to_string();
    let preview = || bf(&p, &["init", "--build", "build", "--out", "../proj-out", "--trace", "skip", "--preview"]);

    // a working directory stated in the file: another operation
    let (code, plain) = preview();
    assert_eq!(code, 0, "{plain}");
    std::fs::write(&ctest, format!("{registered}set_tests_properties([=[{first}]=] PROPERTIES WORKING_DIRECTORY \"{}\")\n", elsewhere.display())).unwrap();
    let (code, moved) = preview();
    assert_eq!(code, 0, "{moved}");
    assert_ne!(op(&plain), op(&moved), "the folder a test runs in is part of the operation");
    let printed = plain.lines().find_map(|l| l.strip_prefix("next       butterfly collect ")).unwrap().to_string();
    let o = Command::new(BF).current_dir(&p).args(shell_words(&format!("collect {printed}"))).output().unwrap();
    assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains("this is not the collection init planned"), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(!t.path().join("proj-out").exists(), "no test ran");

    // the same, through a file the registration includes: not read, so
    // nothing is checked and nothing is claimed
    let settings = p.join("build/test-settings.cmake");
    std::fs::write(&settings, format!("set_tests_properties([=[{first}]=] PROPERTIES WORKING_DIRECTORY \"{}\")\n", elsewhere.display())).unwrap();
    std::fs::write(&ctest, format!("{registered}include(\"{}\")\n", settings.display())).unwrap();
    let (code, out) = preview();
    assert_eq!(code, 0, "setup stays usable: {out}");
    assert!(out.contains("operation  none checked: the build's CTest files say what init does not read without running CTest (CTestTestfile.cmake: include("), "{out}");
    let cmd = out.lines().find_map(|l| l.strip_prefix("next       butterfly collect ")).unwrap().to_string();
    assert!(!cmd.contains("--operation") && !cmd.contains("--plan"), "a manual collection: {cmd}");
    // an operation computed before the include is not accepted with it
    let o = Command::new(BF).current_dir(&p).args(shell_words(&format!("collect {printed}"))).output().unwrap();
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(!o.status.success() && err.contains("cannot be checked") && err.contains("include("), "{err}");
    assert!(!t.path().join("proj-out").exists());
    // the manual collection runs, and claims no setup operation or plan
    std::fs::write(elsewhere.join(".keep"), "").unwrap();
    let o = Command::new(BF).current_dir(&p).args(shell_words(&format!("collect {cmd}"))).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let record: Value = serde_json::from_str(&std::fs::read_to_string(t.path().join("proj-out/run-record.json")).unwrap()).unwrap();
    assert!(record["operation"].is_null() && record["plan"].is_null(), "{record}");
}

/// Review of 5932207, P2 (A09.01): the headers of a target in an
/// `add_subdirectory` are bound as a top-level target's are, and a
/// compiled object whose dependency file is gone refuses the plan by name.
#[test]
fn a09_01_r2_nested_targets_are_bound_and_a_missing_dependency_file_is_named() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path()) else { return };
    // the library moves to src/, as its own CMake folder; its header is
    // ignored, so only its bytes can show a change
    let top = p.join("CMakeLists.txt");
    let cml = std::fs::read_to_string(&top).unwrap();
    let lib: Vec<&str> = cml.lines().filter(|l| l.starts_with("add_library(") || l.starts_with("target_include_directories(")).collect();
    assert_eq!(lib.len(), 2, "{cml}");
    std::fs::write(p.join("src/CMakeLists.txt"), lib.join("\n").replace("src/proj_lib.c", "proj_lib.c").replace(" PUBLIC include", " PUBLIC ../include") + "\n").unwrap();
    std::fs::write(&top, cml.replace(lib[0], "add_subdirectory(src)").replace(&format!("{}\n", lib[1]), "")).unwrap();
    let gi = p.join(".gitignore");
    std::fs::write(&gi, std::fs::read_to_string(&gi).unwrap() + "/include/proj_lib.h\n").unwrap();
    git(&p, &["rm", "-q", "--cached", "include/proj_lib.h"]);
    git(&p, &["add", "-A"]);
    git(&p, &["commit", "-qm", "nested library"]);
    std::fs::remove_dir_all(p.join("build")).unwrap();
    cmake_build(&p, &llvm().unwrap());
    assert!(p.join("build/src/CMakeFiles/proj_lib.dir/DependInfo.cmake").is_file(), "the library is a nested target");

    let mut pty = Pty::spawn(&p, &SETUP, &[]);
    pty.wait_for(PROMPT);
    assert!(pty.seen.contains("compiled   2 source(s) and 1 header(s) of the project"), "{}", pty.seen);
    let h = p.join("include/proj_lib.h");
    let was = std::fs::read(&h).unwrap();
    std::fs::write(&h, [was.as_slice(), b"/* changed at the prompt */\n"].concat()).unwrap();
    let before = snapshot(&p);
    pty.send("yes\n");
    let (code, out) = pty.finish();
    assert_eq!(code, 2, "{out}");
    assert!(out.lines().any(|l| l.starts_with("changed    file include/proj_lib.h: was a file, SHA-256 ")), "{out}");
    assert_eq!(snapshot(&p), before, "nothing written");
    std::fs::write(&h, was).unwrap();

    // an intact, unchanged build is accepted
    let (code, out) = bf(&p, &[&SETUP[..], &["--preview"]].concat());
    assert_eq!(code, 0, "{out}");
    // a dependency file gone from a built object: named, and refused
    let dep = p.join("build/src/CMakeFiles/proj_lib.dir/proj_lib.c.o.d");
    let dep_bytes = std::fs::read(&dep).unwrap();
    std::fs::remove_file(&dep).unwrap();
    let (code, out) = bf(&p, &[&SETUP[..], &["--preview"]].concat());
    assert_eq!(code, 2, "{out}");
    assert!(
        out.contains("refused    the build's record of what it compiled is incomplete")
            && out.contains("build/src/CMakeFiles/proj_lib.dir/proj_lib.c.o.d cannot be read (")
            && out.contains("Build the project again"),
        "{out}"
    );
    assert!(!p.join("verification").exists());

    // review of 702eb5e, P2: an empty dependency file, or a compiled
    // target's missing DependInfo.cmake, is an incomplete record, never a
    // source with no headers
    std::fs::write(&dep, &dep_bytes).unwrap();
    let info = p.join("build/src/CMakeFiles/proj_lib.dir/DependInfo.cmake");
    for (what, path) in [("empty", dep.clone()), ("missing", info.clone())] {
        let was = std::fs::read(&path).unwrap();
        if what == "empty" {
            std::fs::write(&path, "src/CMakeFiles/proj_lib.dir/proj_lib.c.o:\n").unwrap();
        } else {
            std::fs::remove_file(&path).unwrap();
        }
        let (code, out) = bf(&p, &[&SETUP[..], &["--preview"]].concat());
        assert_eq!(code, 2, "{what}: {out}");
        let says = if what == "empty" { "proj_lib.c.o.d does not list its source" } else { "build/src/CMakeFiles/proj_lib.dir/DependInfo.cmake is missing" };
        assert!(out.contains("refused    the build's record of what it compiled is incomplete") && out.contains(says), "{what}: {out}");
        std::fs::write(&path, was).unwrap();
    }
    // rebuilt intact: both sources and the header again
    let (code, out) = bf(&p, &[&SETUP[..], &["--preview"]].concat());
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("compiled   2 source(s) and 1 header(s) of the project"), "{out}");
}

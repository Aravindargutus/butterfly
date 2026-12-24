// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `butterfly init` on a project as it is laid out (Module 01A, ON-01 to
//! ON-12; BF-SETUP-080 to -082).
//!
//! Fixture L is examples/sensor moved into another layout: the controller
//! in firmware/, the test driver in qa/tests/, the requirements split over
//! spec/, the cases and procedure in qa/records/, and the build out of the
//! tree in a folder whose name has a space. M is L without trace records or
//! settings. The checks that need a build (ON-01, -02, -12) need cmake and
//! an LLVM clang (LLVM_BIN); the others need git only.

use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn bf(cwd: &Path, args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_butterfly")).current_dir(cwd).args(args).stdin(Stdio::null()).output().expect("run butterfly");
    (out.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn sh(cwd: &Path, prog: &str, args: &[&str]) {
    let out = Command::new(prog).current_dir(cwd).args(args).output().unwrap_or_else(|e| panic!("{prog}: {e}"));
    assert!(out.status.success(), "{prog} {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

fn llvm() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("LLVM_BIN").map(PathBuf::from).into_iter().collect();
    dirs.extend(["/opt/homebrew/opt/llvm/bin", "/usr/local/opt/llvm/bin", "/usr/lib/llvm-18/bin", "/usr/lib/llvm-19/bin", "/usr/lib/llvm-20/bin"].map(PathBuf::from));
    dirs.into_iter().find(|d| ["clang", "llvm-profdata", "llvm-cov"].iter().all(|t| d.join(t).is_file()))
}

fn sensor() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/sensor")
}

fn write(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn commit(p: &Path, message: &str) {
    sh(p, "git", &["add", "-A"]);
    sh(p, "git", &["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false", "commit", "--allow-empty", "-qm", message]);
}

/// Fixture M (`records` false) or L, committed, in a new folder: the
/// project in `proj/`, beside it the folder the build goes in.
fn layout(tag: &str, records: bool) -> PathBuf {
    let d = butterfly_testsupport::scratch_dir(&format!("init-{tag}"));
    let p = d.join("proj");
    let s = sensor();
    let read = |f: &str| std::fs::read_to_string(s.join(f)).unwrap();
    write(&p.join("firmware/controller.c"), &read("src/controller.c"));
    write(&p.join("qa/tests/driver.c"), &read("driver.c"));
    write(
        &p.join("CMakeLists.txt"),
        &read("CMakeLists.txt")
            .replace("driver.c src/controller.c", "qa/tests/driver.c firmware/controller.c")
            .replace("src/controller.c driver.c", "firmware/controller.c qa/tests/driver.c"),
    );
    write(&p.join(".gitignore"), "out/\n");
    if records {
        let req = read("requirements.yaml").replace("src/controller.c", "firmware/controller.c");
        let mut by: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for item in req.split("\n  - id: ").skip(1) {
            by.entry(&item[..3]).or_default().push(format!("  - id: {}", item.trim_end()));
        }
        for (k, f) in [("SYS", "system"), ("HLR", "high"), ("LLR", "low")] {
            write(&p.join(format!("spec/{f}.yaml")), &format!("requirements:\n{}\n", by[k].join("\n")));
        }
        write(&p.join("qa/records/cases.yaml"), &read("cases.yaml"));
        write(&p.join("qa/records/procedures.yaml"), &read("procedures.yaml"));
        for c in ["before", "after"] {
            write(&p.join(format!("claims/{c}.yaml")), &read(&format!("claims/{c}.yaml")).replace("src/controller.c", "firmware/controller.c"));
        }
    }
    sh(&p, "git", &["init", "-q"]);
    commit(&p, "layout");
    p
}

/// Configure and build `p` into `../build dir/<name>`, or `None` without
/// the tools.
fn build(p: &Path, name: &str) -> Option<PathBuf> {
    let Some(llvm) = llvm() else {
        butterfly_testsupport::fixture_missing("an LLVM clang with llvm-profdata and llvm-cov (set LLVM_BIN)");
        return None;
    };
    if Command::new("cmake").arg("--version").output().map(|o| !o.status.success()).unwrap_or(true) {
        butterfly_testsupport::fixture_missing("cmake 3.21 or later");
        return None;
    }
    let b = p.parent().unwrap().join("build dir").join(name);
    let cc = format!("-DCMAKE_C_COMPILER={}", llvm.join("clang").display());
    let mut args = vec!["-S".to_string(), ".".into(), "-B".into(), b.display().to_string(), cc, "-DCMAKE_C_FLAGS=-fprofile-instr-generate -fcoverage-mapping -O0 -g".into()];
    if cfg!(target_os = "macos") {
        let out = Command::new("xcrun").arg("--show-sdk-path").output().unwrap();
        args.push(format!("-DCMAKE_OSX_SYSROOT={}", String::from_utf8_lossy(&out.stdout).trim()));
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    sh(p, "cmake", &args);
    sh(p, "cmake", &["--build", b.to_str().unwrap()]);
    Some(b)
}

/// Everything under `d`, without following a link: each name's kind, its
/// bytes or link target, its mode and its modification time.
fn snapshot(d: &Path) -> BTreeMap<String, String> {
    use std::os::unix::fs::MetadataExt;
    let mut all = BTreeMap::new();
    let mut todo = vec![d.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let p = e.path();
            let m = std::fs::symlink_metadata(&p).unwrap();
            let rel = p.strip_prefix(d).unwrap().display().to_string();
            // Git's own files, at any depth: a nested repository's are
            // written by Git's background upkeep after a commit, not by init
            if rel.split('/').any(|c| c == ".git") {
                continue;
            }
            let what = if m.file_type().is_symlink() {
                format!("link {}", std::fs::read_link(&p).unwrap().display())
            } else if m.is_dir() {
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

/// The configuration digest a preview printed.
fn config_digest(out: &str) -> String {
    out.lines().find_map(|l| l.strip_prefix("configuration ")).unwrap_or_else(|| panic!("no digest: {out}")).trim().to_string()
}

const RECORDS: [&str; 10] = [
    "--requirements",
    "spec/system.yaml",
    "--requirements",
    "spec/high.yaml",
    "--requirements",
    "spec/low.yaml",
    "--cases",
    "qa/records/cases.yaml",
    "--procedures",
    "qa/records/procedures.yaml",
];

#[test]
fn on01_a_layout_of_its_own_is_mapped_and_a_preview_changes_nothing() {
    let p = layout("on01", true);
    let Some(b) = build(&p, "sensor") else { return };
    let around = p.parent().unwrap();
    let before = snapshot(around);
    let mut args = vec!["init", "--build", "../build dir/sensor", "--out", "../out", "--trace", "use", "--level", "C", "--preview"];
    args.extend(RECORDS);
    let (code, out) = bf(&p, &args);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("build      ../build dir/sensor (CMake, 2 registered test(s))"), "{out}");
    assert!(out.contains("target     ../build dir/sensor/sensor"), "{out}");
    assert!(out.contains("test     accepts_valid_reading") && out.contains("test     rejects_invalid_reading"), "the tests the build registers: {out}");
    assert!(out.contains("+ requirements = [\"spec/system.yaml\", \"spec/high.yaml\", \"spec/low.yaml\"]"), "{out}");
    assert!(out.contains("preview: nothing was written"), "{out}");
    // nothing anywhere changed: no write, no build, no test run
    let after = snapshot(around);
    let changed: Vec<&String> = before.keys().chain(after.keys()).filter(|k| before.get(*k) != after.get(*k)).collect();
    assert!(changed.is_empty(), "the project, the build and their surroundings are as they were: {changed:?}");
    assert!(b.join("CMakeCache.txt").is_file());
}

#[test]
fn on02_two_builds_or_two_record_sets_are_a_choice_never_a_guess() {
    let p = layout("on02", true);
    // two builds inside the project, both configured for it
    let Some(_) = build(&p, "a") else { return };
    let llvm = llvm().unwrap();
    for name in ["build-a", "build-b"] {
        let mut args = vec!["-S".to_string(), ".".into(), "-B".into(), name.into(), format!("-DCMAKE_C_COMPILER={}", llvm.join("clang").display())];
        if cfg!(target_os = "macos") {
            let out = Command::new("xcrun").arg("--show-sdk-path").output().unwrap();
            args.push(format!("-DCMAKE_OSX_SYSROOT={}", String::from_utf8_lossy(&out.stdout).trim()));
        }
        sh(&p, "cmake", &args.iter().map(String::as_str).collect::<Vec<_>>());
    }
    let before = snapshot(&p);
    let (code, out) = bf(&p, &["init", "--non-interactive", "--trace", "skip"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("choose     build: 2 CMake builds are configured for this project (build-a, build-b); choose one with --build"), "{out}");
    // record files in more than one folder: the claims documents too
    let (code, out) = bf(&p, &["init", "--non-interactive", "--build", "build-a", "--trace", "use", "--level", "C"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("choose     requirements: record files in more than one folder"), "{out}");
    assert!(out.contains("nothing was written"));
    assert_eq!(snapshot(&p), before);
}

#[test]
fn on03_trace_is_separate_from_coverage_and_existing_settings_are_kept() {
    // M: skip traceability; nothing to write
    let m = layout("on03m", false);
    let (code, out) = bf(&m, &["init", "--trace", "skip"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("nothing to write"), "{out}");
    assert!(!m.join("butterfly.toml").exists());
    // R: the records alone, no build
    let r = layout("on03r", true);
    for f in ["firmware", "qa/tests", "CMakeLists.txt"] {
        let x = r.join(f);
        if x.is_dir() {
            std::fs::remove_dir_all(&x).unwrap();
        } else {
            std::fs::remove_file(&x).unwrap();
        }
    }
    commit(&r, "records only");
    let mut args = vec!["init", "--trace", "use", "--level", "C", "--preview"];
    args.extend(RECORDS);
    let (code, out) = bf(&r, &args);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("records only: no evidence, so no measured reach"), "{out}");
    assert!(!out.contains("butterfly collect"), "{out}");
    // L with a [trace] section: skip keeps it byte for byte
    let l = layout("on03l", true);
    let settings = "# ours\n[trace]\nlevel = \"B\"\n\n[trace.files]\nrequirements = [\"spec/*.yaml\"]\n";
    write(&l.join("butterfly.toml"), settings);
    commit(&l, "settings");
    for mode in ["skip", "use"] {
        let (code, out) = bf(&l, &["init", "--trace", mode, "--non-interactive"]);
        assert_eq!(code, 0, "{mode}: {out}");
        assert!(out.contains("kept as it is"), "{out}");
    }
    let (code, out) = bf(&l, &["init", "--non-interactive"]);
    assert_eq!(code, 0, "no mode needed with [trace] there: {out}");
    assert_eq!(std::fs::read_to_string(l.join("butterfly.toml")).unwrap(), settings);
}

#[test]
fn on04_only_the_chosen_missing_templates_are_created_where_approved() {
    let families = [
        ("system", "requirements/system/system.yaml.in"),
        ("high-level", "requirements/HLR/hlr.yaml.in"),
        ("low-level", "requirements/LLR/llr.yaml.in"),
        ("cases", "verification/cases/cases.yaml.in"),
        ("procedures", "verification/procedures/procedures.yaml.in"),
    ];
    for (family, path) in families {
        let m = layout(&format!("on04-{family}"), false);
        let before = snapshot(&m);
        let (code, out) = bf(&m, &["init", "--trace", "templates", "--template", family, "--preview"]);
        assert_eq!(code, 0, "{out}");
        let digest = config_digest(&out);
        let (code, out) = bf(&m, &["init", "--trace", "templates", "--template", family, "--approve-config", &digest]);
        assert_eq!(code, 0, "{out}");
        let after = snapshot(&m);
        let new: Vec<&String> = after.keys().filter(|k| !before.contains_key(*k)).collect();
        let parent = Path::new(path).parent().unwrap();
        let mut want: Vec<String> = parent.ancestors().filter(|a| !a.as_os_str().is_empty()).map(|a| a.display().to_string()).collect();
        want.push(path.to_string());
        want.sort();
        assert_eq!(new.iter().map(|s| s.to_string()).collect::<Vec<_>>(), want, "{family}: only its folders and its template");
        for (k, v) in &before {
            assert_eq!(after.get(k), Some(v), "{family}: {k} untouched");
        }
        let t = std::fs::read_to_string(m.join(path)).unwrap();
        assert!(t.lines().all(|l| l.starts_with('#')), "{family}: comments only");
        assert!(!m.join("butterfly.toml").exists(), "templates activate nothing");
    }
    // all five, the cases moved before approval
    let m = layout("on04-all", false);
    let moved = "cases=docs/our cases/cases.yaml.in";
    let mut args = vec!["init", "--trace", "templates"];
    for (f, _) in families.iter().filter(|(f, _)| *f != "cases") {
        args.extend(["--template", f]);
    }
    args.extend(["--template", moved]);
    let (code, out) = bf(&m, &[&args[..], &["--preview"]].concat());
    assert_eq!(code, 0, "{out}");
    let (code, out) = bf(&m, &[&args[..], &["--approve-config", &config_digest(&out)]].concat());
    assert_eq!(code, 0, "{out}");
    assert!(m.join("docs/our cases/cases.yaml.in").is_file());
    assert!(!m.join("verification/cases").exists(), "the default place is not used");
    for (f, path) in families.iter().filter(|(f, _)| *f != "cases") {
        assert!(m.join(path).is_file(), "{f}");
    }
}

#[test]
fn on05_existing_files_are_kept_and_only_missing_families_offered() {
    let m = layout("on05", false);
    write(&m.join("requirements/system/system.yaml"), "requirements:\n  - id: SYS-1\n    type: system\n    status: proposed\n    text: The system shall work.\n");
    write(&m.join("verification/cases/cases.yaml.in"), "# our own edited template\n");
    commit(&m, "partial records");
    let before = snapshot(&m);
    for family in ["system", "cases"] {
        let (code, out) = bf(&m, &["init", "--trace", "templates", "--template", family, "--non-interactive"]);
        assert_eq!(code, 2, "{out}");
        assert!(out.contains(&format!("--template {family}: the project already has it")), "{out}");
    }
    let (code, out) = bf(&m, &["init", "--trace", "templates", "--non-interactive"]);
    assert_eq!(code, 2);
    assert!(out.contains("(missing: high-level, low-level, procedures)"), "{out}");
    assert_eq!(snapshot(&m), before, "both kept byte for byte");
    // an active glob that would read the template as records
    write(&m.join("butterfly.toml"), "[trace]\nlevel = \"C\"\n\n[trace.files]\nrequirements = [\"requirements/**/*\"]\n");
    commit(&m, "settings");
    let (code, out) = bf(&m, &["init", "--trace", "templates", "--template", "low-level", "--non-interactive"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("is matched by [trace.files] requirements = \"requirements/**/*\""), "{out}");
    let (code, out) = bf(&m, &["init", "--trace", "templates", "--template", "low-level=drafts/llr.yaml.in", "--preview"]);
    assert_eq!(code, 0, "relocated, it is offered: {out}");
    assert_eq!(std::fs::read_to_string(m.join("butterfly.toml")).unwrap(), "[trace]\nlevel = \"C\"\n\n[trace.files]\nrequirements = [\"requirements/**/*\"]\n", "no glob edited");
}

#[test]
fn on06_nothing_happens_without_the_right_approval() {
    let m = layout("on06", false);
    let before = snapshot(&m);
    let args = ["init", "--trace", "templates", "--template", "system"];
    let (code, out) = bf(&m, &[&args[..], &["--preview"]].concat());
    assert_eq!(code, 0);
    assert!(out.contains("configuration sha256:") && out.contains("plan          sha256:"), "both digests: {out}");
    assert!(out.contains("create     requirements/system/system.yaml.in") && out.contains("| # Butterfly template: system requirements"), "destination and content: {out}");
    let digest = config_digest(&out);
    let (code, out) = bf(&m, &args);
    assert_eq!(code, 2, "no terminal and no approval: {out}");
    assert!(out.contains("refused    no approval: give --approve-config"), "{out}");
    let wrong = format!("sha256:{}", "0".repeat(64));
    let (code, out) = bf(&m, &[&args[..], &["--approve-config", &wrong]].concat());
    assert_eq!(code, 2);
    assert!(out.contains("is not this configuration's digest"), "{out}");
    let (code, _) = bf(&m, &[&args[..], &["--approve-config", &digest[..digest.len() - 8]]].concat());
    assert_eq!(code, 2, "a shortened digest is not the digest");
    assert_eq!(snapshot(&m), before);
}

#[test]
fn on07_an_approved_settings_change_only_adds_and_a_replay_changes_nothing() {
    let l = layout("on07", true);
    let ours = "# our settings\n[project]\nname = \"sensor\"   # kept\n\n[requirements]\npatterns = [\"@satisfies\"]\n";
    write(&l.join("butterfly.toml"), ours);
    commit(&l, "settings");
    let mut args = vec!["init", "--trace", "use", "--level", "C"];
    args.extend(RECORDS);
    let (code, out) = bf(&l, &[&args[..], &["--preview"]].concat());
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("append     butterfly.toml"), "{out}");
    let (code, out) = bf(&l, &[&args[..], &["--approve-config", &config_digest(&out)]].concat());
    assert_eq!(code, 0, "{out}");
    let now = std::fs::read_to_string(l.join("butterfly.toml")).unwrap();
    assert!(now.starts_with(ours), "what was there is kept byte for byte:\n{now}");
    assert!(now[ours.len()..].contains("[trace]\nlevel = \"C\""), "{now}");
    let (_, trace) = bf(&l, &["trace", "check"]);
    assert!(trace.contains(" satisfied · "), "the section reads: {trace}");
    // the same choices again: nothing to write, the file untouched
    let before = snapshot(&l);
    let (code, out) = bf(&l, &args);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("nothing to write"), "{out}");
    assert_eq!(snapshot(&l), before, "no write, no mtime change");
    // other records than the section names: shown, never edited
    let (code, out) = bf(&l, &["init", "--trace", "use", "--requirements", "spec/low.yaml", "--non-interactive"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("init never changes. To read these records instead, edit [trace.files] yourself"), "{out}");
    assert_eq!(snapshot(&l), before);
}

#[test]
fn on08_a_destination_that_leaves_the_project_or_aliases_is_refused_before_any_write() {
    let m = layout("on08", false);
    let outside = m.parent().unwrap().join("outside");
    std::fs::create_dir(&outside).unwrap();
    write(&outside.join("marker"), "keep");
    std::os::unix::fs::symlink(&outside, m.join("linked")).unwrap();
    std::os::unix::fs::symlink(m.join("nowhere"), m.join("dangling.yaml.in")).unwrap();
    std::fs::create_dir(m.join("Requirements")).unwrap();
    let before = (snapshot(&m), snapshot(&outside));
    for (template, says) in [
        ("system=../escape.yaml.in", "could leave the project root"),
        ("system=/tmp/abs.yaml.in", "relative to the project root"),
        ("system=linked/sys.yaml.in", "linked is a symlink"),
        ("system=dangling.yaml.in", "dangling.yaml.in is a symlink"),
        ("system=requirements/system/system.yaml.in", "Requirements is already there, the same name on a case-insensitive volume"),
    ] {
        let (code, out) = bf(&m, &["init", "--trace", "templates", "--template", template, "--non-interactive"]);
        assert_eq!(code, 2, "{template}: {out}");
        assert!(out.contains(says), "{template}: {out}");
    }
    let (code, out) = bf(&m, &["init", "--trace", "templates", "--template", "system=a/x.yaml.in", "--template", "high-level=A/X.yaml.in", "--non-interactive"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("differ only in case"), "{out}");
    assert_eq!((snapshot(&m), snapshot(&outside)), before, "nothing written, inside or out");
}

#[test]
fn on09_a_change_after_the_preview_refuses_the_plan() {
    let m = layout("on09", false);
    let args = ["init", "--trace", "templates", "--template", "system", "--template", "cases"];
    let (_, out) = bf(&m, &[&args[..], &["--preview"]].concat());
    let digest = config_digest(&out);
    // another file appears where the plan would create one
    write(&m.join("verification/cases/cases.yaml.in"), "# someone else's\n");
    let (code, out) = bf(&m, &[&args[..], &["--approve-config", &digest]].concat());
    assert_eq!(code, 2, "{out}");
    assert_eq!(std::fs::read_to_string(m.join("verification/cases/cases.yaml.in")).unwrap(), "# someone else's\n", "never replaced");
    assert!(!m.join("requirements").exists(), "nothing else written either");
}

#[test]
fn on10_a_failure_part_way_reports_what_was_done_and_a_retry_offers_the_rest() {
    use std::os::unix::fs::PermissionsExt;
    let m = layout("on10", false);
    std::fs::create_dir(m.join("verification")).unwrap();
    std::fs::set_permissions(m.join("verification"), std::fs::Permissions::from_mode(0o555)).unwrap();
    let args = ["init", "--trace", "templates", "--template", "system", "--template", "cases"];
    let (_, out) = bf(&m, &[&args[..], &["--preview"]].concat());
    let (code, out) = bf(&m, &[&args[..], &["--approve-config", &config_digest(&out)]].concat());
    std::fs::set_permissions(m.join("verification"), std::fs::Permissions::from_mode(0o755)).unwrap();
    if code == 0 {
        // a user the permissions do not stop (root): nothing to observe
        return;
    }
    assert_eq!(code, 3, "{out}");
    assert!(out.contains("created    requirements/system/system.yaml.in"), "{out}");
    assert!(out.contains("stopped    verification/cases/"), "{out}");
    assert!(out.contains("not done   verification/cases/cases.yaml.in"), "{out}");
    assert!(out.contains("nothing was removed"), "{out}");
    assert!(m.join("requirements/system/system.yaml.in").is_file(), "kept");
    // again: only what is missing
    let (code, out) = bf(&m, &["init", "--trace", "templates", "--template", "cases", "--preview"]);
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("system.yaml.in"), "{out}");
    // the template that was made, asked for again unchanged: nothing to do
    // (Module 02, case A04); edited, it is the engineer's, and refused
    let (code, out) = bf(&m, &["init", "--trace", "templates", "--template", "system", "--non-interactive"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("template   system: a template requirements/system/system.yaml.in exists, as init writes it; nothing to do"), "{out}");
    let t = m.join("requirements/system/system.yaml.in");
    std::fs::write(&t, std::fs::read_to_string(&t).unwrap() + "# mine\n").unwrap();
    let (code, out) = bf(&m, &["init", "--trace", "templates", "--template", "system", "--non-interactive"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("the project already has it"), "{out}");
}

#[test]
fn on11_templates_give_nothing_and_only_complete_records_are_proposed() {
    let m = layout("on11", false);
    let (_, out) = bf(&m, &["init", "--trace", "templates", "--template", "low-level", "--preview"]);
    let (code, out) = bf(&m, &["init", "--trace", "templates", "--template", "low-level", "--approve-config", &config_digest(&out)]);
    assert_eq!(code, 0, "{out}");
    // an untouched template is no record: use finds none
    let (code, out) = bf(&m, &["init", "--trace", "use", "--level", "C", "--non-interactive"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("no requirement records were found or named"), "{out}");
    // an incomplete record: refused, with the reader's reason
    write(&m.join("requirements/LLR/llr.yaml"), "requirements:\n  - id: LLR-001\n    type: low-level\n    status: proposed\n");
    let (code, out) = bf(&m, &["init", "--trace", "use", "--level", "C", "--requirements", "requirements/LLR/llr.yaml", "--non-interactive"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("the records are incomplete or malformed") && out.contains("TR-I-03"), "{out}");
    assert!(!m.join("butterfly.toml").exists());
    // complete: proposed
    write(
        &m.join("requirements/LLR/llr.yaml"),
        "requirements:\n  - id: LLR-001\n    type: low-level\n    status: proposed\n    verification_method: [test]\n    text: The function shall work.\n",
    );
    let (code, out) = bf(&m, &["init", "--trace", "use", "--level", "C", "--requirements", "requirements/LLR/llr.yaml", "--preview"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("create     butterfly.toml") && out.contains("commit it before collecting"), "{out}");
    let status = Command::new("git").current_dir(&m).args(["status", "--porcelain", "--ignored"]).output().unwrap();
    assert!(!String::from_utf8_lossy(&status.stdout).contains(".gitignore"), "no ignore file touched");
}

#[test]
fn on12_the_sensor_in_its_own_layout_runs_end_to_end() {
    let l = layout("on12", true);
    let Some(_) = build(&l, "sensor") else { return };
    let llvm = llvm().unwrap();
    let mut args = vec!["init", "--build", "../build dir/sensor", "--out", "../out", "--trace", "use", "--level", "C"];
    args.extend(RECORDS);
    let (code, out) = bf(&l, &[&args[..], &["--preview"]].concat());
    assert_eq!(code, 0, "{out}");
    let (code, out) = bf(&l, &[&args[..], &["--approve-config", &config_digest(&out)]].concat());
    assert_eq!(code, 0, "{out}");
    commit(&l, "butterfly.toml");
    let (code, out) = bf(&l, &["collect", "--build", "../build dir/sensor", "--out", "../out", "--config", "butterfly.toml", "--llvm-bin", llvm.to_str().unwrap()]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("accepts_valid_reading            pass") && out.contains("rejects_invalid_reading          pass"), "{out}");
    assert!(!out.contains("withheld"), "{out}");
    let (code, out) = bf(&l, &["ingest", "--run", "../out", "-o", "evidence.json"]);
    assert_eq!(code, 0, "{out}");
    let ev: Value = serde_json::from_str(&std::fs::read_to_string(l.join("evidence.json")).unwrap()).unwrap();
    let reached = |test: &str| -> Vec<u64> {
        let file = ev["files"].as_array().unwrap().iter().position(|f| f["path"].as_str().is_some_and(|p| p.ends_with("firmware/controller.c"))).unwrap();
        let run = ev["tests"].as_array().unwrap().iter().find(|t| t["name"] == test).unwrap();
        run["lines"][file.to_string()].as_array().unwrap().iter().flat_map(|r| r[0].as_u64().unwrap()..=r[1].as_u64().unwrap()).collect()
    };
    assert!(reached("accepts_valid_reading").contains(&13) && !reached("accepts_valid_reading").contains(&11), "nominal: line 11 0/1, 13 1/1");
    assert!(reached("rejects_invalid_reading").contains(&11) && !reached("rejects_invalid_reading").contains(&13), "fault: line 11 1/1, 13 0/1");
    for (doc, want) in [("before", 3), ("after", 0)] {
        let (code, out) = bf(&l, &["requirements", &format!("claims/{doc}.yaml"), "-o", &format!("req-{doc}.json")]);
        assert_eq!(code, 0, "{out}");
        let (code, out) = bf(&l, &["claims", "evidence.json", "--requirements", &format!("req-{doc}.json")]);
        assert_eq!(code, want, "{doc}: {out}");
    }
    let (_, out) = bf(&l, &["trace", "check", "--evidence", "evidence.json"]);
    assert!(out.contains("18 satisfied · 0 declared · 4 gaps · 0 not checked"), "{out}");
    // the two tests' exports exchanged: refused whole, nothing written
    let run = l.parent().unwrap().join("out");
    let (a, b) = (run.join("executions/e1/coverage.json"), run.join("executions/e2/coverage.json"));
    let t = run.join("x.tmp");
    std::fs::rename(&a, &t).unwrap();
    std::fs::rename(&b, &a).unwrap();
    std::fs::rename(&t, &b).unwrap();
    let (code, out) = bf(&l, &["ingest", "--run", "../out", "-o", "swapped.json"]);
    assert_eq!(code, 3, "{out}");
    assert!(!l.join("swapped.json").exists());
}

#[test]
fn every_template_completed_as_it_says_is_accepted_by_the_record_reader() {
    // the templates' guidance is itself checked: uncommented as they say,
    // the five read as records, with no input finding
    let m = layout("templates-read", false);
    let families = ["system", "high-level", "low-level", "cases", "procedures"];
    let mut args = vec!["init", "--trace", "templates"];
    for f in families {
        args.extend(["--template", f]);
    }
    let (_, out) = bf(&m, &[&args[..], &["--preview"]].concat());
    let (code, out) = bf(&m, &[&args[..], &["--approve-config", &config_digest(&out)]].concat());
    assert_eq!(code, 0, "{out}");
    let mut use_args: Vec<String> = ["init", "--trace", "use", "--level", "C", "--preview"].map(String::from).to_vec();
    for (flag, path) in [
        ("--requirements", "requirements/system/system.yaml.in"),
        ("--requirements", "requirements/HLR/hlr.yaml.in"),
        ("--requirements", "requirements/LLR/llr.yaml.in"),
        ("--cases", "verification/cases/cases.yaml.in"),
        ("--procedures", "verification/procedures/procedures.yaml.in"),
    ] {
        let t = std::fs::read_to_string(m.join(path)).unwrap();
        let start = t.lines().position(|l| ["# requirements:", "# test_cases:", "# test_procedures:"].contains(&l)).unwrap();
        let body: String = t.lines().skip(start).map(|l| format!("{}\n", l.strip_prefix("# ").unwrap_or(l))).collect();
        let fin = path.trim_end_matches(".in");
        write(&m.join(fin), &body);
        use_args.extend([flag.to_string(), fin.to_string()]);
    }
    let use_args: Vec<&str> = use_args.iter().map(String::as_str).collect();
    let (code, out) = bf(&m, &use_args);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("records    1 high-level, 1 low-level, 1 system, 1 test case(s), 1 test procedure(s)"), "{out}");
}

// --- review of b83258b ----------------------------------------------------

/// Run a printed `next` command as the engineer would, with this build of
/// butterfly first on the PATH.
fn run_printed(cwd: &Path, line: &str) -> (i32, String) {
    let bin = PathBuf::from(env!("CARGO_BIN_EXE_butterfly"));
    let path = format!("{}:{}", bin.parent().unwrap().display(), std::env::var("PATH").unwrap_or_default());
    let mut c = Command::new("sh");
    c.current_dir(cwd).args(["-c", line]).env("PATH", path);
    if let Some(l) = llvm() {
        c.env("LLVM_BIN", l);
    }
    let out = c.output().unwrap();
    (out.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn next_lines(out: &str) -> Vec<String> {
    out.lines().filter_map(|l| l.strip_prefix("next       ")).map(str::to_string).collect()
}

#[test]
fn p1_01_the_trace_is_suggested_only_for_the_run_it_will_read() {
    // the setup's own run, then a second: the configuration still names the
    // first run's results, and a trace of it would credit the first run's
    // outcomes, however the second went
    let l = layout("p101", true);
    let Some(_) = build(&l, "sensor") else { return };
    let mut args = vec!["init", "--build", "../build dir/sensor", "--out", "../out1", "--trace", "use", "--level", "C"];
    args.extend(RECORDS);
    let (_, out) = bf(&l, &[&args[..], &["--preview"]].concat());
    let (code, out) = bf(&l, &[&args[..], &["--approve-config", &config_digest(&out)]].concat());
    assert_eq!(code, 0, "{out}");
    assert!(next_lines(&out).iter().any(|n| n == "butterfly trace check --evidence evidence.json"), "its own run: {out}");
    commit(&l, "settings");
    let (code, out) = bf(&l, &["init", "--build", "../build dir/sensor", "--out", "../out2"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("[trace.results] reads ../out1/results.jsonl, which is not ../out2/results.jsonl"), "{out}");
    assert!(out.contains("Change [trace.results] to generic = [\"../out2/results.jsonl\"]"), "{out}");
    assert!(!next_lines(&out).iter().any(|n| n.contains("trace check")), "no trace of the wrong run: {out}");
    // with the section naming the new run, the trace is suggested again
    let toml = std::fs::read_to_string(l.join("butterfly.toml")).unwrap().replace("../out1/results.jsonl", "../out2/results.jsonl");
    write(&l.join("butterfly.toml"), &toml);
    commit(&l, "results of out2");
    let (code, out) = bf(&l, &["init", "--build", "../build dir/sensor", "--out", "../out2"]);
    assert_eq!(code, 0, "{out}");
    assert!(next_lines(&out).iter().any(|n| n == "butterfly trace check --evidence evidence.json"), "{out}");
}

#[test]
fn p1_02_an_approval_is_for_one_project() {
    let a = layout("p102a", false);
    let b = layout("p102b", false);
    let args = ["init", "--trace", "templates", "--template", "cases"];
    let (_, out_a) = bf(&a, &[&args[..], &["--preview"]].concat());
    let (_, out_b) = bf(&b, &[&args[..], &["--preview"]].concat());
    assert_ne!(config_digest(&out_a), config_digest(&out_b), "the same choices for two projects are two configurations");
    let before = snapshot(&b);
    let (code, out) = bf(&b, &[&args[..], &["--approve-config", &config_digest(&out_a)]].concat());
    assert_eq!(code, 2, "{out}");
    assert_eq!(snapshot(&b), before);
    let (code, out) = bf(&a, &[&args[..], &["--approve-config", &config_digest(&out_a)]].concat());
    assert_eq!(code, 0, "its own project: {out}");
}

#[test]
fn p1_03_planned_paths_that_cannot_all_be_made_refuse_the_plan_before_any_write() {
    for (system, cases, says) in [
        ("Docs/system.yaml.in", "docs/checks.yaml.in", "differ only in case"),
        ("docs/system.yaml.in", "docs/system.yaml.in/checks.yaml.in", "docs/system.yaml.in is needed as"),
        ("records/system.yaml.in", "records/system.yaml/checks.yaml.in", "records/system.yaml is needed as"),
    ] {
        let m = layout("p103", false);
        let before = snapshot(&m);
        let (s, c) = (format!("system={system}"), format!("cases={cases}"));
        let (code, out) = bf(&m, &["init", "--trace", "templates", "--template", &s, "--template", &c, "--preview"]);
        assert_eq!(code, 2, "{system} + {cases}: {out}");
        assert!(out.contains(says) && out.contains(system) && out.contains(cases), "{system} + {cases}: {out}");
        assert_eq!(snapshot(&m), before);
    }
    // one shared folder, two files: fine
    let m = layout("p103ok", false);
    let args = ["init", "--trace", "templates", "--template", "system=docs/system.yaml.in", "--template", "cases=docs/cases.yaml.in"];
    let (code, out) = bf(&m, &[&args[..], &["--preview"]].concat());
    assert_eq!(code, 0, "{out}");
    let (code, out) = bf(&m, &[&args[..], &["--approve-config", &config_digest(&out)]].concat());
    assert_eq!(code, 0, "{out}");
    assert!(m.join("docs/system.yaml.in").is_file() && m.join("docs/cases.yaml.in").is_file());
}

#[test]
fn p2_04_the_printed_collect_runs_exactly_the_selected_tests() {
    let l = layout("p204", true);
    let cml = std::fs::read_to_string(l.join("CMakeLists.txt")).unwrap() + "add_test(NAME \"sensor fault again\" COMMAND sensor fault)\nadd_executable(other qa/tests/driver.c firmware/controller.c)\nset_target_properties(other PROPERTIES OUTPUT_NAME \"other tool\")\nadd_test(NAME \"other check\" COMMAND other nominal)\n";
    write(&l.join("CMakeLists.txt"), &cml);
    commit(&l, "two programs");
    let Some(_) = build(&l, "two") else { return };
    let (code, out) = bf(&l, &["init", "--build", "../build dir/two", "--trace", "skip", "--non-interactive"]);
    assert_eq!(code, 2, "two programs and no choice: {out}");
    assert!(out.contains("choose     target:"), "{out}");
    let (code, out) = bf(&l, &["init", "--build", "../build dir/two", "--target", "../build dir/two/sensor", "--out", "../run one", "--trace", "skip"]);
    assert_eq!(code, 0, "{out}");
    let next = next_lines(&out);
    let (cmd, op) = next[0].rsplit_once(" --operation ").expect("the collect command carries the operation it checks");
    assert!(cmd.ends_with("--test accepts_valid_reading --test rejects_invalid_reading --test 'sensor fault again'") && op.starts_with("sha256:") && op.len() == 71, "{next:?}");
    let (code, out) = run_printed(&l, &next[0]);
    assert_eq!(code, 0, "the printed command, as printed: {out}");
    let record: Value = serde_json::from_str(&std::fs::read_to_string(l.parent().unwrap().join("run one/run-record.json")).unwrap()).unwrap();
    let ran: Vec<&str> = record["executions"].as_array().unwrap().iter().map(|e| e["test"].as_str().unwrap()).collect();
    assert_eq!(ran, ["accepts_valid_reading", "rejects_invalid_reading", "sensor fault again"]);
    let (code, out) = run_printed(&l, &next[1]);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn p2_05_a_folder_the_ignore_rules_ignore_is_accepted_before_it_exists() {
    for (rules, ok, says) in [
        ("out/\n", true, ""),
        ("out*/\n", true, ""),
        ("out\n", true, ""),
        ("out/*\n!out/results.jsonl\n", false, "(results.jsonl)"),
        ("build/\n", false, "results.jsonl, run-record.json"),
    ] {
        let m = layout("p205", false);
        write(&m.join(".gitignore"), rules);
        commit(&m, "rules");
        let (code, out) = bf(&m, &["init", "--out", "out", "--trace", "skip"]);
        if ok {
            assert_eq!(code, 0, "{rules:?}: {out}");
            assert!(out.contains("out        out (collect creates it)"), "{out}");
        } else {
            assert_eq!(code, 2, "{rules:?}: {out}");
            assert!(out.contains("the ignore rules do not ignore everything collect writes there") && out.contains(says), "{rules:?}: {out}");
        }
        assert!(!m.join("out").exists(), "nothing made");
    }
}

#[test]
fn p2_06_records_found_elsewhere_are_not_offered_a_second_template() {
    let m = layout("p206", false);
    write(&m.join("spec/system.yaml"), "requirements:\n  - id: SYS-1\n    type: system\n    status: proposed\n    text: The system shall work.\n");
    commit(&m, "a system record");
    let (code, out) = bf(&m, &["init", "--trace", "templates", "--non-interactive"]);
    assert_eq!(code, 2);
    assert!(out.contains("(missing: high-level, low-level, cases, procedures; records found: system in spec/system.yaml)"), "{out}");
    let (code, out) = bf(&m, &["init", "--trace", "templates", "--template", "system", "--non-interactive"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("--template system: system records are already in spec/system.yaml. Select them with --trace use"), "{out}");
    assert!(!m.join("requirements").exists());
    // named where it goes, it is the engineer's choice
    let (code, out) = bf(&m, &["init", "--trace", "templates", "--template", "system=drafts/system.yaml.in", "--preview"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("this template is in addition to them"), "{out}");
    // and a missing family is still offered
    let (code, out) = bf(&m, &["init", "--trace", "templates", "--template", "high-level", "--preview"]);
    assert_eq!(code, 0, "{out}");
}

// --- re-review of bff80da ---------------------------------------------------

#[test]
fn bff_p1_a_folder_of_the_same_name_elsewhere_is_another_run() {
    // the fault test fails on demand, so a later run can fail where an
    // earlier one passed (the reviewer's own fixture change)
    let l = layout("bffp1", true);
    let d = std::fs::read_to_string(l.join("qa/tests/driver.c")).unwrap();
    assert!(d.contains("process_reading(-1) == 0 ?"), "the fixture changed: {d}");
    write(&l.join("qa/tests/driver.c"), &format!("#include <stdlib.h>\n{}", d.replace("process_reading(-1) == 0 ?", "process_reading(-1) == 0 && !getenv(\"SENSOR_SIM_FAIL\") ?")));
    write(&l.join(".gitignore"), "out/\nout2/\nout3/\nevidence.json\n");
    std::fs::create_dir_all(l.join("sub")).unwrap();
    write(&l.join("sub/.keep"), "");
    commit(&l, "a fault test that can fail");
    let Some(_) = build(&l, "sensor") else { return };
    let mut args = vec!["init", "--build", "../build dir/sensor", "--out", "out", "--trace", "use", "--level", "C"];
    args.extend(RECORDS);
    let (_, out) = bf(&l, &[&args[..], &["--preview"]].concat());
    let (code, out) = bf(&l, &[&args[..], &["--approve-config", &config_digest(&out)]].concat());
    assert_eq!(code, 0, "{out}");
    commit(&l, "settings");
    // the first run, inside: its printed commands, as printed, run
    let next = next_lines(&out);
    assert_eq!(next.len(), 3, "{next:?}");
    for n in &next[..2] {
        let (code, o) = run_printed(&l, n);
        assert_eq!(code, 0, "{n}: {o}");
    }
    let (_, o) = run_printed(&l, &next[2]);
    assert!(o.contains("18 satisfied · 0 declared · 4 gaps · 0 not checked"), "{o}");
    let (_, status) = (0, Command::new("git").current_dir(&l).args(["status", "--porcelain"]).output().unwrap());
    assert!(status.stdout.is_empty(), "the run left the checkout clean: {}", String::from_utf8_lossy(&status.stdout));

    // the same folder name elsewhere is not the run the configuration reads
    let bare = |o: &str| bf(&l, &["init", "--build", "../build dir/sensor", "--out", o]);
    for (o, shown) in [("../out", "../out/results.jsonl"), ("sub/out", "sub/out/results.jsonl")] {
        let (code, out) = bare(o);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains(&format!("reads out/results.jsonl, which is not {shown}")), "{o}: {out}");
        assert!(!next_lines(&out).iter().any(|n| n.contains("trace check")), "{o}: {out}");
    }
    // and the same folder named another way is the same run
    let abs = l.join("out2").display().to_string();
    for o in ["./out2", &abs] {
        let toml = std::fs::read_to_string(l.join("butterfly.toml")).unwrap();
        write(&l.join("butterfly.toml"), &toml.replace("\"out/results.jsonl\"", "\"out2/results.jsonl\""));
        let (code, out) = bare(o);
        assert_eq!(code, 0, "{out}");
        assert!(next_lines(&out).iter().any(|n| n == "butterfly trace check --evidence evidence.json"), "{o}: {out}");
        write(&l.join("butterfly.toml"), &toml);
    }

    // the second run, beside the project, fails its fault test: following
    // what init prints, nothing credits the first run's pass to it
    let (_, out) = bare("../out");
    let next = next_lines(&out);
    assert_eq!(next.len(), 2, "collect and ingest, no trace: {next:?}");
    let (code, o) = run_printed(&l, &format!("SENSOR_SIM_FAIL=1 {}", next[0]));
    assert_eq!(code, 0, "{o}");
    let (code, o) = run_printed(&l, &next[1]);
    assert_eq!(code, 0, "{o}");
    let results = std::fs::read_to_string(l.parent().unwrap().join("out/results.jsonl")).unwrap();
    assert!(results.contains("\"outcome\":\"fail\""), "{results}");
    // the note's instruction, followed: the failure is what is traced
    let toml = std::fs::read_to_string(l.join("butterfly.toml")).unwrap();
    write(&l.join("butterfly.toml"), &toml.replace("\"out/results.jsonl\"", "\"../out/results.jsonl\""));
    commit(&l, "trace the run beside");
    let (_, o) = run_printed(&l, "butterfly trace check --evidence evidence.json");
    assert!(o.contains("16 satisfied · 0 declared · 6 gaps · 0 not checked"), "{o}");
    // and back: the configuration names the folder beside, the run is inside
    let (_, out) = bare("out3");
    assert!(out.contains("reads ../out/results.jsonl, which is not out3/results.jsonl"), "{out}");
    assert!(!next_lines(&out).iter().any(|n| n.contains("trace check")), "{out}");
}

#[test]
fn bff_p1_destinations_that_cannot_all_be_made_refuse_the_plan() {
    let cases: [(&[&str], &str); 3] = [
        (
            &["--template", "system=docs/all.yaml.in", "--template", "cases=docs/all.yaml.in"],
            "docs/all.yaml.in is needed as a template for --template system=docs/all.yaml.in and as a template for --template cases=docs/all.yaml.in",
        ),
        (&["--out", "out", "--template", "procedures=out/procedures.yaml.in"], "out is needed as"),
        (&["--out", "out", "--template", "system=OUT/system.yaml.in"], "OUT (for --template system=OUT/system.yaml.in) and out (for --out out) differ only in case"),
    ];
    for (args, says) in cases {
        let m = layout("bffp1b", false);
        let before = snapshot(&m);
        let (code, out) = bf(&m, &[&["init", "--trace", "templates"][..], args, &["--preview"]].concat());
        assert_eq!(code, 2, "{args:?}: {out}");
        assert!(out.contains(says), "{args:?}: {out}");
        assert_eq!(snapshot(&m), before);
    }
    // a folder where the completed file is to go
    let m = layout("bffp1c", false);
    std::fs::create_dir_all(m.join("docs/system.yaml")).unwrap();
    let (code, out) = bf(&m, &["init", "--trace", "templates", "--template", "system=docs/system.yaml.in", "--preview"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("docs/system.yaml, the file docs/system.yaml.in is to be completed as, is already there as a folder"), "{out}");
}

#[test]
fn bff_p2_a_rule_that_keeps_any_file_of_a_run_in_view_refuses_the_folder() {
    for (rules, says) in [
        ("out/**\n!out/executions/\n!out/executions/*/\n!out/executions/*/junit.xml\n", "executions/e1/junit.xml"),
        ("out/**\n!out/symbols/\n!out/symbols/**\n", "symbols/program.dSYM/Contents/Info.plist"),
    ] {
        let m = layout("bffp2", false);
        write(&m.join(".gitignore"), rules);
        commit(&m, "rules");
        let (code, out) = bf(&m, &["init", "--out", "out", "--trace", "skip"]);
        assert_eq!(code, 2, "{rules:?}: {out}");
        assert!(out.contains("do not ignore everything collect writes there") && out.contains(says), "{rules:?}: {out}");
    }
}

#[test]
fn bff_06_records_no_mapping_reads_are_found_beside_one() {
    let m = layout("bff06", true);
    write(&m.join("butterfly.toml"), "[trace]\nlevel = \"C\"\n\n[trace.files]\nrequirements = [\"spec/system.yaml\"]\n");
    commit(&m, "a mapping of the system records only");
    let (code, out) = bf(&m, &["init", "--trace", "templates", "--template", "high-level", "--non-interactive"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("--template high-level: high-level records are already in spec/high.yaml"), "{out}");
}

// --- re-review of 3530547 ---------------------------------------------------

/// `butterfly` in `cwd` with `env` set, killed and failed if it has not
/// finished in `secs` seconds: a wait that never ends is a failure here,
/// not a stalled suite.
fn bf_within(cwd: &Path, args: &[&str], env: &[(&str, &str)], secs: u64) -> (i32, String) {
    let dir = tempfile::tempdir().unwrap();
    let (o, e) = (dir.path().join("out"), dir.path().join("err"));
    let mut c = Command::new(env!("CARGO_BIN_EXE_butterfly"));
    c.current_dir(cwd).args(args).stdin(std::process::Stdio::null()).stdout(std::fs::File::create(&o).unwrap()).stderr(std::fs::File::create(&e).unwrap());
    for (k, v) in env {
        c.env(k, v);
    }
    let mut child = c.spawn().unwrap();
    let start = std::time::Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }
        if start.elapsed() > std::time::Duration::from_secs(secs) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("butterfly {args:?} did not finish in {secs} s");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    (status.code().unwrap_or(-1), format!("{}{}", std::fs::read_to_string(&o).unwrap(), std::fs::read_to_string(&e).unwrap()))
}

#[test]
fn c35_a_build_with_a_thousand_tests_is_checked_without_waiting_forever() {
    let l = layout("c35p1", false);
    let cml = std::fs::read_to_string(l.join("CMakeLists.txt")).unwrap() + "foreach(i RANGE 1 1000)\n  add_test(NAME bulk_${i} COMMAND sensor nominal)\nendforeach()\n";
    write(&l.join("CMakeLists.txt"), &cml);
    commit(&l, "a thousand more tests");
    let Some(_) = build(&l, "bulk") else { return };
    let before = snapshot(&l);
    let (code, out) = bf_within(&l, &["init", "--build", "../build dir/bulk", "--out", "out", "--trace", "skip"], &[], 60);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("(CMake, 1002 registered test(s))") && out.contains("  test     bulk_1000\n"), "{out}");
    assert!(out.contains("out        out (collect creates it)"), "{out}");
    assert_eq!(snapshot(&l), before, "a preview writes nothing");
    // a rule that brings back the last execution's report alone
    write(&l.join(".gitignore"), "out/**\n!out/executions/\n!out/executions/e1002/\n!out/executions/e1002/junit.xml\n");
    commit(&l, "the last report kept");
    let (code, out) = bf_within(&l, &["init", "--build", "../build dir/bulk", "--out", "out", "--trace", "skip"], &[], 60);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("collect writes there (executions/e1002/junit.xml)"), "{out}");
}

#[test]
fn c35_a_checkout_git_cannot_be_asked_about_is_no_answer() {
    let m = layout("c35p2", false);
    write(&m.join(".gitignore"), "build/\n");
    commit(&m, "out is not ignored");
    let args = ["init", "--out", "out", "--trace", "skip"];
    let (code, out) = bf_within(&m, &args, &[], 30);
    assert_eq!(code, 2, "Git available: {out}");
    // Git not on the PATH
    let (code, out) = bf_within(&m, &args, &[("PATH", "/nonexistent")], 30);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("cannot be checked: Git could not be run"), "{out}");
    // a checkout Git cannot find
    std::fs::rename(m.join(".git"), m.parent().unwrap().join("moved-git")).unwrap();
    write(&m.join(".git"), "gitdir: /nonexistent/gitdir\n");
    let (code, out) = bf_within(&m, &args, &[], 30);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("cannot be checked: Git could not find the checkout"), "{out}");
    // no checkout at all: nothing to leave unclean, with or without Git
    std::fs::remove_file(m.join(".git")).unwrap();
    for env in [&[][..], &[("PATH", "/nonexistent")][..]] {
        let (code, out) = bf_within(&m, &args, env, 30);
        assert_eq!(code, 0, "{env:?}: {out}");
        assert!(out.contains("out        out (collect creates it)"), "{out}");
    }
    // and records-only onboarding needs no Git
    let (code, out) = bf_within(&m, &["init", "--trace", "templates", "--template", "cases", "--preview"], &[("PATH", "/nonexistent")], 30);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn c35_only_a_folder_ignored_as_a_whole_is_accepted_inside_the_checkout() {
    for (rules, out_dir, ok) in [
        ("out/\n", "out", true),
        ("out*/\n", "out", true),
        ("out\n", "out", true),
        ("/out/\n", "out", true),
        ("gen/\n", "gen/run", true),
        ("gen\n", "gen/run", true),
        ("out/**\n", "out", false),
        ("out/*\n", "out", false),
        ("out/**\n!out/executions/\n!out/executions/*/\n!out/executions/*/9*.profraw\n", "out", false),
        // a rule for the name that a later one gives way to (review of 191dafb)
        ("out\n!out/\nout/**\n", "out", false),
        ("out\n!out/\nout/**\n!out/executions/\n!out/executions/*/\n!out/executions/*/[0-9][0-9]*.profraw\n", "out", false),
        // unrelated rules after a whole-folder one change nothing
        ("out/\n*.json\n*.html\n", "out", true),
    ] {
        let m = layout("c35p3", false);
        write(&m.join(".gitignore"), rules);
        std::fs::create_dir_all(m.join("gen")).unwrap();
        commit(&m, "rules");
        let (code, out) = bf_within(&m, &["init", "--out", out_dir, "--trace", "skip"], &[], 30);
        if ok {
            assert_eq!(code, 0, "{rules:?}: {out}");
        } else {
            assert_eq!(code, 2, "{rules:?}: {out}");
            assert!(out.contains("ignore the files in it, not the folder itself"), "{rules:?}: {out}");
        }
    }
}

#[test]
fn c35_a_checkout_nested_in_the_project_is_another_checkout() {
    // review of 191dafb: an ignored folder holding a repository of its own
    let m = layout("c35p4", false);
    write(&m.join(".gitignore"), "vendor/\n");
    commit(&m, "vendor ignored");
    let inner = m.join("vendor/other");
    write(&inner.join("README"), "another repository\n");
    sh(&inner, "git", &["init", "-q"]);
    commit(&inner, "inner");
    let before = snapshot(&m);
    let (code, out) = bf_within(&m, &["init", "--out", "vendor/other/out", "--trace", "skip"], &[], 30);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("cannot be checked: it is in another checkout, at") && out.contains("vendor/other, nested in the project's"), "{out}");
    assert_eq!(snapshot(&m), before);
    // a folder of the project's own checkout, beside it, is still fine
    let (code, out) = bf_within(&m, &["init", "--out", "vendor/run", "--trace", "skip"], &[], 30);
    assert_eq!(code, 0, "{out}");
}

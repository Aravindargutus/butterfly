// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Module 04, collect each test: what one execution of one test came to,
//! and which test it was (cases COL-06, T03.1, T03.5, T04.05, T05.01,
//! T05.02, T05.03, T05.14 and X04.9; BF-SETUP-011, -018, -027, -031, -034,
//! -035, -047). T01 and COL-01 are in collect_sensor.rs, on fixture S as
//! it is.
//!
//! Each case starts from fixture S (`examples/sensor`), copied and
//! committed, and changes only what the case is about: how its second test,
//! `rejects_invalid_reading`, ends (REC, SKIP), or a test registered beside
//! it (NAMES). The requirements, cases and procedures stay S's, so the trace
//! shows each outcome against the test case it is for. Every case needs
//! cmake and an LLVM clang (LLVM_BIN).

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

fn bf(cwd: &Path, args: &[&str]) -> (i32, String) {
    bf_env(cwd, args, &[])
}

fn bf_env(cwd: &Path, args: &[&str], env: &[(&str, &str)]) -> (i32, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_butterfly"));
    c.current_dir(cwd).args(args).envs(env.iter().copied());
    let out = c.output().expect("run butterfly");
    (out.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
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

/// Fixture S, copied, changed by `change`, committed, configured with an
/// LLVM clang for coverage and built: the project and the LLVM tools.
fn project(tag: &str, change: impl Fn(&Path)) -> Option<(PathBuf, PathBuf)> {
    let Some(llvm) = llvm() else {
        butterfly_testsupport::fixture_missing("an LLVM clang with llvm-profdata and llvm-cov (set LLVM_BIN)");
        return None;
    };
    if Command::new("cmake").arg("--version").output().map(|o| !o.status.success()).unwrap_or(true) {
        butterfly_testsupport::fixture_missing("cmake 3.21 or later");
        return None;
    }
    let d = butterfly_testsupport::scratch_dir(&format!("collect-each-{tag}"));
    let p = d.join("sensor");
    copy_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/sensor"), &p);
    std::fs::write(p.join(".gitignore"), "build/\nout*/\n.out*\n*.json\n*.html\nplain/\n").unwrap();
    change(&p);
    git(&p, &["init", "-q"]);
    git(&p, &["add", "-A"]);
    git(&p, &["commit", "-qm", "sensor"]);
    let cc = format!("-DCMAKE_C_COMPILER={}", llvm.join("clang").display());
    let mut args = vec![
        "-S".to_string(),
        ".".into(),
        "-B".into(),
        "build".into(),
        cc,
        "-DCMAKE_C_FLAGS=-fprofile-instr-generate -fcoverage-mapping -O0 -g".into(),
        "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON".into(),
    ];
    if cfg!(target_os = "macos") {
        let out = Command::new("xcrun").arg("--show-sdk-path").output().unwrap();
        args.push(format!("-DCMAKE_OSX_SYSROOT={}", String::from_utf8_lossy(&out.stdout).trim()));
    }
    sh(&p, "cmake", &args.iter().map(String::as_str).collect::<Vec<_>>());
    sh(&p, "cmake", &["--build", "build"]);
    Some((p, llvm))
}

fn collect(p: &Path, llvm: &Path, out: &str) -> (i32, String) {
    bf(p, &["collect", "--build", "build", "--out", out, "--config", "butterfly.toml", "--llvm-bin", llvm.to_str().unwrap()])
}

fn json(p: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

/// The execution of `test` in a run's record.
fn execution<'a>(record: &'a Value, test: &str) -> &'a Value {
    record["executions"].as_array().unwrap().iter().find(|x| x["test"] == test).unwrap_or_else(|| panic!("no execution of {test}: {record}"))
}

/// The results line of `test`.
fn result(p: &Path, out: &str, test: &str) -> Value {
    let text = std::fs::read_to_string(p.join(out).join("results.jsonl")).unwrap();
    text.lines().skip(1).map(|l| serde_json::from_str::<Value>(l).unwrap()).find(|r| r["test"] == test).unwrap_or_else(|| panic!("no result of {test}: {text}"))
}

/// What the trace says of each execution of the evidence's run.
fn trace_executions(p: &Path, ev: &str) -> Vec<Value> {
    let (_, out) = bf(p, &["trace", "check", "--evidence", ev, "--json"]);
    let start = out.find('{').unwrap_or_else(|| panic!("{out}"));
    let rep: Value = serde_json::from_str(&out[start..]).unwrap_or_else(|e| panic!("{e}: {out}"));
    rep["executions"].as_array().cloned().unwrap_or_default()
}

/// Every file under `dir`, with its bytes.
fn tree(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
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

/// The run folders collect left half made beside `out`.
fn partial(p: &Path, out: &str) -> Vec<PathBuf> {
    std::fs::read_dir(p).unwrap().map(|e| e.unwrap().path()).filter(|q| q.file_name().unwrap().to_string_lossy().starts_with(&format!(".{out}.partial-"))).collect()
}

const FAULT: &str = "if (strcmp(argv[1], \"fault\") == 0) return process_reading(-1) == 0 ? 0 : 1;";

#[test]
fn t05_01_and_t05_02_a_pass_and_a_legitimate_failure_are_each_what_they_were() {
    // the second test checks the wrong expectation: a real assertion failure,
    // after it reached the safe state
    let Some((p, llvm)) = project("fail", |p| edit(p, "driver.c", FAULT, "if (strcmp(argv[1], \"fault\") == 0) return process_reading(-1) == 1 ? 0 : 1;")) else { return };
    let (code, out) = collect(&p, &llvm, "out");
    // a failing test is an observation, not a failed collection
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("outcomes   1 pass, 1 fail, 0 error, 0 skip"), "{out}");
    let record = json(&p.join("out/run-record.json"));
    let pass = execution(&record, "accepts_valid_reading");
    assert_eq!((&pass["outcome"], &pass["ctest"]["exit"], &pass["message"]), (&Value::from("pass"), &Value::from(0), &Value::Null), "T05.01: {pass}");
    let fail = execution(&record, "rejects_invalid_reading");
    assert_eq!(fail["outcome"], "fail", "{fail}");
    assert_eq!(fail["ctest"]["exit"], 8, "CTest's own exit for a failed test: {fail}");
    // its run and profile are kept, measured like any other
    assert_eq!(fail["profiles"].as_array().unwrap().len(), 1, "{fail}");
    assert!(fail["export"]["path"].is_string(), "{fail}");
    assert_eq!(result(&p, "out", "rejects_invalid_reading")["outcome"], "fail");

    let (code, out) = bf(&p, &["ingest", "build", "--run", "out", "--config", "butterfly.toml", "-o", "ev.json"]);
    assert_eq!(code, 0, "{out}");
    let ev = json(&p.join("ev.json"));
    let names: Vec<&str> = ev["tests"].as_array().unwrap().iter().filter(|t| t["execution"].is_object()).map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["accepts_valid_reading", "rejects_invalid_reading"], "both bound, the failed one too");
    // the trace shows the failure as one, against its case, and credits the
    // pass alone
    let xs = trace_executions(&p, "ev.json");
    let of = |t: &str| xs.iter().find(|x| x["test"]["id"] == t || x["test"] == t).unwrap_or_else(|| panic!("{t}: {xs:?}")).clone();
    assert_eq!(of("accepts_valid_reading")["credit"], "credited", "{xs:?}");
    let failed = of("rejects_invalid_reading");
    assert!(failed.to_string().contains("fail"), "{failed}");
}

#[test]
fn t05_03_a_skipped_test_is_no_pass_and_keeps_its_reason() {
    let Some((p, llvm)) = project("skip", |p| {
        edit(p, "driver.c", FAULT, "if (strcmp(argv[1], \"fault\") == 0) return 77;");
        edit(
            p,
            "CMakeLists.txt",
            "add_test(NAME rejects_invalid_reading COMMAND sensor fault)",
            "add_test(NAME rejects_invalid_reading COMMAND sensor fault)\nset_tests_properties(rejects_invalid_reading PROPERTIES SKIP_RETURN_CODE 77)",
        );
    }) else {
        return;
    };
    let (code, out) = collect(&p, &llvm, "out");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("outcomes   1 pass, 0 fail, 0 error, 1 skip"), "{out}");
    let record = json(&p.join("out/run-record.json"));
    let skipped = execution(&record, "rejects_invalid_reading");
    // CTest exits 0 and its report says notrun: zero passes, the reason kept
    assert_eq!((&skipped["outcome"], &skipped["ctest"]["exit"], &skipped["message"]), (&Value::from("skip"), &Value::from(0), &Value::from("SKIP_RETURN_CODE=77")), "{skipped}");
    let r = result(&p, "out", "rejects_invalid_reading");
    assert_eq!((&r["outcome"], &r["message"]), (&Value::from("skip"), &Value::from("SKIP_RETURN_CODE=77")));
    let (code, out) = bf(&p, &["ingest", "build", "--run", "out", "--config", "butterfly.toml", "-o", "ev.json"]);
    assert_eq!(code, 0, "{out}");
    let (_, out) = bf(&p, &["trace", "check", "--evidence", "ev.json"]);
    assert!(out.contains("skipped: SKIP_RETURN_CODE=77"), "the trace shows why: {out}");
    let xs = trace_executions(&p, "ev.json");
    assert!(xs.iter().all(|x| x.to_string().contains("accepts_valid_reading") || x["credit"] != "credited"), "the skipped test is credited with no pass: {xs:?}");
}

#[test]
fn t05_14_a_passed_test_that_wrote_no_profile_has_its_verdict_and_no_measured_reach() {
    // it reaches the safe state and passes, but replaces itself before it
    // can write its profile
    let Some((p, llvm)) = project("quiet", |p| {
        edit(p, "driver.c", "#include <string.h>", "#include <string.h>\n#include <unistd.h>");
        edit(p, "driver.c", FAULT, "if (strcmp(argv[1], \"fault\") == 0) { process_reading(-1); execlp(\"true\", \"true\", (char *)0); return 1; }");
    }) else {
        return;
    };
    let (code, out) = collect(&p, &llvm, "out");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("1 wrote no profile, so what it reached is not measured"), "{out}");
    assert!(out.contains("rejects_invalid_reading: left 1 empty profile file(s), the process having ended before it wrote them, so what it reached will not be measured"), "{out}");
    let record = json(&p.join("out/run-record.json"));
    let quiet = execution(&record, "rejects_invalid_reading");
    assert_eq!((&quiet["outcome"], &quiet["ctest"]["exit"]), (&Value::from("pass"), &Value::from(0)), "its actual verdict: {quiet}");
    // the empty file LLVM's runtime made at start is kept and named, never
    // merged as if it measured nothing
    assert_eq!((&quiet["profiles"], &quiet["profdata"], &quiet["export"]), (&serde_json::json!([]), &Value::Null, &Value::Null), "{quiet}");
    assert_eq!(quiet["empty_profiles"].as_array().unwrap().len(), 1, "{quiet}");
    assert_eq!(quiet["empty_profiles"][0]["sha256"], "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(result(&p, "out", "rejects_invalid_reading")["outcome"], "pass");

    let (code, out) = bf(&p, &["ingest", "build", "--run", "out", "--config", "butterfly.toml", "-o", "ev.json"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("e2 (rejects_invalid_reading) wrote no profile: what it reached is not measured"), "{out}");
    let ev = json(&p.join("ev.json"));
    // no run of it with no lines: there is no measurement of it at all
    assert!(ev["tests"].as_array().unwrap().iter().all(|t| t["name"] != "rejects_invalid_reading"), "{}", ev["tests"]);
    // so the document's claim that it reaches the safe state is not
    // checked, never contradicted as if it measured nothing
    let (c, out) = bf(&p, &["requirements", "claims/after.yaml", "-o", "req.json"]);
    assert_eq!(c, 0, "{out}");
    let (c, out) = bf(&p, &["claims", "ev.json", "--requirements", "req.json"]);
    assert_ne!(c, 3, "no disagreement from a reach that was not measured: {out}");
    assert!(!out.contains("[test-does-not-reach] LLR-SENSOR-01"), "{out}");
}

#[test]
fn t03_1_two_tests_registered_under_one_name_are_refused_before_anything_runs() {
    let Some((p, llvm)) = project("names", |p| {
        edit(
            p,
            "CMakeLists.txt",
            "add_test(NAME rejects_invalid_reading COMMAND sensor fault)",
            "add_test(NAME rejects_invalid_reading COMMAND sensor fault)\nadd_subdirectory(bench)",
        );
        std::fs::create_dir(p.join("bench")).unwrap();
        std::fs::write(p.join("bench/CMakeLists.txt"), "add_test(NAME accepts_valid_reading COMMAND sensor fault)\n").unwrap();
    }) else {
        return;
    };
    let (code, out) = collect(&p, &llvm, "out");
    assert_ne!(code, 0, "{out}");
    assert!(out.contains("CTest registers 2 tests named \"accepts_valid_reading\""), "{out}");
    assert!(out.contains("nominal") && out.contains("fault") && out.contains("bench"), "both registrations named: {out}");
    assert!(out.contains("Nothing was run"), "{out}");
    assert!(!p.join("out").exists() && partial(&p, "out").is_empty(), "nothing written");
    // the other test, chosen on its own, is collected as usual
    let (code, out) =
        bf(&p, &["collect", "--build", "build", "--out", "out", "--config", "butterfly.toml", "--llvm-bin", llvm.to_str().unwrap(), "--test", "rejects_invalid_reading"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(json(&p.join("out/run-record.json"))["executions"].as_array().unwrap().len(), 1);
}

#[test]
fn t03_5_a_selection_that_would_run_two_tests_is_caught_before_collection() {
    // a CTest that reads -R unanchored, as a stand-in for any reading of the
    // selection other than the one it was written for: collect asks CTest
    // what the selection selects before it runs anything
    let Some((p, llvm)) = project("select", |p| {
        edit(
            p,
            "CMakeLists.txt",
            "add_test(NAME accepts_valid_reading COMMAND sensor nominal)",
            "add_test(NAME accepts_valid_reading COMMAND sensor nominal)\nadd_test(NAME accepts_valid_reading_again COMMAND sensor nominal)",
        );
    }) else {
        return;
    };
    let cache = std::fs::read_to_string(p.join("build/CMakeCache.txt")).unwrap();
    let cmake = cache.lines().find_map(|l| l.strip_prefix("CMAKE_COMMAND:INTERNAL=")).unwrap().to_string();
    let ctest = Path::new(&cmake).with_file_name("ctest");
    let tools = p.parent().unwrap().join("tools");
    std::fs::create_dir_all(&tools).unwrap();
    let script = |name: &str, body: String| {
        use std::os::unix::fs::PermissionsExt;
        let f = tools.join(name);
        std::fs::write(&f, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    script("cmake", format!("exec '{cmake}' \"$@\""));
    script(
        "ctest",
        format!(
            "for a; do shift; case \"$a\" in ^*) a=${{a#^}}; a=${{a%$}}; a=$(printf %s \"$a\" | sed 's/\\\\//g');; esac; set -- \"$@\" \"$a\"; done\nexec '{}' \"$@\"",
            ctest.display()
        ),
    );
    std::fs::write(p.join("build/CMakeCache.txt"), cache.replace(&format!("CMAKE_COMMAND:INTERNAL={cmake}"), &format!("CMAKE_COMMAND:INTERNAL={}", tools.join("cmake").display())))
        .unwrap();
    let (code, out) = collect(&p, &llvm, "out");
    assert_ne!(code, 0, "{out}");
    assert!(
        out.contains("the selection -R ^accepts_valid_reading$ for test \"accepts_valid_reading\" selects \"accepts_valid_reading\", \"accepts_valid_reading_again\", not that test alone: nothing was run"),
        "{out}"
    );
    assert!(!p.join("out").exists() && partial(&p, "out").is_empty(), "nothing written");
}

#[test]
fn t04_05_switched_junit_reports_credit_no_test_by_name_or_order() {
    let Some((p, llvm)) = project("switch", |_| {}) else { return };
    let (code, out) = collect(&p, &llvm, "out");
    assert_eq!(code, 0, "{out}");
    let (code, out) = bf(&p, &["ingest", "build", "--run", "out", "--config", "butterfly.toml", "-o", "ev.json"]);
    assert_eq!(code, 0, "{out}");
    let before = std::fs::read(p.join("ev.json")).unwrap();
    let (a, b) = (p.join("out/executions/e1/junit.xml"), p.join("out/executions/e2/junit.xml"));
    let (xa, xb) = (std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap());
    std::fs::write(&a, &xb).unwrap();
    std::fs::write(&b, &xa).unwrap();
    // the files are not the ones the run closed with
    let (code, out) = bf(&p, &["ingest", "build", "--run", "out", "--config", "butterfly.toml", "-o", "ev.json"]);
    assert_eq!(code, 3, "{out}");
    assert!(out.contains("e1's JUnit report executions/e1/junit.xml is not the file the run recorded"), "{out}");
    // a record rewritten to agree with the switched files: the reports name
    // other tests than the executions they are now of, and nothing is taken
    // by its place or its file name
    let mut record = json(&p.join("out/run-record.json"));
    let (da, db) = (record["executions"][0]["junit"]["sha256"].clone(), record["executions"][1]["junit"]["sha256"].clone());
    record["executions"][0]["junit"]["sha256"] = db;
    record["executions"][1]["junit"]["sha256"] = da;
    // and their sizes, which the record keeps beside each digest (Module 04 F3)
    let (sa, sb) = (record["executions"][0]["junit"]["size"].clone(), record["executions"][1]["junit"]["size"].clone());
    record["executions"][0]["junit"]["size"] = sb;
    record["executions"][1]["junit"]["size"] = sa;
    record.as_object_mut().unwrap().remove("closure_sha256");
    let closure = format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(serde_json::to_vec(&record).unwrap()));
    record["closure_sha256"] = closure.into();
    std::fs::write(p.join("out/run-record.json"), serde_json::to_string_pretty(&record).unwrap()).unwrap();
    let (code, out) = bf(&p, &["ingest", "build", "--run", "out", "--config", "butterfly.toml", "-o", "ev.json"]);
    assert_eq!(code, 3, "{out}");
    assert!(out.contains("e1's JUnit report cannot be used: it reports rejects_invalid_reading::rejects_invalid_reading, not accepts_valid_reading"), "{out}");
    assert_eq!(std::fs::read(p.join("ev.json")).unwrap(), before, "the evidence is left as it was");
}

#[test]
fn col_06_a_collection_stopped_before_its_record_closes_earns_nothing_and_leaves_the_previous_run() {
    // the stop is a hook of debug builds only: a release build has no way to
    // be told to stop there
    if !cfg!(debug_assertions) {
        butterfly_testsupport::not_applicable("BUTTERFLY_COLLECT_STOP is compiled into debug builds only");
        return;
    }
    let Some((p, llvm)) = project("interrupt", |_| {}) else { return };
    let (code, out) = collect(&p, &llvm, "out");
    assert_eq!(code, 0, "{out}");
    let (code, out) = bf(&p, &["ingest", "build", "--run", "out", "--config", "butterfly.toml", "-o", "ev.json"]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = bf(&p, &["report", "ev.json", "-o", "report.html"]);
    assert_eq!(code, 0, "{out}");
    let (_, trace_before) = bf(&p, &["trace", "check", "--evidence", "ev.json"]);
    let kept = (tree(&p.join("out")), std::fs::read(p.join("ev.json")).unwrap(), std::fs::read(p.join("report.html")).unwrap());

    // a second collection, stopped after its results are written and before
    // its record closes
    let (code, out) = bf_env(
        &p,
        &["collect", "--build", "build", "--out", "out2", "--config", "butterfly.toml", "--llvm-bin", llvm.to_str().unwrap()],
        &[("BUTTERFLY_COLLECT_STOP", "before-record")],
    );
    assert_eq!(code, 130, "{out}");
    assert!(!p.join("out2").exists(), "no run is published");
    let left = partial(&p, "out2");
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(left[0].join("results.jsonl").is_file() && !left[0].join("run-record.json").exists(), "results written, record not");
    // what it left is no run: ingest refuses it and writes nothing
    let (code, out) = bf(&p, &["ingest", "build", "--run", left[0].to_str().unwrap(), "--config", "butterfly.toml", "-o", "ev2.json"]);
    assert_eq!(code, 3, "{out}");
    assert!(out.contains("has no readable run-record.json"), "{out}");
    assert!(!p.join("ev2.json").exists());
    // the previous run, its evidence and its report are as they were, and
    // the trace reads what it read
    assert_eq!((tree(&p.join("out")), std::fs::read(p.join("ev.json")).unwrap(), std::fs::read(p.join("report.html")).unwrap()), kept);
    assert_eq!(bf(&p, &["trace", "check", "--evidence", "ev.json"]).1, trace_before);
    // and the next collection there is a new, whole one
    let (code, out) = collect(&p, &llvm, "out2");
    assert_eq!(code, 0, "{out}");
    assert!(p.join("out2/run-record.json").is_file());
}

#[test]
fn x04_9_ctest_junit_without_a_manifest_shows_its_verdict_and_earns_no_trace_credit() {
    let Some((p, llvm)) = project("plain", |_| {}) else { return };
    let (code, out) = collect(&p, &llvm, "out");
    assert_eq!(code, 0, "{out}");
    let (code, out) = bf(&p, &["ingest", "build", "--run", "out", "--config", "butterfly.toml", "-o", "ev.json"]);
    assert_eq!(code, 0, "{out}");
    // CTest's own report of each test, as the run kept it, given to the
    // trace as plain JUnit, with no run manifest
    std::fs::create_dir(p.join("plain")).unwrap();
    for e in ["e1", "e2"] {
        std::fs::copy(p.join(format!("out/executions/{e}/junit.xml")), p.join(format!("plain/{e}.xml"))).unwrap();
    }
    let toml = std::fs::read_to_string(p.join("butterfly.toml"))
        .unwrap()
        .replace("generic = [\"out/results.jsonl\"]", "junit = [{ report = \"plain/e1.xml\" }, { report = \"plain/e2.xml\" }]");
    std::fs::write(p.join("plain.toml"), toml).unwrap();
    let (_, plain) = bf(&p, &["trace", "check", "--config", "plain.toml", "--evidence", "ev.json"]);
    assert!(plain.contains("it has no run manifest, and JUnit XML does not say which build it ran"), "{plain}");
    let (_, collected) = bf(&p, &["trace", "check", "--evidence", "ev.json"]);
    assert!(collected.contains("bound to the analysed build"), "{collected}");
    let counts = |s: &str| s.lines().find(|l| l.contains(" satisfied · ")).map(str::to_string).unwrap_or_else(|| panic!("{s}"));
    assert!(counts(&collected).starts_with("18 satisfied") || counts(&collected).contains("18 satisfied"), "{collected}");
    assert!(!counts(&plain).contains("18 satisfied"), "plain JUnit earns less than the collected route: {plain}");
}

/// The fault test starts a child process -- the program again, so that it
/// writes a profile of its own (a forked copy would write the parent's) --
/// and then ends by exec, leaving its own profile empty. In
/// `child_reaches`, the child reaches the safe state; otherwise the child
/// does nothing and the parent reaches it before its exec.
fn forking(child_reaches: bool) -> impl Fn(&Path) {
    move |p: &Path| {
        edit(p, "driver.c", "#include <string.h>", "#include <string.h>\n#include <unistd.h>\n#include <sys/wait.h>");
        let (child, parent) = if child_reaches { ("reach", "") } else { ("noop", "process_reading(-1); ") };
        let fault = format!(
            "if (strcmp(argv[1], \"reach\") == 0) return process_reading(-1) == 0 ? 0 : 1;\n    if (strcmp(argv[1], \"noop\") == 0) return 0;\n    \
             if (strcmp(argv[1], \"fault\") == 0) {{ pid_t c = fork(); if (c == 0) {{ execl(argv[0], argv[0], \"{child}\", (char *)0); _exit(9); }} \
             int s; waitpid(c, &s, 0); {parent}execlp(\"true\", \"true\", (char *)0); return 1; }}"
        );
        edit(p, "driver.c", FAULT, &fault);
    }
}

/// `claims --json` on the evidence for a claims document of the fixture.
fn claims_json(p: &Path, ev: &str, doc: &str) -> Value {
    let (c, out) = bf(p, &["requirements", &format!("claims/{doc}.yaml"), "-o", &format!("req-{doc}.json")]);
    assert_eq!(c, 0, "{out}");
    let (_, out) = bf(p, &["claims", ev, "--requirements", &format!("req-{doc}.json"), "--json"]);
    // the report, then whatever is said on stderr
    let start = out.find('{').unwrap_or_else(|| panic!("{out}"));
    serde_json::Deserializer::from_str(&out[start..]).into_iter::<Value>().next().unwrap().unwrap_or_else(|e| panic!("{e}: {out}"))
}

fn kinds(rep: &Value, key: &str) -> Vec<String> {
    rep[key].as_array().into_iter().flatten().map(|x| format!("{} {}", x["kind"].as_str().unwrap_or("agreed"), x["requirement"].as_str().unwrap_or_default())).collect()
}

/// The count of the safe-state line of the controller in the evidence.
fn safe_state_count(ev: &Value) -> Option<u64> {
    let f = ev["files"].as_array().unwrap().iter().find(|f| f["path"].as_str().unwrap().ends_with("src/controller.c")).unwrap();
    f["lines"][10]["count"].as_u64()
}

/// M1 (decision D4), both directions, and M1b: one execution leaving an
/// empty profile beside a written one keeps its verdict and its files, is
/// incomplete on ingest and on ingest again, and gives no reach -- no
/// agreement, no `test-does-not-reach`, and no test run in the evidence,
/// from which the trace, report and matrix take reach. Its
/// written counters count toward the run's coverage, which says it is
/// incomplete (`provenance.unmeasuredExecutions`, a caveat the report and
/// the viewer show as serious). A run whose only execution is that one is
/// published.
#[test]
fn m1_an_execution_with_an_empty_and_a_written_profile_keeps_its_verdict_and_gives_no_reach() {
    for (child_reaches, only) in [(true, false), (false, false), (true, true)] {
        let tag = format!("mixed-{child_reaches}-{only}");
        let change = forking(child_reaches);
        let Some((p, llvm)) = project(&tag, |p| {
            change(p);
            if only {
                edit(p, "CMakeLists.txt", "add_test(NAME accepts_valid_reading COMMAND sensor nominal)\n", "");
            }
        }) else {
            return;
        };
        let (code, out) = collect(&p, &llvm, "out");
        assert_eq!(code, 0, "{tag}: published: {out}");
        assert!(out.contains("rejects_invalid_reading: left 1 empty profile file(s) beside 1 written one(s)"), "{tag}: {out}");
        let record = json(&p.join("out/run-record.json"));
        let x = execution(&record, "rejects_invalid_reading");
        assert_eq!((&x["outcome"], &x["incomplete"]), (&Value::from("pass"), &Value::from(true)), "{tag}: {x}");
        assert_eq!((x["profiles"].as_array().unwrap().len(), x["empty_profiles"].as_array().unwrap().len()), (1, 1), "{tag}: {x}");
        assert!(x["profdata"].is_object() && x["export"].is_null(), "{tag}: counted, no reach of its own: {x}");
        for again in [false, true] {
            let (code, out) = bf(&p, &["ingest", "build", "--run", "out", "--config", "butterfly.toml", "-o", "ev.json"]);
            assert_eq!(code, 0, "{tag} {again}: {out}");
            assert!(out.contains("left an empty profile beside written ones: what it reached is not measured"), "{tag}: {out}");
            let ev = json(&p.join("ev.json"));
            let unmeasured = &ev["provenance"]["unmeasuredExecutions"];
            assert_eq!(unmeasured.as_array().unwrap().len(), 1, "{tag}: {unmeasured}");
            assert_eq!(unmeasured[0]["test"], "rejects_invalid_reading");
            let caveat = ev["provenance"]["caveats"][0].as_str().unwrap();
            assert!(caveat.starts_with("INCOMPLETE COVERAGE:") && caveat.contains("A zero count here is not proof that a line was not executed"), "{tag}: {caveat}");
            // (a run whose only execution is this one has no test runs at all)
            assert!(ev["tests"].as_array().is_none_or(|ts| ts.iter().all(|t| t["name"] != "rejects_invalid_reading")), "{tag}: no reach of it: {}", ev["tests"]);
            // the written counters count: the child's reach of the safe
            // state is in the run's coverage; the parent's is not measured
            assert_eq!(safe_state_count(&ev).map(|c| c > 0), Some(child_reaches), "{tag}");
            let rep = claims_json(&p, "ev.json", "after");
            let said = [kinds(&rep, "agreed"), kinds(&rep, "disagreements"), kinds(&rep, "notChecked")].concat();
            assert!(!said.iter().any(|k| k.contains("LLR-SENSOR-01") && (k.starts_with("agreed") || k.starts_with("test-does-not-reach"))), "{tag}: {said:?}");
            assert!(said.iter().any(|k| k == "test-reach-not-measured LLR-SENSOR-01"), "{tag}: {said:?}");
        }
        let (code, out) = bf(&p, &["report", "ev.json", "-o", "report.html"]);
        assert_eq!(code, 0, "{out}");
        let html = std::fs::read_to_string(p.join("report.html")).unwrap();
        assert!(html.contains("<div class=\"banner bad\">INCOMPLETE COVERAGE:"), "{tag}: the report shows it as serious");
    }
}

/// M2: the controls, in runs where an execution has a usable profile: two
/// whole profiles give two agreements; a genuinely measured miss -- the
/// nominal test claimed to reach the safe state -- is `test-does-not-reach`.
/// (An empty profile alone is T05.14.)
#[test]
fn m2_whole_profiles_agree_and_a_measured_miss_is_reported() {
    let Some((p, llvm)) = project("controls", |p| {
        std::fs::write(
            p.join("claims/nominal.yaml"),
            std::fs::read_to_string(p.join("claims/after.yaml")).unwrap().replacen("tests: [\"rejects_invalid_reading\"]", "tests: [\"accepts_valid_reading\"]", 1),
        )
        .unwrap();
    }) else {
        return;
    };
    let (code, out) = collect(&p, &llvm, "out");
    assert_eq!(code, 0, "{out}");
    let (code, out) = bf(&p, &["ingest", "build", "--run", "out", "--config", "butterfly.toml", "-o", "ev.json"]);
    assert_eq!(code, 0, "{out}");
    let ev = json(&p.join("ev.json"));
    assert!(ev["provenance"]["unmeasuredExecutions"].as_array().is_none_or(Vec::is_empty), "{}", ev["provenance"]);
    assert!(!ev["provenance"]["caveats"].as_array().unwrap().iter().any(|c| c.as_str().unwrap().starts_with("INCOMPLETE COVERAGE")));
    let rep = claims_json(&p, "ev.json", "after");
    assert_eq!(rep["agreed"].as_array().unwrap().len(), 2, "{rep}");
    let rep = claims_json(&p, "ev.json", "nominal");
    assert!(kinds(&rep, "disagreements").iter().any(|k| k == "test-does-not-reach LLR-SENSOR-01"), "{rep}");
}

/// M3: a run where no execution left a usable profile is not published
/// (exit 1): the previous run, its evidence and its report are as they were,
/// byte for byte.
#[test]
fn m3_a_run_with_only_empty_profiles_publishes_nothing_and_keeps_the_previous_run() {
    let Some((p, llvm)) = project("all-empty", |_| {}) else { return };
    let (code, out) = collect(&p, &llvm, "out");
    assert_eq!(code, 0, "{out}");
    let (code, out) = bf(&p, &["ingest", "build", "--run", "out", "--config", "butterfly.toml", "-o", "ev.json"]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = bf(&p, &["report", "ev.json", "-o", "report.html"]);
    assert_eq!(code, 0, "{out}");
    let kept = (tree(&p.join("out")), std::fs::read(p.join("ev.json")).unwrap(), std::fs::read(p.join("report.html")).unwrap());
    // both tests now end by exec before writing their profiles
    edit(&p, "driver.c", "#include <string.h>", "#include <string.h>\n#include <unistd.h>");
    edit(&p, "driver.c", "int main(int argc, char **argv) {", "int main(int argc, char **argv) {\n    if (argc == 2) { int r = strcmp(argv[1], \"nominal\") == 0 || strcmp(argv[1], \"fault\") == 0 ? 0 : 1; if (r == 0) execlp(\"true\", \"true\", (char *)0); }");
    git(&p, &["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false", "commit", "-qam", "exec"]);
    sh(&p, "cmake", &["--build", "build"]);
    let (code, out) = collect(&p, &llvm, "out2");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("no test wrote a profile"), "{out}");
    assert!(!p.join("out2").exists(), "nothing published");
    assert_eq!((tree(&p.join("out")), std::fs::read(p.join("ev.json")).unwrap(), std::fs::read(p.join("report.html")).unwrap()), kept, "as they were");
}

/// E1, legacy: a collection without the execution identity this version
/// binds (no inventory, no CTest arguments) is refused by ingest, exit 3,
/// and the evidence written before is unchanged byte for byte.
#[test]
fn e1_a_collection_from_before_this_version_is_refused_and_writes_nothing() {
    let Some((p, llvm)) = project("legacy", |_| {}) else { return };
    let (code, out) = collect(&p, &llvm, "out");
    assert_eq!(code, 0, "{out}");
    let (code, out) = bf(&p, &["ingest", "build", "--run", "out", "--config", "butterfly.toml", "-o", "ev.json"]);
    assert_eq!(code, 0, "{out}");
    let before = std::fs::read(p.join("ev.json")).unwrap();
    let path = p.join("out/run-record.json");
    let mut record = json(&path);
    record.as_object_mut().unwrap().remove("inventory");
    for x in record["executions"].as_array_mut().unwrap() {
        let x = x.as_object_mut().unwrap();
        for k in ["ctest", "message", "empty_profiles", "incomplete"] {
            x.remove(k);
        }
    }
    // closed as a collection of that version closed it: the digest of the
    // record without the digest
    record.as_object_mut().unwrap().remove("closure_sha256");
    let closure = format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(serde_json::to_vec(&record).unwrap()));
    record["closure_sha256"] = closure.into();
    std::fs::write(&path, serde_json::to_vec_pretty(&record).unwrap()).unwrap();
    let (code, out) = bf(&p, &["ingest", "build", "--run", "out", "--config", "butterfly.toml", "-o", "ev.json"]);
    assert_eq!(code, 3, "{out}");
    assert!(out.contains("collected by an earlier version of Butterfly") && out.contains("collect again"), "{out}");
    assert_eq!(std::fs::read(p.join("ev.json")).unwrap(), before, "unchanged");
}

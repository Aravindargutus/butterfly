// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Monarch test verdicts beside the coverage, end to end (#16): ingest a
//! results file, find it in the evidence and its provenance, see it per
//! requirement in the report, and refuse a broken file or tampered evidence.
//!
//! Runs only when examples/c-per-test has been built; skipped otherwise.

#[path = "../../testsupport/fixtures/receipt.rs"]
mod receipt;

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_butterfly");

fn root() -> Option<PathBuf> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/c-per-test");
    if !root.join("build/coverage.json").exists() {
        butterfly_testsupport::fixture_missing("run examples/c-per-test/build.sh first");
        return None;
    }
    Some(root)
}

fn test(id: &str, reqs: &[&str], status: &str) -> Value {
    json!({
        "record": "test", "id": id, "file": "tests/lim.rs", "line": 1, "requirements": reqs,
        "test_type": "normal", "method": "low_level", "coupling": [], "test_cases": ["TC-LIM"], "tags": [],
        "expect_crash": false, "timeout_ms": 60000, "status": status, "duration_ms": 2,
        "checks": [], "captures": [], "stdout": {"text": "", "truncated": false}, "stderr": {"text": "", "truncated": false}
    })
}

/// A formal run: 001 passes, 002 passes once and fails once, 005 passes, and
/// LLR-EXTRA-9 is tested though no code here is tagged with it. 003, 004
/// (implemented nowhere), and 006 have no test.
fn results(dir: &Path) -> PathBuf {
    results_with(dir, &"b".repeat(64), "1aa22502ed607cf46f2c8007c374c3c1b6da43a5", false)
}

/// As `results`, with Monarch's executable digest and commit given, and the
/// failing test explained by a disposition when `explained`.
fn results_with(dir: &Path, executable_sha256: &str, commit: &str, explained: bool) -> PathBuf {
    let mut nan = test("lim::clamp_nan", &["LLR-LIM-002"], "fail");
    if explained {
        nan["disposition"] = json!({"explanation": "known defect PR-12", "reviewer": "QA", "date": "2026-11-27"});
    }
    let tests =
        [test("lim::clamp_low", &["LLR-LIM-001"], "pass"), test("lim::clamp_high", &["LLR-LIM-002"], "pass"), nan, test("lim::rate", &["LLR-LIM-005", "LLR-EXTRA-9"], "pass")];
    let mut lines = vec![json!({
        "record": "header", "schema": "monarch-result/1", "monarch_version": "0.1.0",
        "rustc_version": "rustc 1.97.1 (8bab26f4f 2026-07-14)", "target": "aarch64-unknown-none-softfloat", "host_os": "macos",
        "mode": "formal", "config_id": "LIM-CFG-7", "environment": "QEMU virt cortex-a53",
        "started_utc": "2026-11-27T10:00:00Z", "registered_tests": 4,
        "executable": {"path": "/work/lim_image", "sha256": executable_sha256},
        "execution": {"kind": "target", "runner": "qemu-system-aarch64 -kernel {image}", "target": "aarch64-unknown-none-softfloat",
            "host_executable": {"path": "/work/monarch", "sha256": "e".repeat(64)}},
        "inputs": [
            {"role": "requirements", "path": "/work/requirements.txt", "bytes": 60, "sha256": "c".repeat(64)},
            {"role": "test_cases", "path": "/work/test_cases.txt", "bytes": 7, "sha256": "d".repeat(64)}
        ],
        "operator": {"name": "engineer", "source": "option"},
        "revision": {"available": true, "commit": commit, "modified": false}
    })];
    lines.extend(tests.iter().cloned());
    // The listings the declared requirements and test-cases files promise.
    let counts = |pass: u64, fail: u64| json!({"pass": pass, "fail": fail, "panic": 0, "timeout": 0, "crash": 0});
    for (req, tests, c) in [
        ("LLR-EXTRA-9", json!(["lim::rate"]), counts(1, 0)),
        ("LLR-LIM-001", json!(["lim::clamp_low"]), counts(1, 0)),
        ("LLR-LIM-002", json!(["lim::clamp_high", "lim::clamp_nan"]), counts(1, 1)),
        ("LLR-LIM-005", json!(["lim::rate"]), counts(1, 0)),
    ] {
        lines.push(json!({"record": "coverage", "requirement": req, "tests": tests, "counts": c}));
    }
    lines.push(json!({"record": "test_case", "test_case": "TC-LIM", "tests": ["lim::clamp_low", "lim::clamp_high", "lim::clamp_nan", "lim::rate"], "counts": counts(3, 1)}));
    lines.push(json!({
        "record": "summary", "executed": 4, "counts": {"pass": 3, "fail": 1, "panic": 0, "timeout": 0, "crash": 0},
        "not_executed": [], "complete": true, "unexplained": if explained { 0 } else { 1 }, "unused_dispositions": [], "verdict": "fail",
        "finished_utc": "2026-11-27T10:00:01Z"
    }));
    let p = dir.join("monarch.jsonl");
    std::fs::write(&p, lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
    p
}

fn ingest(root: &Path, dir: &Path, results: &Path) -> (Output, PathBuf) {
    let ev = dir.join("evidence.json");
    let o = Command::new(BIN)
        .args(["ingest", root.join("build").to_str().unwrap(), "--source-root", root.to_str().unwrap()])
        .args(["--requirements", root.join("requirements.txt").to_str().unwrap()])
        .arg("--build-record")
        .arg(receipt::cli(root, &root.join("build"), dir, false))
        .arg("--build-info")
        .arg(dir.join("fixture-info.txt"))
        .args(["--monarch-results", results.to_str().unwrap(), "-o", ev.to_str().unwrap()])
        .output()
        .expect("ingest");
    (o, ev)
}

fn report(dir: &Path, ev: &Path) -> Output {
    Command::new(BIN).args(["report", ev.to_str().unwrap(), "-o", dir.join("report.html").to_str().unwrap()]).output().expect("report")
}

#[test]
fn verdicts_are_recorded_and_shown_per_requirement() {
    let Some(root) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-e2e");
    let results = results(&dir);
    let (o, ev) = ingest(&root, &dir, &results);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));

    let v: Value = serde_json::from_slice(&std::fs::read(&ev).unwrap()).unwrap();
    let tr = &v["testResults"];
    assert_eq!(tr["schema"], "monarch-result/1");
    assert_eq!(tr["mode"], "formal");
    assert_eq!(tr["verdict"], "fail");
    assert_eq!(tr["tests"].as_array().unwrap().len(), 4);
    assert_eq!(tr["tests"][2]["status"], "fail");
    // Provenance names the file by the digest the verdicts are attributed to.
    let input = v["provenance"]["inputs"].as_array().unwrap().iter().find(|i| i["role"] == "monarch-results").expect("recorded in provenance");
    assert_eq!(input["sha256"], tr["sha256"]);

    let o = report(&dir, &ev);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let html = std::fs::read_to_string(dir.join("report.html")).unwrap();
    let section = html.split("Requirements-based test results (Monarch)").nth(1).expect("the section is there");
    assert!(section.contains("Verdicts below are Monarch's"), "attributed to Monarch");
    assert!(section.contains("<b class=bad>fail</b>: 4 executed of 4 registered, 3 pass, 1 fail"));
    // Monarch's execution context, environment and configuration are shown.
    assert!(section.contains("on a target, through the runner <code>qemu-system-aarch64 -kernel {image}</code>"), "execution");
    assert!(section.contains("QEMU virt cortex-a53") && section.contains("LIM-CFG-7"), "environment and configuration");
    assert!(section.contains("requirements <code>/work/requirements.txt</code>"), "inputs");
    assert!(section.contains("<code>lim::clamp_nan</code> <span class=bad>fail</span>"));
    for (label, reqs) in [
        ("with no passing Monarch test:", &["LLR-LIM-003", "LLR-LIM-004", "LLR-LIM-006"][..]),
        ("cited by a test that did not pass:", &["LLR-LIM-002"][..]),
        ("no code here is tagged with:", &["LLR-EXTRA-9"][..]),
    ] {
        let line = section.split(label).nth(1).and_then(|s| s.split("</p>").next()).unwrap_or_else(|| panic!("no list {label}"));
        for r in reqs {
            assert!(line.contains(&format!("<code>{r}</code>")), "{label} {r}: {line}");
        }
        assert_eq!(line.matches("<code>").count(), reqs.len(), "{label} {line}");
    }
}

#[test]
fn a_broken_results_file_stops_the_ingest() {
    let Some(root) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-broken");
    let results = results(&dir);
    // The run did not complete: no summary, so no verdict.
    let text = std::fs::read_to_string(&results).unwrap();
    let kept: Vec<&str> = text.lines().filter(|l| !l.contains("\"summary\"")).collect();
    std::fs::write(&results, kept.join("\n") + "\n").unwrap();
    let (o, ev) = ingest(&root, &dir, &results);
    assert!(!o.status.success());
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("monarch.jsonl") && err.contains("the Monarch run did not complete"), "{err}");
    assert!(!ev.exists(), "no evidence written from a partial read");
}

#[test]
fn tampered_verdicts_are_refused_on_load() {
    let Some(root) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-tamper");
    let results = results(&dir);
    let (o, ev) = ingest(&root, &dir, &results);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let mut v: Value = serde_json::from_slice(&std::fs::read(&ev).unwrap()).unwrap();
    v["testResults"]["tests"][2]["status"] = json!("pass");
    std::fs::write(&ev, serde_json::to_vec(&v).unwrap()).unwrap();
    let o = report(&dir, &ev);
    assert!(!o.status.success(), "a verdict that no longer matches its tests must not be reported");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("testResults") && err.contains("verdict"), "{err}");
}

/// The section's digest must be the one provenance recorded for the file
/// (review of #16). A consistency check: it stops the two disagreeing about
/// which file the verdicts came from, not an edit of both.
#[test]
fn a_results_digest_that_disagrees_with_provenance_is_refused() {
    let Some(root) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-digest");
    let results = results(&dir);
    let (o, ev) = ingest(&root, &dir, &results);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let mut v: Value = serde_json::from_slice(&std::fs::read(&ev).unwrap()).unwrap();
    v["testResults"]["sha256"] = json!("f".repeat(64));
    std::fs::write(&ev, serde_json::to_vec(&v).unwrap()).unwrap();
    let o = report(&dir, &ev);
    assert!(!o.status.success(), "a digest that disagrees with provenance must not be reported");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("disagree with provenance's monarch-results input"), "{err}");
}

// --- phase 2: binding to the analysed build, and the gates (#17) -------------

fn check(ev: &Path, args: &[&str]) -> Output {
    Command::new(BIN).arg("check").arg(ev).args(args).output().expect("check")
}

/// The analysed object's digest and Butterfly's commit for examples/c-per-test,
/// from an ingest without Monarch results.
fn analysed(root: &Path, dir: &Path) -> (String, Option<String>, String) {
    let ev = dir.join("plain.json");
    let o = Command::new(BIN).args(["ingest", root.join("build").to_str().unwrap(), "--source-root", root.to_str().unwrap(), "-o", ev.to_str().unwrap()]).output().expect("ingest");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let v: Value = serde_json::from_slice(&std::fs::read(&ev).unwrap()).unwrap();
    let object = v["provenance"]["inputs"].as_array().unwrap().iter().find(|i| i["role"] == "object").expect("an object")["sha256"].as_str().unwrap().to_string();
    let rev = &v["provenance"]["sourceRevision"];
    (object, rev["id"]["revision"].as_str().map(str::to_string), rev["state"].to_string())
}

#[test]
fn results_bound_to_the_build_pass_the_gate() {
    let Some(root) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-bound");
    let (object, commit, state) = analysed(&root, &dir);
    let Some(commit) = commit else {
        butterfly_testsupport::fixture_missing("examples/c-per-test is not in a git working copy");
        return;
    };
    let (o, ev) = ingest(&root, &dir, &results_with(&dir, &object, &commit, false));
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let v: Value = serde_json::from_slice(&std::fs::read(&ev).unwrap()).unwrap();
    assert_eq!(v["testResults"]["binding"]["executable"]["state"], "matches");
    // C25-C27. The previous reader could bind a run with a product
    // receipt even though it had not checked the source owner or index.
    let mut old = v.clone();
    assert!(old["provenance"].as_object_mut().unwrap().remove("sourceAudit").is_some());
    let legacy = dir.join("legacy.json");
    std::fs::write(&legacy, serde_json::to_vec(&old).unwrap()).unwrap();
    let refused = check(&legacy, &["--require-test-results"]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("Re-ingest"));
    if state.contains("clean") {
        assert_eq!(v["testResults"]["binding"]["revision"]["state"], "matches", "{state}");
        assert!(!v["provenance"]["caveats"].to_string().contains("not bound to this build"));
        let o = check(&ev, &["--require-test-results"]);
        assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
        let o = report(&dir, &ev);
        assert!(o.status.success());
        let html = std::fs::read_to_string(dir.join("report.html")).unwrap();
        assert!(html.contains("executable <span class=ok>matches</span><br>source revision <span class=ok>matches</span>"));
        assert!(!html.contains("not shown to belong to this build"));
    }
}

/// Clean Rust toolchain attribution and binding a particular binary
/// are separate decisions. The mixed nightly demo is diagnostic only.
#[test]
fn clean_rust_checkout_without_a_build_record_stays_diagnostic() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/rust");
    if !root.join("build/coverage.json").exists() {
        butterfly_testsupport::fixture_missing("run examples/rust/build.sh first");
        return;
    }
    if Path::new("/rustc").symlink_metadata().is_ok() {
        butterfly_testsupport::fixture_missing("a machine without /rustc");
        return;
    }
    // without it, the project's own unit names the standard library's code
    // it inlines under /rustc/<commit>/, which no toolchain unit vouches for
    let sysroot = Command::new("rustc").args(["--print", "sysroot"]).output().ok().map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()));
    if !sysroot.is_some_and(|s| s.join("lib/rustlib/src/rust/library").is_dir()) {
        butterfly_testsupport::fixture_missing("the rust-src component of the toolchain examples/rust was built with (rust-toolchain.toml lists it)");
        return;
    }
    let dir = butterfly_testsupport::scratch_dir("monarch-bound-rust");
    let (object, commit, state) = analysed(&root, &dir);
    let Some(commit) = commit else {
        butterfly_testsupport::fixture_missing("examples/rust is not in a git working copy");
        return;
    };
    assert!(!state.contains("unknown"), "a std-linked Rust build's own record: {state}");
    let ev = dir.join("evidence.json");
    let o = Command::new(BIN)
        .args(["ingest", root.join("build").to_str().unwrap(), "--source-root", root.to_str().unwrap()])
        .args(["--monarch-results", results_with(&dir, &object, &commit, false).to_str().unwrap(), "-o", ev.to_str().unwrap()])
        .output()
        .expect("ingest");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let v: Value = serde_json::from_slice(&std::fs::read(&ev).unwrap()).unwrap();
    assert_eq!(v["testResults"]["binding"]["executable"]["state"], "matches");
    assert!(state.contains("clean"), "{state}");
    assert_eq!(v["testResults"]["binding"]["revision"]["state"], "unknown");
    assert!(v["provenance"]["caveats"].to_string().contains("--build-record"));
    let gate = check(&ev, &["--require-test-results"]);
    assert_eq!(gate.status.code(), Some(3), "{}", String::from_utf8_lossy(&gate.stderr));
}

#[test]
fn results_from_another_build_fail_the_gate() {
    let Some(root) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-unbound");
    let (o, ev) = ingest(&root, &dir, &results(&dir));
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let v: Value = serde_json::from_slice(&std::fs::read(&ev).unwrap()).unwrap();
    assert_eq!(v["testResults"]["binding"]["executable"]["state"], "differs");
    assert_eq!(v["testResults"]["binding"]["executable"]["monarch"], "b".repeat(64));
    let caveats = v["provenance"]["caveats"].to_string();
    assert!(caveats.contains("not bound to this build: the executable differs"), "a provenance caveat: {caveats}");
    let o = check(&ev, &["--require-test-results"]);
    assert_eq!(o.status.code(), Some(3));
    let out = String::from_utf8_lossy(&o.stderr);
    assert!(out.contains("not bound to this build: the executable differs"), "{out}");
    let o = report(&dir, &ev);
    assert!(o.status.success());
    let html = std::fs::read_to_string(dir.join("report.html")).unwrap();
    assert!(html.contains("<b>not shown to belong to this build</b>") && html.contains("executable <b class=bad>differs</b>"));
}

#[test]
fn requirement_gates_at_and_around_their_thresholds() {
    let Some(root) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-gates");
    // The gates count only results bound to the build, so these are.
    let (object, commit, state) = analysed(&root, &dir);
    let (Some(commit), true) = (commit, state.contains("clean")) else {
        butterfly_testsupport::fixture_missing("examples/c-per-test is not a clean git working copy");
        return;
    };
    let (o, ev) = ingest(&root, &dir, &results_with(&dir, &object, &commit, false));
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    // 003, 004 and 006 have no passing test; 002 has a failing one.
    for (args, code) in [
        (&["--max-requirements-without-passing-test", "2"][..], 3),
        (&["--max-requirements-without-passing-test", "3"][..], 0),
        (&["--max-failed-requirements", "0"][..], 3),
        (&["--max-failed-requirements", "1"][..], 0),
    ] {
        let o = check(&ev, args);
        assert_eq!(o.status.code(), Some(code), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
    }
    let o = check(&ev, &["--max-requirements-without-passing-test", "2"]);
    let out = String::from_utf8_lossy(&o.stderr);
    assert!(out.contains("LLR-LIM-003, LLR-LIM-004, LLR-LIM-006"), "{out}");
    // A disposition explains the failure: it no longer counts.
    let dir2 = butterfly_testsupport::scratch_dir("monarch-gates-explained");
    let (o, ev2) = ingest(&root, &dir2, &results_with(&dir2, &object, &commit, true));
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let o = check(&ev2, &["--max-failed-requirements", "0"]);
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
}

#[test]
fn a_monarch_gate_without_results_is_a_breach() {
    let Some(root) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-none");
    analysed(&root, &dir);
    let o = check(&dir.join("plain.json"), &["--max-failed-requirements", "5"]);
    assert_eq!(o.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&o.stderr).contains("carries no Monarch results"));
}

#[test]
fn a_tampered_binding_is_refused_on_load() {
    let Some(root) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-binding-tamper");
    let (o, ev) = ingest(&root, &dir, &results(&dir));
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let mut v: Value = serde_json::from_slice(&std::fs::read(&ev).unwrap()).unwrap();
    v["testResults"]["binding"]["executable"] = json!({"state": "matches"});
    std::fs::write(&ev, serde_json::to_vec(&v).unwrap()).unwrap();
    let o = check(&ev, &["--require-test-results"]);
    assert!(!o.status.success() && o.status.code() != Some(3), "refused on load, not judged");
    assert!(String::from_utf8_lossy(&o.stderr).contains("testResults.binding"), "{}", String::from_utf8_lossy(&o.stderr));
}

/// The reviewer's finding: the threshold gates passed on results from
/// another build. Each now requires the binding first and counts nothing
/// without it.
#[test]
fn threshold_gates_do_not_count_another_builds_results() {
    let Some(root) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-gates-unbound");
    let (o, ev) = ingest(&root, &dir, &results(&dir));
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    for args in [&["--max-requirements-without-passing-test", "0"][..], &["--max-failed-requirements", "0"][..]] {
        let o = check(&ev, args);
        assert_eq!(o.status.code(), Some(3), "{args:?}");
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(err.contains("not bound to this build: the executable differs"), "{err}");
        assert!(!err.contains("requirement(s)"), "nothing counted: {err}");
    }
}

/// A disposition emptied after ingest is refused on load, not credited.
#[test]
fn a_blank_disposition_is_refused_on_load() {
    let Some(root) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-disposition-tamper");
    let (o, ev) = ingest(&root, &dir, &results_with(&dir, &"b".repeat(64), "1aa22502ed607cf46f2c8007c374c3c1b6da43a5", true));
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let mut v: Value = serde_json::from_slice(&std::fs::read(&ev).unwrap()).unwrap();
    let t = v["testResults"]["tests"].as_array_mut().unwrap().iter_mut().find(|t| t.get("disposition").is_some()).unwrap();
    t["disposition"]["explanation"] = json!("");
    std::fs::write(&ev, serde_json::to_vec(&v).unwrap()).unwrap();
    let o = check(&ev, &["--max-failed-requirements", "0"]);
    assert!(!o.status.success() && o.status.code() != Some(3), "refused on load, not judged");
    assert!(String::from_utf8_lossy(&o.stderr).contains("disposition: its explanation is blank"), "{}", String::from_utf8_lossy(&o.stderr));
}

/// Evidence written by #16 kept a disposition as a string. It loads in
/// this version, is shown as not credited, and the failure counts (#17
/// review).
#[test]
fn a_phase_one_disposition_loads_and_is_not_credited() {
    let Some(root) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-disposition-legacy");
    let (object, commit, state) = analysed(&root, &dir);
    let (Some(commit), true) = (commit, state.contains("clean")) else {
        butterfly_testsupport::fixture_missing("examples/c-per-test is not a clean git working copy");
        return;
    };
    let (o, ev) = ingest(&root, &dir, &results_with(&dir, &object, &commit, true));
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let o = check(&ev, &["--max-failed-requirements", "0"]);
    assert_eq!(o.status.code(), Some(0), "credited as ingested: {}", String::from_utf8_lossy(&o.stderr));
    let mut v: Value = serde_json::from_slice(&std::fs::read(&ev).unwrap()).unwrap();
    let t = v["testResults"]["tests"].as_array_mut().unwrap().iter_mut().find(|t| t.get("disposition").is_some()).unwrap();
    t["disposition"] = json!("known defect PR-12");
    std::fs::write(&ev, serde_json::to_vec(&v).unwrap()).unwrap();
    let o = check(&ev, &["--max-failed-requirements", "0"]);
    assert_eq!(o.status.code(), Some(3), "loads, and the failure counts: {}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stderr).contains("no disposition explains"));
    let o = report(&dir, &ev);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let html = std::fs::read_to_string(dir.join("report.html")).unwrap();
    assert!(html.contains("reviewer and date not kept: re-ingest to credit it"));
}

/// F36/F37. The same digest and current test revision are insufficient.
/// Require the independent snapshot at ingest and again on evidence load.
#[test]
fn cached_executable_cannot_borrow_the_revision_of_a_new_run() {
    let Some(root) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("receipt-replay");
    let (object, Some(commit), state) = analysed(&root, &dir) else { return };
    assert!(state.contains("clean"), "{state}");
    let results = results_with(&dir, &object, &commit, false);
    let proof = receipt::cli(&root, &root.join("build"), &dir, false);
    let info = dir.join("fixture-info.txt");
    let ev = dir.join("result.json");
    let invoke = |with_record: bool| {
        let mut cmd = Command::new(BIN);
        cmd.arg("ingest").arg(root.join("build")).arg("--source-root").arg(&root).arg("--monarch-results").arg(&results).arg("--build-info").arg(&info).arg("-o").arg(&ev);
        if with_record {
            cmd.arg("--build-record").arg(&proof);
        }
        cmd.output().unwrap()
    };
    let o = invoke(false);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(check(&ev, &["--require-test-results"]).status.code(), Some(3));
    let o = invoke(true);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(check(&ev, &["--require-test-results"]).status.code(), Some(0));
    let good = std::fs::read(&ev).unwrap();
    let original: Value = serde_json::from_slice(&std::fs::read(&proof).unwrap()).unwrap();
    for (key, value) in [
        ("revision", json!("1".repeat(commit.len()))),
        ("objects", json!([])),
        ("dwarf", json!(["2".repeat(64)])),
        ("build_info", json!("3".repeat(64))),
        ("coverage", json!("4".repeat(64))),
        ("compiler", json!("gcc")),
        ("system", json!("bazel")),
        ("policy", json!("reuse")),
    ] {
        let mut stale = original.clone();
        stale[key] = value;
        std::fs::write(&proof, serde_json::to_vec(&stale).unwrap()).unwrap();
        assert!(!invoke(true).status.success(), "{key}");
        assert!(std::fs::read(&ev).unwrap() == good, "replaced previous evidence for {key}");
    }
    let mut saved: Value = serde_json::from_slice(&good).unwrap();
    saved["provenance"]["buildRecord"]["revision"] = json!("2".repeat(commit.len()));
    std::fs::write(&ev, serde_json::to_vec(&saved).unwrap()).unwrap();
    assert!(!check(&ev, &["--require-test-results"]).status.success());
    saved["provenance"].as_object_mut().unwrap().remove("buildRecord");
    saved["provenance"]["inputs"].as_array_mut().unwrap().retain(|i| i["role"] != "build-record");
    std::fs::write(&ev, serde_json::to_vec(&saved).unwrap()).unwrap();
    assert!(!check(&ev, &["--require-test-results"]).status.success());
}

// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Reading a Monarch results file, `monarch-result/1` (#16).
//!
//! `fixtures/monarch/development.jsonl` is a real Monarch run (paths and the
//! operator's name replaced): eleven tests citing F-1, eight passing, one
//! failing, two panicking. The other cases build records in the same shape.

use butterfly_ingest::monarch::parse;
use butterfly_model::monarch::TestStatus;
use serde_json::{json, Value};

const DIGEST: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const REAL: &[u8] = include_bytes!("fixtures/monarch/development.jsonl");

/// A formal run's header with `registered` tests, naming everything a formal
/// run must: configuration, environment, a clean revision, and the
/// requirements and test-case files.
fn header(registered: usize) -> Value {
    json!({
        "record": "header", "schema": "monarch-result/1", "monarch_version": "0.1.0",
        "rustc_version": "rustc 1.97.1 (8bab26f4f 2026-07-14)", "target": "aarch64-unknown-none-softfloat",
        "host_os": "macos", "mode": "formal", "config_id": "CFG-1", "environment": "QEMU virt",
        "started_utc": "2026-11-27T10:00:00Z", "registered_tests": registered,
        "executable": {"path": "/work/image", "sha256": "a".repeat(64)},
        "inputs": [
            {"role": "requirements", "path": "/work/requirements.txt", "bytes": 12, "sha256": "c".repeat(64)},
            {"role": "test_cases", "path": "/work/test_cases.txt", "bytes": 5, "sha256": "d".repeat(64)}
        ],
        "operator": {"name": "engineer", "source": "option"},
        "revision": {"available": true, "commit": "1aa22502ed607cf46f2c8007c374c3c1b6da43a5", "modified": false},
        "execution": {"kind": "host"}
    })
}

fn test(id: &str, reqs: &[&str], status: &str) -> Value {
    json!({
        "record": "test", "id": id, "file": "src/lib.rs", "line": 10, "requirements": reqs,
        "test_type": "normal", "method": "low_level", "coupling": [], "test_cases": ["TC-1"], "tags": [],
        "expect_crash": false, "timeout_ms": 60000, "status": status, "duration_ms": 3,
        "checks": [], "captures": [], "stdout": {"text": "", "truncated": false}, "stderr": {"text": "", "truncated": false}
    })
}

fn summary(tests: &[Value]) -> Value {
    let n = |s: &str| tests.iter().filter(|t| t["status"] == s).count();
    let unexplained = tests.iter().filter(|t| t["status"] != "pass" && t.get("disposition").is_none()).count();
    let verdict = if !tests.is_empty() && n("pass") == tests.len() { "pass" } else { "fail" };
    json!({
        "record": "summary", "executed": tests.len(),
        "counts": {"pass": n("pass"), "fail": n("fail"), "panic": n("panic"), "timeout": n("timeout"), "crash": n("crash")},
        "not_executed": [], "complete": true, "unexplained": unexplained, "unused_dispositions": [],
        "verdict": verdict, "finished_utc": "2026-11-27T10:00:05Z"
    })
}

fn lines(records: &[Value]) -> Vec<u8> {
    records.iter().map(|r| format!("{r}\n")).collect::<String>().into_bytes()
}

/// A complete run of `tests`: header, tests, the coverage and test_case
/// listings the header's inputs promise, summary.
fn assemble(tests: &[Value]) -> Vec<Value> {
    let mut r = vec![header(tests.len())];
    r.extend(tests.iter().cloned());
    for (kind, key_field, field) in [("coverage", "requirement", "requirements"), ("test_case", "test_case", "test_cases")] {
        // each identifier's citing tests, in one pass over the tests
        let mut by_key: std::collections::BTreeMap<&str, (Vec<&str>, [u64; 5])> = Default::default();
        for t in tests {
            for key in t[field].as_array().unwrap().iter().filter_map(Value::as_str).filter(|k| !k.trim().is_empty()) {
                let (e, id) = (by_key.entry(key).or_default(), t["id"].as_str().unwrap());
                if e.0.contains(&id) {
                    continue; // a repeated identity, which the parser refuses on its own
                }
                e.0.push(id);
                e.1[["pass", "fail", "panic", "timeout", "crash"].iter().position(|s| t["status"] == *s).unwrap()] += 1;
            }
        }
        for (key, (ids, n)) in by_key {
            r.push(json!({"record": kind, key_field: key, "tests": ids,
                "counts": {"pass": n[0], "fail": n[1], "panic": n[2], "timeout": n[3], "crash": n[4]}}));
        }
    }
    r.push(summary(tests));
    r
}

fn counts(pass: u64, fail: u64) -> Value {
    json!({"pass": pass, "fail": fail, "panic": 0, "timeout": 0, "crash": 0})
}

/// A valid three-test formal run: REQ-1 by two passing tests, REQ-2 by a
/// passing and a failing one, with its coverage and test_case listings.
fn run() -> Vec<Value> {
    let tests = vec![test("t::a", &["REQ-1"], "pass"), test("t::b", &["REQ-1", "REQ-2"], "pass"), test("t::c", &["REQ-2"], "fail")];
    let mut r = vec![header(tests.len())];
    r.extend(tests.iter().cloned());
    r.push(json!({"record": "coverage", "requirement": "REQ-1", "tests": ["t::a", "t::b"], "counts": counts(2, 0)}));
    r.push(json!({"record": "coverage", "requirement": "REQ-2", "tests": ["t::b", "t::c"], "counts": counts(1, 1)}));
    r.push(json!({"record": "test_case", "test_case": "TC-1", "tests": ["t::a", "t::b", "t::c"], "counts": counts(2, 1)}));
    r.push(summary(&tests));
    r
}

fn refused(records: &[Value], why: &str) {
    match parse(&lines(records), "r.jsonl", DIGEST) {
        Ok(_) => panic!("accepted a file that should be refused ({why})"),
        Err(e) => assert!(e.contains(why) && e.contains("r.jsonl"), "{e}"),
    }
}

// --- normal ------------------------------------------------------------------

#[test]
fn n01_real_monarch_run() {
    let r = parse(REAL, "development.jsonl", DIGEST).unwrap();
    assert_eq!(r.mode, "development");
    assert_eq!(r.tests.len(), 11);
    assert_eq!(r.counts(), [8, 1, 2, 0, 0]);
    assert_eq!(r.verdict, "fail");
    assert_eq!(r.unexplained, 3);
    assert!(!r.complete, "a filtered run executes only some registered tests");
    assert_eq!(r.revision.as_deref(), Some("f18d6f001718ef3e4162bb138b928a3be2d411f9"));
    assert_eq!(r.revision_modified, Some(false));
    assert!(r.tests.iter().all(|t| t.requirements == ["F-1"]));
    let failed = r.tests.iter().find(|t| t.status == TestStatus::Fail).unwrap();
    assert_eq!(failed.id, "fixture::status::row4_failed_check");
    assert!(r.check().is_ok());
}

#[test]
fn n02_formal_run_with_two_requirements() {
    let r = parse(&lines(&run()), "r.jsonl", DIGEST).unwrap();
    assert_eq!(r.mode, "formal");
    assert_eq!(r.executable_sha256, "a".repeat(64));
    assert_eq!(r.target, "aarch64-unknown-none-softfloat");
    assert_eq!(r.tests.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["t::a", "t::b", "t::c"], "execution order kept");
    assert_eq!(r.tests[1].requirements, ["REQ-1", "REQ-2"]);
    assert_eq!(r.tests[0].test_cases, ["TC-1"]);
    assert_eq!(r.path, "r.jsonl");
    assert_eq!(r.sha256, DIGEST);
}

#[test]
fn n03_all_passing_run_has_a_pass_verdict() {
    let r = parse(&lines(&assemble(&[test("t::a", &["REQ-1"], "pass")])), "r.jsonl", DIGEST).unwrap();
    assert_eq!(r.verdict, "pass");
    assert_eq!(r.unexplained, 0);
}

#[test]
fn n04_disposition_and_message_kept() {
    let mut t = test("t::c", &["REQ-2"], "fail");
    t["message"] = json!("expected 3, got 4");
    t["disposition"] = json!({"explanation": "known defect PR-7", "reviewer": "QA", "date": "2026-11-27"});
    let r = parse(&lines(&assemble(&[t])), "r.jsonl", DIGEST).unwrap();
    assert_eq!(r.tests[0].message.as_deref(), Some("expected 3, got 4"));
    let d = r.tests[0].disposition.as_ref().unwrap();
    assert_eq!((d.explanation.as_str(), d.reviewer.as_str(), d.date.as_str()), ("known defect PR-7", "QA", "2026-11-27"));
    assert_eq!(r.unexplained, 0, "explained by its disposition");
}

#[test]
fn n05_revision_not_available() {
    // Only a development run may lack a revision.
    let mut records = run();
    records[0]["revision"] = json!({"available": false});
    records[0]["mode"] = json!("development");
    let r = parse(&lines(&records), "r.jsonl", DIGEST).unwrap();
    assert_eq!((r.revision, r.revision_modified), (None, None));
}

// --- abnormal ----------------------------------------------------------------

#[test]
fn a01_other_schema() {
    let mut r = run();
    r[0]["schema"] = json!("monarch-result/2");
    refused(&r, "Butterfly reads \"monarch-result/1\" only");
}

#[test]
fn a02_header_not_first() {
    let mut r = run();
    r.swap(0, 1);
    refused(&r, "the first record is `test`, not the header");
}

#[test]
fn a03_no_summary_means_no_verdict() {
    let mut r = run();
    r.pop();
    refused(&r, "the Monarch run did not complete");
}

#[test]
fn a04_unknown_status() {
    let mut r = run();
    r[1]["status"] = json!("skipped");
    refused(&r, "unknown status \"skipped\"");
}

#[test]
fn a05_summary_counts_disagree() {
    let mut r = run();
    let last = r.len() - 1;
    r[last]["counts"]["pass"] = json!(3);
    refused(&r, "the summary counts 3 `pass` test(s), but the test records have 2");
    let mut r = run();
    r[last]["executed"] = json!(4);
    refused(&r, "the summary counts 4 executed test(s), but the file has 3 test record(s)");
}

#[test]
fn a06_verdict_disagrees_with_statuses() {
    let mut r = run();
    let last = r.len() - 1;
    r[last]["verdict"] = json!("pass");
    refused(&r, "verdict: \"pass\", but the test statuses give \"fail\"");
}

#[test]
fn a07_record_after_summary_or_second_header() {
    let mut r = run();
    r.push(test("t::late", &["REQ-1"], "pass"));
    refused(&r, "a `test` record after the summary");
    let mut r = run();
    r.insert(2, header(3));
    refused(&r, "a second header");
}

#[test]
fn a08_unknown_record_and_missing_field() {
    let mut r = run();
    r.insert(1, json!({"record": "note"}));
    refused(&r, "unknown record \"note\"");
    let mut r = run();
    r[2].as_object_mut().unwrap().remove("requirements");
    refused(&r, "no `requirements`");
}

#[test]
fn a09_duplicate_test_identity() {
    let r = assemble(&[test("t::a", &["REQ-1"], "pass"), test("t::a", &["REQ-2"], "pass")]);
    refused(&r, "identity \"t::a\" appears more than once");
}

#[test]
fn a10_unexplained_and_complete_disagree() {
    let mut r = run();
    let last = r.len() - 1;
    r[last]["unexplained"] = json!(0);
    refused(&r, "unexplained: 0, but 1 test(s)");
    let mut r = run();
    r[last]["not_executed"] = json!(["t::d"]);
    r[0]["registered_tests"] = json!(4);
    refused(&r, "complete: true, but 1 registered test(s) were not executed");
}

// --- robustness --------------------------------------------------------------

#[test]
fn r01_empty_file() {
    let e = parse(b"", "r.jsonl", DIGEST).unwrap_err();
    assert!(e.contains("empty; no header record"), "{e}");
}

#[test]
fn r02_not_utf8() {
    let e = parse(b"\xff\xfe{}\n", "r.jsonl", DIGEST).unwrap_err();
    assert!(e.contains("not UTF-8"), "{e}");
}

#[test]
fn r03_truncated_record() {
    let mut bytes = lines(&run());
    bytes.truncate(bytes.len() - 20);
    let e = parse(&bytes, "r.jsonl", DIGEST).unwrap_err();
    assert!(e.contains("not a JSON record") && e.contains(":8:"), "the summary, on line 8: {e}");
}

#[test]
fn r04_blank_line_inside() {
    let mut bytes = lines(&run()[..2]);
    bytes.extend_from_slice(b"\n");
    bytes.extend_from_slice(&lines(&run()[2..]));
    let e = parse(&bytes, "r.jsonl", DIGEST).unwrap_err();
    assert!(e.contains(":3: an empty line"), "{e}");
}

#[test]
fn r05_many_tests() {
    let tests: Vec<Value> = (0..20_000).map(|i| test(&format!("t::n{i:05}"), &[&format!("REQ-{}", i % 97)], "pass")).collect();
    let parsed = parse(&lines(&assemble(&tests)), "r.jsonl", DIGEST).unwrap();
    assert_eq!(parsed.tests.len(), 20_000);
    assert_eq!(parsed.verdict, "pass");
}

#[test]
fn r06_wrong_types() {
    let mut r = run();
    r[1]["duration_ms"] = json!(-1);
    refused(&r, "`duration_ms` is not a non-negative integer");
    let mut r = run();
    r[1]["requirements"] = json!("REQ-1");
    refused(&r, "`requirements` is not a list");
    let mut r = run();
    r[0]["executable"]["sha256"] = json!("not-a-digest");
    refused(&r, "executableSha256: \"not-a-digest\" is not a SHA-256 digest");
}

// --- review of #16: accounting, formal runs, trailers, execution context ----

/// Eleven tests executed of 93 registered, but nothing listed as not
/// executed and the run called complete: the run is not what it claims.
#[test]
fn a11_registered_tests_must_be_accounted_for() {
    let mut r = run();
    r[0]["registered_tests"] = json!(93);
    refused(&r, "registeredTests: 93, but 3 test(s) executed and 0 not executed account for 3");
}

#[test]
fn a12_not_executed_is_unique_and_disjoint() {
    let mut r = run();
    let last = r.len() - 1;
    r[0]["mode"] = json!("development");
    r[0]["registered_tests"] = json!(5);
    r[last]["not_executed"] = json!(["t::d", "t::d"]);
    r[last]["complete"] = json!(false);
    refused(&r, "notExecuted: identity \"t::d\" appears more than once");
    r[last]["not_executed"] = json!(["t::d", "t::a"]);
    refused(&r, "notExecuted: \"t::a\" is also an executed test");
    r[last]["not_executed"] = json!(["t::d", "  "]);
    refused(&r, "notExecuted: contains a blank identity");
}

#[test]
fn a13_formal_run_rules() {
    let mut r = run();
    r[0].as_object_mut().unwrap().remove("config_id");
    refused(&r, "a formal run names its configuration");
    let mut r = run();
    r[0]["environment"] = json!("  ");
    refused(&r, "a formal run names its environment");
    let mut r = run();
    r[0]["revision"]["modified"] = json!(true);
    refused(&r, "a formal run is made from a committed revision");
    let mut r = run();
    r[0]["inputs"] = json!([{"role": "requirements", "path": "/r", "bytes": 1, "sha256": "c".repeat(64)}]);
    refused(&r, "a formal run reads a test_cases file");
    let mut r = run();
    r[1]["test_cases"] = json!([]);
    let i = r.iter().position(|v| v["record"] == "test_case").unwrap();
    r[i]["tests"] = json!(["t::b", "t::c"]);
    r[i]["counts"] = counts(1, 1);
    refused(&r, "a formal run has a test case for every test, but t::a cites none");
    let mut r = run();
    let last = r.len() - 1;
    r[0]["registered_tests"] = json!(4);
    r[last]["not_executed"] = json!(["t::d"]);
    r[last]["complete"] = json!(false);
    refused(&r, "a formal run executes every registered test");
}

#[test]
fn a14_trailers_in_order_and_consistent() {
    // A bare coverage record before the tests (the reviewer's reproduction).
    let mut r = run();
    r.insert(1, json!({"record": "coverage"}));
    refused(&r, "a `test` record out of order");
    // A bare coverage record in its place.
    let mut r = run();
    let i = r.iter().position(|v| v["record"] == "coverage").unwrap();
    r[i] = json!({"record": "coverage"});
    refused(&r, "no `requirement`");
    // Listing tests that do not cite the requirement.
    let mut r = run();
    r[i]["tests"] = json!(["t::a"]);
    refused(&r, "the `coverage` record for \"REQ-1\" lists");
    // Counts that the listed tests do not have.
    let mut r = run();
    r[i]["counts"] = counts(1, 1);
    refused(&r, "counts statuses its tests do not have");
    // A coverage record after a test_case record.
    let mut r = run();
    let tc = r.iter().position(|v| v["record"] == "test_case").unwrap();
    let cov = r.remove(i);
    r.insert(tc, cov);
    refused(&r, "a `coverage` record out of order");
    // The same requirement listed twice.
    let mut r = run();
    let dup = r[i].clone();
    r.insert(i, dup);
    refused(&r, "a second `coverage` record for \"REQ-1\"");
    // A test listed twice (#19 review): a list, not a set.
    let mut r = run();
    let listed = r[i]["tests"].as_array().unwrap()[0].clone();
    r[i]["tests"].as_array_mut().unwrap().push(listed);
    refused(&r, "lists a test more than once");
}

/// A blank coupling is refused as it is read: couplings are not kept on the
/// results, so no later check would see it (#19 review).
#[test]
fn a15_a_blank_coupling_is_refused() {
    let mut r = run();
    let t = r.iter().position(|v| v["record"] == "test").unwrap();
    r[t]["coupling"] = json!(["  "]);
    refused(&r, "cites a blank coupling");
}

/// An explicit null is an absent optional field, here as elsewhere.
#[test]
fn n07_a_null_execution_is_absent() {
    let mut r = run();
    r[0]["execution"] = Value::Null;
    assert!(parse(&lines(&r), "r.jsonl", DIGEST).unwrap().execution.is_none());
    r[0]["execution"] = json!({"kind": "host", "host_executable": null});
    let e = parse(&lines(&r), "r.jsonl", DIGEST).unwrap().execution.unwrap();
    assert_eq!(e.host_executable_path, None);
    // coverage_profiles null on both sides is a run without profiles
    let mut r = run();
    let last = r.len() - 1;
    r[0]["coverage_profiles"] = Value::Null;
    r[last]["coverage_profiles"] = Value::Null;
    assert!(parse(&lines(&r), "r.jsonl", DIGEST).unwrap().coverage_profiles.is_none());
}

#[test]
fn n06_execution_context_and_inputs_kept() {
    let mut r = run();
    r[0]["execution"] = json!({"kind": "target", "runner": "qemu-system-aarch64 -kernel {image}", "target": "aarch64-unknown-none-softfloat",
        "host_executable": {"path": "/work/monarch", "sha256": "e".repeat(64)}});
    let p = parse(&lines(&r), "r.jsonl", DIGEST).unwrap();
    let e = p.execution.unwrap();
    assert_eq!(e.kind, "target");
    assert_eq!(e.runner.as_deref(), Some("qemu-system-aarch64 -kernel {image}"));
    assert_eq!(e.host_executable_sha256.as_deref(), Some("e".repeat(64).as_str()));
    assert_eq!(p.config_id.as_deref(), Some("CFG-1"));
    assert_eq!(p.environment.as_deref(), Some("QEMU virt"));
    assert_eq!(p.inputs.iter().map(|i| i.role.as_str()).collect::<Vec<_>>(), ["requirements", "test_cases"]);
    assert_eq!(p.registered_tests, 3);
    let mut r = run();
    r[0]["execution"] = json!({"kind": "target", "runner": "qemu"});
    refused(&r, "execution: a target run names its runner, target, and host executable");
}

// --- second review of #16 ----------------------------------------------------

/// A formal run with a blank commit and blank test cases (the reviewer's
/// reproduction), and the same blanks outside a formal run.
#[test]
fn a15_blank_identifiers() {
    let mut r = run();
    r[0]["revision"]["commit"] = json!("");
    refused(&r, "revision: \"\" is not a commit identifier");
    let mut r = run();
    r[0]["revision"]["commit"] = json!("not-a-commit");
    refused(&r, "is not a commit identifier");
    let mut r = run();
    for t in r.iter_mut().filter(|v| v["record"] == "test") {
        t["test_cases"] = json!([""]);
    }
    let i = r.iter().position(|v| v["record"] == "test_case").unwrap();
    r[i]["test_case"] = json!("");
    refused(&r, "a `test_case` record with a blank `test_case`");
    r.remove(i);
    refused(&r, "cites a blank test case");
    let mut r = run();
    r[0]["mode"] = json!("development");
    r[1]["requirements"] = json!(["REQ-1", " "]);
    refused(&r, "t::a cites a blank requirement");
}

// --- third review of #16 -----------------------------------------------------

/// A run that declares its requirements and test-case files has a listing
/// record for every identifier its tests cite. The reviewer's reproduction
/// drops both listings from a formal run.
#[test]
fn a18_declared_inputs_list_every_cited_identifier() {
    let r: Vec<Value> = run().into_iter().filter(|v| v["record"] != "coverage" && v["record"] != "test_case").collect();
    refused(&r, "no `coverage` record for \"REQ-1\", which t::a cites; a run given a requirements file lists every identifier in it (TOR-MON-086)");
    // One requirement's record gone, the other kept.
    let mut r = run();
    let i = r.iter().position(|v| v["requirement"] == "REQ-2").unwrap();
    r.remove(i);
    refused(&r, "no `coverage` record for \"REQ-2\", which t::b cites");
    let mut r = run();
    let i = r.iter().position(|v| v["record"] == "test_case").unwrap();
    r.remove(i);
    refused(&r, "no `test_case` record for \"TC-1\", which t::a cites; a run given a test_cases file lists every identifier in it (TOR-MON-123)");
    // A coupling cited with a couplings file declared, and its record missing.
    let mut r = run();
    r[1]["coupling"] = json!(["CPL-1"]);
    r[0]["inputs"].as_array_mut().unwrap().push(json!({"role": "couplings", "path": "/c", "bytes": 6, "sha256": "e".repeat(64)}));
    refused(&r, "no `coupling` record for \"CPL-1\", which t::a cites; a run given a couplings file lists every identifier in it (TOR-MON-132)");
    let last = r.len() - 1;
    r.insert(last, json!({"record": "coupling", "coupling": "CPL-1", "tests": ["t::a"], "counts": counts(1, 0)}));
    parse(&lines(&r), "r.jsonl", DIGEST).expect("with its coupling record the run is read");
    // Without the input, the citation promises no listing.
    let mut r = run();
    r[0]["mode"] = json!("development");
    r[0]["inputs"] = json!([]);
    r.retain(|v| v["record"] != "coverage" && v["record"] != "test_case");
    parse(&lines(&r), "r.jsonl", DIGEST).expect("a run given no requirements file lists none");
}

/// The header and the execution record name different targets.
#[test]
fn a16_targets_must_agree() {
    let mut r = run();
    r[0]["execution"] = json!({"kind": "target", "runner": "qemu", "target": "thumbv7em-none-eabihf",
        "host_executable": {"path": "/work/monarch", "sha256": "e".repeat(64)}});
    refused(&r, "execution: target \"thumbv7em-none-eabihf\" disagrees with the header's target \"aarch64-unknown-none-softfloat\"");
}

/// Many trailers over many tests: checked from one index, not by scanning
/// the tests for each trailer.
#[test]
fn r07_many_trailers() {
    let tests: Vec<Value> = (0..5_000)
        .map(|i| {
            let mut t = test(&format!("t::n{i:04}"), &[&format!("REQ-{i}")], "pass");
            t["test_cases"] = json!([format!("TC-{i}")]);
            t
        })
        .collect();
    let r = assemble(&tests);
    assert_eq!(r.iter().filter(|v| v["record"] == "coverage" || v["record"] == "test_case").count(), 10_000);
    let started = std::time::Instant::now();
    let parsed = parse(&lines(&r), "r.jsonl", DIGEST).unwrap();
    assert_eq!(parsed.tests.len(), 5_000);
    assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
}

// --- review of #17 -----------------------------------------------------------

/// A disposition earns credit only when it is complete as Monarch requires
/// (TOR-MON-150/151); the reviewer's reproduction was a blank explanation with
/// no reviewer or date.
#[test]
fn a17_incomplete_dispositions() {
    for (d, why) in [
        (json!({"explanation": ""}), "disposition: "),
        (json!({"explanation": "", "reviewer": "QA", "date": "2026-11-27"}), "its explanation is blank"),
        (json!({"explanation": "PR-7", "reviewer": " ", "date": "2026-11-27"}), "its reviewer is blank"),
        (json!({"explanation": "PR-7", "reviewer": "QA"}), "disposition: "),
        (json!({"explanation": "PR-7", "reviewer": "QA", "date": "2026-02-30"}), "is not a calendar date"),
        (json!({"explanation": "PR-7", "reviewer": "QA", "date": "27/11/2026"}), "is not a calendar date"),
        (json!({"explanation": "PR-7", "reviewer": "QA", "date": "2026-11-27", "problem_report": ""}), "its problemReport is blank"),
    ] {
        let mut t = test("t::a", &["REQ-1"], "fail");
        t["test_cases"] = json!(["TC-1"]);
        t["disposition"] = d;
        let mut r = assemble(&[t]);
        r[0]["mode"] = json!("development");
        refused(&r, why);
    }
    // A leap day is a calendar date.
    let mut t = test("t::a", &["REQ-1"], "fail");
    t["disposition"] = json!({"explanation": "PR-7", "reviewer": "QA", "date": "2028-02-29"});
    let mut r = assemble(&[t]);
    r[0]["mode"] = json!("development");
    parse(&lines(&r), "r.jsonl", DIGEST).unwrap();
}

// --- retries and trace versions (BF-MONARCH-005) -------------------------------

/// A run whose header states `retries: 0` and copied `versions`, with the
/// input entry Monarch records beside them (Monarch TOR-MON-311, 313).
fn stating(versions: Value) -> Vec<Value> {
    let mut r = run();
    r[0]["retries"] = json!(0);
    r[0]["trace_versions"] = versions;
    r[0]["inputs"].as_array_mut().unwrap().push(json!({"role": "trace_versions", "path": "/work/versions.json", "bytes": 120, "sha256": "e".repeat(64)}));
    r
}

fn versions() -> Value {
    json!({"schema": "butterfly-versions/1", "case_versions": {"TC-1": "a".repeat(64)}, "procedure_versions": {"TP-1": "b".repeat(64), "TP-2": "c".repeat(64)}})
}

#[test]
fn n08_retries_and_trace_versions_kept() {
    let r = parse(&lines(&stating(versions())), "r.jsonl", DIGEST).unwrap();
    assert_eq!(r.retries, Some(0));
    let v = r.trace_versions.as_ref().unwrap();
    assert_eq!(v.schema.as_deref(), Some("butterfly-versions/1"));
    assert_eq!(v.case_versions.iter().map(|(k, d)| (k.as_str(), d.as_str())).collect::<Vec<_>>(), [("TC-1", "a".repeat(64).as_str())]);
    assert_eq!(v.procedure_versions.keys().map(String::as_str).collect::<Vec<_>>(), ["TP-1", "TP-2"]);
    assert_eq!(r.inputs.iter().filter(|i| i.role == "trace_versions").map(|i| i.path.as_str()).collect::<Vec<_>>(), ["/work/versions.json"]);
    assert!(r.check().is_ok());
    // as the evidence keeps them
    let e = serde_json::to_value(&r).unwrap();
    assert_eq!(e["retries"], 0);
    assert_eq!(
        e["traceVersions"],
        json!({"schema": "butterfly-versions/1", "caseVersions": {"TC-1": "a".repeat(64)}, "procedureVersions": {"TP-1": "b".repeat(64), "TP-2": "c".repeat(64)}})
    );

    // no schema, and maps with nothing in them
    let r = parse(&lines(&stating(json!({"case_versions": {}, "procedure_versions": {}}))), "r.jsonl", DIGEST).unwrap();
    let v = r.trace_versions.unwrap();
    assert_eq!((v.schema, v.case_versions.len(), v.procedure_versions.len()), (None, 0, 0));

    // retries alone, as a run without --trace-versions states it; any count
    // is kept, and what it means is for the reader to decide
    for n in [0, 1, 7] {
        let mut only = run();
        only[0]["retries"] = json!(n);
        let r = parse(&lines(&only), "r.jsonl", DIGEST).unwrap();
        assert_eq!((r.retries, r.trace_versions.is_none()), (Some(n), true));
    }
    // an explicit null is absent, as for the other optional fields
    let mut null = run();
    null[0]["retries"] = Value::Null;
    null[0]["trace_versions"] = Value::Null;
    let r = parse(&lines(&null), "r.jsonl", DIGEST).unwrap();
    assert_eq!((r.retries, r.trace_versions), (None, None));
}

#[test]
fn n09_without_them_the_evidence_is_unchanged() {
    for (records, name) in [(lines(&run()), "a formal run"), (REAL.to_vec(), "a real run")] {
        let r = parse(&records, "r.jsonl", DIGEST).unwrap();
        assert_eq!((r.retries, r.trace_versions.is_none()), (None, true), "{name}");
        let e = serde_json::to_value(&r).unwrap();
        assert!(e.get("retries").is_none() && e.get("traceVersions").is_none(), "{name}: {e}");
    }
}

#[test]
fn a19_retries_and_trace_versions_form() {
    for retries in [json!(-1), json!(0.5), json!("0"), json!(true), json!([0])] {
        let mut r = run();
        r[0]["retries"] = retries;
        refused(&r, "`retries` is not a non-negative integer");
    }
    let sha = |c: &str| c.repeat(64);
    for (versions, why) in [
        (json!([]), "trace_versions: it is not an object".to_string()),
        (json!("versions.json"), "trace_versions: it is not an object".into()),
        (json!([sha("a"), {}, {}]), "trace_versions: it is not an object".into()),
        (json!({"procedure_versions": {}}), "trace_versions: no `case_versions`".into()),
        (json!({"case_versions": {}}), "trace_versions: no `procedure_versions`".into()),
        (json!({"case_versions": {}, "procedure_versions": {}, "run": "r1"}), "trace_versions: unknown field `run`".into()),
        (json!({"case_versions": [], "procedure_versions": {}}), "trace_versions: `case_versions` is not an object".into()),
        (json!({"case_versions": {}, "procedure_versions": null}), "trace_versions: `procedure_versions` is not an object".into()),
        (json!({"case_versions": {"TC-1": 1}, "procedure_versions": {}}), "trace_versions: case_versions: the version of \"TC-1\" is not a string".into()),
        (json!({"schema": 1, "case_versions": {}, "procedure_versions": {}}), "trace_versions: `schema` is not a string".into()),
        // what Monarch itself refuses (its TOR-MON-314), found by the
        // check every load of the evidence makes
        (json!({"case_versions": {"": sha("a")}, "procedure_versions": {}}), "traceVersions: caseVersions: an identifier is empty".into()),
        (json!({"case_versions": {}, "procedure_versions": {"TP-1": sha("A")}}), "traceVersions: procedureVersions: the version of \"TP-1\" is not a SHA-256 digest".into()),
        (json!({"case_versions": {"TC-1": "a".repeat(63)}, "procedure_versions": {}}), "traceVersions: caseVersions: the version of \"TC-1\" is not a SHA-256 digest".into()),
        (json!({"case_versions": {"TC-1": "a".repeat(65)}, "procedure_versions": {}}), "traceVersions: caseVersions: the version of \"TC-1\" is not a SHA-256 digest".into()),
        (
            json!({"case_versions": {"TC-1": format!("{}g", "a".repeat(63))}, "procedure_versions": {}}),
            "traceVersions: caseVersions: the version of \"TC-1\" is not a SHA-256 digest".into(),
        ),
    ] {
        refused(&stating(versions), &why);
    }

    // the versions and their input entry are recorded together, or neither
    let mut r = stating(versions());
    r[0]["inputs"].as_array_mut().unwrap().retain(|i| i["role"] != "trace_versions");
    refused(&r, "the header holds `trace_versions`, and no input has the role `trace_versions`");
    let mut r = stating(versions());
    r[0].as_object_mut().unwrap().remove("trace_versions");
    refused(&r, "an input has the role `trace_versions`, and the header holds no `trace_versions`");
    let mut r = stating(versions());
    let again = r[0]["inputs"][2].clone();
    r[0]["inputs"].as_array_mut().unwrap().push(again);
    refused(&r, "2 inputs have the role `trace_versions`, and Monarch reads one versions file");
}

/// What `Evidence::validate` asks of the Monarch results on every load.
#[test]
fn a20_trace_versions_are_checked_on_load() {
    let ok = parse(&lines(&stating(versions())), "r.jsonl", DIGEST).unwrap();
    let mut r = ok.clone();
    r.trace_versions.as_mut().unwrap().case_versions.insert(String::new(), "a".repeat(64));
    assert_eq!(r.check().unwrap_err(), "traceVersions: caseVersions: an identifier is empty");
    let mut r = ok.clone();
    r.trace_versions.as_mut().unwrap().procedure_versions.insert("TP-3".into(), "not a digest".into());
    assert_eq!(r.check().unwrap_err(), "traceVersions: procedureVersions: the version of \"TP-3\" is not a SHA-256 digest");

    // the versions and the input they were copied from come together
    let mut r = ok.clone();
    r.inputs.retain(|i| i.role != "trace_versions");
    assert_eq!(r.check().unwrap_err(), "traceVersions: recorded with 0 inputs of role trace_versions, not one");
    let mut r = ok.clone();
    let again = r.inputs.iter().find(|i| i.role == "trace_versions").unwrap().clone();
    r.inputs.push(again);
    assert_eq!(r.check().unwrap_err(), "traceVersions: recorded with 2 inputs of role trace_versions, not one");
    let mut r = ok.clone();
    r.trace_versions = None;
    assert_eq!(r.check().unwrap_err(), "inputs: 1 of role trace_versions, and no traceVersions");
    // neither is as before
    let none = parse(&lines(&run()), "r.jsonl", DIGEST).unwrap();
    assert!(none.check().is_ok());
    assert!(ok.check().is_ok());
}

/// A record that gives a key twice in one object is not one Monarch wrote
/// (it writes each object from fields or a map): refused, and not read as
/// the last value given.
#[test]
fn a21_a_key_given_twice_is_refused() {
    let text = String::from_utf8(lines(&stating(versions()))).unwrap();
    // `text` with the first `from` given as `to`, on line `line`
    let twice = |from: &str, to: &str, line: usize| {
        assert!(text.lines().nth(line - 1).unwrap().contains(from), "{from}");
        text.replacen(from, to, 1)
    };
    let (a, b, d, e) = ("a".repeat(64), "b".repeat(64), "d".repeat(64), "e".repeat(64));
    for (bytes, line, key) in [
        // read as the last, it would be a run that allowed no retry
        (twice("\"retries\":0", "\"retries\":3,\"retries\":0", 1), 1, "retries"),
        // a case's and a procedure's version, the current one last or
        // first, or given twice the same (the review of aafc715)
        (twice(&format!("{{\"TC-1\":\"{a}\"}}"), &format!("{{\"TC-1\":\"{d}\",\"TC-1\":\"{a}\"}}"), 1), 1, "TC-1"),
        (twice(&format!("{{\"TC-1\":\"{a}\"}}"), &format!("{{\"TC-1\":\"{a}\",\"TC-1\":\"{d}\"}}"), 1), 1, "TC-1"),
        (twice(&format!("{{\"TC-1\":\"{a}\"}}"), &format!("{{\"TC-1\":\"{a}\",\"TC-1\":\"{a}\"}}"), 1), 1, "TC-1"),
        (twice(&format!("\"TP-1\":\"{b}\""), &format!("\"TP-1\":\"{d}\",\"TP-1\":\"{b}\""), 1), 1, "TP-1"),
        (twice(&format!("\"TP-1\":\"{b}\""), &format!("\"TP-1\":\"{b}\",\"TP-1\":\"{d}\""), 1), 1, "TP-1"),
        (twice(&format!("\"TP-1\":\"{b}\""), &format!("\"TP-1\":\"{b}\",\"TP-1\":\"{b}\""), 1), 1, "TP-1"),
        (twice("\"case_versions\":", "\"case_versions\":{},\"case_versions\":", 1), 1, "case_versions"),
        (twice("\"trace_versions\":", "\"trace_versions\":null,\"trace_versions\":", 1), 1, "trace_versions"),
        // in an object in a list
        (twice(&format!("\"sha256\":\"{e}\""), &format!("\"sha256\":\"{d}\",\"sha256\":\"{e}\""), 1), 1, "sha256"),
        // and in the fields Monarch wrote before these: a failure read as a pass
        (twice("\"status\":\"pass\"", "\"status\":\"fail\",\"status\":\"pass\"", 2), 2, "status"),
        (twice("\"record\":\"summary\"", "\"record\":\"test\",\"record\":\"summary\"", 8), 8, "record"),
    ] {
        let e = parse(bytes.as_bytes(), "r.jsonl", DIGEST).unwrap_err();
        assert!(e.starts_with(&format!("r.jsonl:{line}: an object gives the key \"{key}\" twice at line 1 column ")), "{key}: {e}");
        assert!(e.ends_with(" (monarch-result/1)") && !e.contains("not a JSON record"), "{e}");
    }
    // each key once, the same file is read
    parse(text.as_bytes(), "r.jsonl", DIGEST).unwrap();
    // and JSON that is not a record is still said to be one
    let e = parse(text.replacen("\"retries\":0", "\"retries\":0,", 1).as_bytes(), "r.jsonl", DIGEST).unwrap_err();
    assert!(e.starts_with("r.jsonl:1: not a JSON record: "), "{e}");
}

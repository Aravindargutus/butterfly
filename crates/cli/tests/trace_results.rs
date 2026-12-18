// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Test results from the command line (trace design draft 3, §8):
//! `butterfly trace digests`, and `trace check`, `trace build` and
//! `check --trace` over a run bound to the analysed build -- the complete
//! trace fixture checked against examples/c-per-test's evidence.
//!
//! Runs only when that example has been built.

#[path = "../../testsupport/fixtures/receipt.rs"]
mod receipt;

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn bf(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_butterfly")).current_dir(dir).args(args).output().expect("run");
    (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

fn relative_to(from: &Path, to: &Path) -> String {
    let (from, to) = (from.canonicalize().unwrap(), to.canonicalize().unwrap());
    let up = from.components().count() - 1;
    format!("{}{}", "../".repeat(up), to.strip_prefix("/").unwrap().display())
}

const REV: &str = "0123456789abcdef0123456789abcdef01234567";

/// The complete fixture's records beside the example's evidence, with
/// `out/results.jsonl` named as a result input.
///
/// The evidence is given a clean Git revision: where the example was built
/// decides whether ingest finds one (an export of the repository has none),
/// and a result is bound only to evidence that records its sources' commit.
fn project() -> Option<(PathBuf, String)> {
    let ex = repo().join("examples/c-per-test");
    if !ex.join("build/coverage.json").exists() {
        butterfly_testsupport::fixture_missing("run examples/c-per-test/build.sh first");
        return None;
    }
    let d = butterfly_testsupport::scratch_dir("trace-results");
    for f in ["requirements.yaml", "cases.yaml", "procedures.yaml"] {
        std::fs::copy(repo().join("crates/trace/tests/fixtures/trace-complete").join(f), d.join(f)).unwrap();
    }
    let (c, _, e) = bf(&d, &["ingest", ex.join("build").to_str().unwrap(), "--source-root", ex.to_str().unwrap(), "-o", "evidence.json"]);
    assert_eq!(c, Some(0), "{e}");
    let mut ev: Value = serde_json::from_slice(&std::fs::read(d.join("evidence.json")).unwrap()).unwrap();
    ev["provenance"]["sourceRevision"] = json!({ "vcs": "git", "id": { "revision": REV }, "state": "clean", "verifiedCount": 1, "capturedAt": "ingest" });
    let mut provenance: butterfly_model::Provenance = serde_json::from_value(ev["provenance"].clone()).unwrap();
    receipt::fixture(&mut provenance);
    ev["provenance"] = json!(provenance);
    let mut fixture: butterfly_model::Evidence = serde_json::from_value(ev).unwrap();
    fixture.record_source_audit().unwrap();
    let ev = json!(fixture);
    std::fs::write(d.join("evidence.json"), serde_json::to_string(&ev).unwrap()).unwrap();
    let object = ev["provenance"]["inputs"].as_array().unwrap().iter().find(|i| i["role"] == "object").expect("an analysed object")["sha256"].as_str().unwrap().to_string();
    std::fs::write(
        d.join("butterfly.toml"),
        format!(
            "[trace]\nlevel = \"C\"\nsource_root = \"{}\"\nexclude = [\"src/tests.c\"]\n\n[trace.tags]\nimplements = []\nverifies = []\n\n\
             [trace.files]\nrequirements = [\"requirements.yaml\"]\ncases = [\"cases.yaml\"]\nprocedures = [\"procedures.yaml\"]\n\n\
             [trace.results]\ngeneric = [\"out/results.jsonl\"]\n",
            relative_to(&d, &ex)
        ),
    )
    .unwrap();
    Some((d, object))
}

/// The tests the fixture's procedures execute, from the check itself.
fn declared_tests(d: &Path) -> Vec<String> {
    let (_, out, e) = bf(d, &["trace", "check", "--json"]);
    let v: Value = serde_json::from_str(&out).unwrap_or_else(|_| panic!("{e}"));
    v["executions"].as_array().unwrap().iter().map(|x| x["test"].as_str().unwrap().to_string()).collect()
}

/// Write run `ci-1` of `object`: the versions `trace digests` prints, then
/// every declared test passing, save `failing`.
fn write_run(d: &Path, object: &str, failing: Option<&str>, extra: Option<&str>) {
    let (c, digests, e) = bf(d, &["trace", "digests", "--json"]);
    assert_eq!(c, Some(0), "{e}");
    let mut header: Value = serde_json::from_str(&digests).unwrap();
    header["schema"] = json!("butterfly-results/1");
    header["run_id"] = json!("ci-1");
    header["attempts"] = json!("all");
    let mut text = header.to_string() + "\n";
    for t in declared_tests(d).iter().map(String::as_str).chain(extra) {
        let outcome = if failing == Some(t) { "fail" } else { "pass" };
        text += &(json!({ "build": { "executable_sha256": object, "revision": REV }, "attempt": 1, "test": t, "outcome": outcome }).to_string() + "\n");
    }
    std::fs::create_dir_all(d.join("out")).unwrap();
    std::fs::write(d.join("out/results.jsonl"), text).unwrap();
}

/// Give `test` these attempts, in order, in the run `write_run` wrote.
fn with_attempts(d: &Path, object: &str, test: &str, outcomes: &[&str]) {
    let path = d.join("out/results.jsonl");
    let mut text = String::new();
    for line in std::fs::read_to_string(&path).unwrap().lines() {
        let record: Value = serde_json::from_str(line).unwrap();
        if record["test"] == test {
            if record["attempt"] == 1 {
                for (i, outcome) in outcomes.iter().enumerate() {
                    text += &(json!({ "build": { "executable_sha256": object, "revision": REV }, "attempt": i + 1, "test": test, "outcome": outcome }).to_string() + "\n");
                }
            }
        } else {
            text += &(line.to_string() + "\n");
        }
    }
    std::fs::write(path, text).unwrap();
}

/// Make the fixture pass `release`: it holds a planned requirement and two
/// functions no requirement claims, which release fails on whatever the
/// runs say. The requirement becomes implemented, and claims the two.
fn release_green(d: &Path) {
    let path = d.join("requirements.yaml");
    let records = std::fs::read_to_string(&path).unwrap();
    assert!(records.contains("status: planned"));
    let records = records.replace("status: planned", "status: implemented");
    std::fs::write(path, format!("{}\n    traceability:\n      code:\n        - src/limits.c::band_of\n        - src/limits.c::bank_angle_ok\n", records.trim_end())).unwrap();
}

/// The check under `release`, as JSON, and its exit code.
fn release(d: &Path) -> (Option<i32>, Value) {
    let (c, out, e) = bf(d, &["trace", "check", "--evidence", "evidence.json", "--profile", "release", "--json"]);
    (c, serde_json::from_str(&out).unwrap_or_else(|_| panic!("{e}{out}")))
}

/// What release makes of the runs: its exit code, and how many test cases
/// and procedures are run, and how many are gaps.
fn released(d: &Path) -> (Option<i32>, [usize; 2], [usize; 2]) {
    let (c, v) = release(d);
    (c, ["O-TC-RUN", "O-TP-RUN"].map(|o| count(&v, o, "satisfied")), ["O-TC-RUN", "O-TP-RUN"].map(|o| count(&v, o, "gap")))
}

/// How many rows of `obligation` have `outcome`.
fn count(report: &Value, obligation: &str, outcome: &str) -> usize {
    rows(report, obligation).iter().filter(|(_, o)| *o == outcome).count()
}

fn rows<'a>(report: &'a Value, obligation: &str) -> Vec<(&'a str, &'a str)> {
    report["obligations"].as_array().unwrap().iter().filter(|o| o["obligation"] == obligation).map(|o| (o["item"].as_str().unwrap(), o["outcome"].as_str().unwrap())).collect()
}

#[test]
fn digests_prints_the_version_of_every_case_and_procedure() {
    let Some((d, _)) = project() else { return };
    let (c, out, e) = bf(&d, &["trace", "digests", "--json"]);
    assert_eq!((c, e.as_str()), (Some(0), ""), "{e}");
    let v: Value = serde_json::from_str(&out).unwrap();
    // exactly the two maps a run manifest or a results header holds
    assert_eq!(v.as_object().unwrap().keys().collect::<Vec<_>>(), ["case_versions", "procedure_versions"]);
    let (cases, procedures) = (v["case_versions"].as_object().unwrap(), v["procedure_versions"].as_object().unwrap());
    assert_eq!((cases.len(), procedures.len()), (12, 6));
    assert!(cases.values().chain(procedures.values()).all(|s| s.as_str().is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))));

    // the same, to read
    let (c, text, _) = bf(&d, &["trace", "digests"]);
    assert_eq!(c, Some(0));
    assert!(text.starts_with("case_versions\n") && text.contains("\nprocedure_versions\n"), "{text}");
    for (id, sha) in cases.iter().chain(procedures) {
        assert!(text.lines().any(|l| l.split_whitespace().collect::<Vec<_>>() == [id.as_str(), sha.as_str().unwrap()]), "{id}: {text}");
    }

    // a record's content is its version; where it sits in the file is not
    let cases_yaml = std::fs::read_to_string(d.join("cases.yaml")).unwrap();
    std::fs::write(d.join("cases.yaml"), format!("# reviewed\n{cases_yaml}")).unwrap();
    assert_eq!(bf(&d, &["trace", "digests", "--json"]).1, out);
    std::fs::write(
        d.join("cases.yaml"),
        cases_yaml.replacen("pass_criteria: the result equals the expected value exactly", "pass_criteria: the result equals the expected value", 1),
    )
    .unwrap();
    let after: Value = serde_json::from_str(&bf(&d, &["trace", "digests", "--json"]).1).unwrap();
    let changed: Vec<&String> = cases.keys().filter(|k| after["case_versions"][k.as_str()] != cases[k.as_str()]).collect();
    assert_eq!(changed.len(), 1, "one case was edited: {changed:?}");
    assert_eq!(after["procedure_versions"], v["procedure_versions"]);

    // records in error are said to be, and the digests are still printed
    std::fs::write(d.join("cases.yaml"), format!("{cases_yaml}\n  - id: TC-LIM-SET-N\n")).unwrap();
    let (c, out, e) = bf(&d, &["trace", "digests", "--json"]);
    assert_eq!(c, Some(0));
    assert!(e.contains("note: the trace records have") && e.contains("`butterfly trace check` lists them"), "{e}");
    assert!(serde_json::from_str::<Value>(&out).is_ok());

    // and, as everywhere, nothing is guessed without a [trace] section
    std::fs::write(d.join("butterfly.toml"), "[gate]\n").unwrap();
    let (c, _, e) = bf(&d, &["trace", "digests"]);
    assert_ne!(c, Some(0));
    assert!(e.contains("[trace]"), "{e}");
}

#[test]
fn a_run_bound_to_the_analysed_build_decides_the_run_obligations() {
    let Some((d, object)) = project() else { return };

    // every declared test passed, in a run of this build that recorded the versions
    write_run(&d, &object, None, None);
    let (c, out, e) = bf(&d, &["trace", "check", "--evidence", "evidence.json", "--json"]);
    assert_eq!(c, Some(0), "{e}{out}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["runs"][0]["adapter"], "generic");
    assert_eq!(v["runs"][0]["id"], "ci-1");
    assert!(v["runs"][0].get("unbound").is_none(), "{}", v["runs"][0]);
    let (cases, procedures) = (rows(&v, "O-TC-RUN"), rows(&v, "O-TP-RUN"));
    assert_eq!((cases.len(), procedures.len()), (12, 6));
    assert!(cases.iter().chain(&procedures).all(|(_, outcome)| *outcome == "satisfied"), "{cases:?} {procedures:?}");
    let (_, text, _) = bf(&d, &["trace", "check", "--evidence", "evidence.json"]);
    assert!(text.contains("generic out/results.jsonl · run ci-1 · 12 tests · every attempt reported · bound to the analysed build"), "{text}");
    assert!(!text.contains("no results given"), "{text}");

    // without the evidence there is no build to bind them to
    let (c, text, _) = bf(&d, &["trace", "check"]);
    assert_eq!(c, Some(0), "development does not fail on what is not checked");
    assert!(text.contains("generic out/results.jsonl · run ci-1 · 12 tests · every attempt reported · NOT BOUND: no evidence was given to bind it to"), "{text}");
    assert!(text.contains("warning TR-R-02"), "{text}");

    // one fails: its case and its procedure are gaps, under development too
    let tests = declared_tests(&d);
    write_run(&d, &object, Some(&tests[0]), None);
    let (c, text, _) = bf(&d, &["trace", "check", "--evidence", "evidence.json"]);
    assert_eq!(c, Some(3), "{text}");
    assert!(text.contains("warning TR-R-01 (procedures.yaml:") && text.contains(&format!("generic:{} failed, with no disposition", tests[0])), "{text}");
    assert_eq!(text.lines().filter(|l| l.contains("FAIL O-TC-RUN") || l.contains("FAIL O-TP-RUN")).count(), 2, "{text}");

    // a test the run holds and no procedure names
    write_run(&d, &object, None, Some("limits::undeclared"));
    let (c, text, _) = bf(&d, &["trace", "check", "--evidence", "evidence.json"]);
    assert_eq!(c, Some(0), "{text}");
    assert!(text.contains("warning TR-U-04 (out/results.jsonl): generic:limits::undeclared ran in run ci-1, and traces to no case or procedure"), "{text}");
    let (c, text, _) = bf(&d, &["trace", "check", "--evidence", "evidence.json", "--profile", "release"]);
    assert_eq!(c, Some(3));
    assert!(text.contains("error   TR-U-04 (out/results.jsonl)"), "{text}");

    // another binary's run is credited nothing
    write_run(&d, &"b".repeat(64), None, None);
    let (c, out, _) = bf(&d, &["trace", "check", "--evidence", "evidence.json", "--json"]);
    assert_eq!(c, Some(0));
    let v: Value = serde_json::from_str(&out).unwrap();
    assert!(rows(&v, "O-TC-RUN").iter().all(|(_, outcome)| *outcome == "notChecked"), "{:?}", rows(&v, "O-TC-RUN"));
    assert!(v["findings"].as_array().unwrap().iter().any(|f| f["code"] == "TR-R-02" && f["severity"] == "warning"), "{out}");
    assert!(v["runs"][0]["unbound"].as_str().unwrap().starts_with("its executable bbbbbbbbbbbb is not the analysed object"), "{}", v["runs"][0]);

    // results that are not there yet: development says so and passes, release does not
    std::fs::remove_file(d.join("out/results.jsonl")).unwrap();
    let (c, text, _) = bf(&d, &["trace", "check", "--evidence", "evidence.json"]);
    assert_eq!(c, Some(0), "{text}");
    assert!(text.contains("warning TR-I-09 (out/results.jsonl): [trace.results] generic: out/results.jsonl is not there"), "{text}");
    let (c, text, _) = bf(&d, &["trace", "check", "--evidence", "evidence.json", "--profile", "release"]);
    assert_eq!(c, Some(3));
    assert!(text.contains("error   TR-I-09 (out/results.jsonl)"), "{text}");
}

#[test]
fn the_gate_refuses_a_sidecar_once_a_result_it_was_built_from_changes() {
    let Some((d, object)) = project() else { return };
    write_run(&d, &object, None, None);
    let (c, _, e) = bf(&d, &["trace", "build", "--evidence", "evidence.json"]);
    assert_eq!(c, Some(0), "{e}");
    assert!(e.contains("0 not checked") && e.contains("the check passes under development"), "{e}");
    let side: Value = serde_json::from_slice(&std::fs::read(d.join("trace.json")).unwrap()).unwrap();
    assert_eq!(side["binding"]["results"][0]["path"], "out/results.jsonl");
    let (c, _, e) = bf(&d, &["check", "evidence.json", "--trace", "trace.json"]);
    assert_eq!(c, Some(0), "{e}");
    assert!(e.contains("trace    current; passes under development"), "{e}");

    // the export carries what each execution came to
    let (c, csv, e) = bf(&d, &["trace", "export", "--trace", "trace.json", "--evidence", "evidence.json", "--format", "csv"]);
    assert_eq!(c, Some(0), "{e}");
    let executes: Vec<&str> = csv.lines().filter(|l| l.starts_with("executes,")).collect();
    assert_eq!(executes.len(), 12);
    assert!(executes.iter().all(|l| l.contains(",yaml,pass,") && l.ends_with("; run ci-1")), "{executes:?}");

    // the results change: the sidecar's verdict is not theirs
    let tests = declared_tests(&d);
    write_run(&d, &object, Some(&tests[0]), None);
    let (c, out, e) = bf(&d, &["check", "evidence.json", "--trace", "trace.json", "--json"]);
    assert_eq!(c, Some(3), "{e}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["passed"], false);
    assert!(v["breaches"][0]["message"].as_str().unwrap().contains("is stale: out/results.jsonl changed since the trace was built"), "{out}");
    let (c, _, e) = bf(&d, &["trace", "export", "--trace", "trace.json", "--evidence", "evidence.json", "--format", "csv", "-o", "trace.csv"]);
    assert_eq!(c, Some(3));
    assert!(e.contains("is stale, so it is not exported") && e.contains("out/results.jsonl changed since the trace was built"), "{e}");
    assert!(!d.join("trace.csv").exists());

    // rebuilt from the failing run, it is current, and fails
    let (c, _, e) = bf(&d, &["trace", "build", "--evidence", "evidence.json"]);
    assert_eq!(c, Some(0), "{e}");
    assert!(e.contains("the check fails under development"), "{e}");
    let (c, out, _) = bf(&d, &["check", "evidence.json", "--trace", "trace.json", "--json"]);
    assert_eq!(c, Some(3));
    let v: Value = serde_json::from_str(&out).unwrap();
    assert!(v["breaches"][0]["message"].as_str().unwrap().starts_with("the trace fails under development"), "{out}");
}

#[test]
fn the_release_gate_credits_a_pass_only_where_every_attempt_passed() {
    let Some((d, object)) = project() else { return };
    release_green(&d);
    let tests = declared_tests(&d);
    let execution = |v: &Value| v["executions"].as_array().unwrap().iter().find(|x| x["test"] == tests[0].as_str()).expect("the execution").clone();

    // a test that passed twice, in a run that reports every attempt: release passes
    write_run(&d, &object, None, None);
    with_attempts(&d, &object, &tests[0], &["pass", "pass"]);
    assert_eq!(released(&d), (Some(0), [12, 6], [0, 0]));
    let (_, v) = release(&d);
    assert_eq!((execution(&v)["ended"].as_str(), execution(&v)["attempts"].as_array().map(Vec::len)), (Some("pass"), Some(2)));

    // skipped on its first attempt, and passed on its second: its case and its procedure are gaps
    with_attempts(&d, &object, &tests[0], &["skip", "pass"]);
    assert_eq!(released(&d), (Some(3), [11, 5], [1, 1]));
    let (_, v) = release(&d);
    assert_eq!((execution(&v)["ended"].as_str(), execution(&v)["reason"].as_str()), (Some("flaky"), Some("was skipped on attempt 1, and passed on attempt 2")));
    let (c, text, _) = bf(&d, &["trace", "check", "--evidence", "evidence.json", "--profile", "release"]);
    assert_eq!(c, Some(3), "{text}");
    assert!(text.contains(&format!("generic:{} is flaky: was skipped on attempt 1, and passed on attempt 2", tests[0])), "{text}");
    assert_eq!(text.lines().filter(|l| l.contains("FAIL O-")).count(), 2, "its case and its procedure, and nothing else: {text}");
    // a gap is one under development too
    assert_eq!(bf(&d, &["trace", "check", "--evidence", "evidence.json"]).0, Some(3));

    // `retries = "last"` lets the last attempt decide, and still lists the earlier one
    let toml = std::fs::read_to_string(d.join("butterfly.toml")).unwrap();
    std::fs::write(d.join("butterfly.toml"), toml.replace("level = \"C\"\n", "level = \"C\"\nretries = \"last\"\n")).unwrap();
    assert_eq!(released(&d), (Some(0), [12, 6], [0, 0]));
    let (_, v) = release(&d);
    assert_eq!(execution(&v)["ended"].as_str(), Some("passAfterRetry"), "{v}");
    assert!(v["findings"].as_array().unwrap().iter().any(|f| f["code"] == "TR-R-05" && f["message"].as_str().unwrap().contains("after being skipped on attempt 1")), "{v}");
}

#[test]
fn the_release_gate_gives_no_pass_to_a_junit_report_that_contradicts_itself() {
    let Some((d, object)) = project() else { return };
    release_green(&d);
    // the same procedures, run through JUnit
    let procedures = std::fs::read_to_string(d.join("procedures.yaml")).unwrap();
    std::fs::write(d.join("procedures.yaml"), procedures.replace("adapter: generic", "adapter: junit")).unwrap();
    let toml = std::fs::read_to_string(d.join("butterfly.toml")).unwrap();
    std::fs::write(d.join("butterfly.toml"), toml.replace("generic = [\"out/results.jsonl\"]", "junit = [{ report = \"out/junit.xml\", manifest = \"out/run.json\" }]")).unwrap();
    let tests = declared_tests(&d);
    assert_eq!(tests.len(), 12);

    // Write this report, and the manifest of run `ci-1` for it.
    let write_report = |xml: &str| {
        std::fs::create_dir_all(d.join("out")).unwrap();
        std::fs::write(d.join("out/junit.xml"), xml).unwrap();
        // the report's digest is the one the check itself takes of it
        let _ = std::fs::remove_file(d.join("out/run.json"));
        let (_, unbound) = release(&d);
        let digest = unbound["runs"][0]["sha256"].as_str().expect("the report's digest").to_string();
        let (c, digests, e) = bf(&d, &["trace", "digests", "--json"]);
        assert_eq!(c, Some(0), "{e}");
        let mut manifest: Value = serde_json::from_str(&digests).unwrap();
        manifest["schema"] = json!("butterfly-run/1");
        manifest["run_id"] = json!("ci-1");
        manifest["junit_sha256"] = json!(digest);
        manifest["executable_sha256"] = json!(object);
        manifest["revision"] = json!(REV);
        manifest["attempts"] = json!("all");
        std::fs::write(d.join("out/run.json"), manifest.to_string()).unwrap();
    };
    // a report of the twelve tests in one suite with these counts, each test case made by `case`
    let write = |counts: &str, case: &dyn Fn(&str) -> String| {
        let cases: String = tests.iter().map(|t| case(t)).collect();
        write_report(&format!("<?xml version=\"1.0\"?>\n<testsuites><testsuite name=\"limits\" {counts}>{cases}</testsuite></testsuites>\n"));
    };
    let silent = |t: &str| format!("<testcase name=\"{t}\"/>");

    // twelve tests, none declared skipped, each a test case that shows no failure: release passes
    write("tests=\"12\" skipped=\"0\"", &silent);
    assert_eq!(released(&d), (Some(0), [12, 6], [0, 0]));
    let (_, v) = release(&d);
    assert!(v["runs"][0].get("unbound").is_none() && v["runs"][0].get("contradiction").is_none(), "{}", v["runs"][0]);

    // all twelve declared skipped, and twelve test cases that state nothing
    write("tests=\"12\" skipped=\"12\"", &silent);
    assert_eq!(released(&d), (Some(3), [0, 0], [12, 6]));
    let (_, v) = release(&d);
    let why = "suite limits declares 12 tests skipped or disabled, and the test cases under it show 0";
    assert_eq!(v["runs"][0]["contradiction"], why);
    assert!(v["runs"][0].get("unbound").is_none(), "it is the build's run, and gives no pass: {}", v["runs"][0]);
    let found: Vec<&Value> = v["findings"].as_array().unwrap().iter().filter(|f| f["code"] == "TR-I-12").collect();
    assert_eq!(found.len(), 1, "{v}");
    assert_eq!(found[0]["severity"], "error");
    assert_eq!(
        found[0]["message"],
        format!("[trace.results] junit: out/junit.xml contradicts itself, so no test case of it that states no outcome is read as having passed: {why}")
    );
    for x in v["executions"].as_array().unwrap() {
        assert_eq!((x["ended"].as_str(), x["credit"].as_str()), (Some("notRun"), Some("gap")), "{x}");
        assert_eq!(x["reason"], format!("its outcome is not one this reads (it shows none; {why})"));
        assert_eq!(x["attempts"], json!([{ "index": 1, "verdict": "unread" }]), "the reason is not copied onto each attempt");
    }
    let (c, text, _) = bf(&d, &["trace", "check", "--evidence", "evidence.json"]);
    assert_eq!(c, Some(3), "under development too: {text}");
    assert!(text.contains(&format!("bound to the analysed build · CONTRADICTS ITSELF, so no test case of it that states no outcome is a pass: {why}")), "{text}");
    assert!(text.contains("error   TR-I-12 (out/junit.xml)"), "{text}");

    // the report says which two were skipped: the ten that ran are credited, and the two stay open
    let two_skipped = |t: &str| if t == tests[0] || t == tests[5] { format!("<testcase name=\"{t}\"><skipped/></testcase>") } else { silent(t) };
    write("tests=\"12\" skipped=\"2\"", &two_skipped);
    let (c, [cases, _], [open, _]) = released(&d);
    assert_eq!((c, cases, open), (Some(3), 10, 2));
    let (_, v) = release(&d);
    assert!(v["runs"][0].get("contradiction").is_none(), "{}", v["runs"][0]);
    assert!(v["findings"].as_array().unwrap().iter().all(|f| f["code"] != "TR-I-12"), "{v}");
    for x in v["executions"].as_array().unwrap() {
        let skipped = x["test"] == tests[0].as_str() || x["test"] == tests[5].as_str();
        assert_eq!((x["ended"].as_str(), x["credit"].as_str()), if skipped { (Some("notRun"), Some("gap")) } else { (Some("pass"), Some("credited")) }, "{x}");
    }

    // Rust's libtest counts an ignored test and writes no test case for it: thirteen counted, twelve listed
    write("tests=\"13\" skipped=\"1\" failures=\"0\" errors=\"0\"", &silent);
    assert_eq!(released(&d), (Some(0), [12, 6], [0, 0]));
    // GoogleTest, told to run its disabled tests, counts them in `disabled`: each test case says it ran
    write("tests=\"12\" disabled=\"1\" skipped=\"0\"", &|t| format!("<testcase name=\"{t}\" status=\"run\" result=\"completed\"/>"));
    assert_eq!(released(&d), (Some(0), [12, 6], [0, 0]));
    // the same count over test cases that state nothing
    write("tests=\"12\" disabled=\"1\" skipped=\"0\"", &silent);
    assert_eq!(released(&d), (Some(3), [0, 0], [12, 6]));

    // The review of 111b5e5: a suite counts one disabled test, and its one test case says it ran; a suite beside it
    // holds eleven test cases that state nothing; the suite around both declares `failures`.
    let nested = |failures: &str| {
        let others: String = tests[1..].iter().map(|t| silent(t)).collect();
        format!(
            "<?xml version=\"1.0\"?>\n<testsuites><testsuite name=\"parent\" failures=\"{failures}\"><testsuite name=\"child\" tests=\"1\" disabled=\"1\"><testcase name=\"{}\" status=\"run\" result=\"completed\"/></testsuite><testsuite name=\"sibling\">{others}</testsuite></testsuite></testsuites>\n",
            tests[0]
        )
    };
    write_report(&nested("0"));
    assert_eq!(released(&d), (Some(0), [12, 6], [0, 0]));
    // the test that did not run is not the failure: any of the twelve may be it, and none is credited
    write_report(&nested("1"));
    assert_eq!(released(&d), (Some(3), [0, 0], [12, 6]));
    let (_, v) = release(&d);
    let why = "suite parent declares 1 failures and errors, and the test cases under it show 0";
    assert_eq!(v["runs"][0]["contradiction"], why);
    let found: Vec<&Value> = v["findings"].as_array().unwrap().iter().filter(|f| f["code"] == "TR-I-12").collect();
    assert_eq!((found.len(), found[0]["severity"].as_str()), (1, Some("error")), "{v}");
    for x in v["executions"].as_array().unwrap() {
        assert_eq!((x["ended"].as_str(), x["credit"].as_str()), (Some("notRun"), Some("gap")), "{x}");
    }
}

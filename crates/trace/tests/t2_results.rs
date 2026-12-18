// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Results (design draft 3, §8): which runs are the analysed build's, what
//! each declared execution came to, and the two obligations decided from
//! them, `O-TC-RUN` and `O-TP-RUN`.

mod common;
use butterfly_model::monarch::TraceVersions;
use butterfly_model::revision::{RevisionId, SourceRevision, SourceState, Vcs};
use butterfly_model::{Evidence, Function, InputArtifact, SourceFile};
use butterfly_trace::check::{self, Report};
use butterfly_trace::config;
use butterfly_trace::export;
use butterfly_trace::finding::Severity;
use butterfly_trace::model::{Outcome, Profile};
use butterfly_trace::records;
use butterfly_trace::results::{self, Ended, Execution, History};
use butterfly_trace::sidecar;
use common::*;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The object the evidence analysed, another binary, and the commit both
/// were built from.
const OBJECT: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const OTHER: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const REV: &str = "0123456789abcdef0123456789abcdef01234567";

/// The four tests the procedure runs, each with the one case it exercises.
const TESTS: [(&str, &str); 4] = [("t::tc-1n", "TC-1N"), ("t::tc-1r", "TC-1R"), ("t::tc-2n", "TC-2N"), ("t::tc-2r", "TC-2R")];

const GENERIC: &str = "[trace.results]\ngeneric = [\"out/results.jsonl\"]\n";
const JUNIT: &str = "[trace.results]\njunit = [{ report = \"out/junit.xml\", manifest = \"out/run.json\" }]\n";
const ACCEPT_WAIVERS: &str = "[trace.profile.release]\naccept_waivers = true\n";

fn sha(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

fn put(d: &Path, name: &str, body: &str) {
    let p = d.join(name);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, body).unwrap();
}

/// `[trace]` at level C with `keys` under it, then `sections`.
fn toml_with(keys: &str, sections: &str) -> String {
    format!("[trace]\nlevel = \"C\"\n{keys}\n[trace.files]\nrecords = [\"r/*.yaml\"]\nwaivers = {{ globs = [\"waivers.yaml\"], required = false }}\n\n{sections}")
}

/// A procedure whose executions are `execs`: each a test of `adapter` and
/// the cases it exercises. It implements exactly those cases.
fn tp_on(id: &str, status: &str, adapter: &str, execs: &[(&str, &[&str])]) -> String {
    let mut implemented: Vec<&str> = execs.iter().flat_map(|(_, c)| c.iter().copied()).collect();
    implemented.sort_unstable();
    implemented.dedup();
    let mut s = format!(
        "  - id: {id}\n    status: {status}\n    implements: [{}]\n    environment: host\n    steps: run it\n    evaluation: verdict per test\n    executes:\n",
        implemented.join(", ")
    );
    for (test, cases) in execs {
        s.push_str(&format!("      - test: {{ adapter: {adapter}, id: {test} }}\n        cases: [{}]\n", cases.join(", ")));
    }
    s
}

fn the_requirements() -> String {
    reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved"), llr("LLR-1", "HLR-1", "approved") + "    traceability:\n      code: [src/a.c::f]\n"])
}

fn the_cases() -> String {
    cases(&[
        tc("TC-1N", "HLR-1", "normal", "approved"),
        tc("TC-1R", "HLR-1", "robustness", "approved"),
        tc("TC-2N", "LLR-1", "normal", "approved"),
        tc("TC-2R", "LLR-1", "robustness", "approved"),
    ])
}

fn the_procedure(adapter: &str) -> String {
    procs(&[tp_on("TP-1", "approved", adapter, &[("t::tc-1n", &["TC-1N"]), ("t::tc-1r", &["TC-1R"]), ("t::tc-2n", &["TC-2N"]), ("t::tc-2r", &["TC-2R"])])])
}

/// A complete project: one requirement per level, a normal and a robustness
/// case for each, and one procedure running the four tests on `adapter`.
fn records_on(adapter: &str) -> String {
    format!("{}{}{}", the_requirements(), the_cases(), the_procedure(adapter))
}

/// That project, with `keys` under `[trace]` and `sections` after it.
fn project_on(adapter: &str, keys: &str, sections: &str) -> PathBuf {
    project(&toml_with(keys, sections), &[("r/records.yaml", &records_on(adapter))])
}

/// Evidence of the analysed build: the function `LLR-1` claims, the object
/// `OBJECT`, and the sources clean at `REV`.
fn evidence(d: &Path) -> Evidence {
    let mut ev = Evidence::default();
    ev.files.push(SourceFile {
        id: 0,
        path: d.join("src/a.c").display().to_string(),
        display: "src/a.c".into(),
        text: vec!["int f(void) { return 0; }".into()],
        ..Default::default()
    });
    ev.functions.push(Function { id: 0, name: "f".into(), file_id: 0, line_start: 1, line_end: 1, ..Default::default() });
    ev.provenance.inputs.push(InputArtifact { role: "object".into(), path: "app".into(), sha256: OBJECT.into(), bytes: 1 });
    ev.provenance.source_revision =
        Some(SourceRevision { vcs: Vcs::Git, id: Some(RevisionId { revision: REV.into(), ..Default::default() }), state: SourceState::Clean, ..Default::default() });
    ev
}

fn checked(d: &Path, profile: Profile, ev: &Evidence) -> Report {
    check::run_on(&load(d), profile, Some(ev)).expect("the source root exists")
}

fn execution<'a>(r: &'a Report, test: &str) -> &'a Execution {
    r.executions.iter().find(|x| x.test == test).unwrap_or_else(|| panic!("no execution of {test}:\n{}", check::render(r)))
}

fn outcome<'a>(r: &'a Report, obligation: &str, item: &str) -> (Outcome, &'a str) {
    let row = row(r, obligation, item);
    (row.outcome, row.reason.as_str())
}

/// The messages of the findings with `code`.
fn said<'a>(r: &'a Report, code: &str) -> Vec<&'a str> {
    r.findings.iter().filter(|f| f.code == code).map(|f| f.message.as_str()).collect()
}

/// The codes of the findings about results and executions, sorted.
fn result_codes(r: &Report) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = r.findings.iter().map(|f| f.code).filter(|c| c.starts_with("TR-R") || c.starts_with("TR-U") || c.starts_with("TR-C")).collect();
    v.sort_unstable();
    v
}

/// The versions of the project's cases and procedures as they stand: what a
/// run records.
fn versions(d: &Path) -> results::Digests {
    results::digests(&records::load(&load(d), Profile::Development))
}

// ---- `butterfly-results/1` ----

fn build_of(executable: &str, revision: &str) -> Value {
    json!({ "executable_sha256": executable, "revision": revision })
}

/// The header of run `run`, recording the versions as they stand.
fn header(d: &Path, run: &str, attempts: &str) -> Value {
    let v = versions(d);
    json!({ "schema": "butterfly-results/1", "run_id": run, "attempts": attempts, "case_versions": v.case_versions, "procedure_versions": v.procedure_versions })
}

/// One record of the analysed build.
fn rec(test: &str, attempt: u32, outcome: &str) -> Value {
    json!({ "build": build_of(OBJECT, REV), "attempt": attempt, "test": test, "outcome": outcome })
}

fn jsonl(lines: &[Value]) -> String {
    lines.iter().map(|l| l.to_string() + "\n").collect()
}

/// Run `r1` of the analysed build: `special` as given, and every other test
/// of the procedure passing once, save those in `omit`.
fn generic_without(d: &Path, attempts: &str, omit: &[&str], special: &[Value]) {
    let mut lines = vec![header(d, "r1", attempts)];
    let named = |t: &str| omit.contains(&t) || special.iter().any(|s| s["test"] == t);
    lines.extend(TESTS.iter().filter(|(t, _)| !named(t)).map(|(t, _)| rec(t, 1, "pass")));
    lines.extend(special.iter().cloned());
    put(d, "out/results.jsonl", &jsonl(&lines));
}

fn generic(d: &Path, attempts: &str, special: &[Value]) {
    generic_without(d, attempts, &[], special);
}

// ---- JUnit ----

/// `t::tc-1n` as a JUnit test case: class `t`, name `tc-1n`.
fn testcase(test: &str, inner: &str) -> String {
    let (class, name) = test.split_once("::").unwrap();
    format!("<testcase classname=\"{class}\" name=\"{name}\">{inner}</testcase>")
}

fn junit_xml(cases: &str) -> String {
    format!("<?xml version=\"1.0\"?>\n<testsuites><testsuite name=\"s\">{cases}</testsuite></testsuites>\n")
}

/// Every test of the procedure passing, save `special`, written as given.
fn junit_with(special: &[(&str, &str)]) -> String {
    junit_xml(&TESTS.iter().map(|(t, _)| special.iter().find(|(s, _)| s == t).map_or_else(|| testcase(t, ""), |(_, xml)| xml.to_string())).collect::<String>())
}

/// The manifest of run `ci-42` of the analysed build, for the report `xml`.
fn manifest(d: &Path, xml: &str, attempts: Option<&str>) -> Value {
    let v = versions(d);
    let mut m = json!({
        "schema": "butterfly-run/1", "run_id": "ci-42", "junit_sha256": sha(xml), "executable_sha256": OBJECT, "revision": REV,
        "case_versions": v.case_versions, "procedure_versions": v.procedure_versions,
    });
    if let Some(a) = attempts {
        m["attempts"] = json!(a);
    }
    m
}

/// Write the report and its manifest.
fn junit(d: &Path, xml: &str, attempts: Option<&str>) {
    put(d, "out/junit.xml", xml);
    put(d, "out/run.json", &manifest(d, xml, attempts).to_string());
}

// ---- Monarch ----

fn monarch_test(id: &str, status: &str, requirements: &[&str], cases: &[&str]) -> Value {
    json!({ "id": id, "file": "tests/t.rs", "line": 1, "requirements": requirements, "testCases": cases, "testType": "normal", "method": "low_level", "status": status, "durationMs": 1 })
}

/// The four tests as Monarch reports them passing: each citing the
/// requirement its case verifies, and naming its case.
fn monarch_passing() -> Vec<Value> {
    TESTS.iter().map(|(t, c)| monarch_test(t, "pass", &[if c.starts_with("TC-1") { "HLR-1" } else { "LLR-1" }], &[c])).collect()
}

/// Monarch results of `executable` at `REV`, held by the evidence.
fn monarch(ev: &mut Evidence, executable: &str, tests: Vec<Value>, not_executed: &[&str], inputs: Value) {
    ev.test_results = Some(
        serde_json::from_value(json!({
            "schema": "monarch-result/1", "path": "monarch-results.json", "sha256": "c".repeat(64), "monarchVersion": "1", "mode": "formal",
            "executablePath": "app", "executableSha256": executable, "inputs": inputs, "registeredTests": tests.len() + not_executed.len(),
            "target": "host", "rustcVersion": "rustc", "revision": REV, "revisionModified": false, "startedUtc": "t0", "finishedUtc": "t1",
            "tests": tests, "verdict": "pass", "complete": not_executed.is_empty(), "notExecuted": not_executed, "unexplained": 0,
        }))
        .expect("Monarch results"),
    );
}

/// As `monarch`, of the analysed build, from a run whose header states
/// `retries` and copied `versions` (Monarch TOR-MON-311, 313), with the
/// input entry Monarch records beside the versions.
fn monarch_stating(ev: &mut Evidence, tests: Vec<Value>, retries: Option<u64>, versions: Option<&results::Digests>) {
    let inputs = if versions.is_some() { json!([{ "role": "trace_versions", "path": "versions.json", "sha256": "e".repeat(64) }]) } else { json!([]) };
    monarch(ev, OBJECT, tests, &[], inputs);
    let tr = ev.test_results.as_mut().unwrap();
    tr.retries = retries;
    tr.trace_versions = versions.map(|v| TraceVersions { schema: None, case_versions: v.case_versions.clone(), procedure_versions: v.procedure_versions.clone() });
}

// =====================================================================
// The run obligations
// =====================================================================

#[test]
fn a_bound_run_in_which_every_execution_passed_satisfies_the_run_obligations_and_release_passes() {
    // no results named: not checked, which release fails and development does not
    let none = project_on("generic", "", "");
    let ev = evidence(&none);
    let r = checked(&none, Profile::Release, &ev);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::NotChecked, "no results given"));
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1"), (Outcome::NotChecked, "no results given"));
    assert_eq!((r.exit, r.failed_obligations), (3, 5), "{}", check::render(&r));
    assert!(r.runs.is_empty());
    assert_eq!(execution(&r, "t::tc-1n").ended, Ended::NotChecked);
    assert_eq!(checked(&none, Profile::Development, &ev).exit, 0);

    // a run of the analysed build, every attempt reported, the versions recorded
    let d = project_on("generic", "", GENERIC);
    let ev = evidence(&d);
    generic(&d, "all", &[]);
    for profile in [Profile::Development, Profile::Release] {
        let r = checked(&d, profile, &ev);
        for (test, case) in TESTS {
            assert_eq!(outcome(&r, "O-TC-RUN", case), (Outcome::Satisfied, "passed in TP-1"));
            let x = execution(&r, test);
            assert_eq!((x.ended, x.reason.as_str(), x.run.as_deref(), x.cases.as_slice()), (Ended::Pass, "passed", Some("r1"), &[case.to_string()][..]));
        }
        assert_eq!(outcome(&r, "O-TP-RUN", "TP-1"), (Outcome::Satisfied, "4 of 4 executions passed in run r1"));
        assert_eq!((r.exit, r.errors, r.warnings, r.failed_obligations), (0, 0, 0, 0), "{}", check::render(&r));
        assert_eq!((r.counts.gap, r.counts.not_checked, r.counts.declared), (0, 0, 0), "nothing is left open: {}", check::render(&r));
        let run = &r.runs[0];
        assert_eq!((run.adapter, run.id.as_str(), run.input.as_str(), run.unbound.as_deref(), run.tests), ("generic", "r1", "out/results.jsonl", None, 4));
        assert_eq!(run.sha256, sha(&std::fs::read_to_string(d.join("out/results.jsonl")).unwrap()));
        assert!(check::render(&r).contains("generic out/results.jsonl · run r1 · 4 tests · every attempt reported · bound to the analysed build"), "{}", check::render(&r));
    }
}

/// One row of §8.3's table: what the run reports of `t::tc-1n`, how it says
/// it reports attempts, and what that comes to under each `retries`.
struct Case {
    name: &'static str,
    attempts: &'static str,
    records: Vec<Value>,
    all: (Ended, Outcome),
    last: (Ended, Outcome),
}

#[test]
fn each_row_of_the_outcome_table_under_both_retries_settings() {
    use Ended::*;
    use Outcome::{Gap, Satisfied};
    let t = "t::tc-1n";
    let both = |e: Ended, o: Outcome| ((e, o), (e, o));
    let case = |name, attempts, records: Vec<Value>, (all, last): ((Ended, Outcome), (Ended, Outcome))| Case { name, attempts, records, all, last };
    let table = vec![
        case("one attempt, pass, every attempt reported", "all", vec![rec(t, 1, "pass")], both(Pass, Satisfied)),
        case("one attempt, pass, no retries allowed", "none-allowed", vec![rec(t, 1, "pass")], both(Pass, Satisfied)),
        case("one attempt, fail", "all", vec![rec(t, 1, "fail")], both(Fail, Gap)),
        case("fail, then pass", "all", vec![rec(t, 1, "fail"), rec(t, 2, "pass")], ((Flaky, Gap), (PassAfterRetry, Satisfied))),
        case("pass, then pass", "all", vec![rec(t, 1, "pass"), rec(t, 2, "pass")], both(Pass, Satisfied)),
        case("one attempt reported as both pass and fail", "all", vec![rec(t, 1, "pass"), rec(t, 1, "fail")], both(Conflict, Gap)),
        case("only the final attempt reported, pass", "final-only", vec![rec(t, 1, "pass")], ((NotChecked, Outcome::NotChecked), (Pass, Satisfied))),
        case("skipped", "all", vec![rec(t, 1, "skip")], both(NotRun, Gap)),
        case("errored", "all", vec![rec(t, 1, "error")], both(Fail, Gap)),
        // beyond the table's rows: what a run says of itself is held to
        case("pass, then fail", "all", vec![rec(t, 1, "pass"), rec(t, 2, "fail")], both(Fail, Gap)),
        case("no retries allowed, and two attempts", "none-allowed", vec![rec(t, 1, "fail"), rec(t, 2, "pass")], both(Conflict, Gap)),
        case("no retries allowed, and only a later attempt", "none-allowed", vec![rec(t, 2, "pass")], both(Conflict, Gap)),
        case("no retries allowed, and only a much later attempt", "none-allowed", vec![rec(t, 7, "pass")], both(Conflict, Gap)),
        case("every attempt reported, and the first is missing", "all", vec![rec(t, 2, "pass")], ((NotChecked, Outcome::NotChecked), (Pass, Satisfied))),
        case(
            "only the final attempt promised, and an earlier failure shown",
            "final-only",
            vec![rec(t, 1, "fail"), rec(t, 2, "pass")],
            ((Flaky, Gap), (PassAfterRetry, Satisfied)),
        ),
        case("the same attempt said twice the same way", "all", vec![rec(t, 1, "pass"), rec(t, 1, "pass")], both(Pass, Satisfied)),
        // an attempt that was skipped did not pass either
        case("skipped, then pass", "all", vec![rec(t, 1, "skip"), rec(t, 2, "pass")], ((Flaky, Gap), (PassAfterRetry, Satisfied))),
        case("pass, skipped, then pass", "all", vec![rec(t, 1, "pass"), rec(t, 2, "skip"), rec(t, 3, "pass")], ((Flaky, Gap), (PassAfterRetry, Satisfied))),
        case("only the final attempt promised, and an earlier skip shown", "final-only", vec![rec(t, 1, "skip"), rec(t, 2, "pass")], ((Flaky, Gap), (PassAfterRetry, Satisfied))),
        case("skipped, then fail", "all", vec![rec(t, 1, "skip"), rec(t, 2, "fail")], both(Fail, Gap)),
    ];
    for c in &table {
        for (retries, (ended, expected)) in [("all", c.all), ("last", c.last)] {
            let d = project_on("generic", &format!("retries = \"{retries}\"\n"), GENERIC);
            generic(&d, c.attempts, &c.records);
            let r = checked(&d, Profile::Development, &evidence(&d));
            let what = format!("{} under retries = {retries}:\n{}", c.name, check::render(&r));
            let x = execution(&r, t);
            assert_eq!(x.ended, ended, "{what}");
            assert_eq!(row(&r, "O-TC-RUN", "TC-1N").outcome, expected, "{what}");
            // the procedure is no better than its worst execution
            assert_eq!(row(&r, "O-TP-RUN", "TP-1").outcome, expected, "{what}");
            // what happened stays visible: every attempt, and a finding
            let reported: Vec<(u32, &str)> = c.records.iter().map(|v| (v["attempt"].as_u64().unwrap() as u32, v["outcome"].as_str().unwrap())).collect();
            assert!(reported.iter().all(|(i, _)| x.attempts.iter().any(|a| a.index == *i)), "{what}");
            let code = match ended {
                Fail => vec!["TR-R-01"],
                Conflict => vec!["TR-R-04"],
                Flaky | PassAfterRetry => vec!["TR-R-05"],
                NotRun => vec!["TR-R-06"],
                Pass | NotChecked => vec![],
            };
            assert_eq!(result_codes(&r), code, "{what}");
            // development fails on a gap, and only on one
            assert_eq!(r.exit, if expected == Gap { 3 } else { 0 }, "{what}");
        }
    }

    // the reasons, as a reader sees them
    let show = |retries: &str, attempts: &str, records: &[Value]| {
        let d = project_on("generic", &format!("retries = \"{retries}\"\n"), GENERIC);
        generic(&d, attempts, records);
        let r = checked(&d, Profile::Release, &evidence(&d));
        (
            row(&r, "O-TC-RUN", "TC-1N").reason.clone(),
            row(&r, "O-TC-RUN", "TC-1N").fails,
            r.findings.iter().filter(|f| f.code.starts_with("TR-R")).map(|f| f.message.clone()).collect::<Vec<_>>(),
        )
    };
    let flaky = [rec(t, 1, "fail"), rec(t, 2, "pass")];
    assert_eq!(
        show("all", "all", &flaky),
        (
            "TP-1 generic:t::tc-1n is flaky: failed on attempt 1, and passed on attempt 2".to_string(),
            true,
            vec!["generic:t::tc-1n is flaky: failed on attempt 1, and passed on attempt 2".to_string()]
        )
    );
    assert_eq!(
        show("last", "all", &flaky),
        ("passed in TP-1".to_string(), false, vec!["generic:t::tc-1n is flaky: passed on attempt 2, after failing on attempt 1".to_string()]),
        "the earlier failure is listed"
    );
    let skipped = [rec(t, 1, "skip"), rec(t, 2, "pass")];
    assert_eq!(
        show("all", "all", &skipped),
        (
            "TP-1 generic:t::tc-1n is flaky: was skipped on attempt 1, and passed on attempt 2".to_string(),
            true,
            vec!["generic:t::tc-1n is flaky: was skipped on attempt 1, and passed on attempt 2".to_string()]
        ),
        "every attempt must have passed"
    );
    assert_eq!(
        show("last", "all", &skipped),
        ("passed in TP-1".to_string(), false, vec!["generic:t::tc-1n is flaky: passed on attempt 2, after being skipped on attempt 1".to_string()]),
        "the earlier attempt is listed"
    );
    let (why, fails, _) = show("all", "final-only", &[rec(t, 1, "pass")]);
    assert_eq!((why.as_str(), fails), ("attempt history not recorded", true), "not checked fails release");
    let mut failed = rec(t, 1, "error");
    failed["message"] = json!("segfault");
    let (why, _, findings) = show("all", "all", &[failed]);
    assert_eq!(why, "TP-1 generic:t::tc-1n failed: error: segfault");
    assert_eq!(findings, vec!["generic:t::tc-1n failed, with no disposition that names a problem report (DO-178C 6.4.5.c): failed: error: segfault"]);
    let (why, ..) = show("all", "all", &[rec(t, 1, "pass"), rec(t, 1, "fail")]);
    assert_eq!(why, "TP-1 generic:t::tc-1n is in conflict: attempt 1 is reported with more than one outcome");
}

#[test]
fn an_execution_absent_from_the_run_was_not_run_and_its_case_and_procedure_stay_open() {
    // §8.2: both entries declared, and only one of them run
    let d = project_on("generic", "", GENERIC);
    generic_without(&d, "all", &["t::tc-1r"], &[]);
    let r = checked(&d, Profile::Development, &evidence(&d));
    let x = execution(&r, "t::tc-1r");
    assert_eq!((x.ended, x.reason.as_str(), x.run.as_deref()), (Ended::NotRun, "absent from the run", None));
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1R"), (Outcome::Gap, "TP-1 generic:t::tc-1r was not run: absent from the run"));
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1"), (Outcome::Gap, "generic:t::tc-1r was not run: absent from the run"));
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N").0, Outcome::Satisfied, "the one that ran is credited");
    assert_eq!(said(&r, "TR-R-06"), vec!["generic:t::tc-1r was not run: absent from the run"]);
    assert_eq!(r.exit, 3);
}

#[test]
fn a_case_is_run_only_when_every_execution_of_it_in_every_active_procedure_passed() {
    // TC-1N is exercised by TP-1 and by TP-2, which runs another test
    let body = format!("{}{}{}", the_requirements(), the_cases(), the_procedure("generic") + &tp_on("TP-2", "approved", "generic", &[("t::again", &["TC-1N"])]));
    let d = project(&toml_with("", GENERIC), &[("r/records.yaml", &body)]);
    let ev = evidence(&d);
    generic(&d, "all", &[rec("t::again", 1, "fail")]);
    let r = checked(&d, Profile::Development, &ev);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::Gap, "TP-2 generic:t::again failed"), "TP-1's pass does not cover for it");
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1").0, Outcome::Satisfied);
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-2"), (Outcome::Gap, "generic:t::again failed"));
    generic(&d, "all", &[rec("t::again", 1, "pass")]);
    let r = checked(&d, Profile::Development, &ev);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::Satisfied, "passed in TP-1, TP-2"));
}

/// TP-2 on `adapter`: it implements TC-1R and runs it in t::own, and t::stray
/// lists TC-1N as well, which it does not implement (TR-L-07).
fn stray_tp2(adapter: &str) -> String {
    let p = tp_on("TP-2", "approved", adapter, &[("t::own", &["TC-1R"]), ("t::stray", &["TC-1N"])]);
    assert!(p.contains("implements: [TC-1N, TC-1R]"));
    p.replace("implements: [TC-1N, TC-1R]", "implements: [TC-1R]")
}

/// An execution of a case its procedure does not implement is TR-L-07 and
/// runs nothing for that case, as in T1 (review of 23c9bba): it counts
/// neither for nor against the case's O-TC-RUN.
#[test]
fn an_execution_of_a_case_its_procedure_does_not_implement_counts_for_nothing_in_that_case() {
    let body = format!("{}{}{}", the_requirements(), the_cases(), the_procedure("generic") + &stray_tp2("generic"));
    let d = project(&toml_with("", GENERIC), &[("r/records.yaml", &body)]);
    let ev = evidence(&d);
    for (stray, ended) in [("fail", Ended::Fail), ("pass", Ended::Pass)] {
        generic(&d, "all", &[rec("t::own", 1, "pass"), rec("t::stray", 1, stray)]);
        let r = checked(&d, Profile::Development, &ev);
        assert_eq!(said(&r, "TR-L-07"), vec!["TP-2: an execution exercises TC-1N, which this procedure does not implement"]);
        assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::Satisfied, "passed in TP-1"), "t::stray {stray}ed, and is no run of TC-1N");
        assert_eq!(outcome(&r, "O-TC-RUN", "TC-1R"), (Outcome::Satisfied, "passed in TP-1, TP-2"), "the case TP-2 does implement");
        // the procedure stays open, and the execution is reported as what it came to
        assert_eq!(outcome(&r, "O-TP-CASES", "TP-2"), (Outcome::Gap, "executions exercise TC-1N, which it does not implement"));
        assert_eq!(outcome(&r, "O-TP-RUN", "TP-2").0, Outcome::Gap);
        assert_eq!(execution(&r, "t::stray").ended, ended);
        assert_ne!(r.exit, 0, "TR-L-07 is an error");
    }
}

/// The same for an entry that names no test: it leaves open the cases its
/// procedure implements, and no other.
#[test]
fn an_entry_that_names_no_test_leaves_open_only_the_cases_its_procedure_implements() {
    let nameless = stray_tp2("generic").replace("      - test: { adapter: generic, id: t::stray }\n        cases: [TC-1N]\n", "      - cases: [TC-1N]\n");
    assert!(nameless.ends_with("      - cases: [TC-1N]\n"), "{nameless}");
    let body = format!("{}{}{}", the_requirements(), the_cases(), the_procedure("generic") + &nameless);
    let d = project(&toml_with("", GENERIC), &[("r/records.yaml", &body)]);
    generic(&d, "all", &[rec("t::own", 1, "pass")]);
    let r = checked(&d, Profile::Development, &evidence(&d));
    assert_eq!(said(&r, "TR-L-07"), vec!["TP-2: an execution exercises TC-1N, which this procedure does not implement"]);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::Satisfied, "passed in TP-1"));
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-2").0, Outcome::Gap, "it is still owed a run of its own");
}

/// And what t::stray cites is not what the tests that execute TC-1N cite
/// (TR-R-03).
#[test]
fn the_requirements_cited_by_an_execution_of_a_case_its_procedure_does_not_implement_are_not_the_cases() {
    let body = format!("{}{}{}", the_requirements(), the_cases(), the_procedure("monarch") + &stray_tp2("monarch"));
    let d = project(&toml_with("", ""), &[("r/records.yaml", &body)]);
    let mut ev = evidence(&d);
    let mut tests = monarch_passing();
    tests[0] = monarch_test("t::tc-1n", "pass", &["HLR-7"], &["TC-1N"]);
    tests.push(monarch_test("t::own", "pass", &["HLR-1"], &["TC-1R"]));
    tests.push(monarch_test("t::stray", "pass", &["HLR-1"], &["TC-1N"]));
    monarch(&mut ev, OBJECT, tests, &[], json!([]));
    let r = checked(&d, Profile::Development, &ev);
    assert_eq!(said(&r, "TR-R-03"), vec!["TC-1N verifies HLR-1, and the tests that execute it cite HLR-7"]);
}

// =====================================================================
// The build a result is of
// =====================================================================

#[test]
fn a_result_counts_only_for_the_build_the_evidence_analysed() {
    let d = project_on("generic", "", GENERIC);
    let ev = evidence(&d);
    let run_of = |build: Value| {
        let mut lines = vec![header(&d, "r1", "all")];
        lines.extend(TESTS.iter().map(|(t, _)| json!({ "build": build, "attempt": 1, "test": t, "outcome": "pass" })));
        put(&d, "out/results.jsonl", &jsonl(&lines));
    };
    let credited = |ev: Option<&Evidence>, profile: Profile| check::run_on(&load(&d), profile, ev).unwrap();
    let not_bound = |r: &Report, why: &str| {
        assert_eq!(outcome(r, "O-TC-RUN", "TC-1N"), (Outcome::NotChecked, format!("its result is not bound to the analysed build: {why}").as_str()));
        assert_eq!(outcome(r, "O-TP-RUN", "TP-1").0, Outcome::NotChecked);
        assert_eq!(
            said(r, "TR-R-02"),
            vec![format!("4 of the 4 tests in generic results out/results.jsonl are not bound to the analysed build: {why}. They are not checked, and give no credit")]
        );
    };

    // the analysed object at its commit
    run_of(build_of(OBJECT, REV));
    assert_eq!(outcome(&credited(Some(&ev), Profile::Release), "O-TC-RUN", "TC-1N").0, Outcome::Satisfied);
    // an abbreviated commit names the same one
    run_of(build_of(OBJECT, &REV[..12]));
    assert_eq!(outcome(&credited(Some(&ev), Profile::Release), "O-TC-RUN", "TC-1N").0, Outcome::Satisfied);

    // another binary from the same commit: they cannot exchange credit
    run_of(build_of(OTHER, REV));
    let r = credited(Some(&ev), Profile::Development);
    not_bound(&r, "its executable bbbbbbbbbbbb is not the analysed object (aaaaaaaaaaaa)");
    assert_eq!((r.exit, r.errors, r.warnings), (0, 0, 1), "development: not checked, with a warning");
    let r = credited(Some(&ev), Profile::Release);
    assert_eq!((r.exit, r.errors), (3, 1), "release: TR-R-02 is an error");
    // and the run itself is shown as not this build's, in the report and in the summary
    assert_eq!((r.runs[0].unbound.as_deref(), r.runs[0].unbound_tests), (Some("its executable bbbbbbbbbbbb is not the analysed object (aaaaaaaaaaaa)"), 4));
    let text = check::render(&r);
    assert!(
        text.contains("TR-R-02")
            && text.contains(
                "generic out/results.jsonl · run r1 · 4 tests · every attempt reported · NOT BOUND: its executable bbbbbbbbbbbb is not the analysed object (aaaaaaaaaaaa)"
            ),
        "{text}"
    );
    assert!(!text.contains("· bound to the analysed build"), "{text}");

    // the analysed object, recorded against another commit
    run_of(build_of(OBJECT, &"f".repeat(40)));
    not_bound(&credited(Some(&ev), Profile::Development), &format!("its source revision {} is not the analysed one ({REV})", "f".repeat(40)));
    // six digits name no commit
    run_of(build_of(OBJECT, &REV[..6]));
    not_bound(&credited(Some(&ev), Profile::Development), &format!("its source revision 012345 is not the analysed one ({REV})"));
    // no revision at all
    run_of(json!({ "executable_sha256": OBJECT }));
    not_bound(&credited(Some(&ev), Profile::Development), "it records no source revision");
    // a name is not a digest
    run_of(build_of("app.elf", REV));
    not_bound(&credited(Some(&ev), Profile::Development), "its executable digest \"app.elf\" is not a SHA-256");

    // the right build, and evidence that cannot say which sources it analysed
    run_of(build_of(OBJECT, REV));
    let mut dirty = evidence(&d);
    dirty.provenance.source_revision.as_mut().unwrap().state = SourceState::Modified;
    not_bound(&credited(Some(&dirty), Profile::Development), "the analysed sources differ from their revision");
    let mut unknown = evidence(&d);
    unknown.provenance.source_revision.as_mut().unwrap().state = SourceState::Unknown("git status failed".into());
    not_bound(&credited(Some(&unknown), Profile::Development), "the analysed sources' revision is not established (git status failed)");
    let mut unversioned = evidence(&d);
    unversioned.provenance.source_revision = None;
    not_bound(&credited(Some(&unversioned), Profile::Development), "the evidence records no source revision");
    // a Subversion revision is a number in one repository, and a run names none
    let mut svn = evidence(&d);
    svn.provenance.source_revision = Some(SourceRevision {
        vcs: Vcs::Svn,
        id: Some(RevisionId { revision: "1234".into(), repository_uuid: Some("13f79535-47bb-0310-9956-ffa450edef68".into()), ..Default::default() }),
        state: SourceState::Clean,
        ..Default::default()
    });
    run_of(build_of(OBJECT, "1234"));
    not_bound(&credited(Some(&svn), Profile::Development), "the analysed sources are not at a Git commit, and a revision number alone names no repository");
    run_of(build_of(OBJECT, REV));
    let mut no_object = evidence(&d);
    no_object.provenance.inputs.clear();
    not_bound(&credited(Some(&no_object), Profile::Development), "the evidence records no analysed object");
    // and no evidence at all
    not_bound(&credited(None, Profile::Development), "no evidence was given to bind it to");

    // a file holding two builds: each record is credited to its own
    let mut lines = vec![header(&d, "r1", "all")];
    lines.extend(TESTS.iter().map(|(t, _)| json!({ "build": build_of(if *t == "t::tc-2r" { OTHER } else { OBJECT }, REV), "attempt": 1, "test": t, "outcome": "pass" })));
    put(&d, "out/results.jsonl", &jsonl(&lines));
    let r = credited(Some(&ev), Profile::Development);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N").0, Outcome::Satisfied);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-2R").0, Outcome::NotChecked);
    assert_eq!(said(&r, "TR-R-02").len(), 1);
    assert!(said(&r, "TR-R-02")[0].starts_with("1 of the 4 tests in generic results out/results.jsonl are not bound"));
    assert_eq!((r.runs[0].unbound.as_deref(), r.runs[0].unbound_tests), (None, 1));
    assert!(check::render(&r).contains("· bound to the analysed build, except 1 of its 4 tests"), "{}", check::render(&r));

    // one test, two builds, the analysed one among them: not one test's history
    let mut lines = vec![header(&d, "r1", "all")];
    lines.extend(TESTS.iter().map(|(t, _)| rec(t, 1, "pass")));
    lines.push(json!({ "build": build_of(OTHER, REV), "attempt": 2, "test": "t::tc-1n", "outcome": "pass" }));
    put(&d, "out/results.jsonl", &jsonl(&lines));
    let r = credited(Some(&ev), Profile::Development);
    let x = execution(&r, "t::tc-1n");
    assert_eq!((x.ended, x.reason.as_str()), (Ended::Conflict, "its records name more than one build"));
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N").0, Outcome::Gap);
    // the analysed build written two ways, its commit whole and abbreviated, is one build
    let mut lines = vec![header(&d, "r1", "all")];
    lines.extend(TESTS.iter().map(|(t, _)| rec(t, 1, "pass")));
    lines.push(json!({ "build": build_of(OBJECT, &REV[..12]), "attempt": 2, "test": "t::tc-1n", "outcome": "pass" }));
    put(&d, "out/results.jsonl", &jsonl(&lines));
    let r = credited(Some(&ev), Profile::Release);
    assert_eq!((execution(&r, "t::tc-1n").ended, outcome(&r, "O-TC-RUN", "TC-1N").0, r.exit), (Ended::Pass, Outcome::Satisfied, 0));
    // one test, two builds, neither the analysed one: not this build's
    let third = "c".repeat(64);
    let mut lines = vec![header(&d, "r1", "all")];
    lines.extend(TESTS[1..].iter().map(|(t, _)| rec(t, 1, "pass")));
    lines.extend([OTHER, third.as_str()].iter().map(|exe| json!({ "build": build_of(exe, REV), "test": "t::tc-1n", "outcome": "pass" })));
    put(&d, "out/results.jsonl", &jsonl(&lines));
    let r = credited(Some(&ev), Profile::Development);
    assert_eq!(
        outcome(&r, "O-TC-RUN", "TC-1N"),
        (Outcome::NotChecked, "its result is not bound to the analysed build: its records name more than one build, none of them the analysed one")
    );

    // a file that holds no result is a run of no build, and says so
    put(&d, "out/results.jsonl", &jsonl(&[header(&d, "r1", "all")]));
    let r = credited(Some(&ev), Profile::Development);
    assert_eq!((r.runs[0].unbound.as_deref(), r.runs[0].tests), (Some("it holds no result, and so names no build"), 0));
    assert_eq!(
        said(&r, "TR-R-02"),
        vec!["generic results out/results.jsonl are not bound to the analysed build: it holds no result, and so names no build. They are not checked, and give no credit"]
    );
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::NotChecked, "no result is bound to the analysed build: it holds no result, and so names no build"));
    // and a file all of whose results are another build's is not one a test is absent from
    run_of(build_of(OTHER, REV));
    let mut lines: Vec<Value> = std::fs::read_to_string(d.join("out/results.jsonl")).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    lines.pop();
    put(&d, "out/results.jsonl", &jsonl(&lines));
    let r = credited(Some(&ev), Profile::Development);
    let x = execution(&r, "t::tc-2r");
    assert_eq!(
        (x.ended, x.reason.as_str()),
        (Ended::NotChecked, "no result is bound to the analysed build: its executable bbbbbbbbbbbb is not the analysed object (aaaaaaaaaaaa)"),
        "not `not run`"
    );
}

#[test]
fn a_results_file_that_cannot_be_trusted_whole_is_refused_whole() {
    let d = project_on("generic", "", GENERIC);
    let ev = evidence(&d);
    let refused = |lines: Vec<Value>, says: &str| {
        put(&d, "out/results.jsonl", &jsonl(&lines));
        let r = checked(&d, Profile::Development, &ev);
        let found = said(&r, "TR-I-12");
        assert!(
            found.len() == 1 && found[0].starts_with("[trace.results] generic: out/results.jsonl is not read as butterfly-results/1: ") && found[0].contains(says),
            "{says}: {found:?}"
        );
        // nothing in it is credited, and nothing in it is called not run
        for (test, case) in TESTS {
            let x = execution(&r, test);
            assert_eq!(x.ended, Ended::NotChecked, "{says}");
            assert!(x.reason.starts_with("its results could not be read (out/results.jsonl: "), "{}", x.reason);
            assert_eq!(row(&r, "O-TC-RUN", case).outcome, Outcome::NotChecked);
        }
        assert!(r.runs.is_empty());
        assert_eq!(r.exit, 3, "an unreadable input fails the check");
    };
    let passing: Vec<Value> = TESTS.iter().map(|(t, _)| rec(t, 1, "pass")).collect();
    let with = |extra: Value| {
        let mut l = vec![header(&d, "r1", "all")];
        l.extend(passing.clone());
        l.push(extra);
        l
    };
    // a record that carries no build
    refused(with(json!({ "test": "t::extra", "outcome": "pass" })), "line 6 carries no build, so which build it is a result of is not recorded");
    refused(with(json!({ "build": build_of(OBJECT, REV), "test": "t::extra", "outcome": "passed" })), "line 6: outcome \"passed\" is not one of pass, fail, error, skip");
    refused(with(json!({ "build": build_of(OBJECT, REV), "test": "t::extra", "outcome": "pass", "attempt": 0 })), "line 6: attempts are numbered from 1");
    refused(with(json!({ "build": build_of(OBJECT, REV), "test": " ", "outcome": "pass" })), "line 6 names no test");
    refused(with(json!({ "build": build_of(OBJECT, REV), "test": "t::extra", "outcome": "pass", "verdict": "pass" })), "line 6 is not a result record");
    refused(with(json!({ "build": build_of(OBJECT, REV), "run": "r2", "test": "t::extra", "outcome": "pass" })), "line 6 is a record of run \"r2\", in the file of run \"r1\"");
    refused(
        with(json!({ "build": build_of(OBJECT, REV), "test": "t::extra", "outcome": "pass", "case_sha256": "c".repeat(64) })),
        "line 6: versions are recorded once for the run, as `procedure_versions` and `case_versions` in the header line",
    );
    refused(
        with(json!({ "build": build_of(OBJECT, REV), "test": "t::extra", "outcome": "fail", "disposition": { "explanation": "", "reviewer": "r", "date": "2026-12-01" } })),
        "line 6: a disposition gives its explanation, its reviewer and its date (its explanation is blank)",
    );
    refused(
        with(json!({ "build": build_of(OBJECT, REV), "test": "t::extra", "outcome": "fail", "disposition": { "explanation": "x", "reviewer": "r", "date": "someday" } })),
        "line 6: a disposition gives its explanation, its reviewer and its date (its date \"someday\" is not a calendar date YYYY-MM-DD)",
    );
    // a header that is not one
    refused(passing.clone(), "line 1 is not a butterfly-results/1 header");
    refused(vec![json!({ "schema": "butterfly-results/2", "run_id": "r1" })], "its schema is \"butterfly-results/2\", not butterfly-results/1");
    refused(vec![json!({ "schema": "butterfly-results/1", "run_id": " " })], "its run_id is empty");
    refused(vec![json!({ "schema": "butterfly-results/1", "run_id": "r".repeat(201) })], "its run_id is longer than 200 characters");
    refused(vec![json!({ "schema": "butterfly-results/1", "run_id": "r1", "case_versions": { "TC-1N": "v2" } })], "case_versions: TC-1N = \"v2\" is not a SHA-256 digest");
    refused(vec![], "it is empty");

    // a record of the right run, naming it, is read
    let mut named = with(json!({ "build": build_of(OBJECT, REV), "run": "r1", "test": "t::extra", "outcome": "skip" }));
    named.insert(1, json!({ "build": build_of(OBJECT, REV), "run": "r1", "attempt": 1, "test": "t::tc-1n", "outcome": "pass" }));
    put(&d, "out/results.jsonl", &jsonl(&named));
    let r = checked(&d, Profile::Development, &ev);
    assert_eq!((r.exit, said(&r, "TR-I-12").len()), (0, 0), "{}", check::render(&r));

    // a byte-order mark is not content
    put(&d, "out/results.jsonl", &format!("\u{feff}{}", jsonl(&named)));
    assert_eq!(checked(&d, Profile::Development, &ev).exit, 0);
    // a version written twice is not the last one written
    let (a, b) = ("a".repeat(64), "b".repeat(64));
    put(&d, "out/results.jsonl", &format!("{{\"schema\":\"butterfly-results/1\",\"run_id\":\"r1\",\"case_versions\":{{\"TC-1N\":\"{a}\",\"TC-1N\":\"{b}\"}}}}\n"));
    assert!(said(&checked(&d, Profile::Development, &ev), "TR-I-12")[0].contains("line 1 is not a butterfly-results/1 header: TC-1N is written twice"));

    // a file that is not there yet is evidence not yet supplied
    std::fs::remove_file(d.join("out/results.jsonl")).unwrap();
    let r = checked(&d, Profile::Development, &ev);
    assert_eq!(said(&r, "TR-I-09"), vec!["[trace.results] generic: out/results.jsonl is not there, so the results it was meant to bring in are absent"]);
    let x = execution(&r, "t::tc-1n");
    assert_eq!((x.ended, x.reason.as_str()), (Ended::NotChecked, "its results could not be read (out/results.jsonl is not there)"));
    assert_eq!((r.exit, r.errors, r.warnings), (0, 0, 1), "development passes, and says what it did not check: {}", check::render(&r));
    let r = checked(&d, Profile::Release, &ev);
    assert_eq!((r.exit, r.errors), (3, 1), "release does not");
    // one that is there and cannot be read is broken, under either profile
    std::fs::create_dir(d.join("out/results.jsonl")).unwrap();
    let r = checked(&d, Profile::Development, &ev);
    assert!(
        said(&r, "TR-I-12")[0].starts_with("[trace.results] generic: out/results.jsonl cannot be read, so the results it was meant to bring in are absent: "),
        "{:?}",
        said(&r, "TR-I-12")
    );
    assert_eq!((said(&r, "TR-I-09").len(), r.exit), (0, 3));
}

#[test]
fn a_test_that_two_runs_of_the_build_report_is_credited_from_neither() {
    let d = project_on("generic", "", "[trace.results]\ngeneric = [\"out/a.jsonl\", \"out/b.jsonl\"]\n");
    let ev = evidence(&d);
    let file = |name: &str, run: &str, tests: &[&str]| {
        let mut lines = vec![header(&d, run, "all")];
        lines.extend(tests.iter().map(|t| rec(t, 1, "pass")));
        put(&d, name, &jsonl(&lines));
    };
    // a run in two files, each test in one of them
    file("out/a.jsonl", "r1", &["t::tc-1n", "t::tc-1r"]);
    file("out/b.jsonl", "r2", &["t::tc-2n", "t::tc-2r"]);
    let r = checked(&d, Profile::Release, &ev);
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1"), (Outcome::Satisfied, "4 of 4 executions passed in run r1, r2"));
    assert_eq!(r.exit, 0, "{}", check::render(&r));
    // one test in both: which run is the build's is not established
    file("out/b.jsonl", "r2", &["t::tc-1n", "t::tc-2n", "t::tc-2r"]);
    let r = checked(&d, Profile::Development, &ev);
    let x = execution(&r, "t::tc-1n");
    let both = "2 runs of this build report it (r1 in out/a.jsonl, r2 in out/b.jsonl), so which is the one to credit is not established";
    assert_eq!((x.ended, x.reason.as_str()), (Ended::Conflict, both));
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N").0, Outcome::Gap);
    assert_eq!(result_codes(&r), vec!["TR-R-04"]);

    // The second run reports it failed, for this build. A record of another
    // build beside that one does not take the failure out of the count.
    let mut lines = vec![header(&d, "r2", "all"), rec("t::tc-1n", 1, "fail"), json!({ "build": build_of(OTHER, REV), "attempt": 2, "test": "t::tc-1n", "outcome": "pass" })];
    lines.extend(["t::tc-2n", "t::tc-2r"].iter().map(|t| rec(t, 1, "pass")));
    put(&d, "out/b.jsonl", &jsonl(&lines));
    let r = checked(&d, Profile::Development, &ev);
    let x = execution(&r, "t::tc-1n");
    assert_eq!((x.ended, x.reason.as_str()), (Ended::Conflict, both), "the first run's pass is not credited over it");
    assert_eq!((outcome(&r, "O-TC-RUN", "TC-1N").0, r.exit), (Outcome::Gap, 3));
}

// =====================================================================
// The version a result is of
// =====================================================================

#[test]
fn a_result_counts_only_for_the_version_of_its_case_and_procedure_that_ran() {
    let d = project_on("generic", "", GENERIC);
    let ev = evidence(&d);
    generic(&d, "all", &[]); // records the versions as they stand
    let satisfied = |r: &Report, case: &str| outcome(r, "O-TC-RUN", case).0 == Outcome::Satisfied;
    assert!(satisfied(&checked(&d, Profile::Release, &ev), "TC-1N"));

    // TC-1N's expected result changes: its result is of a case that no longer exists
    let edit = |from: &str, to: &str| put(&d, "r/records.yaml", &records_on("generic").replacen(from, to, 1));
    edit("expected: e", "expected: e, within 1 ms");
    let r = checked(&d, Profile::Development, &ev);
    let (o, why) = outcome(&r, "O-TC-RUN", "TC-1N");
    assert_eq!(o, Outcome::Gap);
    assert!(why.starts_with("TP-1 generic:t::tc-1n stale result: TC-1N is not the version run r1 ran ("), "{why}");
    assert!(satisfied(&r, "TC-1R") && satisfied(&r, "TC-2N"), "the other cases ran as they are");
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1").0, Outcome::Gap, "the procedure's run is no longer of its cases");
    assert_eq!(result_codes(&r), vec!["TR-C-02"]);
    assert!(said(&r, "TR-C-02")[0].starts_with("generic:t::tc-1n: stale result: TC-1N is not the version run r1 ran"));
    let x = execution(&r, "t::tc-1n");
    assert_eq!((x.ended, x.currency.len()), (Ended::Pass, 1), "the test passed; what it passed is not today's case");
    assert_eq!(r.exit, 3);

    // the procedure's steps change: every result of it is stale
    edit("steps: run it", "steps: run it twice");
    let r = checked(&d, Profile::Development, &ev);
    for (_, case) in TESTS {
        let (o, why) = outcome(&r, "O-TC-RUN", case);
        assert!(o == Outcome::Gap && why.contains("stale result: TP-1 is not the version run r1 ran"), "{case}: {why}");
    }
    assert_eq!(result_codes(&r), vec!["TR-C-02"; 4]);

    // a link is part of what a record says
    edit("verifies: [HLR-1]", "verifies: [LLR-1]");
    assert_eq!(outcome(&checked(&d, Profile::Development, &ev), "O-TC-RUN", "TC-1N").0, Outcome::Gap);

    // what is not the version: layout, a comment, the order of the keys, the status
    let body = records_on("generic").replace("    purpose: p\n    inputs: i\n", "    inputs:    i\n    purpose: p\n").replacen(
        "  - id: TC-1N\n    status: approved\n",
        "  # reviewed in the lab\n  - id: TC-1N\n    status: verified\n    owner: someone\n",
        1,
    );
    assert_ne!(body, records_on("generic"));
    put(&d, "r/records.yaml", &body);
    let r = checked(&d, Profile::Release, &ev);
    assert!(TESTS.iter().all(|(_, c)| satisfied(&r, c)), "{}", check::render(&r));
    assert_eq!(r.exit, 0);

    // a run that did not record the versions is not checked against them
    put(&d, "r/records.yaml", &records_on("generic"));
    let mut bare = header(&d, "r1", "all");
    bare.as_object_mut().unwrap().retain(|k, _| !k.ends_with("_versions"));
    let mut lines = vec![bare];
    lines.extend(TESTS.iter().map(|(t, _)| rec(t, 1, "pass")));
    put(&d, "out/results.jsonl", &jsonl(&lines));
    let r = checked(&d, Profile::Release, &ev);
    let both = "procedure version at run time not recorded; case version at run time not recorded";
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::NotChecked, both));
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1"), (Outcome::NotChecked, both));
    assert_eq!(r.exit, 3, "release does not pass on a run of no known version");
    assert_eq!(checked(&d, Profile::Development, &ev).exit, 0);

    // a recorded digest that is simply another one
    let mut wrong = header(&d, "r1", "all");
    wrong["case_versions"]["TC-2R"] = json!("d".repeat(64));
    lines[0] = wrong;
    put(&d, "out/results.jsonl", &jsonl(&lines));
    let r = checked(&d, Profile::Development, &ev);
    assert!(outcome(&r, "O-TC-RUN", "TC-2R").1.contains("stale result: TC-2R is not the version run r1 ran (dddddddddddd then, "));
    assert!(satisfied(&r, "TC-2N"));
}

#[test]
fn the_version_is_what_the_record_says_and_not_how_it_is_written() {
    let digests = |body: &str| {
        let d = project(&toml_with("", ""), &[("r/records.yaml", body)]);
        versions(&d)
    };
    let base = records_on("generic");
    let now = digests(&base);
    assert_eq!(now.case_versions.keys().collect::<Vec<_>>(), ["TC-1N", "TC-1R", "TC-2N", "TC-2R"]);
    assert_eq!(now.procedure_versions.keys().collect::<Vec<_>>(), ["TP-1"]);
    assert!(now.case_versions.values().chain(now.procedure_versions.values()).all(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit())));
    // four cases that differ only by ID and links are four versions
    assert_eq!(now.case_versions.values().collect::<std::collections::BTreeSet<_>>().len(), 4);

    // every field §5.2 gives a case or a procedure, and every link, is in it
    let changed = |from: &str, to: &str| {
        let body = base.replacen(from, to, 1);
        assert_ne!(body, base, "{from}");
        digests(&body)
    };
    for (from, to) in [
        ("purpose: p", "purpose: q"),
        ("inputs: i", "inputs: j"),
        ("conditions: none", "conditions: powered"),
        ("expected: e", "expected: f"),
        ("pass_criteria: c", "pass_criteria: d"),
        ("verifies: [HLR-1]", "verifies: [HLR-1, LLR-1]"),
    ] {
        let then = changed(from, to);
        assert_ne!(then.case_versions["TC-1N"], now.case_versions["TC-1N"], "{from}");
        assert_eq!(then.case_versions["TC-2R"], now.case_versions["TC-2R"], "{from}: only the case edited");
        assert_eq!(then.procedure_versions, now.procedure_versions, "{from}: a case is not its procedure");
    }
    assert_ne!(changed("robustness: invalid-input", "robustness: boundary").case_versions["TC-1R"], now.case_versions["TC-1R"]);
    for (from, to) in [
        ("steps: run it", "steps: run them"),
        ("environment: host", "environment: target"),
        ("evaluation: verdict per test", "evaluation: by review"),
        ("id: t::tc-1n }", "id: t::tc-1n-v2 }"),
        ("adapter: generic, id: t::tc-2r", "adapter: junit, id: t::tc-2r"),
        ("        cases: [TC-1N]", "        cases: [TC-1N, TC-1R]"),
    ] {
        let then = changed(from, to);
        assert_ne!(then.procedure_versions["TP-1"], now.procedure_versions["TP-1"], "{from}");
        assert_eq!(then.case_versions, now.case_versions, "{from}: a procedure is not its cases");
    }

    // and nothing else is: the status, a field §5.2 does not give it, the
    // order of the keys, of the executions and of a link's IDs, the layout
    let rewritten = base
        .replace("status: approved", "status: verified")
        .replace("    purpose: p\n    inputs: i\n", "    inputs:   i\n\n    reviewer: someone\n    purpose: p\n")
        .replace("implements: [TC-1N, TC-1R, TC-2N, TC-2R]", "implements: [TC-2R, TC-2N, TC-1R, TC-1N]")
        .replace(
            "      - test: { adapter: generic, id: t::tc-1n }\n        cases: [TC-1N]\n      - test: { adapter: generic, id: t::tc-1r }\n        cases: [TC-1R]\n",
            "      - cases: [TC-1R]\n        test: { id: t::tc-1r, adapter: generic }\n      - test: { adapter: generic, id: t::tc-1n }\n        cases: [TC-1N]\n",
        );
    assert_ne!(rewritten, base);
    assert_eq!(digests(&format!("# a comment\n{rewritten}")), now);
    // a retired record has no version to run
    let retired = digests(&base.replacen("  - id: TC-2R\n    status: approved", "  - id: TC-2R\n    status: obsolete", 1));
    assert!(!retired.case_versions.contains_key("TC-2R"));
}

// =====================================================================
// JUnit
// =====================================================================

#[test]
fn a_junit_report_is_bound_by_its_run_manifest_and_by_nothing_else() {
    let d = project_on("junit", "", JUNIT);
    let ev = evidence(&d);
    let xml = junit_with(&[]);

    // the report with the manifest CI wrote for it
    junit(&d, &xml, Some("all"));
    let r = checked(&d, Profile::Release, &ev);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::Satisfied, "passed in TP-1"));
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1"), (Outcome::Satisfied, "4 of 4 executions passed in run ci-42"));
    assert_eq!((r.exit, r.errors, r.warnings), (0, 0, 0), "{}", check::render(&r));
    let run = &r.runs[0];
    assert_eq!((run.adapter, run.id.as_str(), run.input.as_str(), run.unbound.as_deref()), ("junit", "ci-42", "out/junit.xml", None));
    assert_eq!(run.manifest.as_ref().map(|m| m.path.as_str()), Some("out/run.json"));
    assert_eq!(run.sha256, sha(&xml));

    let unbound = |r: &Report, why: &str| {
        assert_eq!(outcome(r, "O-TC-RUN", "TC-1N"), (Outcome::NotChecked, format!("its result is not bound to the analysed build: {why}").as_str()));
        assert_eq!(said(r, "TR-R-02"), vec![format!("junit results out/junit.xml are not bound to the analysed build: {why}. They are not checked, and give no credit")]);
        assert_eq!(r.runs[0].unbound.as_deref(), Some(why));
        assert!(check::render(r).contains(&format!("NOT BOUND: {why}")), "{}", check::render(r));
    };
    // the report is rewritten after the manifest was: the manifest is of another
    let edited = junit_with(&[("t::tc-1n", &testcase("t::tc-1n", "<system-out>rerun</system-out>"))]);
    put(&d, "out/junit.xml", &edited);
    unbound(&checked(&d, Profile::Development, &ev), &format!("its run manifest is for another report ({}, and this one is {})", &sha(&xml)[..12], &sha(&edited)[..12]));
    // another binary's run
    let mut m = manifest(&d, &edited, Some("all"));
    m["executable_sha256"] = json!(OTHER);
    put(&d, "out/run.json", &m.to_string());
    unbound(&checked(&d, Profile::Development, &ev), "its executable bbbbbbbbbbbb is not the analysed object (aaaaaaaaaaaa)");
    // a manifest that is not one
    put(&d, "out/run.json", "{ \"schema\": \"butterfly-run/1\" }");
    let r = checked(&d, Profile::Development, &ev);
    unbound(&r, "its run manifest cannot be read");
    assert!(said(&r, "TR-I-12")[0].starts_with("[trace.results] junit: out/run.json is not a butterfly-run/1 run manifest: missing field"), "{:?}", said(&r, "TR-I-12"));
    let mut m = manifest(&d, &edited, Some("all"));
    m["schema"] = json!("butterfly-run/2");
    put(&d, "out/run.json", &m.to_string());
    assert!(said(&checked(&d, Profile::Development, &ev), "TR-I-12")[0].contains("its schema is \"butterfly-run/2\", not butterfly-run/1"));
    // a manifest that is named and is not there
    std::fs::remove_file(d.join("out/run.json")).unwrap();
    let r = checked(&d, Profile::Development, &ev);
    assert_eq!(said(&r, "TR-I-09"), vec!["[trace.results] junit: out/run.json is not there, so the results it was meant to bring in are absent"]);
    unbound(&r, "its run manifest is not there");
    assert!(said(&r, "TR-I-12").is_empty(), "one finding for one file");
    assert_eq!((r.exit, r.errors), (0, 0), "not yet supplied: development passes");
    assert_eq!(checked(&d, Profile::Release, &ev).exit, 3);

    // and a report with no manifest named at all
    let bare = project_on("junit", "", "[trace.results]\njunit = [{ report = \"out/junit.xml\" }]\n");
    put(&bare, "out/junit.xml", &xml);
    let r = checked(&bare, Profile::Development, &evidence(&bare));
    unbound(&r, "it has no run manifest, and JUnit XML does not say which build it ran");
    assert_eq!(r.exit, 0);
    assert_eq!(checked(&bare, Profile::Release, &evidence(&bare)).exit, 3, "never credited");
}

#[test]
fn a_junit_tests_identity_attempts_and_outcome_are_the_adapters_own_rules() {
    let t = "t::tc-1n";
    // what the report says of t::tc-1n, the manifest's `attempts`, and what
    // that comes to under each retries setting
    let came_to = |retries: &str, attempts: Option<&str>, inner: &str| {
        let d = project_on("junit", &format!("retries = \"{retries}\"\n"), JUNIT);
        junit(&d, &junit_with(&[(t, inner)]), attempts);
        let r = checked(&d, Profile::Development, &evidence(&d));
        let x = execution(&r, t);
        (x.ended, x.reason.clone(), row(&r, "O-TC-RUN", "TC-1N").outcome)
    };
    let fail = testcase(t, "<failure message=\"expected 3\"/>");
    let pass = testcase(t, "");

    // identity is classname::name, exactly
    assert_eq!(came_to("all", Some("all"), &pass), (Ended::Pass, "passed".into(), Outcome::Satisfied));
    assert_eq!(came_to("all", Some("all"), "<testcase classname=\"t\" name=\"tc-1N\"/>").0, Ended::NotRun, "a name is matched exactly");
    assert_eq!(came_to("all", Some("all"), "<testcase name=\"t::tc-1n\"/>").0, Ended::Pass, "no classname: the name alone");
    assert_eq!(came_to("all", Some("all"), "<testcase classname=\"x\" name=\"tc-1n\"/>"), (Ended::NotRun, "absent from the run".into(), Outcome::Gap));

    // outcome
    assert_eq!(came_to("all", Some("all"), &fail), (Ended::Fail, "failed: expected 3".into(), Outcome::Gap));
    assert_eq!(came_to("all", Some("all"), &testcase(t, "<error type=\"Segv\"/>")), (Ended::Fail, "failed: Segv".into(), Outcome::Gap));
    assert_eq!(came_to("all", Some("all"), &testcase(t, "<skipped message=\"disabled\"/>")), (Ended::NotRun, "skipped: disabled".into(), Outcome::Gap));
    assert_eq!(came_to("all", Some("all"), "<testcase classname=\"t\" name=\"tc-1n\" status=\"notrun\"/>").0, Ended::NotRun);
    let (ended, why, _) = came_to("all", Some("all"), &testcase(t, "<aborted/>"));
    assert_eq!((ended, why.as_str()), (Ended::NotRun, "its outcome is not one this reads (<aborted> is not an element this reads)"), "what is not understood is no pass");
    assert_eq!(
        came_to("all", Some("all"), "<testcase classname=\"t\" name=\"tc-1n\" status=\"executed\"/>").1,
        "its outcome is not one this reads (status=\"executed\" is not an outcome this reads)"
    );
    assert_eq!(came_to("all", Some("all"), &testcase(t, "<properties><property name=\"k\" value=\"v\"/></properties><system-out>ok</system-out><system-err/>")).0, Ended::Pass);

    // attempts: a manifest that does not say is read as final-only
    assert_eq!(came_to("all", None, &pass), (Ended::NotChecked, "attempt history not recorded".into(), Outcome::NotChecked));
    assert_eq!(came_to("last", None, &pass).0, Ended::Pass);
    assert_eq!(came_to("all", Some("none-allowed"), &pass).0, Ended::Pass);
    // a rerun the report shows inside the test case
    let flaky = testcase(t, "<flakyFailure message=\"first try\"/>");
    assert_eq!(came_to("all", Some("all"), &flaky), (Ended::Flaky, "failed on attempt 1, and passed on attempt 2".into(), Outcome::Gap));
    assert_eq!(came_to("last", Some("all"), &flaky), (Ended::PassAfterRetry, "passed on attempt 2, after failing on attempt 1".into(), Outcome::Satisfied));
    assert_eq!(came_to("all", None, &flaky).0, Ended::Flaky, "an earlier failure shown is one known");
    assert_eq!(came_to("all", Some("none-allowed"), &flaky).0, Ended::Conflict, "a run that allowed no retry, showing one");
    assert_eq!(came_to("all", Some("all"), &testcase(t, "<failure/><rerunFailure/>")).0, Ended::Fail);
    // a test case written twice is its attempts only where the run says it reports every attempt
    let twice = format!("{fail}{pass}");
    assert_eq!(came_to("all", Some("all"), &twice).0, Ended::Flaky);
    assert_eq!(came_to("last", Some("all"), &twice).0, Ended::PassAfterRetry);
    assert_eq!(came_to("last", None, &twice), (Ended::Conflict, "it is reported 2 times, in a run that does not say it reports every attempt".into(), Outcome::Gap));
    assert_eq!(came_to("last", Some("none-allowed"), &twice).0, Ended::Conflict);
    // an attempt whose outcome is not read, or that was skipped, is one that did not pass
    let unread_then_pass = format!("<testcase classname=\"t\" name=\"tc-1n\" status=\"executed\"/>{pass}");
    assert_eq!(came_to("all", Some("all"), &unread_then_pass), (Ended::Flaky, "had an outcome this does not read on attempt 1, and passed on attempt 2".into(), Outcome::Gap));
    assert_eq!(
        came_to("last", Some("all"), &unread_then_pass),
        (Ended::PassAfterRetry, "passed on attempt 2, after an outcome this does not read on attempt 1".into(), Outcome::Satisfied)
    );
    let skipped_then_pass = format!("{}{pass}", testcase(t, "<skipped/>"));
    assert_eq!(came_to("all", Some("all"), &skipped_then_pass), (Ended::Flaky, "was skipped on attempt 1, and passed on attempt 2".into(), Outcome::Gap));
    assert_eq!(came_to("all", Some("all"), &format!("{pass}{pass}")), (Ended::Pass, "passed".into(), Outcome::Satisfied), "every attempt passed");
    // two suites holding one identity are two tests under one name
    let d = project_on("junit", "retries = \"last\"\n", JUNIT);
    let xml = format!(
        "<testsuites><testsuite name=\"a\">{}</testsuite><testsuite name=\"b\">{pass}</testsuite></testsuites>",
        junit_with(&[(t, &fail)]).split("<testsuite name=\"s\">").nth(1).unwrap().split("</testsuite>").next().unwrap()
    );
    junit(&d, &xml, Some("all"));
    let r = checked(&d, Profile::Development, &evidence(&d));
    assert_eq!((execution(&r, t).ended, execution(&r, t).reason.as_str()), (Ended::Conflict, "more than one test suite holds a test of this identity (among them b)"));

    // A report that contradicts itself is read for what its test cases show
    // of themselves, and gives no pass.
    let d = project_on("junit", "", JUNIT);
    let one = |suite: &str, inside: &str| format!("<testsuite name=\"s\"{suite}>{inside}<testcase classname=\"t\" name=\"tc-1n\"/></testsuite>");
    for (contradictory, says) in [
        (one(" failures=\"1\"", ""), "suite s declares 1 failures and errors, and the test cases under it show 0"),
        (one(" failures=\"18446744073709551615\" errors=\"1\"", ""), "suite s declares 18446744073709551616 failures and errors, and the test cases under it show 0"),
        (format!("<testsuites errors=\"1\">{}</testsuites>", one("", "")), "suite (unnamed) declares 1 failures and errors, and the test cases under it show 0"),
        (one(" skipped=\"1\"", ""), "suite s declares 1 tests skipped or disabled, and the test cases under it show 0"),
        (one(" disabled=\"1\"", ""), "suite s declares 1 tests skipped or disabled, and the test cases under it show 0"),
        (format!("<testsuites disabled=\"1\">{}</testsuites>", one("", "")), "suite (unnamed) declares 1 tests skipped or disabled, and the test cases under it show 0"),
        (one("", "<error message=\"setup failed\"/>"), "suite s reports <error> of its own, outside any test case"),
        (one("", "<skipped/>"), "suite s reports <skipped> of its own, outside any test case"),
        (one("", "<aborted/>"), "suite s holds <aborted> outside any test case, which is not an element this reads"),
    ] {
        junit(&d, &contradictory, Some("all"));
        let r = checked(&d, Profile::Development, &evidence(&d));
        assert_eq!(
            said(&r, "TR-I-12"),
            vec![format!("[trace.results] junit: out/junit.xml contradicts itself, so no test case of it that states no outcome is read as having passed: {says}")]
        );
        let x = execution(&r, t);
        assert_eq!((x.ended, x.reason.clone()), (Ended::NotRun, format!("its outcome is not one this reads (it shows none; {says})")), "{says}");
        assert_eq!((row(&r, "O-TC-RUN", "TC-1N").outcome, r.runs.len(), r.exit), (Outcome::Gap, 1, 3), "{says}");
        assert_eq!(r.runs[0].contradiction.as_deref(), Some(says));
    }
    // A report that cannot be read is not read at all: one that is not XML,
    // brings a DTD, is not a report of test suites, or counts in words.
    let crowded =
        format!("<testsuite name=\"s\"><properties{}/><testcase classname=\"t\" name=\"tc-1n\"/></testsuite>", (0..100).map(|i| format!(" a{i}=\"\"")).collect::<String>());
    for (bad, says) in [
        ("{}", "it is not XML this reads"),
        (crowded.as_str(), "it is not XML this reads: an element with more than 64 attributes"),
        ("<testsuite name=\"s\" failures=\"1.0\"><testcase classname=\"t\" name=\"tc-1n\"/></testsuite>", "suite s declares failures=\"1.0\", which is not a count"),
        ("<testsuite name=\"s\" skipped=\"true\"><testcase classname=\"t\" name=\"tc-1n\"/></testsuite>", "suite s declares skipped=\"true\", which is not a count"),
        ("<testsuite name=\"s\"><group><testcase classname=\"t\" name=\"tc-1n\"/></group></testsuite>", "it holds a <testcase> inside <group>, where no test suite holds it"),
        ("<!DOCTYPE t [<!ENTITY x \"y\">]><testsuite name=\"s\"><testcase name=\"&x;\"/></testsuite>", "it is not XML this reads"),
        ("<html/>", "its root element is <html>, not <testsuites> or <testsuite>"),
        ("<testsuite name=\"s\"><testcase classname=\"t\"/></testsuite>", "suite s holds a test case with no name"),
    ] {
        junit(&d, bad, Some("all"));
        let r = checked(&d, Profile::Development, &evidence(&d));
        let found = said(&r, "TR-I-12");
        assert!(found.len() == 1 && found[0].starts_with("[trace.results] junit: out/junit.xml is not read as a JUnit report: ") && found[0].contains(says), "{says}: {found:?}");
        assert!(execution(&r, t).reason.starts_with("its results could not be read (out/junit.xml: "), "{says}");
        assert_eq!((execution(&r, t).ended, r.runs.len(), r.exit), (Ended::NotChecked, 0, 3), "{says}");
    }
    // one identity spelt by two class and name pairs is two tests under one name
    let d = project(&toml_with("retries = \"last\"\n", JUNIT), &[("r/records.yaml", &records_on("junit").replace("id: t::tc-1n }", "id: a::b::c }"))]);
    junit(&d, &junit_with(&[(t, "<testcase classname=\"a::b\" name=\"c\"><failure/></testcase><testcase classname=\"a\" name=\"b::c\"/>")]), Some("all"));
    let r = checked(&d, Profile::Development, &evidence(&d));
    assert_eq!((execution(&r, "a::b::c").ended, execution(&r, "a::b::c").reason.as_str()), (Ended::Conflict, "2 tests of different class and name spell this identity"));
}

#[test]
fn under_retries_all_the_release_gate_credits_a_pass_only_where_every_attempt_passed() {
    let t = "t::tc-1n";
    // what release makes of the test's case and procedure, and what the test came to
    let released = |r: &Report| (r.exit, row(r, "O-TC-RUN", "TC-1N").outcome, row(r, "O-TP-RUN", "TP-1").outcome, execution(r, t).ended);

    // a complete history, `retries = all` being the default
    let generic_run = |records: &[Value]| {
        let d = project_on("generic", "", GENERIC);
        generic(&d, "all", records);
        checked(&d, Profile::Release, &evidence(&d))
    };
    assert_eq!(released(&generic_run(&[rec(t, 1, "pass"), rec(t, 2, "pass")])), (0, Outcome::Satisfied, Outcome::Satisfied, Ended::Pass), "passed, then passed");
    let r = generic_run(&[rec(t, 1, "skip"), rec(t, 2, "pass")]);
    assert_eq!(released(&r), (3, Outcome::Gap, Outcome::Gap, Ended::Flaky), "skipped, then passed:\n{}", check::render(&r));
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1").1, "generic:t::tc-1n is flaky: was skipped on attempt 1, and passed on attempt 2");
    // the other three executions are credited as before
    assert_eq!((r.counts.gap, r.failed_obligations), (2, 2), "{}", check::render(&r));

    // JUnit: the test case written twice, in a run that says it reports every attempt
    let junit_run = |attempts: &str| {
        let d = project_on("junit", "", JUNIT);
        junit(&d, &junit_with(&[(t, attempts)]), Some("all"));
        checked(&d, Profile::Release, &evidence(&d))
    };
    let pass = testcase(t, "");
    assert_eq!(released(&junit_run(&format!("{pass}{pass}"))), (0, Outcome::Satisfied, Outcome::Satisfied, Ended::Pass), "passed, then passed");
    for (earlier, says) in [
        ("<testcase classname=\"t\" name=\"tc-1n\" status=\"executed\"/>".to_string(), "had an outcome this does not read on attempt 1"),
        (testcase(t, "<wibble/>"), "had an outcome this does not read on attempt 1"),
        (testcase(t, "<skipped/>"), "was skipped on attempt 1"),
        ("<testcase classname=\"t\" name=\"tc-1n\" status=\"notrun\"/>".to_string(), "was skipped on attempt 1"),
    ] {
        let r = junit_run(&format!("{earlier}{pass}"));
        assert_eq!(released(&r), (3, Outcome::Gap, Outcome::Gap, Ended::Flaky), "{says}:\n{}", check::render(&r));
        assert_eq!(execution(&r, t).reason, format!("{says}, and passed on attempt 2"));
        assert_eq!(said(&r, "TR-R-05"), vec![format!("junit:t::tc-1n is flaky: {says}, and passed on attempt 2")]);
    }
}

#[test]
fn a_report_that_says_tests_were_skipped_and_not_which_gives_no_pass() {
    let d = project_on("junit", "", JUNIT);
    let ev = evidence(&d);
    let suite = |counts: &str, skipped: &[&str]| {
        let cases: String = TESTS.iter().map(|(t, _)| testcase(t, if skipped.contains(t) { "<skipped/>" } else { "" })).collect();
        format!("<?xml version=\"1.0\"?>\n<testsuites><testsuite name=\"s\" {counts}>{cases}</testsuite></testsuites>\n")
    };

    // four tests, four declared skipped, and four test cases that show no outcome
    junit(&d, &suite("tests=\"4\" skipped=\"4\"", &[]), Some("all"));
    let why = "suite s declares 4 tests skipped or disabled, and the test cases under it show 0";
    for profile in [Profile::Development, Profile::Release] {
        let r = checked(&d, profile, &ev);
        for (test, case) in TESTS {
            let x = execution(&r, test);
            assert_eq!((x.ended, x.reason.clone(), x.credit), (Ended::NotRun, format!("its outcome is not one this reads (it shows none; {why})"), results::Credit::Gap), "{test}");
            // the reason is the report's, said with the execution and not copied onto each attempt
            assert_eq!(x.attempts.iter().map(|a| (a.index, a.message.as_deref())).collect::<Vec<_>>(), [(1, None)], "{test}");
            let (run, said) = outcome(&r, "O-TC-RUN", case);
            assert_eq!((run, said), (Outcome::Gap, format!("TP-1 junit:{test} is not taken to have run: its outcome is not one this reads (it shows none; {why})").as_str()));
        }
        assert_eq!(row(&r, "O-TP-RUN", "TP-1").outcome, Outcome::Gap);
        assert_eq!((r.exit, r.counts.gap, r.counts.satisfied > 0), (3, 5, true), "{}", check::render(&r));
        // said once for the report, an error under either profile, and once on each execution
        let found: Vec<_> = r.findings.iter().filter(|f| f.code == "TR-I-12").collect();
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].severity, found[0].message.as_str()),
            (
                Severity::Error,
                format!("[trace.results] junit: out/junit.xml contradicts itself, so no test case of it that states no outcome is read as having passed: {why}").as_str()
            )
        );
        assert_eq!(said(&r, "TR-R-06").len(), 4);
        // it is still a run of this build, and says of itself what it is worth
        let run = &r.runs[0];
        assert_eq!((run.unbound.as_deref(), run.contradiction.as_deref(), run.tests), (None, Some(why), 4));
        assert!(
            check::render(&r).contains(&format!("bound to the analysed build · CONTRADICTS ITSELF, so no test case of it that states no outcome is a pass: {why}")),
            "{}",
            check::render(&r)
        );
    }

    // the same four, where the report says which two were skipped: the two that ran are credited
    junit(&d, &suite("tests=\"4\" skipped=\"2\"", &["t::tc-1r", "t::tc-2r"]), Some("all"));
    let r = checked(&d, Profile::Release, &ev);
    assert!(said(&r, "TR-I-12").is_empty(), "{}", check::render(&r));
    assert_eq!(r.runs[0].contradiction, None);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::Satisfied, "passed in TP-1"));
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-2N"), (Outcome::Satisfied, "passed in TP-1"));
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1R"), (Outcome::Gap, "TP-1 junit:t::tc-1r was not run: skipped"));
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-2R"), (Outcome::Gap, "TP-1 junit:t::tc-2r was not run: skipped"));
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1"), (Outcome::Gap, "junit:t::tc-1r was not run: skipped; junit:t::tc-2r was not run: skipped"));
    assert_eq!((r.exit, execution(&r, "t::tc-1n").credit, execution(&r, "t::tc-1r").credit), (3, results::Credit::Credited, results::Credit::Gap));

    // one skip short of what the suite declares: which of the three that say nothing did not run is not told
    junit(&d, &suite("tests=\"4\" skipped=\"2\"", &["t::tc-1r"]), Some("all"));
    let r = checked(&d, Profile::Release, &ev);
    assert_eq!(said(&r, "TR-I-12").len(), 1);
    assert_eq!((execution(&r, "t::tc-1n").ended, execution(&r, "t::tc-1r").ended, execution(&r, "t::tc-1r").reason.as_str()), (Ended::NotRun, Ended::NotRun, "skipped"));
    assert!((0..4).all(|i| outcome(&r, "O-TC-RUN", TESTS[i].1).0 == Outcome::Gap), "{}", check::render(&r));

    // a failure the report shows stands in a report that contradicts itself, and can be seen for what it is
    let failing =
        suite("skipped=\"1\"", &[]).replacen("<testcase classname=\"t\" name=\"tc-1n\">", "<testcase classname=\"t\" name=\"tc-1n\"><failure message=\"expected 3\"/>", 1);
    junit(&d, &failing, Some("all"));
    let r = checked(&d, Profile::Release, &ev);
    assert_eq!((execution(&r, "t::tc-1n").ended, execution(&r, "t::tc-1n").reason.as_str()), (Ended::Fail, "failed: expected 3"));
    assert_eq!(execution(&r, "t::tc-2n").ended, Ended::NotRun);

    // nothing declared skipped and nothing skipped: the release gate passes
    junit(&d, &suite("tests=\"4\" skipped=\"0\" disabled=\"0\" failures=\"0\" errors=\"0\"", &[]), Some("all"));
    let r = checked(&d, Profile::Release, &ev);
    assert_eq!((r.exit, r.errors, r.failed_obligations), (0, 0, 0), "{}", check::render(&r));
}

#[test]
fn a_suites_count_is_held_against_the_test_cases_that_state_nothing_and_no_others() {
    let d = project_on("junit", "", JUNIT);
    let ev = evidence(&d);
    // what release makes of the report: the exit code, how many cases are run, and whether it contradicts itself
    let released = |xml: &str| {
        junit(&d, xml, Some("all"));
        let r = checked(&d, Profile::Release, &ev);
        let run = TESTS.iter().filter(|(_, case)| row(&r, "O-TC-RUN", case).outcome == Outcome::Satisfied).count();
        (r.exit, run, r.runs[0].contradiction.clone(), said(&r, "TR-I-12").len())
    };
    let report = |suite: &str, cases: &str| format!("<?xml version=\"1.0\"?>\n<testsuites><testsuite name=\"limits\" {suite}>{cases}</testsuite></testsuites>\n");
    let silent: String = TESTS.iter().map(|(t, _)| testcase(t, "")).collect();
    let stating = |status: &str| TESTS.iter().map(|(t, _)| testcase(t, "").replacen("<testcase ", &format!("<testcase {status} "), 1)).collect::<String>();

    // Rust's libtest and Mocha count a test they skipped, and write no test case for it: five counted, four listed
    assert_eq!(released(&report("tests=\"5\" skipped=\"1\" failures=\"0\" errors=\"0\"", &silent)), (0, 4, None, 0));
    // one more declared skipped than the tests it does not list: one of the four listed did not run
    let (exit, run, why, errors) = released(&report("tests=\"5\" skipped=\"2\"", &silent));
    assert_eq!((exit, run, errors), (3, 0, 1));
    assert_eq!(
        why.as_deref(),
        Some("suite limits declares 2 tests skipped or disabled, and the test cases under it show 0; only 1 test counted and not listed may be one of them")
    );
    // four counted, four listed, and four declared skipped
    assert_eq!(released(&report("tests=\"4\" skipped=\"4\"", &silent)).0, 3);

    // GoogleTest, told to run its disabled tests, counts them in `disabled`: each test case says it ran
    assert_eq!(released(&report("tests=\"4\" disabled=\"1\" skipped=\"0\"", &stating("status=\"run\" result=\"completed\""))), (0, 4, None, 0));
    // Catch2 and doctest count assertions, and say of each test case that it ran
    assert_eq!(released(&report("tests=\"9\" failures=\"0\" skipped=\"3\"", &stating("status=\"run\""))), (0, 4, None, 0));
    // the same counts over test cases that state nothing: which of them did not run is not told
    assert_eq!(released(&report("tests=\"4\" disabled=\"1\" skipped=\"0\"", &silent)).0, 3);

    // one test case states nothing among three that say they ran: it alone is not a pass
    let mixed =
        format!("{}{}", testcase("t::tc-1n", ""), TESTS[1..].iter().map(|(t, _)| testcase(t, "").replacen("<testcase ", "<testcase status=\"run\" ", 1)).collect::<String>());
    let (exit, run, why, errors) = released(&report("disabled=\"1\"", &mixed));
    assert_eq!((exit, run, errors), (3, 3, 1));
    assert_eq!(why.as_deref(), Some("suite limits declares 1 tests skipped or disabled, and the test cases under it show 0"));
    let r = checked(&d, Profile::Release, &ev);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N").0, Outcome::Gap);
    assert_eq!(execution(&r, "t::tc-1r").credit, results::Credit::Credited);

    // pytest: a skipped test whose teardown failed is one test case that shows a skip and an error
    let both = format!(
        "{}{}",
        testcase("t::tc-1n", "<skipped type=\"pytest.skip\" message=\"no hw\"/><error message=\"failed on teardown\"/>"),
        TESTS[1..].iter().map(|(t, _)| testcase(t, "")).collect::<String>()
    );
    let (exit, run, why, errors) = released(&report("errors=\"1\" failures=\"0\" skipped=\"1\" tests=\"4\"", &both));
    assert_eq!((exit, run, why, errors), (3, 3, None, 0), "its own failure is the only gap");
    // a generator that counts failed assertions writes a failure for each
    let twice = format!("{}{}", testcase("t::tc-1n", "<failure message=\"a\"/><failure message=\"b\"/>"), TESTS[1..].iter().map(|(t, _)| testcase(t, "")).collect::<String>());
    assert_eq!(released(&report("failures=\"2\"", &twice)), (3, 3, None, 0));

    // a count written in another case or with a prefix is the same count
    for spelt in ["Skipped=\"4\"", "SKIPPED=\"4\"", "x:skipped=\"4\" skipped=\"0\"", "skipped=\"0\" x:skipped=\"4\""] {
        let xml = format!("<testsuites xmlns:x=\"urn:x\"><testsuite name=\"limits\" tests=\"4\" {spelt}>{silent}</testsuite></testsuites>");
        assert_eq!(released(&xml).0, 3, "{spelt}");
    }
}

#[test]
fn a_failure_is_held_apart_from_the_skips_of_the_suites_around_it_and_a_test_counted_is_one_at_most() {
    let d = project_on("junit", "", JUNIT);
    let ev = evidence(&d);
    let released = |xml: &str| {
        junit(&d, xml, Some("all"));
        let r = checked(&d, Profile::Release, &ev);
        let run = TESTS.iter().filter(|(_, case)| row(&r, "O-TC-RUN", case).outcome == Outcome::Satisfied).count();
        (r.exit, run, r.runs[0].contradiction.clone(), said(&r, "TR-I-12").len())
    };
    let ran = |t: &str| testcase(t, "").replacen("<testcase ", "<testcase status=\"run\" result=\"completed\" ", 1);
    let silent = |ts: &[(&str, &str)]| ts.iter().map(|(t, _)| testcase(t, "")).collect::<String>();

    // The review of 111b5e5: a suite counts one disabled test, and its one test case says it ran (GoogleTest, told
    // to run its disabled tests); a suite beside it holds three test cases that state nothing; the suite around both
    // declares `failures`.
    let nested = |failures: &str| {
        format!(
            "<?xml version=\"1.0\"?>\n<testsuites><testsuite name=\"parent\" failures=\"{failures}\"><testsuite name=\"child\" tests=\"1\" disabled=\"1\">{}</testsuite><testsuite name=\"sibling\">{}</testsuite></testsuite></testsuites>\n",
            ran(TESTS[0].0),
            silent(&TESTS[1..])
        )
    };
    assert_eq!(released(&nested("0")), (0, 4, None, 0));
    let r = checked(&d, Profile::Release, &ev);
    assert_eq!((r.errors, r.failed_obligations), (0, 0), "{}", check::render(&r));
    // The test that did not run is not the failure: which test failed is not told, and each of the four may be it,
    // the one that says it ran as much as the three that state nothing.
    let why = "suite parent declares 1 failures and errors, and the test cases under it show 0";
    assert_eq!(released(&nested("1")), (3, 0, Some(why.to_string()), 1));
    let r = checked(&d, Profile::Release, &ev);
    for (t, case) in TESTS {
        assert_eq!((execution(&r, t).credit, outcome(&r, "O-TC-RUN", case).0), (results::Credit::Gap, Outcome::Gap), "{t}");
    }
    assert_eq!(
        said(&r, "TR-I-12"),
        [format!("[trace.results] junit: out/junit.xml contradicts itself, so no test case of it that states no outcome is read as having passed: {why}")]
    );

    // Rust's libtest inside a suite that declares a failure: the test it counts and does not list is its skip, and
    // is not the failure too
    let libtest = |around: &str| {
        format!(
            "<?xml version=\"1.0\"?>\n<testsuites><testsuite name=\"parent\" {around}><testsuite name=\"test\" tests=\"3\" skipped=\"1\">{}</testsuite><testsuite name=\"sibling\">{}</testsuite></testsuite></testsuites>\n",
            silent(&TESTS[..2]),
            silent(&TESTS[2..])
        )
    };
    assert_eq!(released(&libtest("failures=\"0\"")), (0, 4, None, 0));
    let (exit, run, why, errors) = released(&libtest("failures=\"1\""));
    assert_eq!((exit, run, errors), (3, 0, 1));
    assert_eq!(
        why.as_deref(),
        Some("suite parent declares 1 failures and errors, and the test cases under it show 0; 1 test counted and not listed may be one of them, and a test that suite test declares and does not show may be that test")
    );
    // one more test that the suite around them counts and does not list may be the failure
    assert_eq!(released(&libtest("failures=\"1\" tests=\"6\"")), (0, 4, None, 0));

    // The review of 9f8b52c: a suite inside the one that counts a test it does not list, counting no tests itself,
    // declares a failure. The test counted and not listed may be in it and be that failure: then the skip is one of
    // the four listed.
    let inside =
        |inner: &str| format!("<?xml version=\"1.0\"?>\n<testsuites><testsuite name=\"test\" tests=\"5\" skipped=\"1\">{}{inner}</testsuite></testsuites>\n", silent(&TESTS[..]));
    assert_eq!(released(&inside("")), (0, 4, None, 0));
    let (exit, run, why, errors) = released(&inside("<testsuite name=\"empty\" failures=\"1\"/>"));
    assert_eq!((exit, run, errors), (3, 0, 1));
    assert_eq!(
        why.as_deref(),
        Some("suite test declares 1 tests skipped or disabled, and the test cases under it show 0; 1 test counted and not listed may be one of them, and a test that suite empty declares and does not show may be that test")
    );
    // one that counts its tests, none, holds none of them: its failure is no test of the report
    assert_eq!(released(&inside("<testsuite name=\"empty\" tests=\"0\" failures=\"1\"/>")), (0, 4, None, 0));
}

// =====================================================================
// Monarch
// =====================================================================

#[test]
fn a_monarch_pass_is_not_checked_until_monarch_records_its_attempts_and_the_versions() {
    // every thing the run does not record is said, not only the first
    for (retries, why) in [
        ("all", "attempt history not recorded; procedure version at run time not recorded; case version at run time not recorded"),
        ("last", "procedure version at run time not recorded; case version at run time not recorded"),
    ] {
        let d = project_on("monarch", &format!("retries = \"{retries}\"\n"), "");
        let mut ev = evidence(&d);
        monarch(&mut ev, OBJECT, monarch_passing(), &[], json!([]));
        let r = checked(&d, Profile::Release, &ev);
        assert_eq!(r.runs[0].unbound, None, "bound by Butterfly's own comparison");
        assert_eq!((r.runs[0].adapter, r.runs[0].id.as_str(), r.runs[0].input.as_str()), ("monarch", "c".repeat(64).as_str(), "monarch-results.json"));
        for (_, case) in TESTS {
            assert_eq!(outcome(&r, "O-TC-RUN", case), (Outcome::NotChecked, why), "retries = {retries}");
        }
        assert_eq!(outcome(&r, "O-TP-RUN", "TP-1"), (Outcome::NotChecked, why));
        assert_eq!((r.exit, r.errors), (3, 0), "release fails on what is not checked, and on nothing else: {}", check::render(&r));
        let dev = checked(&d, Profile::Development, &ev);
        assert_eq!((dev.exit, dev.warnings), (0, 0), "{}", check::render(&dev));
    }
}

#[test]
fn a_monarch_run_that_retries_nothing_and_copies_the_versions_is_checked_against_them() {
    let satisfied = |r: &Report, case: &str| outcome(r, "O-TC-RUN", case).0 == Outcome::Satisfied;

    // retries: 0 and the versions as they stand: credited under either
    // setting, and release passes
    for retries in ["all", "last"] {
        let d = project_on("monarch", &format!("retries = \"{retries}\"\n"), "");
        let mut ev = evidence(&d);
        monarch_stating(&mut ev, monarch_passing(), Some(0), Some(&versions(&d)));
        let r = checked(&d, Profile::Release, &ev);
        for (test, case) in TESTS {
            assert_eq!(outcome(&r, "O-TC-RUN", case), (Outcome::Satisfied, "passed in TP-1"), "retries = {retries}: {}", check::render(&r));
            assert_eq!((execution(&r, test).ended, execution(&r, test).reason.as_str()), (Ended::Pass, "passed"));
        }
        let (o, why) = outcome(&r, "O-TP-RUN", "TP-1");
        assert!(o == Outcome::Satisfied && why.starts_with("4 of 4 executions passed in run "), "{why}");
        assert_eq!((r.exit, r.errors, r.warnings, r.failed_obligations), (0, 0, 0, 0), "{}", check::render(&r));
        assert_eq!((r.runs[0].adapter, r.runs[0].attempts, r.runs[0].unbound.as_deref()), ("monarch", History::NoneAllowed, None));
        assert!(check::render(&r).contains("· 4 tests · no retries allowed · bound to the analysed build"), "{}", check::render(&r));
    }

    // a run that states another number of retries, or none, reports the
    // last attempt only: under all its pass is not checked, under last the
    // last attempt decides
    for stated in [None, Some(1)] {
        for (retries, expected) in [("all", (Outcome::NotChecked, "attempt history not recorded")), ("last", (Outcome::Satisfied, "passed in TP-1"))] {
            let d = project_on("monarch", &format!("retries = \"{retries}\"\n"), "");
            let mut ev = evidence(&d);
            monarch_stating(&mut ev, monarch_passing(), stated, Some(&versions(&d)));
            let r = checked(&d, Profile::Release, &ev);
            assert_eq!(r.runs[0].attempts, History::FinalOnly, "retries stated: {stated:?}");
            for (_, case) in TESTS {
                assert_eq!(outcome(&r, "O-TC-RUN", case), expected, "retries stated: {stated:?}, retries = {retries}");
            }
        }
    }

    // retries: 0 with no versions copied: not checked for the versions alone
    let d = project_on("monarch", "", "");
    let mut ev = evidence(&d);
    monarch_stating(&mut ev, monarch_passing(), Some(0), None);
    let r = checked(&d, Profile::Release, &ev);
    let both = "procedure version at run time not recorded; case version at run time not recorded";
    for (_, case) in TESTS {
        assert_eq!(outcome(&r, "O-TC-RUN", case), (Outcome::NotChecked, both));
    }
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1"), (Outcome::NotChecked, both));
    assert_eq!(r.exit, 3, "release does not pass on a run of no known version");

    // the versions are the ones the run was given: a case edited since is
    // stale, and so is its procedure's run; the other cases ran as they are
    let mut ev = evidence(&d);
    monarch_stating(&mut ev, monarch_passing(), Some(0), Some(&versions(&d)));
    let edit = |from: &str, to: &str| put(&d, "r/records.yaml", &records_on("monarch").replacen(from, to, 1));
    edit("expected: e", "expected: e, within 1 ms");
    let r = checked(&d, Profile::Development, &ev);
    let (o, why) = outcome(&r, "O-TC-RUN", "TC-1N");
    assert!(o == Outcome::Gap && why.starts_with("TP-1 monarch:t::tc-1n stale result: TC-1N is not the version run "), "{why}");
    assert!(satisfied(&r, "TC-1R") && satisfied(&r, "TC-2N") && satisfied(&r, "TC-2R"), "{}", check::render(&r));
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1").0, Outcome::Gap);
    assert_eq!(result_codes(&r), vec!["TR-C-02"]);
    assert_eq!(execution(&r, "t::tc-1n").ended, Ended::Pass, "the test passed; what it passed is not today's case");

    // the procedure edited since: every result of it is stale
    edit("steps: run it", "steps: run it twice");
    let r = checked(&d, Profile::Development, &ev);
    for (_, case) in TESTS {
        let (o, why) = outcome(&r, "O-TC-RUN", case);
        assert!(o == Outcome::Gap && why.contains("stale result: TP-1 is not the version run "), "{case}: {why}");
    }
    assert_eq!(result_codes(&r), vec!["TR-C-02"; 4]);

    // a case the versions leave out has no version recorded, and nothing
    // else changes
    put(&d, "r/records.yaml", &records_on("monarch"));
    let mut partial = versions(&d);
    partial.case_versions.remove("TC-2R");
    let mut ev = evidence(&d);
    monarch_stating(&mut ev, monarch_passing(), Some(0), Some(&partial));
    let r = checked(&d, Profile::Development, &ev);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-2R"), (Outcome::NotChecked, "case version at run time not recorded"));
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1"), (Outcome::NotChecked, "case version at run time not recorded"));
    assert!(satisfied(&r, "TC-1N") && satisfied(&r, "TC-1R") && satisfied(&r, "TC-2N"));

    // a version that is simply another digest is stale
    let mut wrong = versions(&d);
    wrong.case_versions.insert("TC-2R".into(), "d".repeat(64));
    let mut ev = evidence(&d);
    monarch_stating(&mut ev, monarch_passing(), Some(0), Some(&wrong));
    let r = checked(&d, Profile::Development, &ev);
    assert!(outcome(&r, "O-TC-RUN", "TC-2R").1.contains("stale result: TC-2R is not the version run "), "{}", outcome(&r, "O-TC-RUN", "TC-2R").1);
    assert!(outcome(&r, "O-TC-RUN", "TC-2R").1.contains("(dddddddddddd then, "));
    assert!(satisfied(&r, "TC-2N"));

    // the schema the file gave is copied, and not read
    let mut ev = evidence(&d);
    monarch_stating(&mut ev, monarch_passing(), Some(0), Some(&versions(&d)));
    ev.test_results.as_mut().unwrap().trace_versions.as_mut().unwrap().schema = Some("anything/9".into());
    let r = checked(&d, Profile::Release, &ev);
    assert!(TESTS.iter().all(|(_, c)| satisfied(&r, c)) && r.exit == 0, "{}", check::render(&r));

    // with no retry allowed, a failure is the test's only attempt, and fails
    let mut tests = monarch_passing();
    tests[3] = monarch_test("t::tc-2r", "fail", &["LLR-1"], &["TC-2R"]);
    let mut ev = evidence(&d);
    monarch_stating(&mut ev, tests, Some(0), Some(&versions(&d)));
    let r = checked(&d, Profile::Development, &ev);
    assert_eq!((outcome(&r, "O-TC-RUN", "TC-2R").0, execution(&r, "t::tc-2r").ended), (Outcome::Gap, Ended::Fail));
    assert!(satisfied(&r, "TC-2N"));
}

#[test]
fn what_monarch_reports_of_a_test_decides_its_execution() {
    let d = project_on("monarch", "retries = \"last\"\n", "");
    let with = |tests: Vec<Value>, not_executed: &[&str], executable: &str| {
        let mut ev = evidence(&d);
        monarch(&mut ev, executable, tests, not_executed, json!([]));
        checked(&d, Profile::Development, &ev)
    };
    let replaced = |test: Value| {
        let mut tests = monarch_passing();
        let i = tests.iter().position(|t| t["id"] == test["id"]).unwrap();
        tests[i] = test;
        tests
    };

    // a failure, a panic, a timeout and a crash are failures
    for status in ["fail", "panic", "timeout", "crash"] {
        let mut t = monarch_test("t::tc-1n", status, &["HLR-1"], &["TC-1N"]);
        t["message"] = json!("boom");
        let r = with(replaced(t), &[], OBJECT);
        assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::Gap, format!("TP-1 monarch:t::tc-1n failed: {status}: boom").as_str()));
        assert_eq!(said(&r, "TR-R-01"), vec![format!("monarch:t::tc-1n failed, with no disposition that names a problem report (DO-178C 6.4.5.c): failed: {status}: boom")]);
        assert_eq!(r.exit, 3);
    }
    // a disposition explains the failure, and the execution stays failed
    let mut t = monarch_test("t::tc-1n", "fail", &["HLR-1"], &["TC-1N"]);
    t["disposition"] = json!({ "explanation": "the bench supply drooped", "reviewer": "A. Reviewer", "date": "2026-12-01", "problemReport": "PR-9" });
    let r = with(replaced(t.clone()), &[], OBJECT);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N").0, Outcome::Gap);
    assert_eq!(execution(&r, "t::tc-1n").ended, Ended::Fail);
    assert_eq!(said(&r, "TR-R-01"), vec!["monarch:t::tc-1n failed; explained under PR-9 by A. Reviewer on 2026-12-01: the bench supply drooped. The execution stays failed"]);
    assert_eq!(execution(&r, "t::tc-1n").disposition.as_ref().map(|d| d.reviewer.as_str()), Some("A. Reviewer"));
    // one that names no problem report explains nothing
    t["disposition"].as_object_mut().unwrap().remove("problemReport");
    assert!(said(&with(replaced(t), &[], OBJECT), "TR-R-01")[0].contains("with no disposition that names a problem report"));

    // a test the run reports twice is not one result
    let mut twice = monarch_passing();
    twice.push(monarch_test("t::tc-1n", "fail", &["HLR-1"], &["TC-1N"]));
    let r = with(twice, &[], OBJECT);
    assert_eq!((execution(&r, "t::tc-1n").ended, execution(&r, "t::tc-1n").reason.as_str()), (Ended::Conflict, "the run reports it 2 times"));

    // registered and not executed: not run
    let r = with(monarch_passing().into_iter().filter(|t| t["id"] != "t::tc-2r").collect(), &["t::tc-2r"], OBJECT);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-2R"), (Outcome::Gap, "TP-1 monarch:t::tc-2r was not run: skipped: registered, and not executed"));
    assert_eq!(result_codes(&r), vec!["TR-R-06"]);
    // absent altogether
    let r = with(monarch_passing().into_iter().filter(|t| t["id"] != "t::tc-2r").collect(), &[], OBJECT);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-2R"), (Outcome::Gap, "TP-1 monarch:t::tc-2r was not run: absent from the run"));

    // results of another executable are not this build's
    let r = with(monarch_passing(), &[], OTHER);
    assert_eq!(
        outcome(&r, "O-TC-RUN", "TC-1N"),
        (Outcome::NotChecked, "its result is not bound to the analysed build: its executable bbbbbbbbbbbb is not the analysed one (aaaaaaaaaaaa)")
    );
    assert_eq!(said(&r, "TR-R-02").len(), 1);
    assert_eq!(r.exit, 0);

    // the instrumented binary a coverage run exports its coverage from is
    // the executable, as ingest and the evidence's own check take it
    let mut instrumented = evidence(&d);
    instrumented.provenance.inputs.push(InputArtifact { role: "coverage-binary".into(), path: "app-cov".into(), sha256: OTHER.into(), bytes: 1 });
    monarch(&mut instrumented, OTHER, monarch_passing(), &[], json!([]));
    let r = checked(&d, Profile::Development, &instrumented);
    assert_eq!(r.runs[0].unbound, None, "{}", check::render(&r));
    assert!(said(&r, "TR-R-02").is_empty());

    // and what the evidence says of its own binding is not taken for it
    let mut claimed = evidence(&d);
    monarch(&mut claimed, OTHER, monarch_passing(), &[], json!([]));
    claimed.test_results.as_mut().unwrap().binding =
        Some(butterfly_model::monarch::Binding { executable: butterfly_model::monarch::Bound::Matches, revision: butterfly_model::monarch::Bound::Matches });
    let r = checked(&d, Profile::Development, &claimed);
    assert!(r.runs[0].unbound.is_some() && outcome(&r, "O-TC-RUN", "TC-1N").0 == Outcome::NotChecked, "decided here, from the digests");

    // a disposition Monarch would have refused is not one
    let mut t = monarch_test("t::tc-1n", "fail", &["HLR-1"], &["TC-1N"]);
    t["disposition"] = json!({ "explanation": "the bench supply drooped", "reviewer": "A. Reviewer", "date": "yesterday", "problemReport": "PR-9" });
    let r = with(replaced(t), &[], OBJECT);
    assert!(execution(&r, "t::tc-1n").disposition.is_none());
    assert!(said(&r, "TR-R-01")[0].contains("with no disposition that names a problem report"));

    // the requirements the tests cite, against those the case verifies
    let r = with(replaced(monarch_test("t::tc-1n", "pass", &["HLR-7", "HLR-8"], &["TC-1N"])), &[], OBJECT);
    assert_eq!(said(&r, "TR-R-03"), vec!["TC-1N verifies HLR-1, and the tests that execute it cite HLR-7, HLR-8"]);
    assert_eq!(r.findings.iter().find(|f| f.code == "TR-R-03").map(|f| (f.severity, f.id.as_deref())), Some((Severity::Warning, Some("TC-1N"))));
    // one that cites nothing is not a citation that disagrees
    assert!(said(&with(replaced(monarch_test("t::tc-1n", "pass", &[], &["TC-1N"])), &[], OBJECT), "TR-R-03").is_empty());

    // the cases the result itself names
    let r = with(replaced(monarch_test("t::tc-1n", "pass", &["HLR-1"], &["TC-9"])), &[], OBJECT);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::Gap, "TP-1 monarch:t::tc-1n names TC-9 as the cases it exercised, and not TC-1N"));
    assert_eq!(said(&r, "TR-U-06"), vec![format!("monarch:t::tc-1n in run {} names TC-9 as a case it exercised, which is not defined", "c".repeat(64))]);
    // a case it names besides the one declared: of another execution, or retired
    let r = with(replaced(monarch_test("t::tc-1n", "pass", &["HLR-1"], &["TC-1N", "TC-2N"])), &[], OBJECT);
    assert_eq!(said(&r, "TR-U-06"), vec![format!("monarch:t::tc-1n in run {} names TC-2N as a case it exercised, which no execution of this test lists", "c".repeat(64))]);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N").0, Outcome::NotChecked, "the case declared is among those it names");
    let old = project(
        &toml_with("retries = \"last\"\n", ""),
        &[("r/records.yaml", &format!("{}{}{}", the_requirements(), the_cases() + &tc("TC-OLD", "HLR-1", "normal", "obsolete"), the_procedure("monarch")))],
    );
    let mut ev = evidence(&old);
    monarch(&mut ev, OBJECT, replaced(monarch_test("t::tc-1n", "pass", &["HLR-1"], &["TC-1N", "TC-OLD"])), &[], json!([]));
    let r = checked(&old, Profile::Release, &ev);
    assert_eq!(said(&r, "TR-U-06"), vec![format!("monarch:t::tc-1n in run {} names TC-OLD as a case it exercised, which is retired (obsolete)", "c".repeat(64))]);
    assert_eq!(r.findings.iter().find(|f| f.code == "TR-U-06").map(|f| f.severity), Some(Severity::Error), "an error under release");
    // one that names none leaves the declaration to speak
    let r = with(replaced(monarch_test("t::tc-1n", "pass", &["HLR-1"], &[])), &[], OBJECT);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N").0, Outcome::NotChecked);
}

// =====================================================================
// Explained failures and waivers
// =====================================================================

#[test]
fn a_waiver_declares_a_failed_execution_only_where_the_profile_accepts_waivers() {
    let d = project(
        &toml_with("", &format!("{GENERIC}\n{ACCEPT_WAIVERS}")),
        &[("r/records.yaml", &records_on("generic")), ("waivers.yaml", &waiver("W-1", "r1", "generic", "t::tc-1n", &["TC-1N"]))],
    );
    let ev = evidence(&d);
    generic(&d, "all", &[rec("t::tc-1n", 1, "fail")]);

    // release accepts waivers here
    let r = checked(&d, Profile::Release, &ev);
    let x = execution(&r, "t::tc-1n");
    assert_eq!((x.ended, x.reason.as_str()), (Ended::Fail, "failed"), "the execution stays failed, and listed");
    assert_eq!(x.waived, BTreeMap::from([("TC-1N".to_string(), "W-1".to_string())]));
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::Declared, "waived: W-1"));
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1"), (Outcome::Declared, "waived: W-1"), "all its other entries pass");
    assert!(!row(&r, "O-TC-RUN", "TC-1N").fails && !row(&r, "O-TP-RUN", "TP-1").fails);
    assert_eq!(said(&r, "TR-R-01").len(), 1, "the failure stays reported");
    assert_eq!((r.exit, r.errors, r.counts.declared), (0, 0, 2), "{}", check::render(&r));
    assert_eq!(
        r.waivers.iter().map(|w| (w.id.as_str(), w.run.as_str(), w.problem_report.as_str(), w.approved_by.as_str(), w.date.as_str())).collect::<Vec<_>>(),
        [("W-1", "r1", "PR-7", "the QA lead", "2026-12-01")]
    );

    // development does not: both stay gaps, and say the waiver is there
    let r = checked(&d, Profile::Development, &ev);
    let why = "failed; waiver W-1 has no effect: this profile does not set accept_waivers";
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::Gap, format!("TP-1 generic:t::tc-1n {why}").as_str()));
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1"), (Outcome::Gap, format!("generic:t::tc-1n {why}").as_str()));
    assert!(execution(&r, "t::tc-1n").waived.is_empty());
    assert_eq!(execution(&r, "t::tc-1n").waivers_not_accepted, BTreeMap::from([("TC-1N".to_string(), "W-1".to_string())]));
    assert_eq!(r.exit, 3);

    // another entry of the procedure fails, unwaived: the procedure is a gap
    generic(&d, "all", &[rec("t::tc-1n", 1, "fail"), rec("t::tc-2n", 1, "fail")]);
    let r = checked(&d, Profile::Release, &ev);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::Declared, "waived: W-1"));
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1"), (Outcome::Gap, "generic:t::tc-2n failed"));
    assert_eq!(r.exit, 3);

    // a waiver is of one run: the same failure in another is not waived
    let mut lines = vec![header(&d, "r2", "all"), rec("t::tc-1n", 1, "fail")];
    lines.extend(TESTS[1..].iter().map(|(t, _)| rec(t, 1, "pass")));
    put(&d, "out/results.jsonl", &jsonl(&lines));
    let r = checked(&d, Profile::Release, &ev);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::Gap, "TP-1 generic:t::tc-1n failed"));
    assert_eq!(said(&r, "TR-R-07"), vec!["waiver W-1 waives nothing: no run of this build reports generic:t::tc-1n as failed in run r1"]);

    // a waiver of an execution that passed waives nothing, and declares nothing
    generic(&d, "all", &[]);
    let r = checked(&d, Profile::Release, &ev);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::Satisfied, "passed in TP-1"));
    assert_eq!((said(&r, "TR-R-07").len(), r.exit), (1, 0));

    // a flaky execution is not a failed one
    generic(&d, "all", &[rec("t::tc-1n", 1, "fail"), rec("t::tc-1n", 2, "pass")]);
    let r = checked(&d, Profile::Release, &ev);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N").0, Outcome::Gap);
    assert_eq!(said(&r, "TR-R-07").len(), 1);
}

#[test]
fn a_waiver_covers_the_cases_it_lists_and_must_list_cases_its_execution_does() {
    // one test exercising two cases
    let body = format!("{}{}{}", the_requirements(), the_cases(), procs(&[tp_on("TP-1", "approved", "generic", &[("t::h", &["TC-1N", "TC-1R"]), ("t::l", &["TC-2N", "TC-2R"])])]));
    let files = |waivers: &str| project(&toml_with("", &format!("{GENERIC}\n{ACCEPT_WAIVERS}")), &[("r/records.yaml", &body), ("waivers.yaml", waivers)]);
    let run = |d: &Path| {
        put(d, "out/results.jsonl", &jsonl(&[header(d, "r1", "all"), rec("t::h", 1, "fail"), rec("t::l", 1, "pass")]));
        checked(d, Profile::Release, &evidence(d))
    };

    // waived for one of its two cases: that case is declared, the other and the procedure are not
    let r = run(&files(&waiver("W-1", "r1", "generic", "t::h", &["TC-1N"])));
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::Declared, "waived: W-1"));
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1R"), (Outcome::Gap, "TP-1 generic:t::h failed"));
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1"), (Outcome::Gap, "generic:t::h failed"));
    // waived for both, by two waivers
    let r = run(&files(&(waiver("W-1", "r1", "generic", "t::h", &["TC-1N"]) + &waiver("W-2", "r1", "generic", "t::h", &["TC-1R"]))));
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1R"), (Outcome::Declared, "waived: W-2"));
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1"), (Outcome::Declared, "waived: W-1, W-2"));
    assert_eq!(r.exit, 0, "{}", check::render(&r));
    // where the profile accepts no waiver, one is said to have no effect only
    // on the cases it names
    let d = files(&waiver("W-1", "r1", "generic", "t::h", &["TC-1N"]));
    put(&d, "out/results.jsonl", &jsonl(&[header(&d, "r1", "all"), rec("t::h", 1, "fail"), rec("t::l", 1, "pass")]));
    let r = checked(&d, Profile::Development, &evidence(&d));
    let why = "failed; waiver W-1 has no effect: this profile does not set accept_waivers";
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::Gap, format!("TP-1 generic:t::h {why}").as_str()));
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1R"), (Outcome::Gap, "TP-1 generic:t::h failed"));
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1"), (Outcome::Gap, format!("generic:t::h {why}").as_str()));

    // TR-L-08: a case its execution does not list
    let r = run(&files(&waiver("W-1", "r1", "generic", "t::h", &["TC-1N", "TC-2N"])));
    assert_eq!(said(&r, "TR-L-08"), vec!["waiver W-1 names TC-2N, which its execution generic:t::h does not list"]);
    let f = r.findings.iter().find(|f| f.code == "TR-L-08").unwrap();
    assert_eq!((f.severity, f.id.as_deref(), f.file.as_deref(), f.line), (Severity::Error, Some("W-1"), Some("waivers.yaml"), Some(3)));
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-2N").0, Outcome::Satisfied, "it waives nothing it does not list");
    assert_eq!(r.exit, 3);
    // it is a link between the register and the records: found with no run at all
    let d = files(&waiver("W-1", "r1", "generic", "t::nowhere", &["TC-1N"]));
    std::fs::write(d.join("butterfly.toml"), toml_with("", "")).unwrap();
    let r = checked(&d, Profile::Development, &evidence(&d));
    assert_eq!(said(&r, "TR-L-08"), vec!["waiver W-1 names TC-1N, which its execution generic:t::nowhere does not list (no active procedure declares that execution)"]);
    assert!(said(&r, "TR-R-07").is_empty(), "with no run given, whether it waives anything is not known");

    // a waiver that is not whole is not read
    let partial = "- id: W-1\n  execution: { run: r1, adapter: generic }\n  cases: [TC-1N]\n  approved_by: someone\n";
    let r = run(&files(partial));
    assert_eq!(said(&r, "TR-I-03"), vec!["waiver W-1 is not read: it lacks execution.test, problem_report, date"]);
    assert!(r.waivers.is_empty());
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N").0, Outcome::Gap);
    let r = run(&files("- execution: { run: r1, adapter: generic, test: t::h }\n"));
    assert_eq!(said(&r, "TR-I-03"), vec!["waiver 1 has no `id`"]);
    // two waivers under one ID
    let r = run(&files(&(waiver("W-1", "r1", "generic", "t::h", &["TC-1N"]) + &waiver("W-1", "r1", "generic", "t::h", &["TC-1R"]))));
    assert_eq!(said(&r, "TR-I-01"), vec!["waiver W-1 is defined twice: first at waivers.yaml:1; no occurrence applies"]);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1R").0, Outcome::Gap);
    // a case listed twice is waived once
    let r = run(&files(&waiver("W-1", "r1", "generic", "t::h", &["TC-1N", "TC-1N", "TC-1R"])));
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::Declared, "waived: W-1"));
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1"), (Outcome::Declared, "waived: W-1"));
    assert_eq!(r.waivers[0].cases.len(), 2);
    // a register written as a mapping
    let nested = |w: String| w.replace("\n  ", "\n    ").replacen("- id", "  - id", 1);
    let r = run(&files(&format!("waivers:\n{}", nested(waiver("W-1", "r1", "generic", "t::h", &["TC-1N", "TC-1R"])))));
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1"), (Outcome::Declared, "waived: W-1"), "{}", check::render(&r));
    // a key a register does not have is said, and what it holds is not read in silence
    let r =
        run(&files(&format!("waivers:\n{}waviers:\n{}", nested(waiver("W-1", "r1", "generic", "t::h", &["TC-1N"])), nested(waiver("W-2", "r1", "generic", "t::h", &["TC-1R"])))));
    assert_eq!(said(&r, "TR-I-10"), vec!["unknown key `waviers` in a waiver register, which holds `waivers`"]);
    assert_eq!(r.findings.iter().find(|f| f.code == "TR-I-10").map(|f| (f.severity, f.file.as_deref())), Some((Severity::Error, Some("waivers.yaml"))));
    assert_eq!((r.waivers.len(), outcome(&r, "O-TC-RUN", "TC-1R").0, r.exit), (1, Outcome::Gap, 3));
    // and one that is neither
    for invalid in ["waivers: none\n", "waivers: null\n", "waivers:\n"] {
        let r = run(&files(invalid));
        assert_eq!(said(&r, "TR-I-12"), vec!["waivers.yaml: a waiver register is a list of waivers, or a mapping whose `waivers` key holds one"]);
    }
    assert!(said(&run(&files("waivers: []\n")), "TR-I-12").is_empty());
}

// =====================================================================
// The reverse direction (§8.6)
// =====================================================================

#[test]
fn a_test_that_ran_and_that_no_procedure_names_is_reported() {
    let d = project_on("generic", "", GENERIC);
    let ev = evidence(&d);
    generic(&d, "all", &[rec("t::extra", 1, "pass")]);
    let said_of = |r: &Report| r.findings.iter().filter(|f| f.code.starts_with("TR-U")).map(|f| (f.code, f.severity, f.message.clone(), f.file.clone())).collect::<Vec<_>>();
    let extra = "generic:t::extra ran in run r1, and traces to no case or procedure (DO-178C 6.4.4.1.d)".to_string();
    let file = Some("out/results.jsonl".to_string());

    // development: a warning, and the check passes
    let r = checked(&d, Profile::Development, &ev);
    assert_eq!(said_of(&r), vec![("TR-U-04", Severity::Warning, extra.clone(), file.clone())]);
    assert_eq!((r.exit, r.warnings), (0, 1));
    // release: an error, and exit 3
    let r = checked(&d, Profile::Release, &ev);
    assert_eq!(said_of(&r), vec![("TR-U-04", Severity::Error, extra, file)]);
    assert_eq!((r.exit, r.failed_obligations), (3, 0), "every obligation holds; the undeclared test alone fails it");

    // a test that did not run binds to nothing, and neither does another build's
    generic(&d, "all", &[rec("t::extra", 1, "skip")]);
    assert!(said_of(&checked(&d, Profile::Release, &ev)).is_empty());
    generic(&d, "all", &[json!({ "build": build_of(OTHER, REV), "test": "t::extra", "outcome": "pass" })]);
    let r = checked(&d, Profile::Development, &ev);
    assert!(said_of(&r).is_empty());
    assert_eq!(said(&r, "TR-R-02").len(), 1);
    // a failure nobody declared ran all the same
    generic(&d, "all", &[rec("t::extra", 1, "fail")]);
    assert_eq!(said_of(&checked(&d, Profile::Development, &ev)).len(), 1);

    // a test only a retired procedure names
    let body = records_on("generic") + &tp_on("TP-OLD", "obsolete", "generic", &[("t::old", &["TC-1N"])]) + &tp_on("TP-NEXT", "proposed", "generic", &[("t::next", &["TC-1N"])]);
    put(&d, "r/records.yaml", &body);
    generic(&d, "all", &[rec("t::old", 1, "pass"), rec("t::next", 1, "pass")]);
    let r = checked(&d, Profile::Development, &ev);
    assert_eq!(
        said_of(&r).into_iter().map(|(code, _, message, _)| (code, message)).collect::<Vec<_>>(),
        vec![
            ("TR-U-04", "generic:t::next ran in run r1, and traces to no active procedure: only to TP-NEXT (proposed)".to_string()),
            ("TR-U-06", "generic:t::old ran in run r1, and binds only to retired procedures: TP-OLD (obsolete)".to_string()),
        ]
    );
    assert!(r.executions.iter().all(|x| x.procedure == "TP-1"), "only an active procedure is owed a run");
}

// =====================================================================
// Implicit procedures (§8.5)
// =====================================================================

fn implicit(adapter: &str) -> String {
    let execs: String = TESTS.iter().map(|(t, c)| format!("  {{ test = {{ adapter = \"{adapter}\", id = \"{t}\" }}, cases = [\"{c}\"] }},\n")).collect();
    format!("[trace.procedures.implicit]\nid = \"TP-VERIFY\"\nscript = \"tools/verify.sh\"\nimplements = [\"TC-1N\", \"TC-1R\", \"TC-2N\", \"TC-2R\"]\nexecutes = [\n{execs}]\n")
}

/// The project with no procedure record: its procedure is a script.
fn implicit_project(adapter: &str, keys: &str, results: &str) -> PathBuf {
    let body = format!("{}{}", the_requirements(), the_cases());
    project(&toml_with(keys, &format!("{results}\n{}", implicit(adapter))), &[("r/records.yaml", &body), ("tools/verify.sh", "#!/bin/sh\nmake test\n")])
}

#[test]
fn an_implicit_procedure_is_its_script_and_what_it_declares_and_a_result_counts_only_for_both() {
    let d = implicit_project("generic", "", GENERIC);
    let ev = evidence(&d);
    let script = sha("#!/bin/sh\nmake test\n");
    let version = versions(&d).procedure_versions["TP-VERIFY"].clone();
    assert_eq!(versions(&d).procedure_versions.len(), 1);
    assert_ne!(version, script, "its version is more than its script's digest");

    // the run recorded that version
    generic(&d, "all", &[]);
    let r = checked(&d, Profile::Release, &ev);
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-VERIFY"), (Outcome::Satisfied, "4 of 4 executions passed in run r1"));
    assert_eq!(outcome(&r, "O-TC-TP", "TC-1N"), (Outcome::Satisfied, "by TP-VERIFY"));
    assert_eq!(outcome(&r, "O-TP-CASES", "TP-VERIFY").0, Outcome::Satisfied);
    assert_eq!((r.exit, r.errors), (0, 0), "{}", check::render(&r));
    // the trace data says the procedure is implicit, and which script it is
    let tp = r.records.iter().find(|x| x.id == "TP-VERIFY").unwrap();
    let implicit = tp.implicit.as_ref().expect("implicit");
    assert_eq!(
        (implicit.script.as_str(), implicit.sha256.as_deref(), tp.status.as_deref(), tp.file.as_str(), tp.version.as_deref()),
        ("tools/verify.sh", Some(script.as_str()), Some("implicit"), "butterfly.toml", Some(version.as_str()))
    );
    let links: Vec<export::Link> = export::links(&r).into_iter().filter(|l| l.from == "TP-VERIFY").collect();
    assert_eq!((links.iter().filter(|l| l.role == "realises").count(), links.iter().filter(|l| l.role == "executes").count()), (4, 4));
    assert!(links.iter().all(|l| l.source == "implicit procedure"), "every link of it says where it comes from");
    assert!(links.iter().filter(|l| l.role == "executes").all(|l| l.resolution == "pass"));

    // the script changes after the run: the results are of another procedure
    put(&d, "tools/verify.sh", "#!/bin/sh\nmake test FAST=1\n");
    assert_ne!(versions(&d).procedure_versions["TP-VERIFY"], version);
    let r = checked(&d, Profile::Development, &ev);
    let (o, why) = outcome(&r, "O-TP-RUN", "TP-VERIFY");
    assert!(o == Outcome::Gap && why.contains("stale result: TP-VERIFY is not the version run r1 ran"), "{why}");
    assert_eq!(result_codes(&r), vec!["TR-C-02"; 4]);
    put(&d, "tools/verify.sh", "#!/bin/sh\nmake test\n");
    assert_eq!(versions(&d).procedure_versions["TP-VERIFY"], version);

    // What it declares changes after the run, and the script does not: one
    // test is now said to exercise a second case, whose own test is dropped.
    // The run was not of that procedure either.
    let declared = std::fs::read_to_string(d.join("butterfly.toml")).unwrap();
    let widened = declared
        .replace(
            "{ test = { adapter = \"generic\", id = \"t::tc-1n\" }, cases = [\"TC-1N\"] }",
            "{ test = { adapter = \"generic\", id = \"t::tc-1n\" }, cases = [\"TC-1N\", \"TC-1R\"] }",
        )
        .replace("  { test = { adapter = \"generic\", id = \"t::tc-1r\" }, cases = [\"TC-1R\"] },\n", "");
    assert_eq!((widened.matches("TC-1R").count(), declared.matches("TC-1R").count()), (2, 2), "TC-1R moved to another test");
    assert_ne!(widened, declared);
    std::fs::write(d.join("butterfly.toml"), &widened).unwrap();
    assert_ne!(versions(&d).procedure_versions["TP-VERIFY"], version, "what it declares is part of its version");
    let r = checked(&d, Profile::Release, &ev);
    let (o, why) = outcome(&r, "O-TP-RUN", "TP-VERIFY");
    assert!(o == Outcome::Gap && why.contains("stale result: TP-VERIFY is not the version run r1 ran"), "{why}");
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1R").0, Outcome::Gap, "a passing test newly said to exercise it gives it nothing");
    assert_eq!(r.exit, 3);
    std::fs::write(d.join("butterfly.toml"), &declared).unwrap();
    assert_eq!(checked(&d, Profile::Release, &ev).exit, 0);

    // a run that did not record it: not checked
    let mut h = header(&d, "r1", "all");
    h.as_object_mut().unwrap().remove("procedure_versions");
    let mut lines = vec![h];
    lines.extend(TESTS.iter().map(|(t, _)| rec(t, 1, "pass")));
    put(&d, "out/results.jsonl", &jsonl(&lines));
    let r = checked(&d, Profile::Release, &ev);
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-VERIFY"), (Outcome::NotChecked, "procedure version at run time not recorded"));
    assert_eq!(r.exit, 3);
    // one that recorded the script's digest alone recorded another version
    let mut h = header(&d, "r1", "all");
    h["procedure_versions"]["TP-VERIFY"] = json!(script);
    lines[0] = h;
    put(&d, "out/results.jsonl", &jsonl(&lines));
    assert_eq!(outcome(&checked(&d, Profile::Release, &ev), "O-TP-RUN", "TP-VERIFY").0, Outcome::Gap);

    // a script that cannot be read has no version
    generic(&d, "all", &[]);
    std::fs::remove_file(d.join("tools/verify.sh")).unwrap();
    let r = checked(&d, Profile::Development, &ev);
    assert!(said(&r, "TR-I-12")[0].starts_with("[trace.procedures.implicit] TP-VERIFY: its script tools/verify.sh cannot be read, so the procedure has no version"));
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-VERIFY"), (Outcome::NotChecked, "the version of TP-VERIFY cannot be taken"));
    assert!(versions(&d).procedure_versions.is_empty());
}

#[test]
fn a_monarch_run_can_show_an_implicit_procedures_script_changed_and_not_that_the_procedure_stands() {
    let d = implicit_project("monarch", "retries = \"last\"\n", "");
    let script = sha("#!/bin/sh\nmake test\n");
    let with = |inputs: Value| {
        let mut ev = evidence(&d);
        monarch(&mut ev, OBJECT, monarch_passing(), &[], inputs);
        checked(&d, Profile::Development, &ev)
    };
    let unrecorded = "procedure version at run time not recorded; case version at run time not recorded";
    // The script as it stands is among the files Monarch read. What the
    // procedure declared of it then is not recorded, so its version is not.
    let r = with(json!([{ "role": "requirements", "path": "reqs.toml", "sha256": "e".repeat(64) }, { "role": "artifact", "path": "tools/verify.sh", "sha256": script }]));
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-VERIFY"), (Outcome::NotChecked, unrecorded));
    // the script by name, with another digest: the run was of another script
    let r = with(json!([{ "role": "artifact", "path": "./tools/verify.sh", "sha256": "e".repeat(64) }]));
    let stale = format!("stale result: tools/verify.sh is not the script run {} ran, read at ./tools/verify.sh (eeeeeeeeeeee then, {} now)", "c".repeat(64), &script[..12]);
    let (o, why) = outcome(&r, "O-TP-RUN", "TP-VERIFY");
    assert!(o == Outcome::Gap && why.contains(&stale), "{why}");
    assert_eq!(result_codes(&r), vec!["TR-C-02"; 4]);
    // and it stays stale beside another file of today's content
    let r = with(json!([{ "role": "artifact", "path": "copy/verify.sh", "sha256": script }, { "role": "artifact", "path": "tools/verify.sh", "sha256": "e".repeat(64) }]));
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-VERIFY").0, Outcome::Gap);
    // an absolute path is not the script at its path, but ending as it does
    // it may be it: not checked, the file named beside what is not recorded
    let r = with(json!([{ "role": "artifact", "path": "/tools/verify.sh", "sha256": "e".repeat(64) }]));
    let may = format!(
        "procedure version at run time not recorded; and run {} read /tools/verify.sh, which may be tools/verify.sh, with another digest (eeeeeeeeeeee then, {} now); case version at run time not recorded",
        "c".repeat(64),
        &script[..12]
    );
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-VERIFY"), (Outcome::NotChecked, may.as_str()));
    // no input of that name: nothing is recorded of it
    let r = with(json!([{ "role": "requirements", "path": "reqs.toml", "sha256": "e".repeat(64) }]));
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-VERIFY"), (Outcome::NotChecked, unrecorded));
}

#[test]
fn a_monarch_run_that_copied_the_versions_is_still_held_to_the_script_it_read() {
    let d = implicit_project("monarch", "", "");
    let script = sha("#!/bin/sh\nmake test\n");
    // a run that copied the versions as they stand, and read the script at
    // `read`, when it is given
    let with = |read: Option<&str>| {
        let mut ev = evidence(&d);
        monarch_stating(&mut ev, monarch_passing(), Some(0), Some(&versions(&d)));
        if let Some(digest) = read {
            let tr = ev.test_results.as_mut().unwrap();
            tr.inputs.push(butterfly_model::monarch::Input { role: "artifact".into(), path: "./tools/verify.sh".into(), sha256: digest.into() });
        }
        checked(&d, Profile::Release, &ev)
    };
    // the recorded versions alone, and with the script as it stands: credited
    for read in [None, Some(script.as_str())] {
        let r = with(read);
        let (o, why) = outcome(&r, "O-TP-RUN", "TP-VERIFY");
        assert!(o == Outcome::Satisfied && why.starts_with("4 of 4 executions passed in run "), "read {read:?}: {why}");
        assert_eq!(r.exit, 0, "{}", check::render(&r));
    }
    // the run read another script: its recorded version does not make that
    // script today's, and every result of the procedure is stale
    let r = with(Some(&"e".repeat(64)));
    let stale = format!("stale result: tools/verify.sh is not the script run {} ran, read at ./tools/verify.sh (eeeeeeeeeeee then, {} now)", "c".repeat(64), &script[..12]);
    let (o, why) = outcome(&r, "O-TP-RUN", "TP-VERIFY");
    assert!(o == Outcome::Gap && why.contains(&stale), "{why}");
    for (_, case) in TESTS {
        assert_eq!(outcome(&r, "O-TC-RUN", case).0, Outcome::Gap, "{case}");
    }
    assert_eq!(result_codes(&r), vec!["TR-C-02"; 4]);
    assert_eq!(r.exit, 3);
}

/// A run that copied the versions as they stand, and read each of `read`
/// (a path and a digest), checked under `release`.
fn reading(d: &Path, read: &[(&str, &str)]) -> Report {
    let mut ev = evidence(d);
    monarch_stating(&mut ev, monarch_passing(), Some(0), Some(&versions(d)));
    let tr = ev.test_results.as_mut().unwrap();
    for (path, digest) in read {
        tr.inputs.push(butterfly_model::monarch::Input { role: "artifact".into(), path: (*path).into(), sha256: (*digest).into() });
    }
    checked(d, Profile::Release, &ev)
}

#[test]
fn a_monarch_run_is_held_to_the_script_it_read_wherever_it_read_it() {
    let d = implicit_project("monarch", "", "");
    let script = sha("#!/bin/sh\nmake test\n");
    let other = "e".repeat(64);
    let stale_at = |r: &Report, path: &str| {
        let (o, why) = outcome(r, "O-TP-RUN", "TP-VERIFY");
        let stale = format!("stale result: tools/verify.sh is not the script run {} ran, read at {path} (eeeeeeeeeeee then, {} now)", "c".repeat(64), &script[..12]);
        assert!(o == Outcome::Gap && why.contains(&stale), "{path}: {why}");
        assert_eq!(result_codes(r), vec!["TR-C-02"; 4], "{path}");
        assert_eq!(r.exit, 3, "{path}");
    };
    // not stale, and not credited: not checked, naming the file
    let withheld_at = |r: &Report, path: &str| {
        let may_be = format!("run {} read {path}, which may be tools/verify.sh, with another digest (eeeeeeeeeeee then, {} now)", "c".repeat(64), &script[..12]);
        assert_eq!(outcome(r, "O-TP-RUN", "TP-VERIFY"), (Outcome::NotChecked, may_be.as_str()), "{path}");
        for (_, case) in TESTS {
            assert_eq!(outcome(r, "O-TC-RUN", case), (Outcome::NotChecked, may_be.as_str()), "{path}: {case}");
        }
        assert!(result_codes(r).is_empty(), "{path}: {:?}", result_codes(r));
        assert_eq!(r.exit, 3, "{path}");
    };
    let credited = |r: &Report, what: &str| {
        let (o, why) = outcome(r, "O-TP-RUN", "TP-VERIFY");
        assert!(o == Outcome::Satisfied && why.starts_with("4 of 4 executions passed in run "), "{what}: {why}");
        assert_eq!(r.exit, 0, "{what}: {}", check::render(r));
    };

    // Monarch records the absolute path of each file it read, links
    // resolved (its TOR-MON-161): here, the script's own
    let here = std::fs::canonicalize(d.join("tools/verify.sh")).unwrap();
    let here = here.to_str().unwrap();
    credited(&reading(&d, &[(here, script.as_str())]), "today's script, read here");
    stale_at(&reading(&d, &[(here, other.as_str())]), here);
    // read in another directory or on another machine: the path ends with
    // the script's as butterfly.toml gives it, so it may be the script and
    // is not known to be. Another digest keeps the run from credit.
    for elsewhere in ["/home/runner/work/app/app/tools/verify.sh", "C:\\work\\app\\tools\\verify.sh", "/work/app/./tools/x/../verify.sh", "/tools/verify.sh"] {
        withheld_at(&reading(&d, &[(elsewhere, other.as_str())]), elsewhere);
    }
    // the script's path ends it, component by component
    for not in ["/work/app/verify.sh", "/work/app/other-tools/verify.sh", "/work/app/tools/verify.sh.orig", "/work/app/tools/verify.sh/data", "verify.sh"] {
        credited(&reading(&d, &[(not, other.as_str())]), not);
    }
    // every file read is compared, not the first only: the script read with
    // another digest makes the run stale beside a file that may be it, or
    // that is it and today's
    for read in [[("/work/app/tools/verify.sh", other.as_str()), (here, other.as_str())], [(here, script.as_str()), ("./tools/verify.sh", other.as_str())]] {
        let (path, _) = read[1];
        stale_at(&reading(&d, &read), path);
    }
    // and a file that may be the script withholds credit beside the script
    // as it stands, read in either order
    for read in [[(here, script.as_str()), ("/work/app/tools/verify.sh", other.as_str())], [("/work/app/tools/verify.sh", other.as_str()), (here, script.as_str())]] {
        withheld_at(&reading(&d, &read), "/work/app/tools/verify.sh");
    }
}

/// The review of aafc715: a path a Monarch run read is read as the host it
/// ran on spells one. On macOS or Linux a `\` is a byte of a name, so a
/// file named `another\tools\verify.sh` is not the script, and leaves the
/// run its credit; on Windows, and where the evidence does not say, it may
/// be, and withholds it. On Windows and macOS, which may read a name in
/// either case, so does a path that ends with the script's in another. The
/// script at its exact path, changed, is stale on
/// every host. A run that also recorded no versions is not checked for
/// both reasons, and says both, naming the file.
#[test]
fn a_path_a_run_read_is_read_as_its_host_spells_it_and_every_reason_is_given() {
    let d = implicit_project("monarch", "", "");
    let script = sha("#!/bin/sh\nmake test\n");
    let other = "e".repeat(64);
    let run = "c".repeat(64);
    // a run on `host` that read `path`, with the versions as they stand
    // when `recorded`
    let on = |host: Option<&str>, path: &str, recorded: bool| {
        let mut ev = evidence(&d);
        monarch_stating(&mut ev, monarch_passing(), Some(0), recorded.then(|| versions(&d)).as_ref());
        let tr = ev.test_results.as_mut().unwrap();
        tr.host_os = host.map(str::to_string);
        tr.inputs.push(butterfly_model::monarch::Input { role: "artifact".into(), path: path.into(), sha256: other.clone() });
        checked(&d, Profile::Release, &ev)
    };
    let may_be = |path: &str| format!("run {run} read {path}, which may be tools/verify.sh, with another digest (eeeeeeeeeeee then, {} now)", &script[..12]);
    for host in ["macos", "linux"] {
        for path in ["another\\tools\\verify.sh", "/work/another\\tools\\verify.sh", "C:\\work\\app\\tools\\verify.sh", "tools\\verify.sh"] {
            let r = on(Some(host), path, true);
            let (o, why) = outcome(&r, "O-TP-RUN", "TP-VERIFY");
            assert!(o == Outcome::Satisfied && why.starts_with("4 of 4 executions passed in run "), "{host} {path}: {why}");
            for (_, case) in TESTS {
                assert_eq!(outcome(&r, "O-TC-RUN", case).0, Outcome::Satisfied, "{host} {path}: {case}");
            }
            assert_eq!(r.exit, 0, "{host} {path}: {}", check::render(&r));
        }
        // a path that ends with the script's as POSIX spells it may be it
        let r = on(Some(host), "/work/app/tools/verify.sh", true);
        assert_eq!(outcome(&r, "O-TP-RUN", "TP-VERIFY"), (Outcome::NotChecked, may_be("/work/app/tools/verify.sh").as_str()), "{host}");
    }
    for host in [Some("windows"), None] {
        for path in ["another\\tools\\verify.sh", "C:\\work\\app\\tools\\verify.sh"] {
            let r = on(host, path, true);
            assert_eq!(outcome(&r, "O-TP-RUN", "TP-VERIFY"), (Outcome::NotChecked, may_be(path).as_str()), "{host:?} {path}");
            for (_, case) in TESTS {
                assert_eq!(outcome(&r, "O-TC-RUN", case), (Outcome::NotChecked, may_be(path).as_str()), "{host:?} {path}: {case}");
            }
            assert_eq!(r.exit, 3, "{host:?} {path}");
        }
    }
    // a name that is the script's but for its case may be it where the host
    // may read either case: not on Linux
    let cased = "/work/app/TOOLS/Verify.sh";
    for host in [Some("macos"), Some("windows"), None] {
        assert_eq!(outcome(&on(host, cased, true), "O-TP-RUN", "TP-VERIFY"), (Outcome::NotChecked, may_be(cased).as_str()), "{host:?}");
    }
    let r = on(Some("linux"), cased, true);
    assert_eq!((outcome(&r, "O-TP-RUN", "TP-VERIFY").0, r.exit), (Outcome::Satisfied, 0));
    // `tools\verify.sh` is the script's own path as Windows spells it, and
    // may be it where the host is not recorded
    let r = on(Some("windows"), "tools\\verify.sh", true);
    let (o, why) = outcome(&r, "O-TP-RUN", "TP-VERIFY");
    assert!(o == Outcome::Gap && why.contains("stale result: tools/verify.sh is not the script run"), "{why}");
    assert_eq!(outcome(&on(None, "tools\\verify.sh", true), "O-TP-RUN", "TP-VERIFY"), (Outcome::NotChecked, may_be("tools\\verify.sh").as_str()));
    // the script itself, changed, read where it is: stale on every host
    let here = std::fs::canonicalize(d.join("tools/verify.sh")).unwrap();
    let here = here.to_str().unwrap();
    for host in [Some("macos"), Some("windows"), None] {
        let r = on(host, here, true);
        let (o, why) = outcome(&r, "O-TP-RUN", "TP-VERIFY");
        assert!(o == Outcome::Gap && why.contains(&format!("is not the script run {run} ran, read at {here}")), "{host:?}: {why}");
        assert_eq!(r.exit, 3, "{host:?}");
    }
    // no versions recorded, and a file that may be the script read: not
    // checked, for both reasons, the file named
    let r = on(Some("macos"), "/work/app/tools/verify.sh", false);
    let (o, why) = outcome(&r, "O-TP-RUN", "TP-VERIFY");
    assert_eq!(o, Outcome::NotChecked, "{why}");
    assert!(why.contains("procedure version at run time not recorded") && why.contains(&may_be("/work/app/tools/verify.sh")), "{why}");
    for (_, case) in TESTS {
        let (o, why) = outcome(&r, "O-TC-RUN", case);
        assert!(o == Outcome::NotChecked && why.contains("version at run time not recorded") && why.contains(&may_be("/work/app/tools/verify.sh")), "{case}: {why}");
    }
    // and where the file is the script at its exact path, the gap stands
    let r = on(Some("macos"), here, false);
    let (o, why) = outcome(&r, "O-TP-RUN", "TP-VERIFY");
    assert!(o == Outcome::Gap && why.contains(&format!("read at {here}")), "{why}");
}

/// Read through a link, the script is the file the link leads to, and
/// that is the path Monarch records.
#[cfg(unix)]
#[test]
fn a_script_read_through_a_link_is_known_by_the_path_it_leads_to_where_the_run_was_made() {
    let d = implicit_project("monarch", "", "");
    let script = sha("#!/bin/sh\nmake test\n");
    // tools/ is a link to scripts/, which holds the script
    std::fs::rename(d.join("tools"), d.join("scripts")).unwrap();
    std::os::unix::fs::symlink("scripts", d.join("tools")).unwrap();
    let here = std::fs::canonicalize(d.join("tools/verify.sh")).unwrap();
    let here = here.to_str().unwrap();
    assert!(here.ends_with("/scripts/verify.sh"), "{here}");
    let other = "e".repeat(64);
    let r = reading(&d, &[(here, other.as_str())]);
    let (o, why) = outcome(&r, "O-TP-RUN", "TP-VERIFY");
    assert!(o == Outcome::Gap && why.contains(&format!("read at {here} (eeeeeeeeeeee then, {} now)", &script[..12])), "{why}");
    assert_eq!(r.exit, 3);
    // The resolved suffix survives relocation. Neither this observation
    // nor the supplied procedure version can establish a pass in the copy.
    let r = reading(&d, &[("/work/app/scripts/verify.sh", other.as_str())]);
    let (o, why) = outcome(&r, "O-TP-RUN", "TP-VERIFY");
    assert_eq!((o, r.exit), (Outcome::NotChecked, 3), "{why}");
    assert!(why.contains("/work/app/scripts/verify.sh"), "{why}");
    for (_, case) in TESTS {
        assert_eq!(outcome(&r, "O-TC-RUN", case).0, Outcome::NotChecked);
    }
}

/// BF-TRACE-027. Only the exact observed target can corroborate a linked
/// script. No matching observation clears a different conflicting input.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_linked_script_needs_a_matching_local_observation_without_conflicts() {
    let d = implicit_project("monarch", "", "");
    let script = sha("#!/bin/sh\nmake test\n");
    std::fs::rename(d.join("tools/verify.sh"), d.join("target.sh")).unwrap();
    std::os::unix::fs::symlink("../target.sh", d.join("tools/verify.sh")).unwrap();
    let here = d.join("target.sh").canonicalize().unwrap().to_str().unwrap().to_owned();
    let check = |host: Option<&str>, paths: &[(&str, &str)]| {
        let mut ev = evidence(&d);
        monarch_stating(&mut ev, monarch_passing(), Some(0), Some(&versions(&d)));
        let tr = ev.test_results.as_mut().unwrap();
        tr.host_os = host.map(str::to_string);
        for &(path, digest) in paths {
            tr.inputs.push(butterfly_model::monarch::Input { role: "artifact".into(), path: path.to_owned(), sha256: digest.to_owned() });
        }
        let r = checked(&d, Profile::Release, &ev);
        let (state, reason) = outcome(&r, "O-TP-RUN", "TP-VERIFY");
        for (_, c) in TESTS {
            assert_eq!(outcome(&r, "O-TC-RUN", c).0, state);
        }
        (state, r.exit, reason.to_owned())
    };
    let local = Some(std::env::consts::OS);
    let good = (here.as_str(), script.as_str());
    assert_eq!(check(local, &[good]).0, Outcome::Satisfied);
    for host in [None, Some("ios"), Some("other")] {
        assert_eq!(check(host, &[good]).0, Outcome::NotChecked);
    }
    for input in [vec![], vec![("tools/verify.sh", script.as_str())], vec![("/moved/target.sh", script.as_str())]] {
        assert_eq!(check(local, &input).0, Outcome::NotChecked);
    }
    let other = "e".repeat(64);
    let a = ("/a/target.sh", other.as_str());
    let b = ("/b/tools/verify.sh", other.as_str());
    let (state, exit, reason) = check(local, &[a, b, good, a]);
    assert_eq!((state, exit), (Outcome::NotChecked, 3));
    assert_eq!(reason.matches(a.0).count(), 1);
    assert!(reason.contains(b.0));
    assert_eq!(check(local, &[good, b, a]).2, reason);
    assert_eq!(check(local, &[a, good, (here.as_str(), other.as_str())]).0, Outcome::Gap);
    std::fs::hard_link(&here, d.join("also.sh")).unwrap();
    assert_eq!(check(local, &[good]).0, Outcome::NotChecked);
}

/// Exercise the negative comparison even on hosts without APFS aliases.
#[test]
fn a_different_unicode_spelling_never_clears_a_conflicting_monarch_input() {
    for (declared, read) in [("vérify.sh", "ve\u{301}rify.sh"), ("σ.sh", "ς.sh"), ("k.sh", "\u{212a}.sh")] {
        let d = implicit_project("monarch", "", "");
        let config = d.join("butterfly.toml");
        let cfg = std::fs::read_to_string(&config).unwrap().replace("verify.sh", declared);
        std::fs::write(&config, cfg).unwrap();
        std::fs::rename(d.join("tools/verify.sh"), d.join("tools").join(declared)).unwrap();
        let old = format!("/old/tools/{read}");
        let mut ev = evidence(&d);
        monarch_stating(&mut ev, monarch_passing(), Some(0), Some(&versions(&d)));
        ev.test_results.as_mut().unwrap().inputs.push(butterfly_model::monarch::Input { role: "artifact".into(), path: old.clone(), sha256: "e".repeat(64) });
        for host in ["macos", "ios", "windows", "", "unknown-host"] {
            ev.test_results.as_mut().unwrap().host_os = Some(host.into());
            for (profile, expected) in [(Profile::Development, 0), (Profile::Release, 3)] {
                let r = checked(&d, profile, &ev);
                let (o, reason) = outcome(&r, "O-TP-RUN", "TP-VERIFY");
                assert_eq!((o, r.exit), (Outcome::NotChecked, expected), "{host}: {reason}");
                assert!(reason.contains(&old), "{reason}");
                for (_, case) in TESTS {
                    assert_eq!(outcome(&r, "O-TC-RUN", case).0, Outcome::NotChecked);
                }
            }
        }
    }
}

#[test]
fn an_implicit_procedure_declares_what_a_record_would() {
    let body = format!("{}{}", the_requirements(), the_cases());
    let with = |implicit: &str, body: &str| {
        let d = project(&toml_with("", implicit), &[("r/records.yaml", body), ("tools/verify.sh", "x")]);
        checked(&d, Profile::Development, &evidence(&d))
    };
    let errors_of =
        |r: &Report| r.findings.iter().filter(|f| f.severity == Severity::Error && f.id.as_deref() == Some("TP-VERIFY")).map(|f| (f.code, f.message.clone())).collect::<Vec<_>>();
    let head = "[trace.procedures.implicit]\nid = \"TP-VERIFY\"\nscript = \"tools/verify.sh\"\n";

    // nothing is inferred: with no cases and no executions it implements and runs nothing
    let r = with(head, &body);
    assert_eq!(
        errors_of(&r),
        vec![
            ("TR-I-03", "[trace.procedures.implicit] TP-VERIFY: `implements` is required: the test cases this procedure was developed from".to_string()),
            ("TR-I-03", "[trace.procedures.implicit] TP-VERIFY: `executes` is required: the tests it runs, each with the cases it exercises".to_string()),
        ]
    );
    assert_eq!(outcome(&r, "O-TC-TP", "TC-1N").0, Outcome::Gap, "no case is taken to be its");
    // an execution with no cases, an unknown adapter, a case it does not implement
    let r = with(&format!("{head}implements = [\"TC-1N\"]\nexecutes = [{{ test = {{ adapter = \"pytest\", id = \"t::a\" }} }}, {{ test = {{ adapter = \"generic\", id = \"t::b\" }}, cases = [\"TC-1N\", \"TC-1R\"] }}]\n"), &body);
    let errors = errors_of(&r);
    assert!(errors.contains(&("TR-I-03", "[trace.procedures.implicit] TP-VERIFY: each `executes` entry lists the cases it exercises in `cases`".to_string())), "{errors:?}");
    assert!(errors.contains(&("TR-I-13", "[trace.procedures.implicit] TP-VERIFY: adapter \"pytest\" is not one of monarch, junit, generic".to_string())), "{errors:?}");
    assert!(errors.iter().any(|(code, _)| *code == "TR-L-07"), "its links are checked as a record's are: {errors:?}");
    // an ID that is not a procedure's, and one a record already has
    let r = with(&head.replace("TP-VERIFY", "VERIFY"), &body);
    assert!(r.findings.iter().any(|f| f.code == "TR-I-02" && f.message.contains("VERIFY: the ID of a test procedure starts with \"TP-\"")), "{}", check::render(&r));
    let r = with(&format!("{}\n", implicit("generic").replace("TP-VERIFY", "TP-1")), &records_on("generic"));
    assert!(r.findings.iter().any(|f| f.code == "TR-I-01" && f.message.starts_with("TP-1 is defined twice: first at r/records.yaml:")), "{}", check::render(&r));
    assert_eq!(r.records.iter().filter(|x| x.id == "TP-1").count(), 1);
}

#[test]
fn an_execution_names_an_adapter_that_exists() {
    let d = project_on("pytest", "", "");
    let r = checked(&d, Profile::Development, &evidence(&d));
    let found: Vec<&str> = said(&r, "TR-I-13");
    assert_eq!(found.len(), 4);
    assert_eq!(found[0], "TP-1: adapter \"pytest\" is not one of monarch, junit, generic");
    assert_eq!(r.exit, 3, "it would otherwise stay not checked for ever");
}

// =====================================================================
// What an independent review of the first build found
// =====================================================================

#[test]
fn two_inputs_of_one_run_are_each_read_against_the_versions_they_recorded() {
    // one CI run in two files, both headers naming it
    let d = project_on("generic", "", "[trace.results]\ngeneric = [\"out/a.jsonl\", \"out/b.jsonl\"]\n");
    let ev = evidence(&d);
    let part = |name: &str, header: Value, tests: &[&str]| {
        let mut lines = vec![header];
        lines.extend(tests.iter().map(|t| rec(t, 1, "pass")));
        put(&d, name, &jsonl(&lines));
    };
    let bare = || {
        let mut h = header(&d, "ci-1", "all");
        h.as_object_mut().unwrap().retain(|k, _| !k.ends_with("_versions"));
        h
    };
    let (first, second) = (["t::tc-1n", "t::tc-1r"], ["t::tc-2n", "t::tc-2r"]);
    // both record the versions that stand
    part("out/a.jsonl", header(&d, "ci-1", "all"), &first);
    part("out/b.jsonl", header(&d, "ci-1", "all"), &second);
    let r = checked(&d, Profile::Release, &ev);
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1"), (Outcome::Satisfied, "4 of 4 executions passed in run ci-1"));
    assert_eq!(r.exit, 0, "{}", check::render(&r));
    let x = execution(&r, "t::tc-2n");
    assert_eq!((x.run.as_deref(), x.input.as_deref()), (Some("ci-1"), Some("out/b.jsonl")));

    // The second records another version of a case it holds. The first has
    // the same run identifier and the right versions: they are not its.
    let mut stale = header(&d, "ci-1", "all");
    stale["case_versions"]["TC-2N"] = json!("d".repeat(64));
    part("out/b.jsonl", stale, &second);
    let r = checked(&d, Profile::Release, &ev);
    assert!(outcome(&r, "O-TC-RUN", "TC-2N").1.contains("stale result: TC-2N is not the version run ci-1 ran (dddddddddddd then"), "{}", check::render(&r));
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-2R").0, Outcome::Satisfied);
    assert_eq!((result_codes(&r), r.exit), (vec!["TR-C-02"], 3));

    // the second records no version at all
    part("out/b.jsonl", bare(), &second);
    let r = checked(&d, Profile::Release, &ev);
    let unrecorded = "procedure version at run time not recorded; case version at run time not recorded";
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-2N"), (Outcome::NotChecked, unrecorded));
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N").0, Outcome::Satisfied, "the first input's results are still its own");
    assert_eq!(r.exit, 3);

    // the smallest form: a first input that holds nothing but the run's name
    put(&d, "out/a.jsonl", &jsonl(&[json!({ "schema": "butterfly-results/1", "run_id": "ci-1" })]));
    part("out/b.jsonl", bare(), &["t::tc-1n", "t::tc-1r", "t::tc-2n", "t::tc-2r"]);
    let r = checked(&d, Profile::Release, &ev);
    for (_, case) in TESTS {
        assert_eq!(outcome(&r, "O-TC-RUN", case), (Outcome::NotChecked, unrecorded));
    }
    assert_eq!(r.exit, 3);

    // the first holds a test for another build, and versions that stand; the
    // second holds it for this build, and records another version
    let mut lines = vec![header(&d, "ci-1", "all"), json!({ "build": build_of(OTHER, REV), "test": "t::tc-2n", "outcome": "pass" })];
    lines.extend(first.iter().map(|t| rec(t, 1, "pass")));
    put(&d, "out/a.jsonl", &jsonl(&lines));
    let mut stale = header(&d, "ci-1", "all");
    stale["case_versions"]["TC-2N"] = json!("d".repeat(64));
    part("out/b.jsonl", stale, &second);
    let r = checked(&d, Profile::Development, &ev);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-2N").0, Outcome::Gap, "the header compared is the one of the input that holds it");

    // JUnit: two reports of one run, each with its manifest
    let d = project_on(
        "junit",
        "",
        "[trace.results]\njunit = [{ report = \"out/unit.xml\", manifest = \"out/unit.json\" }, { report = \"out/integ.xml\", manifest = \"out/integ.json\" }]\n",
    );
    let ev = evidence(&d);
    let report = |name: &str, tests: &[&str], edit: &dyn Fn(&mut Value)| {
        let xml = junit_xml(&tests.iter().map(|t| testcase(t, "")).collect::<String>());
        put(&d, &format!("out/{name}.xml"), &xml);
        let mut m = manifest(&d, &xml, Some("all"));
        edit(&mut m);
        put(&d, &format!("out/{name}.json"), &m.to_string());
    };
    report("unit", &first, &|_| {});
    report("integ", &second, &|_| {});
    assert_eq!(checked(&d, Profile::Release, &ev).exit, 0);
    report("integ", &second, &|m| m["procedure_versions"]["TP-1"] = json!("e".repeat(64)));
    let r = checked(&d, Profile::Release, &ev);
    assert!(outcome(&r, "O-TC-RUN", "TC-2R").1.contains("stale result: TP-1 is not the version run ci-42 ran (eeeeeeeeeeee then"), "{}", check::render(&r));
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N").0, Outcome::Satisfied);
    assert_eq!(r.exit, 3);
}

#[test]
fn an_entry_that_names_no_test_leaves_its_cases_open() {
    let nameless = "  - id: TP-2\n    status: approved\n    implements: [TC-1N]\n    environment: host\n    steps: run it\n    evaluation: verdict per test\n    executes:\n      - cases: [TC-1N]\n";
    let body = format!("{}{}{}{nameless}", the_requirements(), the_cases(), the_procedure("generic"));
    let d = project(&toml_with("", GENERIC), &[("r/records.yaml", &body)]);
    generic(&d, "all", &[]);
    let r = checked(&d, Profile::Development, &evidence(&d));
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::Gap, "TP-2: an execution names no test"), "TP-1's pass does not cover for it");
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-2"), (Outcome::Gap, "an execution names no test"));
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1R").0, Outcome::Satisfied);
    let link = export::links(&r).into_iter().find(|l| l.from == "TP-2" && l.role == "executes").unwrap();
    assert_eq!((link.to.as_str(), link.resolution.as_str()), ("?:?", "unresolved: names no test"));

    // where it is the only entry listing a case, the case is a gap, not "no results given"
    let only = nameless.replace("TC-1N", "TC-1R").replace("TP-2", "TP-3");
    let body = format!(
        "{}{}{}{only}",
        the_requirements(),
        the_cases(),
        procs(&[tp_on("TP-1", "approved", "generic", &[("t::tc-1n", &["TC-1N"]), ("t::tc-2n", &["TC-2N"]), ("t::tc-2r", &["TC-2R"])])])
    );
    put(&d, "r/records.yaml", &body);
    generic_without(&d, "all", &["t::tc-1r"], &[]);
    let r = checked(&d, Profile::Development, &evidence(&d));
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1R"), (Outcome::Gap, "TP-3: an execution names no test"));
}

#[test]
fn a_test_whose_outcome_is_not_read_is_still_a_test_the_run_holds() {
    let d = project_on("junit", "", JUNIT);
    let ev = evidence(&d);
    let with_extra = |extra: &str| {
        junit(&d, &junit_xml(&format!("{}{extra}", TESTS.iter().map(|(t, _)| testcase(t, "")).collect::<String>())), Some("all"));
        checked(&d, Profile::Release, &ev)
    };
    // an undeclared test, plainly written
    let r = with_extra("<testcase classname=\"x\" name=\"extra\"/>");
    assert_eq!(said(&r, "TR-U-04"), vec!["junit:x::extra ran in run ci-42, and traces to no case or procedure (DO-178C 6.4.4.1.d)"]);
    assert_eq!(r.exit, 3);
    // and in each form whose outcome is not read: it is reported all the same
    for form in [
        "<testcase classname=\"x\" name=\"extra\"><passed/></testcase>",
        "<testcase classname=\"x\" name=\"extra\" status=\"executed\"/>",
        "<testcase classname=\"x\" name=\"extra\"><Failure message=\"boom\"/></testcase>",
    ] {
        let r = with_extra(form);
        assert_eq!((said(&r, "TR-U-04").len(), r.exit), (1, 3), "{form}");
    }
    // one that was skipped did not run, and binds to nothing
    let r = with_extra("<testcase classname=\"x\" name=\"extra\"><skipped/></testcase>");
    assert_eq!((said(&r, "TR-U-04").len(), r.exit), (0, 0));
    // a test case where no suite holds it is neither read nor left out: the report is refused
    let r = with_extra("<group><testcase classname=\"x\" name=\"extra\"/></group>");
    assert_eq!(said(&r, "TR-I-12"), vec!["[trace.results] junit: out/junit.xml is not read as a JUnit report: it holds a <testcase> inside <group>, where no test suite holds it"]);

    // declared, its outcome not read: a gap that does not say it did not run
    let t = "t::tc-1n";
    junit(&d, &junit_with(&[(t, &testcase(t, "<aborted/>"))]), Some("all"));
    let r = checked(&d, Profile::Development, &ev);
    let unread = "is not taken to have run: its outcome is not one this reads (<aborted> is not an element this reads)";
    assert_eq!(said(&r, "TR-R-06"), vec![format!("junit:t::tc-1n {unread}")]);
    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::Gap, format!("TP-1 junit:t::tc-1n {unread}").as_str()));
    assert_eq!(serde_json::to_value(&execution(&r, t).attempts).unwrap(), json!([{ "index": 1, "verdict": "unread", "message": "<aborted> is not an element this reads" }]));
}

#[test]
fn a_disposition_explains_the_attempt_that_decided_and_no_other() {
    let d = project_on("generic", "retries = \"last\"\n", GENERIC);
    let ev = evidence(&d);
    let explained = |attempt: u32, outcome: &str| {
        let mut r = rec("t::tc-1n", attempt, outcome);
        r["disposition"] = json!({ "explanation": "the bench supply drooped", "reviewer": "A. Reviewer", "date": "2026-12-01", "problem_report": "PR-9" });
        r
    };
    // recorded with the first attempt, and the second fails too: the failure that decides has none
    generic(&d, "all", &[explained(1, "fail"), rec("t::tc-1n", 2, "fail")]);
    let r = checked(&d, Profile::Development, &ev);
    assert!(execution(&r, "t::tc-1n").disposition.is_none());
    assert!(said(&r, "TR-R-01")[0].contains("with no disposition that names a problem report"));
    // recorded with the attempt that decides
    generic(&d, "all", &[rec("t::tc-1n", 1, "fail"), explained(2, "fail")]);
    let r = checked(&d, Profile::Development, &ev);
    assert_eq!(said(&r, "TR-R-01"), vec!["generic:t::tc-1n failed; explained under PR-9 by A. Reviewer on 2026-12-01: the bench supply drooped. The execution stays failed"]);
    assert_eq!((outcome(&r, "O-TC-RUN", "TC-1N").0, r.exit), (Outcome::Gap, 3), "explained is not passed");
    // a pass is not explained by what was said of an earlier failure
    generic(&d, "all", &[explained(1, "fail"), rec("t::tc-1n", 2, "pass")]);
    let r = checked(&d, Profile::Development, &ev);
    let x = execution(&r, "t::tc-1n");
    assert_eq!((x.ended, x.disposition.is_none()), (Ended::PassAfterRetry, true));
}

#[test]
fn what_a_run_says_is_shown_as_text_and_kept_short() {
    let d = project_on("generic", "", GENERIC);
    let mut failed = rec("t::tc-1n", 1, "fail");
    failed["message"] = json!(format!("\u{1b}[31mred\u{1b}[0m\nFAIL O-TC-RUN forged line {}", "x".repeat(5000)));
    generic(&d, "all", &[failed]);
    let r = checked(&d, Profile::Development, &evidence(&d));
    let text = check::render(&r);
    assert!(!text.contains('\u{1b}'), "no escape sequence reaches the terminal");
    assert!(text.contains("\\u{1b}[31mred\\u{1b}[0m\\nFAIL O-TC-RUN forged line"), "{text}");
    assert_eq!(text.lines().filter(|l| l.trim_start().starts_with("FAIL O-TC-RUN")).count(), 1, "a message cannot write a line of the report: {text}");
    // a name the run gives is shown no longer in a finding
    generic(&d, "all", &[rec(&format!("t::{}", "n".repeat(5000)), 1, "pass")]);
    let named = checked(&d, Profile::Development, &evidence(&d));
    let found = said(&named, "TR-U-04");
    assert!(found.len() == 1 && found[0].chars().count() < 320 && found[0].contains("nnnn… ran in run r1"), "{found:?}");
    // the message is the run's, of any length, and is repeated wherever its execution is
    let x = execution(&r, "t::tc-1n");
    assert!(x.reason.chars().count() < 220 && x.reason.ends_with('…'), "{} characters", x.reason.chars().count());
    assert!(text.len() < 4000, "{} bytes", text.len());
}

// =====================================================================
// The configuration, the sidecar and the export
// =====================================================================

#[test]
fn the_result_inputs_are_named_relative_to_the_configuration_and_once() {
    let parse = |sections: &str| config::parse(&toml_with("", sections), Path::new("proj/butterfly.toml"));
    let refused = |sections: &str, says: &str| {
        let e = parse(sections).expect_err(sections);
        assert!(e.contains(says) && e.contains("proj/butterfly.toml"), "{sections:?}: {e}");
    };
    let c = parse(&format!("{JUNIT}generic = [\"a.jsonl\", \"b.jsonl\"]\n")).unwrap().unwrap();
    assert_eq!(c.results.junit.iter().map(|j| (j.report.as_str(), j.manifest.as_deref())).collect::<Vec<_>>(), [("out/junit.xml", Some("out/run.json"))]);
    assert_eq!(c.results.generic, ["a.jsonl", "b.jsonl"]);
    assert!(parse("").unwrap().unwrap().results.junit.is_empty());

    refused("[trace.results]\ngeneric = [\"/tmp/results.jsonl\"]\n", "[trace.results] generic \"/tmp/results.jsonl\" is absolute");
    refused("[trace.results]\njunit = [{ report = \"/tmp/j.xml\" }]\n", "is absolute");
    refused("[trace.results]\njunit = [{ report = \"j.xml\", manifest = \"/tmp/run.json\" }]\n", "is absolute");
    refused("[trace.results]\ngeneric = [\"\"]\n", "[trace.results] generic is empty");
    refused("[trace.results]\ngeneric = [\"a.jsonl\", \"a.jsonl\"]\n", "[trace.results] names \"a.jsonl\" twice");
    refused("[trace.results]\njunit = [{ report = \"a.xml\", manifest = \"a.xml\" }]\n", "names \"a.xml\" twice");
    refused("[trace.results]\ntap = [\"a.tap\"]\n", "unknown field `tap`");
    refused("[trace.results]\njunit = [{ report = \"a.xml\", run = \"r.json\" }]\n", "unknown field `run`");
    refused("[trace.results]\njunit = [{ manifest = \"r.json\" }]\n", "missing field `report`");
    refused("[trace.procedures.implicit]\nid = \" \"\nscript = \"s.sh\"\n", "[trace.procedures.implicit] id is empty");
    refused("[trace.procedures.implicit]\nid = \"TP-V\"\nscript = \"/bin/sh\"\n", "is absolute");
    refused("[trace.procedures.implicit]\nid = \"TP-V\"\n", "missing field `script`");
    refused("[trace.procedures.explicit]\nid = \"TP-V\"\n", "unknown field `explicit`");

    // they are part of the effective configuration
    let digest = |sections: &str| parse(sections).unwrap().unwrap().digest();
    assert_ne!(digest(""), digest(GENERIC));
    assert_ne!(digest(GENERIC), digest(JUNIT));
    assert_ne!(digest(&implicit("generic")), digest(&implicit("junit")));
    assert_ne!(digest(""), digest(ACCEPT_WAIVERS));
}

#[test]
fn a_sidecar_is_stale_when_a_result_a_manifest_or_an_implicit_script_changes() {
    const TOOL: &str = "butterfly test";
    let text = |ev: &Evidence| serde_json::to_string(ev).unwrap();
    let built = |d: &Path, ev: &Evidence| sidecar::build(&load(d), Profile::Development, &d.join("evidence.json"), &text(ev), ev, None, TOOL).expect("builds").0;
    let reasons =
        |side: &sidecar::Sidecar, d: &Path, ev: &Evidence| sidecar::currency(side, &load(d), Profile::Development, &d.join("evidence.json"), &text(ev), ev, None, TOOL).reasons;

    // the results file
    let d = project_on("generic", "", GENERIC);
    let ev = evidence(&d);
    generic(&d, "all", &[]);
    let side = built(&d, &ev);
    assert_eq!(side.binding.results.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["out/results.jsonl"]);
    assert_eq!(side.binding.results[0].sha256, sha(&std::fs::read_to_string(d.join("out/results.jsonl")).unwrap()));
    assert_eq!(reasons(&side, &d, &ev), Vec::<String>::new());
    generic(&d, "all", &[rec("t::tc-1n", 1, "fail")]);
    assert_eq!(reasons(&side, &d, &ev), ["out/results.jsonl changed since the trace was built"]);
    std::fs::remove_file(d.join("out/results.jsonl")).unwrap();
    assert_eq!(reasons(&side, &d, &ev), ["out/results.jsonl changed since the trace was built"], "gone is changed");
    // an input the configuration now also names
    generic(&d, "all", &[]);
    std::fs::write(d.join("butterfly.toml"), toml_with("", "[trace.results]\ngeneric = [\"out/results.jsonl\", \"out/more.jsonl\"]\n")).unwrap();
    let why = reasons(&side, &d, &ev);
    assert!(
        why.contains(&"the [trace] configuration changed since the trace was built".to_string())
            && why.contains(&"out/more.jsonl is read now, and was not when the trace was built".to_string()),
        "{why:?}"
    );
    // and one it no longer names
    std::fs::write(d.join("butterfly.toml"), toml_with("", "")).unwrap();
    let why = reasons(&side, &d, &ev);
    assert!(why.contains(&"\"out/results.jsonl\" was read when the trace was built, and is not now".to_string()), "{why:?}");
    std::fs::write(d.join("butterfly.toml"), toml_with("", "[trace.results]\ngeneric = [\"out/results.jsonl\", \"out/more.jsonl\"]\n")).unwrap();
    // a sidecar round-trips with its result binding
    let back: sidecar::Sidecar = serde_json::from_str(&serde_json::to_string(&built(&d, &ev)).unwrap()).unwrap();
    assert_eq!(back.binding.results.len(), 2);
    assert!(back.binding.results[1].sha256.starts_with("unread: "), "an input that is not there is bound as one");

    // the report and its manifest, each alone
    let d = project_on("junit", "", JUNIT);
    let ev = evidence(&d);
    let xml = junit_with(&[]);
    junit(&d, &xml, Some("all"));
    let side = built(&d, &ev);
    assert_eq!(side.binding.results.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["out/junit.xml", "out/run.json"]);
    assert_eq!(reasons(&side, &d, &ev), Vec::<String>::new());
    put(&d, "out/run.json", &manifest(&d, &xml, Some("none-allowed")).to_string());
    assert_eq!(reasons(&side, &d, &ev), ["out/run.json changed since the trace was built"]);
    junit(&d, &junit_with(&[("t::tc-1n", &testcase("t::tc-1n", "<failure/>"))]), Some("all"));
    assert_eq!(reasons(&side, &d, &ev), ["out/junit.xml changed since the trace was built", "out/run.json changed since the trace was built"]);

    // only the implicit procedure's script
    let d = implicit_project("generic", "", GENERIC);
    let ev = evidence(&d);
    generic(&d, "all", &[]);
    let side = built(&d, &ev);
    assert_eq!(side.binding.results.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["out/results.jsonl", "tools/verify.sh"]);
    assert_eq!(reasons(&side, &d, &ev), Vec::<String>::new());
    put(&d, "tools/verify.sh", "#!/bin/sh\nmake test FAST=1\n");
    assert_eq!(reasons(&side, &d, &ev), ["tools/verify.sh changed since the trace was built"]);

    // Monarch's results are in the evidence, and bound with it
    let d = project_on("monarch", "", "");
    let mut ev = evidence(&d);
    monarch(&mut ev, OBJECT, monarch_passing(), &[], json!([]));
    let side = built(&d, &ev);
    assert!(side.binding.results.is_empty());
    let mut failed = ev.clone();
    monarch(&mut failed, OBJECT, vec![monarch_test("t::tc-1n", "fail", &["HLR-1"], &["TC-1N"])], &[], json!([]));
    assert!(reasons(&side, &d, &failed)[0].starts_with("the evidence is not the file the trace was built from"));
}

/// The export of a project's sidecar, built and found current under
/// `profile`: the links, the CSV, the JSON and the HTML.
fn exported(d: &Path, ev: &Evidence, profile: Profile) -> (Vec<export::Link>, String, Value, String) {
    const TOOL: &str = "butterfly test";
    let text = serde_json::to_string(ev).unwrap();
    let cfg = load(d);
    let side = sidecar::build(&cfg, profile, &d.join("evidence.json"), &text, ev, None, TOOL).unwrap().0;
    let cur = sidecar::currency(&side, &cfg, profile, &d.join("evidence.json"), &text, ev, None, TOOL);
    let r = cur.report().expect("current");
    let checked = export::Checked { binding: cur.binding.as_ref().unwrap(), recorded_by: &side.tool, checked_by: TOOL };
    (export::links(r), export::csv(r), export::json(&side, &checked, r), export::html(&side, &checked, r))
}

#[test]
fn the_export_shows_what_each_execution_came_to() {
    let d = project(
        &toml_with("", &format!("{GENERIC}\n{ACCEPT_WAIVERS}")),
        &[("r/records.yaml", &records_on("generic")), ("waivers.yaml", &waiver("W-1", "r<1>", "generic", "t::tc-1n", &["TC-1N"]))],
    );
    let ev = evidence(&d);
    let mut failed = rec("t::tc-1n", 1, "fail");
    failed["message"] = json!("<b>expected</b> 3");
    failed["disposition"] = json!({ "explanation": "known <i>drift</i>", "reviewer": "A. Reviewer", "date": "2026-12-01", "problem_report": "PR-9" });
    let mut lines = vec![header(&d, "r<1>", "all"), failed, rec("t::tc-1r", 1, "skip")];
    lines.extend(TESTS[2..].iter().map(|(t, _)| rec(t, 1, "pass")));
    put(&d, "out/results.jsonl", &jsonl(&lines));
    let (links, csv, json, html) = exported(&d, &ev, Profile::Release);

    // each execution, with what it came to and the run it was decided from
    let exec =
        |test: &str| links.iter().find(|l| l.role == "executes" && l.to == format!("generic:{test}")).map(|l| (l.from.as_str(), l.resolution.as_str(), l.detail.as_str())).unwrap();
    assert_eq!(exec("t::tc-1n"), ("TP-1", "fail: failed: <b>expected</b> 3", "cases: TC-1N; run r<1>; TC-1N waived by W-1"), "failed stays failed, with its waiver beside it");
    assert_eq!(exec("t::tc-1r"), ("TP-1", "not run: skipped", "cases: TC-1R; run r<1>"));
    assert_eq!(exec("t::tc-2n"), ("TP-1", "pass", "cases: TC-2N; run r<1>"));
    assert!(csv.contains("executes,TP-1,TP,generic:t::tc-2n,test,yaml,pass,cases: TC-2N; run r<1>\r\n"), "{csv}");

    assert_eq!(json["runs"][0]["id"], "r<1>");
    assert_eq!(json["runs"][0]["attempts"], "all");
    assert_eq!(json["executions"].as_array().unwrap().len(), 4);
    assert_eq!((&json["executions"][0]["ended"], &json["executions"][0]["credit"]), (&json!("fail"), &json!("waived")));
    assert_eq!(json["executions"][0]["input"], "out/results.jsonl");
    assert_eq!(json["executions"][0]["waived"]["TC-1N"], "W-1");
    assert_eq!(json["executions"][0]["disposition"]["problemReport"], "PR-9");
    assert_eq!((&json["executions"][1]["ended"], &json["executions"][1]["credit"]), (&json!("notRun"), &json!("gap")));
    assert_eq!((&json["executions"][2]["ended"], &json["executions"][2]["credit"]), (&json!("pass"), &json!("credited")));
    assert_eq!(json["waivers"][0]["id"], "W-1");
    assert_eq!(json["binding"]["results"][0]["path"], "out/results.jsonl");

    assert!(html.contains("<h2>Results: the runs read, and what each declared execution came to</h2>"));
    assert!(
        html.contains("<code>r&lt;1&gt;</code>") && html.contains("failed: &lt;b&gt;expected&lt;/b&gt; 3") && html.contains("known &lt;i&gt;drift&lt;/i&gt;"),
        "what a run says is shown as text"
    );
    assert!(!html.contains("<b>expected") && !html.contains("<i>drift") && !html.contains("r<1>"), "{html}");
    assert!(html.contains("<span class=\"b decl\">waived</span> for <code>TC-1N</code> by <code>W-1</code>"));
    assert!(html.contains("<span class=\"b gap\">fail</span>") && html.contains("<span class=\"b gap\">not run</span>") && html.contains("<span class=\"b ok\">pass</span>"));
    assert!(html.contains("<span class=\"b ok\">bound</span>") && !html.contains("not bound"));
    assert!(html.contains("<td>Results, run manifests and procedure scripts</td><td><code>out/results.jsonl</code>"));
}

#[test]
fn a_test_that_passed_and_credits_nothing_is_not_a_pass_in_the_export() {
    let d = project_on("generic", "", GENERIC);
    let ev = evidence(&d);
    generic(&d, "all", &[]);
    let of = |links: &[export::Link], test: &str| links.iter().find(|l| l.role == "executes" && l.to == format!("generic:{test}")).map(|l| l.resolution.clone()).unwrap();

    // a case is edited after the run: its test passed, of a case that no longer stands
    put(&d, "r/records.yaml", &records_on("generic").replacen("expected: e", "expected: e, within 1 ms", 1));
    let (links, csv, json, html) = exported(&d, &ev, Profile::Development);
    let stale = of(&links, "t::tc-1n");
    assert!(stale.starts_with("no credit: stale result: TC-1N is not the version run r1 ran ("), "{stale}");
    assert_eq!(of(&links, "t::tc-1r"), "pass");
    assert!(csv.contains("generic:t::tc-1n,test,yaml,\"no credit: stale result: TC-1N is not the version run r1 ran"), "{csv}");
    assert!(!csv.contains("generic:t::tc-1n,test,yaml,pass"));
    assert_eq!((&json["executions"][0]["ended"], &json["executions"][0]["credit"]), (&json!("pass"), &json!("gap")), "what the test said, and what it credits");
    assert!(json["executions"][0]["noCredit"].as_str().unwrap().starts_with("stale result: TC-1N"));
    assert!(html.contains("<span class=\"b gap\">pass, not credited</span>"), "{html}");
    assert_eq!(html.matches("<span class=\"b ok\">pass</span>").count(), 6, "three executions that credit, each marked in its table row and on its link");

    // a run that recorded no version: not credited, and marked as not checked
    put(&d, "r/records.yaml", &records_on("generic"));
    let mut bare = header(&d, "r1", "all");
    bare.as_object_mut().unwrap().retain(|k, _| !k.ends_with("_versions"));
    let mut lines = vec![bare];
    lines.extend(TESTS.iter().map(|(t, _)| rec(t, 1, "pass")));
    put(&d, "out/results.jsonl", &jsonl(&lines));
    let (links, _, json, html) = exported(&d, &ev, Profile::Development);
    assert_eq!(of(&links, "t::tc-1n"), "no credit: procedure version at run time not recorded; case version at run time not recorded");
    assert_eq!(json["executions"][0]["credit"], "notChecked");
    assert!(html.contains("<span class=\"b nc\">pass, not credited</span>") && !html.contains("<span class=\"b ok\">pass</span>"), "{html}");

    // a results file that was given and refused is not "no results given"
    put(&d, "out/results.jsonl", &jsonl(&[header(&d, "r1", "all"), json!({ "test": "t::tc-1n", "outcome": "pass" })]));
    let (links, _, _, html) = exported(&d, &ev, Profile::Development);
    assert!(of(&links, "t::tc-1n").starts_with("not checked: its results could not be read (out/results.jsonl: line 2 carries no build"));
    assert!(html.contains("No run was read. Each execution below says why it has no result.") && !html.contains("No results were given"));
    // and a run of another build is shown as one
    let mut lines = vec![header(&d, "r1", "all")];
    lines.extend(TESTS.iter().map(|(t, _)| json!({ "build": build_of(OTHER, REV), "test": t, "outcome": "pass" })));
    put(&d, "out/results.jsonl", &jsonl(&lines));
    let (_, _, json, html) = exported(&d, &ev, Profile::Development);
    assert_eq!(json["runs"][0]["unbound"], "its executable bbbbbbbbbbbb is not the analysed object (aaaaaaaaaaaa)");
    assert!(
        html.contains("<span class=\"b nc\">not bound</span> its executable bbbbbbbbbbbb is not the analysed object (aaaaaaaaaaaa)")
            && !html.contains("<span class=\"b ok\">bound</span>")
    );
}

/// BF-TRACE-027, L15. Model a successful read with no usable canonical
/// identity independently of the host's ability to create such a path.
#[test]
fn a_current_digest_cannot_replace_an_unavailable_script_identity() {
    use butterfly_trace::model::Obligation;
    let d = implicit_project("monarch", "", "");
    let cfg = load(&d);
    let mut ev = evidence(&d);
    monarch_stating(&mut ev, monarch_passing(), Some(0), Some(&versions(&d)));
    let current = records::load(&cfg, Profile::Release);
    let script = current.get("TP-VERIFY").unwrap();
    std::fs::rename(d.join("tools/verify.sh"), d.join("temp.sh")).unwrap();
    let mut set = records::load(&cfg, Profile::Release);
    std::fs::rename(d.join("temp.sh"), d.join("tools/verify.sh")).unwrap();
    let procedure = set.records.iter_mut().find(|r| r.id == "TP-VERIFY").unwrap();
    procedure.version.clone_from(&script.version);
    procedure.implicit.as_mut().unwrap().sha256.clone_from(&script.implicit.as_ref().unwrap().sha256);
    set.findings.clear();
    for profile in [Profile::Development, Profile::Release] {
        let decision = results::decide(&cfg, profile, &set, Some(&ev));
        let (status, reason) = decision.outcome(Obligation::TpRun, "TP-VERIFY").unwrap();
        assert_eq!(status, Outcome::NotChecked);
        assert!(reason.contains("canonical identity"), "{reason}");
        for (_, case) in TESTS {
            assert_eq!(decision.outcome(Obligation::TcRun, case).unwrap().0, Outcome::NotChecked);
        }
    }
}

/// BF-TRACE-027, U11/U14. Exercise real Linux directory entries rather
/// than simulating case-sensitive names on a normalizing volume.
#[cfg(target_os = "linux")]
#[test]
fn linux_distinguishes_literal_names_but_never_guesses_a_non_utf8_target() {
    use butterfly_model::monarch::Input;
    use std::os::unix::ffi::OsStrExt;
    let d = implicit_project("monarch", "", "");
    let config = d.join("butterfly.toml");
    let orig = std::fs::read_to_string(&config).unwrap();
    let first = d.join("tools/vérify.sh");
    let second = d.join("tools/ve\u{301}rify.sh");
    let script = d.join("tools/verify.sh");
    std::fs::rename(&script, &first).unwrap();
    std::fs::write(&config, orig.replace("verify.sh", "vérify.sh")).unwrap();
    std::fs::File::create_new(&second).unwrap();
    let mut ev = evidence(&d);
    monarch_stating(&mut ev, monarch_passing(), Some(0), Some(&versions(&d)));
    let tr = ev.test_results.as_mut().unwrap();
    tr.host_os = Some("linux".into());
    for path in [&first, &second] {
        let digest = sha(&std::fs::read_to_string(path).unwrap());
        tr.inputs.push(Input { role: "artifact".into(), path: path.canonicalize().unwrap().into_os_string().into_string().unwrap(), sha256: digest });
    }
    let check = |ev: &Evidence, status: Outcome| {
        for profile in [Profile::Development, Profile::Release] {
            let r = checked(&d, profile, ev);
            assert_eq!(outcome(&r, "O-TP-RUN", "TP-VERIFY").0, status);
            for (_, case) in TESTS {
                assert_eq!(outcome(&r, "O-TC-RUN", case).0, status);
            }
            assert_eq!(r.exit, if profile == Profile::Release && status == Outcome::NotChecked { 3 } else { 0 });
        }
    };
    check(&ev, Outcome::Satisfied);
    let target = d.join("tools").join(std::ffi::OsStr::from_bytes(b"unrepresentable-\xff"));
    std::fs::rename(&first, &target).unwrap();
    std::os::unix::fs::symlink(&target, &script).unwrap();
    std::fs::write(&config, orig).unwrap();
    assert!(script.canonicalize().unwrap().to_str().is_none());
    let mut ev = evidence(&d);
    monarch_stating(&mut ev, monarch_passing(), Some(0), Some(&versions(&d)));
    check(&ev, Outcome::NotChecked);
}

/// BF-TRACE-027 L16–L18. The original input path was resolved by
/// Monarch. A second artifact cannot establish where the link led.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn retargeting_a_link_cannot_transfer_credit_between_artifacts() {
    use butterfly_model::monarch::Input;
    let d = implicit_project("monarch", "", "");
    let link = d.join("tools/verify.sh");
    let first = d.join("first.sh");
    let second = d.join("second.sh");
    std::fs::rename(&link, &first).unwrap();
    std::fs::copy(&first, &second).unwrap();
    let point = |target: &Path| std::os::unix::fs::symlink(target, &link).unwrap();
    point(&first);
    let at_collection = versions(&d);
    let artifact =
        |path: &Path| Input { role: "artifact".into(), path: path.canonicalize().unwrap().to_str().unwrap().into(), sha256: sha(&std::fs::read_to_string(path).unwrap()) };
    let original = artifact(&link);
    let extra = artifact(&second);
    let check = |files: &[Input], expected: Outcome| {
        let mut ev = evidence(&d);
        monarch_stating(&mut ev, monarch_passing(), Some(0), Some(&at_collection));
        let tr = ev.test_results.as_mut().unwrap();
        tr.host_os = Some(std::env::consts::OS.into());
        tr.inputs.extend_from_slice(files);
        for profile in [Profile::Development, Profile::Release] {
            let r = checked(&d, profile, &ev);
            let (state, why) = outcome(&r, "O-TP-RUN", "TP-VERIFY");
            assert_eq!(state, expected, "{why}");
            assert_eq!(r.exit, if expected == Outcome::Gap || (profile == Profile::Release && expected == Outcome::NotChecked) { 3 } else { 0 });
            for (_, case) in TESTS {
                assert_eq!(outcome(&r, "O-TC-RUN", case).0, expected);
            }
        }
    };
    check(std::slice::from_ref(&original), Outcome::Satisfied);
    let mut changed = original.clone();
    changed.sha256 = "b".repeat(64);
    check(&[changed.clone(), extra.clone()], Outcome::Gap);
    check(&[original.clone(), extra.clone()], Outcome::NotChecked);
    std::fs::remove_file(&link).unwrap();
    point(&second);
    assert_eq!(versions(&d), at_collection);
    for input in [original, changed] {
        check(&[input.clone(), extra.clone()], Outcome::NotChecked);
        check(&[extra.clone(), input], Outcome::NotChecked);
    }
    check(std::slice::from_ref(&extra), Outcome::Satisfied);
    check(&[Input { role: "requirements".into(), ..extra }], Outcome::NotChecked);
}

/// BF-TRACE-027 P25–P27. A recorded stream name can still identify
/// the unnamed data of a Windows file. A POSIX colon stays literal.
#[test]
fn windows_stream_spelling_cannot_conceal_a_conflicting_input() {
    let d = implicit_project("monarch", "", "");
    let mut ev = evidence(&d);
    monarch_stating(&mut ev, monarch_passing(), Some(0), Some(&versions(&d)));
    let mut check = |host: Option<&str>, path: &str, expected| {
        let tr = ev.test_results.as_mut().unwrap();
        tr.host_os = host.map(str::to_owned);
        tr.inputs.truncate(1);
        tr.inputs.push(butterfly_model::monarch::Input { role: "artifact".into(), path: path.into(), sha256: "b".repeat(64) });
        for profile in [Profile::Development, Profile::Release] {
            let r = checked(&d, profile, &ev);
            assert_eq!(outcome(&r, "O-TP-RUN", "TP-VERIFY").0, expected, "{host:?} {path}");
            assert_eq!(r.exit, if expected == Outcome::NotChecked && profile == Profile::Release { 3 } else { 0 });
            for (_, case) in TESTS {
                assert_eq!(outcome(&r, "O-TC-RUN", case).0, expected);
            }
        }
    };
    for host in [Some("windows"), None, Some("unknown")] {
        for path in
            [r"C:\old\tools\verify.sh::$DATA", r"\\?\C:\old\tools\verify.sh::$DATA", r"\\server\share\tools\Verify.SH::$data", "tools/verify.sh::$DATA", "tools/verify.sh:stream"]
        {
            check(host, path, Outcome::NotChecked);
        }
        check(host, "other/verify.sh::$DATA", Outcome::Satisfied);
    }
    for host in ["linux", "macos", "ios"] {
        check(Some(host), "tools/verify.sh::$DATA", Outcome::Satisfied);
    }
}

/// BF-TRACE-021 V22–V24. Layout does not affect data. Whitespace inside
/// the decoded value can be part of the specified test input or output.
#[test]
fn versions_preserve_whitespace_in_data_including_nested_values() {
    let body = records_on("monarch");
    let digest = |expected: &str| {
        let text = body.replacen("expected: e", &format!("expected: {expected}"), 1);
        let d = project(&toml_with("", ""), &[("r/records.yaml", &text)]);
        versions(&d)
    };
    let null = digest("{stdout: null}");
    let text = digest(r#"{stdout: "null"}"#);
    assert_ne!(null, text);
    assert_eq!(text, digest("{stdout: !!str null}"));
    assert_eq!(null, digest("{stdout: !!null 'null'}"));
    let plain = digest("{ stdout: SAFE }");
    assert_eq!(plain, digest(r#"{stdout: "SAFE"}"#));
    assert_eq!(plain, digest("{stdout: 'SAFE'} # comment"));
    let mut distinct = std::collections::BTreeSet::new();
    for payload in ["SAFE", " SAFE", "SAFE ", "SAFE\\n", "SAFE\\r\\n", "SAFE\\t", "\\tSAFE", "SAFE\\u00a0"] {
        let v = digest(&format!(r#"{{stdout: "{payload}"}}"#));
        assert!(distinct.insert(v.case_versions["TC-1N"].clone()), "{payload:?}");
        assert_eq!(v.case_versions["TC-1R"], plain.case_versions["TC-1R"]);
        assert_eq!(v.procedure_versions, plain.procedure_versions);
    }
    assert_eq!(digest(r#"{stdout: "SAFE\n"}"#), digest(r#"{stdout: "SAFE\x0a"}"#));
}

/// BF-TRACE-019/021/027, T06. Only the syntax around a scalar is layout.
/// A run collected against the old declaration and a run collected after
/// the edit must both withhold credit, for different reasons.
#[test]
fn exact_execution_identity_survives_yaml_and_toml() {
    for implicit in [false, true] {
        let (d, file, token, id) = if implicit {
            (implicit_project("monarch", "", ""), "butterfly.toml", "\"t::tc-1n\"", "TP-VERIFY")
        } else {
            (project_on("monarch", "", ""), "r/records.yaml", "t::tc-1n", "TP-1")
        };
        let original = std::fs::read_to_string(d.join(file)).unwrap();
        let before = versions(&d);
        let mut ev = evidence(&d);
        for name in [" t::tc-1n", "t::tc-1n\n", "t::tc-1n\u{a0}", "\tt::tc-1n"] {
            put(&d, file, &original.replace(token, &json!(name).to_string()));
            let after = versions(&d);
            assert_ne!(before.procedure_versions[id], after.procedure_versions[id], "{file} {name:?}");
            assert_eq!(before.case_versions, after.case_versions);
            for (recorded, code) in [(&before, "TR-C-02"), (&after, "TR-R-06")] {
                monarch_stating(&mut ev, monarch_passing(), Some(0), Some(recorded));
                for profile in [Profile::Development, Profile::Release] {
                    let r = checked(&d, profile, &ev);
                    assert_eq!(r.exit, 3);
                    assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N").0, Outcome::Gap);
                    assert_eq!(outcome(&r, "O-TP-RUN", id).0, Outcome::Gap);
                    assert!(!said(&r, code).is_empty());
                    assert!(!said(&r, "TR-U-04").is_empty());
                }
            }
        }
        let name = "test with spaces";
        put(&d, file, &original.replace(token, &json!(name).to_string()));
        let mut tests = monarch_passing();
        tests[0]["id"] = json!(name);
        monarch_stating(&mut ev, tests, Some(0), Some(&versions(&d)));
        assert_eq!(checked(&d, Profile::Release, &ev).exit, 0);
    }
}

/// BF-TRACE-025, T20. Accepting waivers does not relax the identity check.
#[test]
fn exact_waiver_identity_keeps_a_near_miss_failed() {
    let d = project_on("monarch", "", ACCEPT_WAIVERS);
    let mut ev = evidence(&d);
    let mut tests = monarch_passing();
    tests[0]["status"] = json!("fail");
    monarch_stating(&mut ev, tests, Some(0), Some(&versions(&d)));
    let tr = ev.test_results.as_mut().unwrap();
    tr.verdict = "fail".into();
    tr.unexplained = 1;
    let valid = json!({"id":"W-1", "execution":{"run":tr.sha256, "adapter":"monarch", "test":"t::tc-1n"},
                       "cases":["TC-1N"],"problem_report":"PR-1","approved_by":"QA","date":"2026-12-17"});
    for key in ["/execution/run", "/execution/adapter", "/execution/test", "/cases/0"] {
        for extra in ["", "\n", " ", "\t", "\u{a0}"] {
            let mut w = valid.clone();
            let field = w.pointer_mut(key).unwrap();
            *field = json!(format!("{}{extra}", field.as_str().unwrap()));
            put(&d, "waivers.yaml", &json!([w]).to_string());
            let r = checked(&d, Profile::Release, &ev);
            let accepted = extra.is_empty();
            let want = if accepted { Outcome::Declared } else { Outcome::Gap };
            assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N").0, want, "{key} {extra:?}");
            assert_eq!(outcome(&r, "O-TP-RUN", "TP-1").0, want);
            assert_eq!(execution(&r, "t::tc-1n").ended, Ended::Fail);
            assert_eq!(said(&r, "TR-R-07").len(), usize::from(!accepted && key != "/cases/0"));
            assert_eq!(said(&r, "TR-L-08").len(), usize::from(!accepted && key != "/execution/run"));
            assert_eq!(r.exit, if accepted { 0 } else { 3 });
        }
    }
}

/// BF-TRACE-027, X03. Equal digests and common path prefixes cannot
/// identify a conflict. Even two equal ends can hide a different middle.
#[test]
fn long_script_conflicts_are_distinct_before_display() {
    let d = implicit_project("monarch", "", "");
    let mut ev = evidence(&d);
    monarch_stating(&mut ev, monarch_passing(), Some(0), Some(&versions(&d)));
    for tail in [String::new(), "a/".repeat(120)] {
        let input =
            |tag: &str| butterfly_model::monarch::Input { path: format!("/{}{tag}/{tail}tools/verify.sh", "a/".repeat(120)), role: "artifact".into(), sha256: OTHER.into() };
        let (a, b) = (input("first-build"), input("second-build"));
        let mut reasons = Vec::new();
        for order in [[&a, &b, &a], [&b, &a, &b]] {
            let tr = ev.test_results.as_mut().unwrap();
            tr.inputs.truncate(1);
            tr.inputs.extend(order.into_iter().cloned());
            let r = checked(&d, Profile::Release, &ev);
            let (state, reason) = outcome(&r, "O-TC-RUN", "TC-1N");
            assert_eq!((r.exit, state), (3, Outcome::NotChecked));
            assert_eq!(reason.matches("which may be").count(), 2, "{reason}");
            let labels: Vec<_> = reason.split(" read ").skip(1).map(|p| p.split_once(", which may be").unwrap().0).collect();
            assert_ne!(labels[0], labels[1]);
            assert!(labels.iter().all(|l| l.chars().count() <= 200 && l.ends_with("tools/verify.sh")));
            if tail.is_empty() {
                assert!(labels[0].contains("first-build") && labels[1].contains("second-build"));
            }
            reasons.push(reason.to_owned());
        }
        assert_eq!(reasons[0], reasons[1]);
    }
}

/// BF-TRACE-027, Z03. Two distinct observations of one path must have
/// distinguishable labels, even when only the last SHA-256 digit differs.
#[test]
fn script_conflicts_distinguish_digests_sharing_a_prefix() {
    let d = implicit_project("monarch", "", "");
    let mut ev = evidence(&d);
    monarch_stating(&mut ev, monarch_passing(), Some(0), Some(&versions(&d)));
    let now = sha(&std::fs::read_to_string(d.join("tools/verify.sh")).unwrap());
    let first = format!("{}1", "0".repeat(63));
    let second = format!("{}2", "0".repeat(63));
    for (path, state) in [("/other/tools/verify.sh", Outcome::NotChecked), ("tools/verify.sh", Outcome::Gap)] {
        let input = |digest: &str| butterfly_model::monarch::Input { path: path.into(), role: "artifact".into(), sha256: digest.into() };
        let (a, b) = (input(&first), input(&second));
        for (profile, exit) in [(Profile::Development, if state == Outcome::Gap { 3 } else { 0 }), (Profile::Release, 3)] {
            let mut prior = None;
            for order in [[&a, &b, &a], [&b, &a, &b]] {
                let inputs = &mut ev.test_results.as_mut().unwrap().inputs;
                inputs.truncate(1);
                inputs.extend(order.into_iter().cloned());
                let report = checked(&d, profile, &ev);
                let (actual, reason) = outcome(&report, "O-TC-RUN", "TC-1N");
                assert_eq!((actual, report.exit), (state, exit));
                let comparisons: Vec<_> = reason.split(" then, ").collect();
                assert_eq!(comparisons.len(), 3, "{reason}");
                for (i, digest) in [&first, &second].into_iter().enumerate() {
                    assert!(comparisons[i].ends_with(&format!("({digest}")), "{reason}");
                    assert!(comparisons[i + 1].starts_with(&format!("{} now)", &now[..12])), "{reason}");
                }
                if let Some(previous) = prior.replace(reason.to_owned()) {
                    assert_eq!(previous, reason);
                }
            }
        }
    }
}

/// Even a single stale input must be distinguishable from the current script.
#[test]
fn script_label_includes_the_first_difference_from_the_current_digest() {
    let d = implicit_project("monarch", "", "");
    let mut ev = evidence(&d);
    monarch_stating(&mut ev, monarch_passing(), Some(0), Some(&versions(&d)));
    let now = sha(&std::fs::read_to_string(d.join("tools/verify.sh")).unwrap());
    let mut then = now.clone();
    then.replace_range(12..13, if &now[12..13] == "0" { "1" } else { "0" });
    ev.test_results.as_mut().unwrap().inputs.push(butterfly_model::monarch::Input { path: "tools/verify.sh".into(), role: "artifact".into(), sha256: then.clone() });
    let report = checked(&d, Profile::Development, &ev);
    let (state, reason) = outcome(&report, "O-TC-RUN", "TC-1N");
    assert_eq!((state, report.exit), (Outcome::Gap, 3));
    assert!(reason.contains(&format!("({} then, {} now)", &then[..13], &now[..13])), "{reason}");
}

/// BF-TRACE-025. A malformed or out-of-scope member cannot leave a
/// smaller, valid-looking authorization. A separate approval still stands.
#[test]
fn waivers_are_atomic_and_collisions_have_no_winner() {
    let body = records_on("generic");
    let cfg = toml_with("", &format!("{GENERIC}\n{ACCEPT_WAIVERS}")).replace("waivers.yaml", "waivers*.yaml");
    let w = |id: &str, cases: &[&str]| waiver(id, "r1", "generic", "t::tc-1n", cases);
    let valid = w("W-1", &["TC-1N"]);
    let run = |first: &str, second: &str| {
        let d = project(&cfg, &[("r/records.yaml", &body), ("waivers.yaml", first), ("waivers2.yaml", second)]);
        generic(&d, "all", &[rec("t::tc-1n", 1, "fail")]);
        checked(&d, Profile::Release, &evidence(&d))
    };
    for (member, code) in [("null", "TR-I-03"), ("[]", "TR-I-03"), ("TC-1R", "TR-L-08"), ("unknown", "TR-L-08")] {
        let r = run(&w("W-1", &["TC-1N", member]), "[]");
        assert!(!said(&r, code).is_empty());
        assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N").0, Outcome::Gap);
        assert_eq!(outcome(&r, "O-TP-RUN", "TP-1").0, Outcome::Gap);
        assert!(execution(&r, "t::tc-1n").waiver_ids.is_empty());
    }
    let broken = valid.replace("  approved_by: the QA lead\n", "").replace("id: W-1", r#"id: "W-\u0031""#);
    for (a, b) in [(&valid, &broken), (&broken, &valid), (&valid, &valid)] {
        let r = run(a, b);
        assert_eq!(r.exit, 3);
        assert!(!said(&r, "TR-I-01").is_empty());
        assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N").0, Outcome::Gap);
        assert!(execution(&r, "t::tc-1n").waived.is_empty());
        let r = run(&format!("{a}{}", w("OK", &["TC-1N"])), b);
        assert_eq!(r.exit, 3);
        assert_eq!(outcome(&r, "O-TC-RUN", "TC-1N"), (Outcome::Declared, "waived: OK"));
        assert_eq!(outcome(&r, "O-TP-RUN", "TP-1"), (Outcome::Declared, "waived: OK"));
        assert_eq!(execution(&r, "t::tc-1n").waived["TC-1N"], "OK");
    }
}

#[test]
fn opaque_approvals_intersect_each_use_of_a_shared_test() {
    let body = format!(
        "{}{}{}",
        the_requirements(),
        the_cases(),
        procs(&[tp_on("TP-1", "approved", "generic", &[("t::h", &["TC-1N"]), ("t::l", &["TC-2N", "TC-2R"])]), tp_on("TP-2", "approved", "generic", &[("t::h", &["TC-1R"])])])
    );
    let run = |ids: &[(&str, &[&str])]| {
        let all: String = ids.iter().map(|(id, cases)| waiver(&json!(id).to_string(), "r1", "generic", "t::h", cases)).collect();
        let d = project(&toml_with("", &format!("{GENERIC}\n{ACCEPT_WAIVERS}")), &[("r/records.yaml", &body), ("waivers.yaml", &all)]);
        put(&d, "out/results.jsonl", &jsonl(&[header(&d, "r1", "all"), rec("t::h", 1, "fail"), rec("t::l", 1, "pass")]));
        checked(&d, Profile::Release, &evidence(&d))
    };
    let both: &[&str] = &["TC-1R", "TC-1N"];
    let r = run(&[("A, B", both)]);
    assert_eq!(r.exit, 0, "{}", check::render(&r));
    for id in ["TP-1", "TP-2"] {
        assert_eq!(outcome(&r, "O-TP-RUN", id), (Outcome::Declared, "waived: \"A, B\""));
    }
    for x in r.executions.iter().filter(|x| x.test == "t::h") {
        assert_eq!(x.waiver_ids.len(), 1);
        assert!(x.waiver_ids[&x.cases[0]].contains("A, B"));
    }
    let r = run(&[("B", both), ("A", both)]);
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1").1, "waived: A, B");
    let r = run(&[("A, B", &["TC-1R"])]);
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-1").0, Outcome::Gap);
    assert_eq!(outcome(&r, "O-TP-RUN", "TP-2").0, Outcome::Declared);
    let r = run(&[("A, B", &["TC-1R", "TC-1N", "unknown"])]);
    assert_eq!(r.exit, 3);
    for id in ["TP-1", "TP-2"] {
        assert_eq!(outcome(&r, "O-TP-RUN", id).0, Outcome::Gap);
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn harmless_dots_keep_the_script_version_but_never_normalize_a_parent() {
    let d = implicit_project("monarch", "", "");
    let mut ev = evidence(&d);
    let before = versions(&d);
    monarch_stating(&mut ev, monarch_passing(), Some(0), Some(&before));
    let cfg = std::fs::read_to_string(d.join("butterfly.toml")).unwrap();
    for name in ["./tools/verify.sh", "././tools/verify.sh", ".//tools//./verify.sh", "tools/../tools/verify.sh"] {
        put(&d, "butterfly.toml", &cfg.replace("tools/verify.sh", name));
        assert_eq!(versions(&d), before);
        let r = checked(&d, Profile::Release, &ev);
        assert_eq!(outcome(&r, "O-TP-RUN", "TP-VERIFY").0, if name.contains("..") { Outcome::NotChecked } else { Outcome::Satisfied }, "{name}");
    }
}

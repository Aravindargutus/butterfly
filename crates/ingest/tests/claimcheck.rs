// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The document's traceability claim against the measurement (#57).

mod common;

use butterfly_model::claimcheck::compare;
use butterfly_model::reqtext::{Claim, Requirement, Requirements, Source, REQTEXT_SCHEMA};
use butterfly_model::{Evidence, ExternalTool, InputArtifact, PathSyntax, TestRun};
use std::collections::BTreeMap;

/// Two functions in one file, the first tagged and reached by `t_one`, the
/// second tagged and reached by nothing.
fn evidence() -> Evidence {
    let f = common::file(&["a();", "b();"], &[Some(1), Some(1)]);
    let mut reached = common::function(0, "reached", 1, 1);
    reached.requirements = vec!["REQ-1".into()];
    reached.tests = vec![0];
    let mut unreached = common::function(1, "unreached", 2, 2);
    unreached.requirements = vec!["REQ-2".into()];
    let mut ev = common::evidence(vec![f], vec![reached, unreached]);
    ev.files[0].function_ids = vec![0, 1];
    let mut lines = BTreeMap::new();
    lines.insert(0usize, vec![(1u32, 1u32)]);
    ev.tests = vec![TestRun { id: 0, name: "t_one".into(), path: "t_one.json".into(), functions: vec![0], lines }];
    ev
}

fn reqs(entries: Vec<Requirement>) -> Requirements {
    let mut entries = entries;
    entries.sort_by(|a, b| a.id.cmp(&b.id));
    Requirements {
        schema: REQTEXT_SCHEMA.into(),
        generator: "test".into(),
        sources: vec![Source { path: "llr.yaml".into(), sha256: "0".repeat(64), count: entries.len() }],
        entries,
        skipped: BTreeMap::new(),
        without_text: Vec::new(),
    }
}

fn req(id: &str, status: &str, code: &[&str], tests: &[&str]) -> Requirement {
    Requirement {
        id: id.into(),
        text: "a statement".into(),
        kind: Some("low-level".into()),
        status: Some(status.into()),
        parent: None,
        claim: Claim { code: code.iter().map(|s| (*s).into()).collect(), tests: tests.iter().map(|s| (*s).into()).collect() },
        detail: BTreeMap::new(),
        source: 0,
        line: None,
    }
}

/// `compare`, without the `tag-not-in-document` findings.
///
/// `evidence()` tags REQ-1 and REQ-2, and most documents below hold one of
/// them, written for the one claim the test is about; the other's tag then
/// cites an ID the document does not hold. That finding is pinned by its own
/// test, and is beside the point of these.
fn compare_own(ev: &Evidence, reqs: &Requirements) -> butterfly_model::claimcheck::Report {
    let mut r = compare(ev, reqs);
    r.disagreements.retain(|d| d.kind != "tag-not-in-document");
    r
}

fn kinds(r: &butterfly_model::claimcheck::Report) -> Vec<&str> {
    r.disagreements.iter().map(|d| d.kind.as_str()).collect()
}

/// The case this whole module exists for: the document asserts a test
/// verifies a requirement, and the measurement says that test never entered
/// the code implementing it. Invisible from either document alone.
#[test]
fn a_test_claimed_to_verify_code_it_never_entered_is_reported() {
    let r = compare_own(&evidence(), &reqs(vec![req("REQ-2", "implemented", &["demo.c::unreached"], &["tests.c::t_one"])]));
    assert_eq!(kinds(&r), ["test-does-not-reach"], "{:#?}", r.disagreements);
    assert!(r.disagreements[0].measured.contains("executed none of the lines"), "{:?}", r.disagreements[0]);
}

/// A claim naming code that is not there at all -- renamed, deleted, never
/// built -- is the commonest way a traceability argument rots.
///
/// A rename reports *both* halves, and that pairing is the useful part: the
/// name the document still uses, and the tagged function it does not
/// mention. Between them they say what to change and to what.
#[test]
fn a_claim_naming_code_that_does_not_exist_is_reported() {
    let r = compare_own(&evidence(), &reqs(vec![req("REQ-1", "implemented", &["demo.c::renamed_away"], &[])]));
    assert!(kinds(&r).contains(&"code-not-found"), "{:#?}", r.disagreements);
    assert!(kinds(&r).contains(&"tagged-not-claimed"), "and names the function that is tagged: {:#?}", r.disagreements);
    assert!(r.disagreements.iter().any(|d| d.measured.contains("reached")), "by name: {:#?}", r.disagreements);
}

/// The document names code that exists but carries no tag for it.
#[test]
fn code_claimed_but_not_tagged_is_reported() {
    let r = compare_own(&evidence(), &reqs(vec![req("REQ-1", "implemented", &["demo.c::unreached"], &[])]));
    assert!(kinds(&r).contains(&"claimed-not-tagged"), "{:#?}", r.disagreements);
}

/// The source is tagged with a requirement the document's traceability does
/// not mention: usually the document is behind.
#[test]
fn code_tagged_but_not_claimed_is_reported() {
    // claims only `reached`, but REQ-1 is also... no: tag a second function
    let mut ev = evidence();
    ev.functions[1].requirements = vec!["REQ-1".into()];
    let r = compare_own(&ev, &reqs(vec![req("REQ-1", "implemented", &["demo.c::reached"], &[])]));
    assert!(kinds(&r).contains(&"tagged-not-claimed"), "{:#?}", r.disagreements);
}

/// `implemented` with nothing behind it. Distinct from `planned`, which is
/// expected to have none -- and in the corpus this was built against, 212 of
/// 304 are planned, so conflating them would bury this.
#[test]
fn implemented_with_no_code_is_reported_but_planned_is_not() {
    let r = compare_own(&evidence(), &reqs(vec![req("REQ-9", "implemented", &[], &[])]));
    assert_eq!(kinds(&r), ["implemented-no-code"]);

    let r = compare_own(&evidence(), &reqs(vec![req("REQ-9", "planned", &[], &[])]));
    assert!(r.is_empty(), "a planned requirement with no code is expected: {:#?}", r.disagreements);
    assert_eq!(r.unclaimed, ["REQ-9"], "and is counted as claiming nothing, not as agreeing");
}

/// The other direction: the source cites an ID the document does not hold.
/// Every other kind starts from the document, so without this a tag for a
/// misspelt or retired requirement was compared with nothing and passed --
/// code claiming a requirement nobody wrote (#325). One finding per tagged
/// function, after the document's own.
#[test]
fn a_tag_citing_an_id_the_document_does_not_hold_is_reported() {
    let mut ev = evidence();
    ev.functions[1].line_requirements.insert(2, vec!["REQ-TYPO".into()]);
    ev.functions[0].requirements.push("REQ-TYPO".into());
    let r = compare(&ev, &reqs(vec![req("REQ-2", "implemented", &["demo.c::unreached"], &[])]));
    let found: Vec<(&str, &str, &str)> = r.disagreements.iter().map(|d| (d.kind.as_str(), d.requirement.as_str(), d.measured.as_str())).collect();
    assert_eq!(
        found,
        [
            ("tag-not-in-document", "REQ-1", "`reached` is tagged with it in the source"),
            ("tag-not-in-document", "REQ-TYPO", "`reached` is tagged with it in the source"),
            ("tag-not-in-document", "REQ-TYPO", "`unreached` is tagged with it in the source"),
        ],
        "{:#?}",
        r.disagreements
    );
    assert_eq!(r.disagreements[0].claimed, "not in the requirements document");
    assert!(!r.is_empty(), "a disagreement like any other, so the gate fails on it");
    assert_eq!(r.agreed, ["REQ-2"], "and the requirement the document does hold still agrees");

    // a document holding every ID the source cites has nothing of this kind
    let r = compare(&evidence(), &reqs(vec![req("REQ-1", "implemented", &["demo.c::reached"], &[]), req("REQ-2", "implemented", &["demo.c::unreached"], &[])]));
    assert!(r.is_empty(), "{:#?}", r.disagreements);
}

/// Agreement is stated as plainly as disagreement, or a check that never
/// looked reads like a check that found nothing.
#[test]
fn a_claim_the_measurement_bears_out_is_recorded_as_agreement() {
    let r = compare_own(&evidence(), &reqs(vec![req("REQ-1", "implemented", &["demo.c::reached"], &["tests.c::t_one"])]));
    assert!(r.is_empty(), "{:#?}", r.disagreements);
    assert_eq!(r.agreed, ["REQ-1"]);
}

/// A near-miss must not read as agreement: reporting an unverified
/// requirement as traced is worse than a false alarm.
#[test]
fn matching_is_exact_and_a_near_miss_does_not_pass() {
    // `ached` is a suffix of `reached`, and `emo.c` of `demo.c`. Neither may
    // resolve: a near-miss that resolved would report an unverified
    // requirement as traced, which is worse than any false alarm.
    let r = compare_own(&evidence(), &reqs(vec![req("REQ-1", "implemented", &["demo.c::ached"], &[])]));
    assert!(kinds(&r).contains(&"code-not-found"), "a partial symbol is not a match: {:#?}", r.disagreements);
    assert!(r.agreed.is_empty(), "and certainly not agreement");

    let r = compare_own(&evidence(), &reqs(vec![req("REQ-1", "implemented", &["emo.c::reached"], &[])]));
    assert!(kinds(&r).contains(&"code-not-found"), "a partial path component is not a match: {:#?}", r.disagreements);
    assert!(r.agreed.is_empty());
}

/// The document's path may be longer than the evidence's display path, which
/// is the ordinary case: `src/limits.c` against `limits.c`.
#[test]
fn a_longer_claim_path_still_matches_on_whole_components() {
    let r = compare_own(&evidence(), &reqs(vec![req("REQ-1", "implemented", &["src/demo.c::reached"], &[])]));
    assert!(r.is_empty(), "{:#?}", r.disagreements);
}

/// Without per-test data a test claim cannot be checked, and inventing a
/// disagreement would be as wrong as inventing an agreement.
#[test]
fn without_per_test_data_a_test_claim_is_not_judged() {
    let mut ev = evidence();
    ev.tests.clear();
    ev.functions[0].tests.clear();
    let r = compare_own(&ev, &reqs(vec![req("REQ-1", "implemented", &["demo.c::reached"], &["tests.c::t_one"])]));
    assert!(r.is_empty(), "no per-test data means no verdict: {:#?}", r.disagreements);
}

/// A tag on one line claims that line. A test that enters the function
/// elsewhere and never executes the tagged line has verified nothing --
/// counting it would report an unverified requirement as verified, the same
/// inversion #42 fixed in the matrix (review of #57).
#[test]
fn a_test_that_enters_the_function_but_misses_the_tagged_line_is_not_verification() {
    let f0 = common::file(&["a();", "b();"], &[Some(1), Some(1)]);
    let mut fun = common::function(0, "two_liner", 1, 2);
    // only line 2 implements it
    fun.line_requirements.insert(2, vec!["REQ-LINE".into()]);
    let mut ev = common::evidence(vec![f0], vec![fun]);
    ev.files[0].function_ids = vec![0];
    // the test enters the function, but only reaches line 1
    let mut lines = BTreeMap::new();
    lines.insert(0usize, vec![(1u32, 1u32)]);
    ev.tests = vec![TestRun { id: 0, name: "t".into(), path: "t.json".into(), functions: vec![0], lines }];
    ev.functions[0].tests = vec![0];

    let r = compare_own(&ev, &reqs(vec![req("REQ-LINE", "implemented", &["demo.c::two_liner"], &["tests.c::t"])]));
    assert!(kinds(&r).contains(&"test-does-not-reach"), "entering the function is not verifying the line: {:#?}", r.disagreements);
    assert!(r.agreed.is_empty(), "and certainly not agreement");
}

/// The same fixture, with the test actually reaching the tagged line.
#[test]
fn a_test_that_executes_the_tagged_line_does_verify_it() {
    let f0 = common::file(&["a();", "b();"], &[Some(1), Some(1)]);
    let mut fun = common::function(0, "two_liner", 1, 2);
    fun.line_requirements.insert(2, vec!["REQ-LINE".into()]);
    let mut ev = common::evidence(vec![f0], vec![fun]);
    ev.files[0].function_ids = vec![0];
    let mut lines = BTreeMap::new();
    lines.insert(0usize, vec![(2u32, 2u32)]); // reaches line 2
    ev.tests = vec![TestRun { id: 0, name: "t".into(), path: "t.json".into(), functions: vec![0], lines }];
    ev.functions[0].tests = vec![0];

    let r = compare_own(&ev, &reqs(vec![req("REQ-LINE", "implemented", &["demo.c::two_liner"], &["tests.c::t"])]));
    assert!(r.is_empty(), "{:#?}", r.disagreements);
    assert_eq!(r.agreed, ["REQ-LINE"]);
}

/// A namespaced symbol keeps its namespace. Splitting the claim at the last
/// `::` read `demo.cpp::ns::run` as `run` inside a file called
/// `demo.cpp::ns`, and rejected a claim that was correct.
#[test]
fn a_namespaced_claim_resolves_to_its_namespaced_function() {
    let f0 = common::file(&["a();"], &[Some(1)]);
    let mut fun = common::function(0, "ns::run", 1, 1);
    fun.requirements = vec!["REQ-NS".into()];
    let mut ev = common::evidence(vec![f0], vec![fun]);
    ev.files[0].function_ids = vec![0];

    let r = compare_own(&ev, &reqs(vec![req("REQ-NS", "implemented", &["demo.c::ns::run"], &[])]));
    assert!(r.is_empty(), "the qualified claim resolves: {:#?}", r.disagreements);
    assert_eq!(r.agreed, ["REQ-NS"]);
}

/// ...and an under-qualified one does not quietly match it. This was the
/// false agreement: `demo.c::run` matching an evidence `ns::run`.
#[test]
fn an_under_qualified_claim_does_not_match_a_namespaced_function() {
    let f0 = common::file(&["a();"], &[Some(1)]);
    let mut fun = common::function(0, "ns::run", 1, 1);
    fun.requirements = vec!["REQ-NS".into()];
    let mut ev = common::evidence(vec![f0], vec![fun]);
    ev.files[0].function_ids = vec![0];

    let r = compare_own(&ev, &reqs(vec![req("REQ-NS", "implemented", &["demo.c::run"], &[])]));
    assert!(kinds(&r).contains(&"code-not-found"), "an under-qualified claim is not a match: {:#?}", r.disagreements);
    assert!(r.agreed.is_empty(), "and must never read as agreement");
}

/// The `file.c:name` encoding for a file-scoped static still resolves --
/// that specific form is what the looser rule was there for.
#[test]
fn the_static_encoding_still_resolves() {
    let f0 = common::file(&["a();"], &[Some(1)]);
    let mut fun = common::function(0, "demo.c:helper", 1, 1);
    fun.requirements = vec!["REQ-S".into()];
    let mut ev = common::evidence(vec![f0], vec![fun]);
    ev.files[0].function_ids = vec![0];

    let r = compare_own(&ev, &reqs(vec![req("REQ-S", "implemented", &["demo.c::helper"], &[])]));
    assert!(r.is_empty(), "{:#?}", r.disagreements);
}

/// The defect #233 reports: a test claim the evidence cannot check counted
/// as agreement, with nothing in the report to say otherwise.
///
/// `without_per_test_data_a_test_claim_is_not_judged` above pins the other
/// half -- that no disagreement is invented. Both halves matter, and only
/// together do they say what the tool established: nothing, about this
/// claim. A gate reading `agreed` was being told the opposite.
#[test]
fn a_test_claim_that_could_not_be_checked_is_not_agreement() {
    let mut ev = evidence();
    ev.tests.clear();
    ev.functions[0].tests.clear();
    let r = compare_own(&ev, &reqs(vec![req("REQ-1", "implemented", &["demo.c::reached"], &["tests.c::t_one"])]));

    assert!(r.is_empty(), "still no invented disagreement: {:#?}", r.disagreements);
    assert!(r.agreed.is_empty(), "a claim nobody could look at is not agreement (#233): {:?}", r.agreed);
    assert!(r.unclaimed.is_empty(), "the document did make a claim, so it is not `unclaimed` either: {:?}", r.unclaimed);

    assert_eq!(r.not_checked.len(), 1, "{:#?}", r.not_checked);
    assert_eq!(r.not_checked[0].kind, "no-per-test-data");
    assert_eq!(r.not_checked[0].requirement, "REQ-1");
    assert_eq!(r.not_checked[0].claimed, "tests.c::t_one", "the claim is echoed in the document's own words");
    assert!(r.not_checked[0].reason.contains("--tests"), "and the reason names what would let it be checked: {}", r.not_checked[0].reason);
    assert_eq!(r.not_checked_requirements(), ["REQ-1"]);
}

/// The code half of the same requirement really was checked and really did
/// agree. Suppressing the whole requirement from `agreed` is deliberate --
/// `agreed` is documented as "whose *every* claim agreed" -- and the
/// evidence that the code claim was examined is that a wrong one still
/// disagrees here, rather than disappearing into `not_checked`.
#[test]
fn an_unchecked_test_claim_does_not_mask_a_wrong_code_claim() {
    let mut ev = evidence();
    ev.tests.clear();
    ev.functions[0].tests.clear();
    let r = compare_own(&ev, &reqs(vec![req("REQ-1", "implemented", &["demo.c::renamed_away"], &["tests.c::t_one"])]));

    assert!(kinds(&r).contains(&"code-not-found"), "the code claim is still checked: {:#?}", r.disagreements);
    assert_eq!(r.not_checked.len(), 1, "and the test claim is still reported unchecked: {:#?}", r.not_checked);
    assert!(r.agreed.is_empty());
}

/// The second way a test claim goes unchecked, which #233 does not mention:
/// per-test data is present and the named test really ran, but nothing
/// locates the requirement in the code -- no tag in the evidence, no code
/// claim in the document -- so the reach check has no lines to ask about and
/// is skipped.
///
/// With a status other than `implemented` no `implemented-no-code`
/// disagreement fires either, so before this fix the requirement fell
/// straight through to `agreed`: a second false agreement by the same
/// mechanism, reached without the missing-per-test-data precondition the
/// issue describes.
#[test]
fn a_test_claim_with_nothing_to_scope_it_is_not_agreement_either() {
    let r = compare_own(&evidence(), &reqs(vec![req("REQ-NOSCOPE", "planned", &[], &["tests.c::t_one"])]));

    assert!(r.is_empty(), "nothing to disagree with: {:#?}", r.disagreements);
    assert!(r.agreed.is_empty(), "the reach check never ran, so this is not agreement (#233): {:?}", r.agreed);
    assert_eq!(r.not_checked.len(), 1, "{:#?}", r.not_checked);
    assert_eq!(r.not_checked[0].kind, "claim-has-no-scope");
    assert!(r.not_checked[0].reason.contains("no tag"), "{}", r.not_checked[0].reason);
}

/// A claim the measurement really did answer stays agreement, and carries no
/// unchecked marker. Without this the fix could be "mark everything
/// unchecked", which would be as useless as marking nothing.
#[test]
fn a_claim_the_measurement_could_answer_is_still_agreement() {
    let r = compare_own(&evidence(), &reqs(vec![req("REQ-1", "implemented", &["demo.c::reached"], &["tests.c::t_one"])]));
    assert!(r.is_empty(), "{:#?}", r.disagreements);
    assert_eq!(r.agreed, ["REQ-1"]);
    assert!(r.not_checked.is_empty(), "this one was checked: {:#?}", r.not_checked);
}

/// `--json` must carry the distinction, which is the half of #233 that no
/// terminal note could cover: a CI gate reads this and nothing else.
#[test]
fn the_json_report_distinguishes_checked_agreement_from_an_unchecked_claim() {
    let mut ev = evidence();
    ev.tests.clear();
    ev.functions[0].tests.clear();
    let r = compare_own(&ev, &reqs(vec![req("REQ-1", "implemented", &["demo.c::reached"], &["tests.c::t_one"])]));

    let v: serde_json::Value = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
    assert_eq!(v["agreed"].as_array().unwrap().len(), 0, "{v}");
    assert_eq!(v["notChecked"][0]["kind"], "no-per-test-data", "{v}");
    assert_eq!(v["notChecked"][0]["requirement"], "REQ-1", "{v}");
    assert!(v["notChecked"][0]["reason"].is_string(), "{v}");

    // and a report written before the field existed still loads
    let old: butterfly_model::claimcheck::Report = serde_json::from_str(r#"{"disagreements":[],"agreed":["X"],"unclaimed":[]}"#).expect("older reports still deserialise");
    assert!(old.not_checked.is_empty());
}

/// Tag audit, finding 1: `called` and `never_called` share line 1 (one-line
/// C functions side by side), both lines of the test's coverage. The test
/// entered `called` and `main` only, so line 1's hit is `called`'s, and the
/// requirement `never_called` implements was not reached -- whatever a
/// line-per-file comparison said.
fn neighbours(cols: bool) -> Evidence {
    let f = common::file(&["int called(void) { return 1; } int never_called(void) { return 2; }", "int main(void) { return called(); }"], &[Some(1), Some(1)]);
    let mut called = common::function(0, "called", 1, 1);
    let mut never = common::function(1, "never_called", 1, 1);
    never.requirements = vec!["LLR-NEVER".into()];
    never.count = 0;
    if cols {
        (called.col_start, called.col_end) = (Some(18), Some(31));
        (never.col_start, never.col_end) = (Some(56), Some(69));
    }
    let main = common::function(2, "main", 2, 2);
    let mut ev = common::evidence(vec![f], vec![called, never, main]);
    ev.files[0].function_ids = vec![0, 1, 2];
    ev.tests = vec![TestRun { id: 0, name: "t_called".into(), path: "t.json".into(), functions: vec![0, 2], lines: BTreeMap::from([(0usize, vec![(1u32, 2u32)])]) }];
    ev
}

#[test]
fn a_neighbours_hit_on_a_shared_line_is_no_reach() {
    for cols in [false, true] {
        let r = compare_own(&neighbours(cols), &reqs(vec![req("LLR-NEVER", "implemented", &["demo.c::never_called"], &["t_called"])]));
        assert_eq!(kinds(&r), ["test-does-not-reach"], "columns {cols}: {:#?}", r);
        assert!(r.disagreements[0].measured.contains("line 1 of `never_called`") && r.disagreements[0].measured.contains("never entered"), "{:?}", r.disagreements[0]);
        assert!(r.agreed.is_empty());
    }
}

/// Where the test entered both, line coverage cannot say whose code ran on
/// the line they share: reach is not checked, and not agreed -- unless the
/// other claims the requirement too, or the claimed function has a line of
/// its own the test hit (the fault path, on its own line).
#[test]
fn a_shared_line_both_neighbours_ran_on_is_unclear_reach() {
    let mut ev = neighbours(false);
    ev.tests[0].functions = vec![0, 1, 2];
    let doc = reqs(vec![req("LLR-NEVER", "implemented", &["demo.c::never_called"], &["t_called"])]);
    let r = compare_own(&ev, &doc);
    assert!(r.disagreements.is_empty(), "{:#?}", r.disagreements);
    assert_eq!(r.not_checked.iter().map(|n| n.kind.as_str()).collect::<Vec<_>>(), ["test-reach-unclear"]);
    assert!(r.not_checked[0].reason.contains("line 1 of `never_called`, which `called` also holds"), "{}", r.not_checked[0].reason);
    assert!(r.agreed.is_empty());

    // the other claims it too: whichever ran there, its code is the
    // requirement's
    let mut both = ev.clone();
    both.functions[0].requirements = vec!["LLR-NEVER".into()];
    let r = compare_own(&both, &reqs(vec![req("LLR-NEVER", "implemented", &["demo.c::never_called", "demo.c::called"], &["t_called"])]));
    assert!(r.disagreements.is_empty() && r.not_checked.is_empty(), "{:#?}", r);
    assert_eq!(r.agreed, ["LLR-NEVER"]);

    // a tagged fault-path line of its own, reached: credit kept
    let f = common::file(
        &["int sensor(int x) {", "  if (x < 0)", "    return safe();", "  return x;", "}", "int t_fault(void) { return sensor(-1); }"],
        &[Some(2), Some(2), Some(1), Some(1), Some(1), Some(1)],
    );
    let mut sensor = common::function(0, "sensor", 1, 5);
    sensor.line_requirements = BTreeMap::from([(3u32, vec!["LLR-FAULT".to_string()])]);
    let mut ev = common::evidence(vec![f], vec![sensor, common::function(1, "t_fault", 6, 6)]);
    ev.files[0].function_ids = vec![0, 1];
    let run = |name: &str, lines: Vec<(u32, u32)>| TestRun { id: 0, name: name.into(), path: "t.json".into(), functions: vec![0, 1], lines: BTreeMap::from([(0usize, lines)]) };
    let doc = reqs(vec![req("LLR-FAULT", "implemented", &["demo.c::sensor"], &["t"])]);
    ev.tests = vec![run("t", vec![(1, 3), (5, 6)])];
    let r = compare_own(&ev, &doc);
    assert_eq!(r.agreed, ["LLR-FAULT"], "{:#?}", r);
    // and the normal path alone does not reach it
    ev.tests = vec![run("t", vec![(1, 2), (4, 6)])];
    assert_eq!(kinds(&compare_own(&ev, &doc)), ["test-does-not-reach"]);
}

/// Tag audit, finding 2: an absolute path names one file. `/src/owner.c`
/// is not `/work/isolated/src/owner.c`, whatever they end with.
#[test]
fn an_absolute_claim_path_names_one_file_exactly() {
    let mut ev = evidence();
    ev.files[0].path = "/work/isolated/src/demo.c".into();
    let wrong = compare_own(&ev, &reqs(vec![req("REQ-1", "implemented", &["/src/demo.c::reached"], &[])]));
    // and so `reached`, tagged, is code the document does not claim
    assert_eq!(kinds(&wrong), ["code-not-found", "tagged-not-claimed"], "{:#?}", wrong);
    assert!(wrong.disagreements[0].measured.contains("it recorded /work/isolated/src/demo.c"), "{}", wrong.disagreements[0].measured);
    assert!(wrong.agreed.is_empty());
    for exact in ["/work/isolated/src/demo.c::reached", "/work/isolated/./src//demo.c::reached"] {
        let r = compare_own(&ev, &reqs(vec![req("REQ-1", "implemented", &[exact], &[])]));
        assert!(r.disagreements.is_empty(), "{exact}: {:#?}", r.disagreements);
        assert_eq!(r.agreed, ["REQ-1"]);
    }
    // relative suffixes still resolve where they name the one file
    for rel in ["src/demo.c::reached", "demo.c::reached", "isolated/src/demo.c::reached"] {
        assert_eq!(compare_own(&ev, &reqs(vec![req("REQ-1", "implemented", &[rel], &[])])).agreed, ["REQ-1"], "{rel}");
    }
    // an absolute claim never matches a relative recorded path
    ev.files[0].path = "src/demo.c".into();
    assert_eq!(kinds(&compare_own(&ev, &reqs(vec![req("REQ-1", "implemented", &["/src/demo.c::reached"], &[])]))), ["code-not-found", "tagged-not-claimed"]);
}

/// Tag audit, finding 3: `guard.c` ends both `left/guard.c` and
/// `right/guard.c`, so it names neither: the claim is ambiguous, its
/// candidates named, and earns nothing -- also where only one of them has
/// the function. Naming each in full resolves each.
#[test]
fn a_short_claim_path_ending_two_files_is_ambiguous() {
    let left = common::file(&["static int guard(void) { return 0; }"], &[Some(1)]);
    let mut right = left.clone();
    right.id = 1;
    let (mut left, mut right) = (left, right);
    left.path = "/w/left/guard.c".into();
    right.path = "/w/right/guard.c".into();
    left.function_ids = vec![0];
    right.function_ids = vec![1];
    let mut g0 = common::function(0, "guard", 1, 1);
    g0.requirements = vec!["LLR-GUARD".into()];
    let mut g1 = g0.clone();
    (g1.id, g1.file_id) = (1, 1);
    let ev = common::evidence(vec![left, right], vec![g0, g1]);
    let r = compare_own(&ev, &reqs(vec![req("LLR-GUARD", "implemented", &["guard.c::guard"], &[])]));
    // and so neither tagged `guard` is the claim's
    assert_eq!(kinds(&r), ["code-ambiguous", "tagged-not-claimed", "tagged-not-claimed"], "{:#?}", r);
    assert!(r.disagreements[0].measured.contains("/w/left/guard.c or /w/right/guard.c"), "{}", r.disagreements[0].measured);
    assert!(r.agreed.is_empty());
    let r = compare_own(&ev, &reqs(vec![req("LLR-GUARD", "implemented", &["left/guard.c::guard", "right/guard.c::guard"], &[])]));
    assert!(r.disagreements.is_empty(), "{:#?}", r.disagreements);
    assert_eq!(r.agreed, ["LLR-GUARD"]);
    // one file without it: still two files the path may name
    let mut one = ev.clone();
    one.functions[1].name = "other".into();
    let r = compare_own(&one, &reqs(vec![req("LLR-GUARD", "implemented", &["guard.c::guard"], &[])]));
    assert_eq!(kinds(&r)[0], "code-ambiguous", "{:#?}", r);
}

/// Tag audit re-review, finding 2: a path is read as the host that read
/// the evidence's files reads one, which the evidence records. Elsewhere
/// than Windows a `\` is part of a file's name: `src\sensor.c` is a file
/// of its own, beside the directory `src`, and a claim on it is not a
/// claim on `src/sensor.c`, whose code the coverage recorded. On Windows
/// `\` and `/` alike separate directories.
#[test]
fn a_backslash_separates_directories_only_where_the_host_that_read_the_files_reads_so() {
    let claim = |ev: &Evidence, c: &str| compare_own(ev, &reqs(vec![req("REQ-1", "implemented", &[c], &[])]));
    let mut ev = evidence();
    ev.provenance.path_syntax = Some(PathSyntax::Posix);
    ev.files[0].path = "/w/src/sensor.c".into();
    for other in [r"/w/src\sensor.c::reached", r"src\sensor.c::reached", r"\sensor.c::reached"] {
        let r = claim(&ev, other);
        assert_eq!(kinds(&r), ["code-not-found", "tagged-not-claimed"], "{other}: {r:#?}");
        assert!(r.disagreements[0].measured.contains("a `\\` in the claim's path is part of a file's name"), "{other}: {}", r.disagreements[0].measured);
    }
    for same in ["/w/src/sensor.c::reached", "src/sensor.c::reached", "sensor.c::reached"] {
        assert_eq!(claim(&ev, same).agreed, ["REQ-1"], "{same}");
    }
    // the file whose name holds the `\`, where it is the one compiled
    ev.files[0].path = r"/w/src\sensor.c".into();
    assert_eq!(claim(&ev, r"/w/src\sensor.c::reached").agreed, ["REQ-1"]);
    assert_eq!(claim(&ev, r"src\sensor.c::reached").agreed, ["REQ-1"]);
    assert_eq!(kinds(&claim(&ev, "/w/src/sensor.c::reached")), ["code-not-found", "tagged-not-claimed"]);
    assert_eq!(kinds(&claim(&ev, "src/sensor.c::reached")), ["code-not-found", "tagged-not-claimed"]);
    // a host on Windows, whatever the path starts with
    ev.provenance.path_syntax = Some(PathSyntax::Windows);
    for recorded in [r"C:\w\src\sensor.c", "C:/w/src/sensor.c", r"\\host\w\src\sensor.c", r"src\sensor.c", "/w/src/sensor.c"] {
        ev.files[0].path = recorded.into();
        for c in [r"src\sensor.c::reached", "src/sensor.c::reached"] {
            assert_eq!(claim(&ev, c).agreed, ["REQ-1"], "{recorded}: {c}");
        }
    }
    ev.files[0].path = r"C:\w\src\sensor.c".into();
    for c in [r"C:\w\src\sensor.c::reached", "C:/w/src/sensor.c::reached"] {
        assert_eq!(claim(&ev, c).agreed, ["REQ-1"], "{c}");
    }
    assert_eq!(kinds(&claim(&ev, r"C:\v\src\sensor.c::reached")), ["code-not-found", "tagged-not-claimed"]);
}

/// Tag audit re-review of 9ebce70, P1 on paths, of b32b892, and of
/// 6d2f071: no path decides how the evidence's paths are read. Not a `\`
/// in a relative one -- a file elsewhere may be named with one -- nor a
/// tool under `/opt` or an input on a drive, the analysing host's; nor a
/// recorded path that begins with `/`, or with a drive: elsewhere than
/// Windows `C:/helper.c` is a file in a directory named `C:`. Where the
/// evidence does not record how the host that read its files reads a
/// path, a claim whose two readings name different code is not checked,
/// never agreed, and what it names either way is not reported as tagged
/// and unclaimed.
#[test]
fn no_recorded_path_says_how_the_paths_are_read() {
    let claim = |ev: &Evidence, c: &str| compare_own(ev, &reqs(vec![req("REQ-1", "implemented", &[c], &[])]));
    let mut ev = evidence();
    assert_eq!(ev.provenance.path_syntax, None, "as an ingest before it was recorded wrote it");
    ev.files[0].path = r"src\sensor.c".into();
    let tool = ExternalTool { name: "llvm-objdump".into(), path: "/opt/homebrew/opt/llvm/bin/llvm-objdump".into(), version: "21".into(), sha256: None };
    let unclear = |ev: &Evidence, what: &str| {
        let r = claim(ev, "src/sensor.c::reached");
        assert!(r.agreed.is_empty() && r.disagreements.is_empty(), "{what}: {r:#?}");
        let unchecked: Vec<(&str, &str)> = r.not_checked.iter().map(|n| (n.requirement.as_str(), n.kind.as_str())).collect();
        assert_eq!(unchecked, [("REQ-1", "code-path-unclear")], "{what}");
        let why = &r.not_checked[0].reason;
        assert!(
            why.contains("does not record how the host that read its files reads a path")
                && why.contains("names no analysed function where only `/` separates directories")
                && why.contains(r"names `reached` in `src\sensor.c` where `\` does too"),
            "{what}: {why}"
        );
        // the file's last name is `src\sensor.c` one way and `sensor.c` the
        // other, so a claim on `sensor.c` names it only one way
        assert_eq!(claim(ev, "sensor.c::reached").not_checked[0].kind, "code-path-unclear", "{what}");
        // one that reads the same both ways is checked
        assert_eq!(claim(ev, r"src\sensor.c::reached").agreed, ["REQ-1"], "{what}");
    };
    // the reviewer's evidence, of every round: relative files with a tool
    // run from `/opt`, an input read from a drive, both, neither
    let inputs = |p: &str| vec![InputArtifact { role: "coverage".into(), path: p.into(), sha256: String::new(), bytes: 0 }];
    for (input, tools) in
        [("build/coverage.json", vec![tool.clone()]), (r"C:\w\build\coverage.json", vec![]), (r"C:\w\build\coverage.json", vec![tool]), ("build/coverage.json", vec![])]
    {
        ev.provenance.inputs = inputs(input);
        ev.provenance.external_tools = tools;
        unclear(&ev, input);
    }
    // and beside it another analysed file, at a path that begins with `/`,
    // with a drive, or in a directory named `C:` (the re-review of 6d2f071)
    for beside in ["/w/inc/x.h", r"C:\w\inc\x.h", "C:/helper.c", "aux/helper.c"] {
        let mut two = ev.clone();
        let mut other = two.files[0].clone();
        (other.id, other.path, other.function_ids) = (1, beside.into(), vec![]);
        two.files.push(other);
        unclear(&two, beside);
    }
}

/// The re-review of 6d2f071, P1: on macOS a helper in a directory named
/// `C:` was compiled beside `src\sensor.c`, a file whose name holds the
/// `\`, while another file, `src/sensor.c`, defines the same function and
/// was never compiled. A claim on `src/sensor.c` names that other file,
/// as the host that read the files reads a path, and does not agree; the
/// recorded spelling does. On Windows the two spellings are one file.
#[test]
fn a_directory_named_like_a_drive_says_nothing_of_how_paths_are_read() {
    let claim = |ev: &Evidence, c: &str| compare_own(ev, &reqs(vec![req("REQ-1", "implemented", &[c], &[])]));
    let mut ev = evidence();
    ev.files[0].path = r"src\sensor.c".into();
    let mut helper = ev.files[0].clone();
    (helper.id, helper.path, helper.function_ids) = (1, "C:/helper.c".into(), vec![]);
    ev.files.push(helper);
    ev.provenance.path_syntax = Some(PathSyntax::Posix);
    let r = claim(&ev, "src/sensor.c::reached");
    assert_eq!(kinds(&r), ["code-not-found", "tagged-not-claimed"], "{r:#?}");
    assert!(r.agreed.is_empty() && r.not_checked.is_empty(), "{r:#?}");
    assert!(r.disagreements[0].measured.contains(r"a `\` in the path the coverage recorded (`src\sensor.c`) is part of a file's name"), "{}", r.disagreements[0].measured);
    assert_eq!(claim(&ev, r"src\sensor.c::reached").agreed, ["REQ-1"]);
    ev.provenance.path_syntax = Some(PathSyntax::Windows);
    for c in ["src/sensor.c::reached", r"src\sensor.c::reached"] {
        assert_eq!(claim(&ev, c).agreed, ["REQ-1"], "{c}");
    }
}

/// The re-review of 6d2f071, P1: two files the coverage recorded with the
/// same components, one absolute and one relative (Clang given both, from
/// two roots). They are two files, and a claim on their last name is
/// ambiguous, both named, though only one defines the function; each one's
/// own path names it alone.
#[test]
fn two_recorded_paths_that_start_apart_are_two_files() {
    let claim = |ev: &Evidence, c: &str| compare_own(ev, &reqs(vec![req("REQ-1", "implemented", &[c], &[])]));
    let mut ev = evidence();
    // `reached` and `unreached` in the absolute one; nothing in the other
    ev.files[0].path = "/w/src/guard.c".into();
    let mut other = ev.files[0].clone();
    (other.id, other.path, other.function_ids) = (1, "w/src/guard.c".into(), vec![]);
    ev.files.push(other);
    for syntax in [PathSyntax::Posix, PathSyntax::Windows] {
        ev.provenance.path_syntax = Some(syntax);
        for short in ["guard.c::reached", "src/guard.c::reached", "w/src/guard.c::reached"] {
            let r = claim(&ev, short);
            let want: &[&str] = if short.starts_with("w/") { &["code-not-found", "tagged-not-claimed"] } else { &["code-ambiguous", "tagged-not-claimed"] };
            assert_eq!(kinds(&r), want, "{syntax:?} {short}: {r:#?}");
            assert!(r.agreed.is_empty(), "{syntax:?} {short}");
            if want[0] == "code-ambiguous" {
                assert!(r.disagreements[0].measured.contains("/w/src/guard.c or w/src/guard.c"), "{}", r.disagreements[0].measured);
            }
        }
        assert_eq!(claim(&ev, "/w/src/guard.c::reached").agreed, ["REQ-1"], "{syntax:?}");
    }
    // a share and a root, on Windows
    ev.provenance.path_syntax = Some(PathSyntax::Windows);
    (ev.files[0].path, ev.files[1].path) = (r"\\w\src\guard.c".into(), r"\w\src\guard.c".into());
    assert_eq!(kinds(&claim(&ev, "guard.c::reached"))[0], "code-ambiguous");
    assert_eq!(claim(&ev, r"\\w\src\guard.c::reached").agreed, ["REQ-1"]);
    assert_eq!(kinds(&claim(&ev, r"\w\src\guard.c::reached"))[0], "code-not-found");
}

/// Tag audit re-review of b32b892, P1 on paths: the coverage recorded the
/// relative `src/sensor.c`, read from the source root, where another file,
/// `other/src/sensor.c`, defines the same function. A claim on it is a
/// claim on that other file, which nothing compiled, and does not agree:
/// extra directories in a claim name another file, and nothing the
/// evidence records places them. The exact path agrees, and a short one
/// two recorded files end with is still ambiguous.
#[test]
fn a_longer_relative_claim_names_another_file_than_the_recorded_one() {
    let claim = |ev: &Evidence, c: &str| compare_own(ev, &reqs(vec![req("REQ-1", "implemented", &[c], &[])]));
    let mut ev = evidence();
    ev.files[0].path = "src/sensor.c".into();
    for longer in ["other/src/sensor.c::reached", "/w/other/src/sensor.c::reached"] {
        let r = claim(&ev, longer);
        assert_eq!(kinds(&r), ["code-not-found", "tagged-not-claimed"], "{longer}: {r:#?}");
        assert!(r.agreed.is_empty(), "{longer}");
    }
    let said = claim(&ev, "other/src/sensor.c::reached").disagreements[0].measured.clone();
    assert!(said.contains("the coverage recorded `src/sensor.c`, which the claim's path ends with") && said.contains("write the path as the coverage recorded it"), "{said}");
    for exact in ["src/sensor.c::reached", "sensor.c::reached"] {
        assert_eq!(claim(&ev, exact).agreed, ["REQ-1"], "{exact}");
    }
    // a second recorded `sensor.c`: the short claim is ambiguous, the
    // exact one is not
    let mut two = ev.clone();
    let mut lib = two.files[0].clone();
    (lib.id, lib.path) = (1, "lib/sensor.c".into());
    two.files.push(lib);
    let mut copy = two.functions[0].clone();
    (copy.id, copy.file_id) = (2, 1);
    two.functions.push(copy);
    assert_eq!(kinds(&claim(&two, "sensor.c::reached"))[0], "code-ambiguous");
    assert!(kinds(&claim(&two, "src/sensor.c::reached")).iter().all(|k| *k != "code-ambiguous" && *k != "code-not-found"));
}

/// Tag audit, finding 7: a verifies tag cites a requirement and implements
/// nothing, so it corroborates no code claim; an implements tag beside it
/// does.
#[test]
fn a_verifies_tag_corroborates_no_code_claim() {
    let mut ev = evidence();
    ev.functions[0].requirements.clear();
    ev.functions[0].verifies = vec!["REQ-1".into()];
    let doc = reqs(vec![req("REQ-1", "implemented", &["demo.c::reached"], &[])]);
    let r = compare_own(&ev, &doc);
    assert_eq!(kinds(&r), ["claimed-not-tagged"], "{:#?}", r);
    assert!(r.disagreements[0].measured.contains("cites it in a verifies tag, which implements nothing"), "{}", r.disagreements[0].measured);
    // both roles, expressly: the implements tag answers the claim
    ev.functions[0].requirements = vec!["REQ-1".into()];
    assert_eq!(compare_own(&ev, &doc).agreed, ["REQ-1"]);
    // a verifies tag naming an ID the document lacks is a hole too
    ev.functions[1].line_verifies = BTreeMap::from([(2u32, vec!["REQ-GONE".to_string()])]);
    let all = compare(&ev, &doc);
    assert!(
        all.disagreements.iter().any(|d| d.kind == "tag-not-in-document" && d.requirement == "REQ-GONE" && d.measured.contains("cites it in a verifies tag")),
        "{:#?}",
        all.disagreements
    );
}

/// A tag the reader kept but counted for nothing says why where its
/// function is claimed.
#[test]
fn a_claim_on_a_function_whose_tag_counts_for_nothing_says_why() {
    let mut ev = evidence();
    ev.functions[0].requirements.clear();
    ev.tag_notes = vec![butterfly_model::TagNote {
        file_id: 0,
        line: 1,
        column: Some(4),
        requirement: "REQ-1".into(),
        role: "implements".into(),
        functions: vec![0],
        why: "it is in an arm of a conditional group (line 1) that holds no code the build compiled, so it may be compiled out".into(),
        disputed: false,
    }];
    let r = compare_own(&ev, &reqs(vec![req("REQ-1", "implemented", &["demo.c::reached"], &[])]));
    assert_eq!(kinds(&r), ["claimed-not-tagged"]);
    assert!(r.disagreements[0].measured.contains("the implements tag naming it on line 1 counts for nothing: it is in an arm"), "{}", r.disagreements[0].measured);
}

/// BF-TAGS-004: one occurrence can be withheld from multiple owners,
/// while two occurrences on the same line must both be checked.
#[test]
fn an_unplaced_typo_is_reported_once_per_occurrence() {
    let mut ev = evidence();
    let note = |col, k| butterfly_model::TagNote {
        file_id: 0,
        line: 1,
        column: Some(col),
        requirement: "REQ-TYPO".into(),
        role: "implements".into(),
        functions: vec![k],
        why: "unknown owner".into(),
        disputed: false,
    };
    ev.tag_notes = vec![note(4, 0), note(4, 1), note(33, 0)];
    let doc = reqs(vec![req("REQ-1", "implemented", &["demo.c::reached"], &[])]);
    let r = compare(&ev, &doc);
    let typos: Vec<_> = r.disagreements.iter().filter(|d| d.kind == "tag-not-in-document" && d.requirement == "REQ-TYPO").collect();
    assert_eq!(typos.len(), 2, "{typos:?}");
    assert!(typos[0].measured.contains(":1:4 "));
    assert!(typos[1].measured.contains(":1:33 "));
}

/// The tag re-review of reader 11, D: a tag that counts for no function is
/// a tag still, and a typo in it as much a hole as in one that counts --
/// `tag-not-in-document`, once for its place, saying why it counts for
/// none. Not where the function it is noted on carries the ID anyway, nor
/// where it may be no tag at all (only some readings find it, `disputed`),
/// nor in a note an earlier reader wrote, which does not say which are.
#[test]
fn a_tag_that_counts_for_no_function_is_checked_against_the_document() {
    let mut ev = evidence();
    let note = |line: u32, id: &str, functions: Vec<usize>, disputed: bool| butterfly_model::TagNote {
        file_id: 0,
        line,
        column: None,
        requirement: id.into(),
        role: "implements".into(),
        functions,
        why: "it is in the arguments of an invocation of a macro".into(),
        disputed,
    };
    ev.tag_notes = vec![
        note(1, "REQ-TYPO", vec![0], false),
        note(1, "REQ-TYPO", vec![1], false),
        note(2, "REQ-NOWHERE", vec![], false),
        note(3, "REQ-MAYBE", vec![0], true),
        note(4, "REQ-2", vec![1], false),
    ];
    let doc = reqs(vec![req("REQ-1", "implemented", &["demo.c::reached"], &[])]);
    let found = |r: &butterfly_model::claimcheck::Report| -> Vec<(String, String)> {
        r.disagreements
            .iter()
            .filter(|d| d.kind == "tag-not-in-document" && d.measured.contains("counts for no function"))
            .map(|d| (d.requirement.clone(), d.measured.clone()))
            .collect()
    };
    let r = compare(&ev, &doc);
    let f = found(&r);
    assert_eq!(f.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["REQ-TYPO", "REQ-NOWHERE"], "{:#?}", r.disagreements);
    assert!(
        f[0].1.contains("the implements tag naming it at ") && f[0].1.contains(":1 is in the source") && f[0].1.ends_with("it is in the arguments of an invocation of a macro"),
        "{}",
        f[0].1
    );
    // not REQ-2: the function it is noted on is tagged with it, said already
    assert_eq!(ev.functions[1].requirements, ["REQ-2"]);
    // an earlier reader's notes are not read so
    ev.provenance.tag_reader = butterfly_model::TAG_READER - 1;
    assert!(found(&compare(&ev, &doc)).is_empty());
}

/// Tag audit, finding 7, old evidence: an older ingest kept no tag's role,
/// so a code claim, a test's reach and `implemented` with no code are not
/// checked against its tags -- never agreed -- while what does not rest on
/// them (a claim naming no code, a test never run) still is.
#[test]
fn evidence_an_older_ingest_read_answers_no_claim_its_tags_decide() {
    let mut ev = evidence();
    ev.provenance.tag_reader = 0;
    let doc = reqs(vec![
        req("REQ-1", "implemented", &["demo.c::reached"], &["t_one"]),
        req("REQ-2", "implemented", &[], &[]),
        req("REQ-3", "implemented", &["demo.c::gone"], &["t_never"]),
    ]);
    let r = compare(&ev, &doc);
    assert!(r.agreed.is_empty(), "{:#?}", r);
    let unchecked: Vec<(&str, &str)> = r.not_checked.iter().map(|n| (n.requirement.as_str(), n.kind.as_str())).collect();
    assert_eq!(unchecked, [("REQ-1", "tags-from-older-ingest"), ("REQ-1", "tags-from-older-ingest"), ("REQ-2", "tags-from-older-ingest")]);
    assert!(r.not_checked[0].reason.contains("re-run ingest"));
    assert_eq!(kinds(&r), ["code-not-found", "test-not-found"], "{:#?}", r.disagreements);
    assert!(r.notes.iter().any(|n| n.contains("older ingest")), "{:?}", r.notes);
    // the same of an earlier version of this reader (2a0027f and 9ebce70 both
    // wrote 2), whose placement this one corrects, and of a reader newer than
    // this build knows: not checked, and said in their own words
    for (reader, kind, said) in [(2, "tags-from-older-ingest", "earlier version"), (butterfly_model::TAG_READER + 1, "tags-from-newer-ingest", "newer tag reader")] {
        ev.provenance.tag_reader = reader;
        let r = compare(&ev, &doc);
        assert!(r.agreed.is_empty(), "{reader}: {r:#?}");
        let unchecked: Vec<(&str, &str)> = r.not_checked.iter().map(|n| (n.requirement.as_str(), n.kind.as_str())).collect();
        assert_eq!(unchecked, [("REQ-1", kind), ("REQ-1", kind), ("REQ-2", kind)], "{reader}");
        assert!(r.not_checked[0].reason.contains(said), "{}", r.not_checked[0].reason);
        assert!(r.notes.iter().any(|n| n.contains(said)), "{:?}", r.notes);
    }
    // the same evidence, read now: checked
    ev.provenance.tag_reader = butterfly_model::TAG_READER;
    let r = compare(&ev, &doc);
    assert_eq!(r.agreed, ["REQ-1", "REQ-2"]);
    assert!(r.notes.is_empty());
}

/// Tag audit, finding 10: under `scope = "body"` or `"both"` a tag in the
/// body claims the whole function, and the report says so wherever such
/// credit is given.
#[test]
fn a_widening_scope_is_said_where_the_credit_is_given() {
    for scope in ["header", "body", "both"] {
        let mut ev = evidence();
        // as ingest records it
        ev.provenance.build_info.insert("requirement_scope".into(), format!("{scope} (lookback 30)"));
        let r = compare_own(&ev, &reqs(vec![req("REQ-1", "implemented", &["demo.c::reached"], &["t_one"])]));
        assert_eq!(r.agreed, ["REQ-1"]);
        let said = r.notes.iter().any(|n| n.contains(&format!("scope = \"{scope}\"")) && n.contains("does not show it reached the tagged line"));
        assert_eq!(said, scope != "header", "{scope}: {:?}", r.notes);
    }
}

/// The tag re-review of c6d2957, P2: a file's name may begin or end with a
/// space. Clang compiled ` sensor.c`, or `sensor.c `, and its sibling
/// `sensor.c` was never compiled: a claim on the recorded name agrees, the
/// space beside the `::` included, and one on the sibling's does not.
#[test]
fn a_space_in_a_files_name_is_part_of_it() {
    let claim = |ev: &Evidence, c: &str| compare_own(ev, &reqs(vec![req("REQ-1", "implemented", &[c], &[])]));
    let mut ev = evidence();
    ev.provenance.path_syntax = Some(PathSyntax::Posix);
    for (recorded, exact) in
        [(" sensor.c", " sensor.c::reached"), ("sensor.c ", "sensor.c ::reached"), ("src/ sensor.c", "src/ sensor.c::reached"), ("/w/sensor.c ", "/w/sensor.c ::reached")]
    {
        ev.files[0].path = recorded.into();
        assert_eq!(claim(&ev, exact).agreed, ["REQ-1"], "{recorded:?}");
        let sibling = exact.replace(" ::", "::").replace("/ ", "/");
        let sibling = sibling.strip_prefix(' ').unwrap_or(&sibling);
        let r = claim(&ev, sibling);
        assert!(r.agreed.is_empty(), "{recorded:?}, {sibling:?}: {r:#?}");
        assert_eq!(kinds(&r), ["code-not-found", "tagged-not-claimed"], "{recorded:?}, {sibling:?}");
    }
}

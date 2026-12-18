// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `claims` against Monarch's verdicts (#18): a test the document says
//! verifies a requirement is checked against the run, only when the run is
//! bound to the build.

mod common;

use butterfly_model::claimcheck::{compare, Report};
use butterfly_model::monarch::TestStatus;
use butterfly_model::reqtext::{Claim, Requirement, Requirements};
use butterfly_model::Evidence;

/// One function, `f0`, tagged LLR-0; no per-test coverage.
fn evidence(tests: &[(&str, &[&str], TestStatus)], bound: bool) -> Evidence {
    let mut file = common::file(&["a", "b", "c"], &[Some(1), Some(1), Some(1)]);
    let mut f = common::function(0, "f0", 1, 3);
    f.requirements = vec!["LLR-0".into()];
    file.function_ids.push(0);
    let mut e = common::evidence(vec![file], vec![f]);
    e.test_results = Some(common::monarch(tests, bound));
    e
}

fn claiming(tests: &[&str]) -> Requirements {
    Requirements {
        entries: vec![Requirement {
            id: "LLR-0".into(),
            text: "shall".into(),
            claim: Claim { code: vec![], tests: tests.iter().map(|t| t.to_string()).collect() },
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn kinds(r: &Report) -> Vec<&str> {
    r.disagreements.iter().map(|d| d.kind.as_str()).collect()
}

#[test]
fn m01_a_claimed_test_that_cites_it_and_passed_agrees() {
    let r = compare(&evidence(&[("lim::clamp", &["LLR-0"], TestStatus::Pass)], true), &claiming(&["lim::clamp"]));
    assert!(r.disagreements.is_empty() && r.not_checked.is_empty(), "{r:?}");
    assert_eq!(r.agreed, vec!["LLR-0"]);
    // written with the file Monarch recorded it in, as the corpus writes
    // claims, in any spelling of that path
    for claim in ["tests/t.rs::lim::clamp", "./tests/t.rs::lim::clamp", "tests/../tests/t.rs::lim::clamp"] {
        let r = compare(&evidence(&[("lim::clamp", &["LLR-0"], TestStatus::Pass)], true), &claiming(&[claim]));
        assert_eq!(r.agreed, vec!["LLR-0"], "{claim}: {r:?}");
    }
}

/// The reviewer's reproduction: the right test ID in the wrong file is not
/// agreement. It is left unchecked, since which test the claim means is not
/// established, and the test it may name is not reported as unclaimed.
#[test]
fn m06_a_claim_naming_another_file_does_not_agree() {
    let run: &[(&str, &[&str], TestStatus)] = &[("lim::clamp", &["LLR-0"], TestStatus::Pass)];
    for claim in ["tests/wrong.rs::lim::clamp", "other/t.rs::lim::clamp", "t2.rs::lim::clamp"] {
        let r = compare(&evidence(run, true), &claiming(&[claim]));
        assert!(r.agreed.is_empty() && r.disagreements.is_empty(), "{claim}: {r:?}");
        assert_eq!(r.not_checked.len(), 1, "{claim}: {r:?}");
        assert_eq!(r.not_checked[0].kind, "monarch-file-unverified");
        assert!(r.not_checked[0].reason.contains("declared in `tests/t.rs`"), "{}", r.not_checked[0].reason);
    }
    // A test that did not execute has no recorded file to check against.
    let r = compare(&evidence(run, true), &claiming(&["tests/t.rs::t::skipped"]));
    assert_eq!(r.not_checked.iter().map(|n| n.kind.as_str()).collect::<Vec<_>>(), ["monarch-file-unverified"], "{r:?}");
    assert!(r.not_checked[0].reason.contains("records no file"), "{}", r.not_checked[0].reason);
    // Unbound, it is the binding that leaves it unchecked.
    let r = compare(&evidence(run, false), &claiming(&["tests/wrong.rs::lim::clamp"]));
    assert_eq!(r.not_checked.iter().map(|n| n.kind.as_str()).collect::<Vec<_>>(), ["monarch-not-bound"], "{r:?}");
}

#[test]
fn m02_each_disagreement() {
    let run: &[(&str, &[&str], TestStatus)] =
        &[("t::other", &["LLR-9"], TestStatus::Pass), ("t::failing", &["LLR-0"], TestStatus::Fail), ("t::extra", &["LLR-0"], TestStatus::Pass)];
    let r = compare(&evidence(run, true), &claiming(&["t::other", "t::failing", "t::skipped"]));
    // in the order the document claims them, then the unclaimed
    assert_eq!(kinds(&r), vec!["test-does-not-cite", "test-did-not-pass", "test-not-in-run", "cited-not-claimed"], "{r:?}");
    assert!(r.disagreements[0].measured.contains("cites LLR-9"));
    assert!(r.disagreements[1].measured.contains("verdict is fail"));
    assert!(r.disagreements[3].measured.contains("t::extra"));
    assert!(r.agreed.is_empty());
}

#[test]
fn m03_unbound_results_check_nothing_and_say_so() {
    let r = compare(&evidence(&[("t::failing", &["LLR-0"], TestStatus::Fail)], false), &claiming(&["t::failing"]));
    assert!(r.disagreements.is_empty(), "{r:?}");
    assert_eq!(r.not_checked.len(), 1);
    assert_eq!(r.not_checked[0].kind, "monarch-not-bound");
    assert!(r.agreed.is_empty(), "unchecked is not agreed");
}

#[test]
fn m04_matching_is_exact() {
    // a near miss is not the test: no false agreement
    let run: &[(&str, &[&str], TestStatus)] = &[("lim::clamp", &["LLR-0"], TestStatus::Pass)];
    for claim in ["clamp", "lim::clam", "lim::clamp_nan", "other::lim::clamp"] {
        let r = compare(&evidence(run, true), &claiming(&[claim]));
        assert!(r.agreed.is_empty(), "{claim}: {r:?}");
    }
}

#[test]
fn m05_with_no_test_claims_monarch_adds_nothing() {
    let r = compare(&evidence(&[("t::a", &["LLR-0"], TestStatus::Fail)], true), &claiming(&[]));
    assert!(r.disagreements.is_empty(), "the document made no test claim to contradict: {r:?}");
}

/// The reviewer's re-review: an absolute path was matched to another by its
/// suffix, and a per-test coverage run of the same name skipped the file
/// check. Paths now match only when equal, both relative or both absolute.
#[test]
fn m07_paths_match_exactly_and_coverage_does_not_bypass_the_file_check() {
    let run: &[(&str, &[&str], TestStatus)] = &[("lim::clamp", &["LLR-0"], TestStatus::Pass)];
    let mut e = evidence(run, true);
    e.test_results.as_mut().unwrap().tests[0].file = "/work/tests/t.rs".into();
    let r = compare(&e, &claiming(&["/work/tests/t.rs::lim::clamp"]));
    assert_eq!(r.agreed, vec!["LLR-0"], "{r:?}");
    for claim in ["/tests/t.rs::lim::clamp", "tests/t.rs::lim::clamp", "/other/work/tests/t.rs::lim::clamp", "../tests/t.rs::lim::clamp"] {
        let r = compare(&e, &claiming(&[claim]));
        assert!(r.agreed.is_empty() && r.disagreements.is_empty(), "{claim}: {r:?}");
        assert_eq!(r.not_checked.iter().map(|n| n.kind.as_str()).collect::<Vec<_>>(), ["monarch-file-unverified"], "{claim}: {r:?}");
    }
    // Per-test coverage has a run of the same name that reached f0.
    let mut e = evidence(run, true);
    e.functions[0].tests = vec![0];
    let mut lines = std::collections::BTreeMap::new();
    lines.insert(0usize, vec![(1u32, 3u32)]);
    e.tests = vec![butterfly_model::TestRun { id: 0, name: "lim::clamp".into(), path: "clamp.json".into(), functions: vec![0], lines }];
    let r = compare(&e, &claiming(&["tests/wrong.rs::lim::clamp"]));
    assert!(r.agreed.is_empty(), "{r:?}");
    assert_eq!(r.not_checked.iter().map(|n| n.kind.as_str()).collect::<Vec<_>>(), ["monarch-file-unverified"], "{r:?}");
    let r = compare(&e, &claiming(&["tests/t.rs::lim::clamp"]));
    assert_eq!(r.agreed, vec!["LLR-0"], "with the recorded file it agrees: {r:?}");
}

/// The reviewer's third probe: a same-named coverage run that did not reach
/// the requirement's code judged a wrong-file claim (`test-does-not-reach`),
/// which can fail `claims`, though the claim's test was never established.
#[test]
fn m08_an_unverified_claim_is_not_judged_by_coverage_either() {
    let run: &[(&str, &[&str], TestStatus)] = &[("lim::clamp", &["LLR-0"], TestStatus::Pass)];
    let mut e = evidence(run, true);
    // the coverage run of that name reached nothing of f0
    e.tests = vec![butterfly_model::TestRun { id: 0, name: "lim::clamp".into(), path: "clamp.json".into(), functions: vec![], lines: Default::default() }];
    let r = compare(&e, &claiming(&["tests/wrong.rs::lim::clamp"]));
    assert!(r.disagreements.is_empty() && r.agreed.is_empty(), "{r:?}");
    assert_eq!(r.not_checked.iter().map(|n| n.kind.as_str()).collect::<Vec<_>>(), ["monarch-file-unverified"], "{r:?}");
    // With the recorded file, coverage does judge it.
    let r = compare(&e, &claiming(&["tests/t.rs::lim::clamp"]));
    assert!(r.disagreements.iter().any(|d| d.kind == "test-does-not-reach"), "{r:?}");
}

/// The reviewer's #20 probe: a Monarch identity with `::` of its own, whose
/// coverage reached none of the requirement's code. Bare or file-qualified,
/// the claim names the same test run and the same verdict: it does not
/// reach.
#[test]
fn m09_a_namespaced_identity_is_judged_by_its_own_coverage() {
    let run: &[(&str, &[&str], TestStatus)] = &[("suite::t_clamp", &["LLR-0"], TestStatus::Pass)];
    let mut e = evidence(run, true);
    e.tests = vec![butterfly_model::TestRun { id: 0, name: "suite::t_clamp".into(), path: "t.json".into(), functions: vec![], lines: Default::default() }];
    for claim in ["suite::t_clamp", "tests/t.rs::suite::t_clamp"] {
        let r = compare(&e, &claiming(&[claim]));
        assert!(r.agreed.is_empty(), "{claim}: {r:?}");
        assert_eq!(kinds(&r), ["test-does-not-reach"], "{claim}: {r:?}");
    }
}

/// The reviewer's second #20 probe: `t_clamp` ran, and `suite::t_clamp` is
/// a registered test Monarch did not execute. A claim of the skipped one
/// names it, is not split into the one that ran, and is not in the run.
#[test]
fn m10_a_test_monarch_did_not_execute_is_never_credited_as_another() {
    let mut e = evidence(&[("t_clamp", &["LLR-0"], TestStatus::Pass)], true);
    let tr = e.test_results.as_mut().unwrap();
    tr.not_executed = vec!["suite::t_clamp".into()];
    let mut lines = std::collections::BTreeMap::new();
    lines.insert(0usize, vec![(1u32, 3u32)]);
    e.functions[0].tests = vec![0];
    e.tests = vec![butterfly_model::TestRun { id: 0, name: "t_clamp".into(), path: "t.json".into(), functions: vec![0], lines }];
    let r = compare(&e, &claiming(&["t_clamp", "suite::t_clamp"]));
    assert!(r.agreed.is_empty(), "{r:?}");
    assert!(kinds(&r).contains(&"test-not-in-run"), "{r:?}");
    assert!(r.disagreements.iter().any(|d| d.claimed == "suite::t_clamp" && d.kind == "test-not-in-run"), "{r:?}");
}

/// A claimed test that Monarch registered but did not run is not agreement,
/// also when per-test coverage has a run of the same short name that reaches
/// the requirement's code: the claim names Monarch's test, and Monarch says
/// it did not run (review of #19).
#[test]
fn m11_a_test_monarch_did_not_run_is_reported_whatever_coverage_shares_its_name() {
    let mut e = evidence(&[("t::ran", &["LLR-0"], TestStatus::Pass)], true);
    let lines: std::collections::BTreeMap<usize, Vec<(u32, u32)>> = [(0usize, vec![(1u32, 3u32)])].into_iter().collect();
    e.tests = vec![butterfly_model::TestRun { id: 0, name: "skipped".into(), path: "skipped.json".into(), functions: vec![0], lines }];
    let r = compare(&e, &claiming(&["t::skipped"]));
    assert!(kinds(&r).contains(&"test-not-in-run"), "{r:?}");
    assert!(r.agreed.is_empty(), "not agreed: {r:?}");
}

/// A disposition recorded before reviewers and dates were kept says so,
/// rather than "explained by , :" (review of #19).
#[test]
fn m12_a_legacy_disposition_reads_as_one() {
    let mut e = evidence(&[("t::failing", &["LLR-0"], TestStatus::Fail)], true);
    e.test_results.as_mut().unwrap().tests[0].disposition =
        Some(butterfly_model::monarch::Disposition { explanation: "known defect PR-12".into(), reviewer: String::new(), date: String::new(), problem_report: None, legacy: true });
    let r = compare(&e, &claiming(&["t::failing"]));
    let d = r.disagreements.iter().find(|d| d.kind == "test-did-not-pass").expect("{r:?}");
    assert!(d.measured.contains("(explained, reviewer and date not kept: known defect PR-12)"), "{}", d.measured);
}

/// The review of 7515f80: in one run, one test's profile was attributed and
/// reached the requirement's code, and a second passing test's was not. The
/// second claim is not agreement: its verdict is checked, its reach is listed
/// as not checked, whatever coverage the first test has.
#[test]
fn m13_a_passing_test_without_attributed_coverage_is_not_agreement() {
    use butterfly_model::monarch::{CoverageProfile, TestCoverage};
    let run: &[(&str, &[&str], TestStatus)] = &[("t::covered", &["LLR-0"], TestStatus::Pass), ("t::uncovered", &["LLR-0"], TestStatus::Pass)];
    let profile =
        |state: &str| CoverageProfile { file: "x/1.profraw".into(), state: state.into(), exited: true, other_files: 0, fork_free: true, bytes: None, sha256: None, reason: None };
    let mixed = |second: Option<TestCoverage>, status: TestStatus| {
        let mut e = evidence(run, true);
        let tr = e.test_results.as_mut().unwrap();
        tr.tests[0].coverage_profile = Some(profile("collected"));
        tr.tests[0].coverage = Some(TestCoverage { in_aggregate: true, eligible: true, reason: None, test_run: Some(0) });
        tr.tests[1].coverage_profile = Some(profile("absent"));
        tr.tests[1].coverage = second;
        tr.tests[1].status = status;
        let lines: std::collections::BTreeMap<usize, Vec<(u32, u32)>> = [(0usize, vec![(1u32, 3u32)])].into_iter().collect();
        e.functions[0].tests = vec![0];
        e.tests = vec![butterfly_model::TestRun { id: 0, name: "t::covered".into(), path: "covered.json".into(), functions: vec![0], lines }];
        e
    };
    let absent = Some(TestCoverage { in_aggregate: false, eligible: false, reason: Some("absent".into()), test_run: None });

    // control: with the second test citing another requirement, the covered
    // test alone is claimed and agrees
    let mut e = mixed(absent.clone(), TestStatus::Pass);
    e.test_results.as_mut().unwrap().tests[1].requirements = vec!["LLR-9".into()];
    let r = compare(&e, &claiming(&["t::covered"]));
    assert!(r.disagreements.is_empty() && r.not_checked.is_empty(), "{r:?}");
    assert_eq!(r.agreed, vec!["LLR-0"]);

    // the reviewer's case: both claimed, both pass
    let r = compare(&mixed(absent.clone(), TestStatus::Pass), &claiming(&["t::covered", "t::uncovered"]));
    assert!(r.disagreements.is_empty(), "{r:?}");
    assert!(r.agreed.is_empty(), "a passing verdict alone is not agreement: {r:?}");
    assert_eq!(r.not_checked.iter().map(|n| (n.kind.as_str(), n.claimed.as_str())).collect::<Vec<_>>(), [("test-reach-not-checked", "t::uncovered")], "{r:?}");
    assert!(r.not_checked[0].reason.contains("not attributed to it (absent)"), "{}", r.not_checked[0].reason);

    // the verdict is still judged
    let r = compare(&mixed(absent, TestStatus::Fail), &claiming(&["t::covered", "t::uncovered"]));
    assert_eq!(kinds(&r), ["test-did-not-pass"], "{r:?}");
    assert_eq!(r.not_checked.iter().map(|n| n.kind.as_str()).collect::<Vec<_>>(), ["test-reach-not-checked"], "{r:?}");

    // a test with no coverage decision at all says so
    let mut e = mixed(None, TestStatus::Pass);
    e.test_results.as_mut().unwrap().tests[1].coverage_profile = None;
    let r = compare(&e, &claiming(&["t::covered", "t::uncovered"]));
    assert!(r.agreed.is_empty(), "{r:?}");
    assert!(r.not_checked[0].reason.contains("Monarch recorded no coverage profile"), "{}", r.not_checked[0].reason);
}

/// The review of c3b6a95: a run whose profiles all reach the aggregate but
/// none of which is attributed (none is fork-free) leaves the evidence with
/// no test runs at all. A passing claimed test is still not agreement: its
/// reach was not checked, exactly as when another test's was.
#[test]
fn m14_no_attributed_test_at_all_is_not_agreement_either() {
    use butterfly_model::monarch::{CoverageProfile, TestCoverage};
    let run: &[(&str, &[&str], TestStatus)] = &[("t::forks", &["LLR-0"], TestStatus::Pass)];
    let mut e = evidence(run, true);
    let tr = e.test_results.as_mut().unwrap();
    tr.tests[0].coverage_profile =
        Some(CoverageProfile { file: "x/1.profraw".into(), state: "collected".into(), exited: true, other_files: 0, fork_free: false, bytes: None, sha256: None, reason: None });
    tr.tests[0].coverage = Some(TestCoverage { in_aggregate: true, eligible: false, reason: Some("fork-free-not-established".into()), test_run: None });
    assert!(e.tests.is_empty());
    let r = compare(&e, &claiming(&["t::forks"]));
    assert!(r.disagreements.is_empty(), "{r:?}");
    assert!(r.agreed.is_empty(), "a passing verdict alone is not agreement: {r:?}");
    assert_eq!(r.not_checked.iter().map(|n| (n.kind.as_str(), n.claimed.as_str())).collect::<Vec<_>>(), [("test-reach-not-checked", "t::forks")], "{r:?}");
    assert!(r.not_checked[0].reason.contains("not attributed to it (fork-free-not-established)"), "{}", r.not_checked[0].reason);

    // a claimed test the run does not know is not found, not "no per-test
    // data" (that would tell the user to re-run with --tests, which cannot
    // be combined with --monarch-profiles)
    // (`t::forks` still cites LLR-0 without the document claiming it)
    let r = compare(&e, &claiming(&["t::deleted"]));
    assert_eq!(kinds(&r), ["test-not-found", "cited-not-claimed"], "{r:?}");
    assert!(r.agreed.is_empty() && r.not_checked.is_empty(), "{r:?}");

    // control: without coverage profiles, Monarch's verdict alone is judged
    // (#18), as before
    let r = compare(&evidence(run, true), &claiming(&["t::forks"]));
    assert!(r.disagreements.is_empty() && r.not_checked.is_empty(), "{r:?}");
    assert_eq!(r.agreed, vec!["LLR-0"]);
}

/// F41.03, .11, .43. A separate measurement never repairs the run binding.
#[test]
fn unbound_run_precedes_an_exact_independent_hit_or_miss() {
    let id = "suite::fault";
    for status in [TestStatus::Pass, TestStatus::Fail] {
        for claim in [id, "tests/t.rs::suite::fault", "wrong.rs::suite::fault"] {
            for lines in [Default::default(), [(0, vec![(1, 3)])].into_iter().collect()] {
                let mut ev = evidence(&[(id, &["LLR-0"], status)], false);
                ev.tests.push(butterfly_model::TestRun { id: 0, name: id.into(), path: "fault.json".into(), functions: vec![0], lines });
                let report = compare(&ev, &claiming(&[claim]));
                assert!(report.agreed.is_empty() && report.disagreements.is_empty(), "{report:?}");
                assert_eq!(report.not_checked.len(), 1);
                assert_eq!(report.not_checked[0].kind, "monarch-not-bound");
            }
        }
    }
}

#[test]
fn lost_measurement_withholds_reach_but_keeps_the_failed_verdict() {
    for status in [TestStatus::Pass, TestStatus::Fail] {
        let id = "suite::fault";
        let mut ev = evidence(&[(id, &["LLR-0"], status)], true);
        ev.provenance.unavailable_tests.insert(id.into(), "ambiguous measurements".into());
        let report = compare(&ev, &claiming(&[id]));
        assert!(report.agreed.is_empty());
        assert_eq!(report.not_checked.len(), 1);
        assert_eq!(report.not_checked[0].kind, "test-reach-not-checked");
        assert!(report.not_checked[0].reason.contains("ambiguous"));
        if status == TestStatus::Fail {
            assert_eq!(kinds(&report), ["test-did-not-pass"]);
        } else {
            assert!(report.disagreements.is_empty());
        }
    }
}

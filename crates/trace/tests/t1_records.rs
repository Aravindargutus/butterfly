// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Contract 1, records and links (design draft 3, §5): kind resolution,
//! fields per kind, links, and the §5.4 acceptance fixtures.

mod common;
use butterfly_trace::check;
use butterfly_trace::config;
use butterfly_trace::finding::Severity;
use butterfly_trace::model::{Class, Kind, Profile};
use butterfly_trace::obligations::NoEvidence;
use common::*;
use std::path::Path;

/// Fixture 1: the shipped examples/c-per-test/llr.yaml, read in place and
/// untouched, under `development` at level C with no evidence.
#[test]
fn fixture_1_the_shipped_llr_file_gives_exactly_its_expected_diagnostics() {
    let dir = repo().join("examples/c-per-test");
    let before = std::fs::read(dir.join("llr.yaml")).unwrap();
    // The configuration is given as text, so nothing is written beside the
    // example: its directory is only where the glob is resolved.
    let cfg = config::parse("[trace]\nlevel = \"C\"\n\n[trace.files]\nrequirements = [\"llr.yaml\"]\n", &dir.join("butterfly.toml")).unwrap().unwrap();
    let r = check::run(&cfg, Profile::Development, &NoEvidence);

    // exactly four records, none dropped
    let got: Vec<(&str, Option<Kind>, bool, Class)> = r.records.iter().map(|x| (x.id.as_str(), x.kind, x.derived, x.class)).collect();
    assert_eq!(
        got,
        vec![
            ("LLR-LIM-001", Some(Kind::LowLevel), false, Class::Active),
            ("LLR-LIM-002", Some(Kind::LowLevel), false, Class::Active),
            ("LLR-LIM-003", Some(Kind::LowLevel), true, Class::Active),
            ("LLR-LIM-004", Some(Kind::LowLevel), false, Class::Planned),
        ]
    );
    // the expected diagnostics, and no other TR-I or TR-L finding
    assert_eq!(
        codes(&r),
        pairs(&[
            ("TR-I-03", "LLR-LIM-001"),
            ("TR-L-01", "LLR-LIM-001"),
            ("TR-I-03", "LLR-LIM-002"),
            ("TR-L-01", "LLR-LIM-002"),
            ("TR-I-03", "LLR-LIM-003"),
            ("TR-I-05", "LLR-LIM-003"),
            ("TR-I-03", "LLR-LIM-004"),
            ("TR-L-01", "LLR-LIM-004"),
        ]),
        "{}",
        check::render(&r)
    );
    for f in r.findings.iter().filter(|f| f.code == "TR-I-03") {
        assert!(f.message.contains("verification_method"), "{}", f.message);
    }
    let dangling: Vec<(&str, bool)> = r.findings.iter().filter(|f| f.code == "TR-L-01").map(|f| (f.id.as_deref().unwrap(), f.message.contains("HLR-LIM-002"))).collect();
    assert_eq!(dangling, vec![("LLR-LIM-001", false), ("LLR-LIM-002", false), ("LLR-LIM-004", true)]);
    // LLR-LIM-003 is a derived low-level requirement: DO-178C 5.2.2.b asks
    // the reason it exists (5.1.2.h is the high-level requirement's clause)
    let tr_i_05: Vec<&str> = r.findings.iter().filter(|f| f.code == "TR-I-05").map(|f| f.message.as_str()).collect();
    assert_eq!(tr_i_05, ["LLR-LIM-003: a derived requirement needs a `rationale`, the reason it exists (DO-178C 5.2.2.b)"]);

    // the claims are kept as claims; T1 does not resolve them
    let one = r.records.iter().find(|x| x.id == "LLR-LIM-001").unwrap();
    assert_eq!(one.code_claims, vec!["src/limits.c::clamp_alt"]);
    assert_eq!(one.test_claims, vec!["src/tests.c::t_clamp", "src/tests.c::t_ceiling"]);
    assert_eq!(r.exit, 3);
    assert_eq!(std::fs::read(dir.join("llr.yaml")).unwrap(), before, "the fixture is read, never written");
}

fn complete() -> std::path::PathBuf {
    repo().join("crates/trace/tests/fixtures/trace-complete")
}

/// Copy the complete fixture, applying `edit` to one of its files.
fn complete_with(file: &str, edit: impl Fn(&str) -> String) -> std::path::PathBuf {
    let src = complete();
    let d = butterfly_testsupport::scratch_dir("trace-complete");
    for f in ["butterfly.toml", "requirements.yaml", "cases.yaml", "procedures.yaml"] {
        let body = std::fs::read_to_string(src.join(f)).unwrap();
        std::fs::write(d.join(f), if f == file { edit(&body) } else { body }).unwrap();
    }
    d
}

#[test]
fn fixture_2_the_complete_set_has_no_findings_and_passes_development() {
    let r = run(&complete(), Profile::Development);
    assert!(r.findings.is_empty(), "{}", check::render(&r));
    assert_eq!(r.exit, 0, "{}", check::render(&r));
    let kinds = |k: Kind| r.records.iter().filter(|x| x.kind == Some(k)).count();
    assert_eq!((kinds(Kind::System), kinds(Kind::HighLevel), kinds(Kind::LowLevel), kinds(Kind::TestCase), kinds(Kind::TestProcedure)), (1, 2, 4, 12, 6));
    // the evidence-based obligations are listed as not checked
    assert!(r.counts.not_checked > 0);
    for o in r.obligations.iter().filter(|o| o.obligation.needs_evidence()) {
        assert!(matches!(o.outcome, butterfly_trace::model::Outcome::NotChecked | butterfly_trace::model::Outcome::NotApplicable), "{:?}", o);
    }
    assert!(check::render(&r).contains("not checked (no evidence given; no results given)"), "{}", check::render(&r));
}

#[test]
fn fixture_2_mutation_removing_one_rationale_gives_exactly_one_new_finding() {
    let d = complete_with("requirements.yaml", |s| {
        let start = s.find("    rationale: >-\n      No higher-level").expect("LLR-LIM-003's rationale");
        let end = s[start..].find("    traceability:").unwrap() + start;
        format!("{}{}", &s[..start], &s[end..])
    });
    let r = run(&d, Profile::Development);
    assert_eq!(codes(&r), pairs(&[("TR-I-05", "LLR-LIM-003")]), "{}", check::render(&r));
    assert_eq!(r.exit, 3);
}

#[test]
fn both_example_shapes_import() {
    // §5.5, as written in the design
    let shape = "requirements:
  - id: HLR-PART-002
    type: high-level
    status: approved
    text: When a partition's window starts, the kernel shall ...
    parents: [SYS-PART-001]
    verification_method: [test]

test_cases:
  - id: TC-PART-014
    status: approved
    verifies: [LLR-PART-007]
    category: robustness
    robustness: invalid-input
    purpose: ...
    inputs: ...
    conditions: none
    expected: ...
    pass_criteria: ...

test_procedures:
  - id: TP-PART-003
    status: approved
    implements: [TC-PART-014, TC-PART-015]
    environment: qemu-aarch64 (approved configuration 3)
    steps: ...
    evaluation: libtest verdict per test; non-zero exit fails the procedure
    executes:
      - test: { adapter: monarch, id: part_tests::overlapping_windows_are_rejected }
        cases: [TC-PART-014]
      - test: { adapter: monarch, id: part_tests::window_gap_is_refused }
        cases: [TC-PART-015]
";
    let d = project(&toml("B"), &[("shape.yaml", shape)]);
    let r = run(&d, Profile::Development);
    let kinds: Vec<(&str, Option<Kind>)> = r.records.iter().map(|x| (x.id.as_str(), x.kind)).collect();
    assert_eq!(kinds, vec![("HLR-PART-002", Some(Kind::HighLevel)), ("TC-PART-014", Some(Kind::TestCase)), ("TP-PART-003", Some(Kind::TestProcedure))]);
    // Every record and field is read; the only findings are the IDs this
    // excerpt names and does not define.
    assert!(r.findings.iter().all(|f| f.code == "TR-L-01"), "{}", check::render(&r));
    let tp = &r.records[2];
    assert_eq!(tp.executes.len(), 2);
    assert_eq!(tp.executes[0].adapter.as_deref(), Some("monarch"));
    assert_eq!(tp.executes[0].test.as_deref(), Some("part_tests::overlapping_windows_are_rejected"));

    // ...and the legacy shape is fixture 1.
}

#[test]
fn both_spellings_of_derived_mean_the_same_thing() {
    let rat = "    rationale: a design decision\n";
    let d = project(
        &toml("C"),
        &[(
            "r.yaml",
            &format!(
                "requirements:
  - id: LLR-A
    type: derived
    status: approved
    verification_method: [test]
    text: The function shall a.
{rat}  - id: LLR-B
    type: low-level
    derived: true
    status: approved
    verification_method: [test]
    text: The function shall b.
{rat}  - id: HLR-C
    type: derived
    status: approved
    verification_method: [test]
    text: The software shall c.
{rat}"
            ),
        )],
    );
    let r = run(&d, Profile::Development);
    let got: Vec<(&str, Option<Kind>, bool)> = r.records.iter().map(|x| (x.id.as_str(), x.kind, x.derived)).collect();
    assert_eq!(got, vec![("LLR-A", Some(Kind::LowLevel), true), ("LLR-B", Some(Kind::LowLevel), true), ("HLR-C", Some(Kind::HighLevel), true)]);
    assert!(r.findings.is_empty(), "{}", check::render(&r));
}

/// A derived requirement without its reason is TR-I-05, citing the clause
/// of its own level: DO-178C 5.1.2.h for a high-level requirement, 5.2.2.b
/// for a low-level one.
#[test]
fn a_derived_requirement_without_its_reason_cites_the_clause_of_its_level() {
    let d = project(
        &toml("C"),
        &[(
            "r.yaml",
            "requirements:
  - id: HLR-D
    type: high-level
    derived: true
    status: approved
    verification_method: [test]
    text: The software shall d.
  - id: LLR-D
    type: low-level
    derived: true
    status: approved
    verification_method: [test]
    text: The function shall d.
",
        )],
    );
    let r = run(&d, Profile::Development);
    let got: Vec<(&str, &str)> = r.findings.iter().filter(|f| f.code == "TR-I-05").map(|f| (f.id.as_deref().unwrap(), f.message.as_str())).collect();
    assert_eq!(
        got,
        [
            ("HLR-D", "HLR-D: a derived requirement needs a `rationale`, the reason it exists (DO-178C 5.1.2.h)"),
            ("LLR-D", "LLR-D: a derived requirement needs a `rationale`, the reason it exists (DO-178C 5.2.2.b)"),
        ]
    );
}

/// One file `r.yaml` holding `body`; the error findings of a development check.
fn rejected(body: &str) -> Vec<(String, String)> {
    let d = project(&toml("C"), &[("r.yaml", body)]);
    let r = run(&d, Profile::Development);
    assert_eq!(r.exit, 3, "{}", check::render(&r));
    errors(&r)
}

#[test]
fn parents_and_legacy_parent_together_are_refused_even_when_they_agree() {
    let body = format!(
        "{}{}",
        reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved")]),
        "  - id: LLR-1\n    type: low-level\n    status: approved\n    parents: [HLR-1]\n    traceability:\n      parent: HLR-1\n    verification_method: [test]\n    text: The function shall x.\n"
    );
    assert!(rejected(&body).contains(&("TR-L-05".into(), "LLR-1".into())));
}

#[test]
fn an_active_case_that_verifies_nothing_is_refused() {
    let body = format!("{}{}", reqs(&[sys("SYS-1")]), cases(&[tc("TC-1", "", "normal", "approved")]));
    assert!(rejected(&body).contains(&("TR-L-06".into(), "TC-1".into())));
}

#[test]
fn a_case_missing_inputs_conditions_or_pass_criteria_is_refused() {
    for field in ["inputs", "conditions", "pass_criteria"] {
        let case = tc("TC-1", "HLR-1", "normal", "approved");
        let without: String = case.lines().filter(|l| !l.trim_start().starts_with(&format!("{field}:"))).map(|l| format!("{l}\n")).collect();
        let body = format!("{}{}", reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved")]), cases(&[without]));
        let e = rejected(&body);
        assert!(e.contains(&("TR-I-03".into(), "TC-1".into())), "{field}: {e:?}");
    }
    // `conditions: none` is the explicit way to say there are none
    let body = format!("{}{}", reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved")]), cases(&[tc("TC-1", "HLR-1", "normal", "approved")]));
    let d = project(&toml("C"), &[("r.yaml", &body)]);
    assert!(!errors(&run(&d, Profile::Development)).iter().any(|(c, _)| c == "TR-I-03"));
    // and an empty string counts as missing
    let body = body.replace("conditions: none", "conditions: ''");
    assert!(rejected(&body).contains(&("TR-I-03".into(), "TC-1".into())));
}

#[test]
fn an_explicit_procedure_missing_evaluation_or_environment_is_refused() {
    for field in ["evaluation", "environment"] {
        let p = tp("TP-1", &["TC-1"]);
        let without: String = p.lines().filter(|l| !l.trim_start().starts_with(&format!("{field}:"))).map(|l| format!("{l}\n")).collect();
        let body = format!("{}{}{}", reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved")]), cases(&[tc("TC-1", "HLR-1", "normal", "approved")]), procs(&[without]));
        assert!(rejected(&body).contains(&("TR-I-03".into(), "TP-1".into())), "{field}");
    }
}

#[test]
fn an_unknown_container_key_is_refused_and_named() {
    let d = project(&toml("C"), &[("r.yaml", &format!("{}test_case:\n{}", reqs(&[sys("SYS-1")]), tc("TC-1", "SYS-1", "normal", "approved")))]);
    let r = run(&d, Profile::Development);
    let f = r.findings.iter().find(|f| f.code == "TR-I-10").expect("TR-I-10");
    assert!(f.message.contains("`test_case`"), "{}", f.message);
    assert_eq!(r.exit, 3);
    assert!(!r.records.iter().any(|x| x.id == "TC-1"), "nothing is read from an unknown container");
}

#[test]
fn an_unknown_or_contradicting_type_is_refused() {
    let unknown = "requirements:\n  - id: HLR-1\n    type: high_level\n    status: approved\n    text: t\n";
    assert_eq!(rejected(unknown), pairs(&[("TR-I-11", "HLR-1")]));
    let contradicting = format!("{}test_cases:\n  - id: TC-1\n    type: high-level\n    status: approved\n", reqs(&[sys("SYS-1")]));
    assert!(rejected(&contradicting).contains(&("TR-I-11".into(), "TC-1".into())));
    let in_requirements = "requirements:\n  - id: TC-9\n    type: test-case\n    status: approved\n";
    assert!(rejected(in_requirements).contains(&("TR-I-11".into(), "TC-9".into())));
}

#[test]
fn ids_are_unique_across_files_and_kinds() {
    let d = project(&toml("C"), &[("a.yaml", &reqs(&[sys("SYS-1")])), ("b.yaml", &cases(&[tc("SYS-1", "SYS-1", "normal", "approved")]))]);
    let r = run(&d, Profile::Development);
    let f = r.findings.iter().find(|f| f.code == "TR-I-01").expect("TR-I-01");
    assert!(f.message.contains("a.yaml"), "names the first definition: {}", f.message);
    assert_eq!(r.records.len(), 1);
}

#[test]
fn the_id_prefix_must_agree_with_the_kind() {
    assert!(rejected(&reqs(&[sys("REQ-1")])).contains(&("TR-I-02".into(), "REQ-1".into())));
    // configurable
    let d = project("[trace]\nlevel = \"C\"\n[trace.files]\nr = [\"*.yaml\"]\n[trace.ids]\nsystem = \"REQ-\"\n", &[("r.yaml", &reqs(&[sys("REQ-1")]))]);
    assert!(!codes(&run(&d, Profile::Development)).iter().any(|(c, _)| c == "TR-I-02"));
}

#[test]
fn an_unknown_status_is_refused_and_discharges_nothing() {
    let body = reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "baselined")]);
    let d = project(&toml("C"), &[("r.yaml", &body)]);
    let r = run(&d, Profile::Development);
    assert!(errors(&r).contains(&("TR-I-04".into(), "HLR-1".into())));
    assert_eq!(r.records[1].class, Class::Unknown);
    assert_eq!(row(&r, "O-SYS-DOWN", "SYS-1").outcome, butterfly_trace::model::Outcome::Gap);
    // the project can name it
    let d = project(&format!("{}[trace.status]\nactive = [\"baselined\", \"approved\"]\n", toml("C")), &[("r.yaml", &body)]);
    assert!(!codes(&run(&d, Profile::Development)).iter().any(|(c, _)| c == "TR-I-04"));
}

#[test]
fn links_must_name_a_defined_record_of_an_allowed_kind_that_is_not_retired() {
    let body = format!(
        "{}{}",
        reqs(&[
            sys("SYS-1"),
            sys("SYS-OLD").replace("status: approved", "status: obsolete"),
            hlr("HLR-1", "SYS-1", "approved"),
            hlr("HLR-2", "SYS-OLD", "approved"),
            llr("LLR-1", "SYS-1", "approved"),
            llr("LLR-2", "HLR-9", "approved"),
        ]),
        cases(&[tc("TC-1", "SYS-1", "normal", "approved")])
    );
    let e = rejected(&body);
    for want in [("TR-L-04", "HLR-2"), ("TR-L-02", "LLR-1"), ("TR-L-01", "LLR-2"), ("TR-L-02", "TC-1")] {
        assert!(e.contains(&(want.0.into(), want.1.into())), "{want:?} in {e:?}");
    }
}

#[test]
fn a_cycle_through_parents_is_found_once() {
    let body = reqs(&[hlr("HLR-1", "HLR-2", "approved"), hlr("HLR-2", "HLR-1", "approved")]);
    let d = project(&toml("C"), &[("r.yaml", &body)]);
    let r = run(&d, Profile::Development);
    let cycles: Vec<_> = r.findings.iter().filter(|f| f.code == "TR-L-03").collect();
    assert_eq!(cycles.len(), 1, "{}", check::render(&r));
    assert!(cycles[0].message.contains("HLR-1 → HLR-2 → HLR-1"), "{}", cycles[0].message);
}

#[test]
fn an_execution_naming_a_case_its_procedure_does_not_implement_is_refused() {
    let p = tp("TP-1", &["TC-1"]).replace("cases: [TC-1]", "cases: [TC-1, TC-2]");
    let body = format!(
        "{}{}{}",
        reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved")]),
        cases(&[tc("TC-1", "HLR-1", "normal", "approved"), tc("TC-2", "HLR-1", "robustness", "approved")]),
        procs(&[p])
    );
    assert!(rejected(&body).contains(&("TR-L-07".into(), "TP-1".into())));
}

#[test]
fn a_tbd_parent_warns_in_development_and_fails_release() {
    let body = format!(
        "{}{}{}",
        reqs(&[sys("SYS-1"), hlr("HLR-1", "TBD-7", "approved")]),
        cases(&[tc("TC-1", "HLR-1", "normal", "approved"), tc("TC-2", "HLR-1", "robustness", "approved")]),
        procs(&[tp("TP-1", &["TC-1", "TC-2"])])
    );
    let d = project(&toml("D"), &[("r.yaml", &body)]);
    let dev = run(&d, Profile::Development);
    let f = dev.findings.iter().find(|f| f.code == "TR-I-08").expect("TR-I-08");
    assert_eq!(f.severity, Severity::Warning);
    assert!(!dev.findings.iter().any(|f| f.code == "TR-L-01"), "a TBD parent is not a dangling link");
    let o = row(&dev, "O-HLR-UP", "HLR-1");
    assert_eq!((o.outcome, o.reason.as_str(), o.fails), (butterfly_trace::model::Outcome::NotChecked, "parent to be decided: TBD-7", false));
    // SYS-1 has no HLR child now, which is a real gap; with it given one, a
    // warning is all a TBD parent costs in development
    let body2 = body.replace("requirements:\n", &format!("requirements:\n{}", hlr("HLR-2", "SYS-1", "approved")));
    let body2 = body2
        .replace("verifies: [HLR-1]\n    category: normal", "verifies: [HLR-1, HLR-2]\n    category: normal")
        .replace("verifies: [HLR-1]\n    category: robustness", "verifies: [HLR-1, HLR-2]\n    category: robustness");
    let d2 = project(&toml("D"), &[("r.yaml", &body2)]);
    let dev2 = run(&d2, Profile::Development);
    assert_eq!(dev2.exit, 0, "{}", check::render(&dev2));
    let rel = run(&d2, Profile::Release);
    assert_eq!(rel.findings.iter().find(|f| f.code == "TR-I-08").unwrap().severity, Severity::Error);
    assert!(row(&rel, "O-HLR-UP", "HLR-1").fails);
    assert_eq!(rel.exit, 3);
}

#[test]
fn a_legacy_parent_on_a_record_that_takes_none_is_refused() {
    let s = sys("SYS-1") + "    traceability:\n      parent: NOPE\n";
    assert!(rejected(&reqs(&[s])).contains(&("TR-L-02".into(), "SYS-1".into())));
    let c = tc("TC-1", "HLR-1", "normal", "approved") + "    traceability:\n      parent: HLR-1\n";
    let body = format!("{}{}", reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved")]), cases(&[c]));
    assert!(rejected(&body).contains(&("TR-L-02".into(), "TC-1".into())));
}

#[test]
fn one_file_matched_by_two_globs_is_read_once() {
    let d = project("[trace]\nlevel = \"C\"\n[trace.files]\nall = [\"reqs/*.yaml\"]\none = [\"reqs/r.yaml\"]\n", &[("reqs/r.yaml", &reqs(&[sys("SYS-1")]))]);
    let r = run(&d, Profile::Development);
    assert!(!codes(&r).iter().any(|(c, _)| c == "TR-I-01"), "{}", check::render(&r));
    assert_eq!(r.records.len(), 1);
}

#[test]
fn one_defect_is_one_finding() {
    let body = reqs(&[sys("SYS-1"), sys("SYS-OLD").replace("approved", "obsolete"), hlr("HLR-1", "SYS-OLD, SYS-OLD", "approved")]);
    let e = rejected(&body);
    assert_eq!(e.iter().filter(|(c, _)| c == "TR-L-04").count(), 1, "{e:?}");
    // a case that is undefined is TR-L-01, not also TR-L-07
    let p = tp("TP-1", &["TC-1"]).replace("cases: [TC-1]", "cases: [TC-1, TC-404]");
    let body = format!("{}{}{}", reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved")]), cases(&[tc("TC-1", "HLR-1", "normal", "approved")]), procs(&[p]));
    let e = rejected(&body);
    assert!(e.contains(&("TR-L-01".into(), "TP-1".into())));
    assert!(!e.contains(&("TR-L-07".into(), "TP-1".into())), "{e:?}");
}

#[test]
fn a_claim_or_method_written_as_a_mapping_is_reported_not_dropped() {
    let claim = llr("LLR-1", "HLR-1", "approved") + "    traceability:\n      code: { file: a.c }\n";
    let body = reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved"), claim]);
    assert!(rejected(&body).contains(&("TR-I-12".into(), "LLR-1".into())));
    let method = hlr("HLR-1", "SYS-1", "approved").replace("verification_method: [test]", "verification_method: { test: yes }");
    let e = rejected(&reqs(&[sys("SYS-1"), method]));
    assert!(e.contains(&("TR-I-12".into(), "HLR-1".into())), "{e:?}");
}

#[test]
fn more_than_one_shall_sentence_is_a_warning_only() {
    let one = sys("SYS-1").replace("The system shall do SYS-1.", "The system shall start. The system shall stop.");
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[one]))]);
    let r = run(&d, Profile::Development);
    let f = r.findings.iter().find(|f| f.code == "TR-I-07").expect("TR-I-07");
    assert_eq!(f.severity, Severity::Warning);
    assert_eq!(r.errors, 0);
}

#[test]
fn fields_beyond_the_kinds_own_are_kept_as_detail_and_never_an_error() {
    let rec = sys("SYS-1") + "    safety:\n      related: true\n    verification_criteria: by inspection\n    owner: flight-controls\n";
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[rec]))]);
    assert!(run(&d, Profile::Development).findings.is_empty());
}

#[test]
fn a_retired_record_needs_only_id_type_and_status() {
    let d = project(&toml("C"), &[("r.yaml", "requirements:\n  - id: HLR-9\n    type: high-level\n    status: deleted\n")]);
    let r = run(&d, Profile::Development);
    assert!(r.findings.is_empty(), "{}", check::render(&r));
    assert!(r.obligations.iter().all(|o| o.item != "HLR-9"), "a tombstone carries no obligation");
}

#[test]
fn malformed_files_and_entries_are_findings_not_silence() {
    let cases_: &[(&str, &str)] = &[
        ("not a mapping", "- id: SYS-1\n"),
        ("container not a list", "requirements: SYS-1\n"),
        ("entry not a mapping", "requirements:\n  - SYS-1\n"),
        ("not YAML", "requirements: [\n"),
        ("a key twice", "requirements:\n  - id: SYS-1\n    type: system\n    type: system\n    status: approved\n    text: t\n"),
        ("empty file", ""),
        ("an alias", "requirements:\n  - &a\n    id: SYS-1\n  - *a\n"),
        ("an anchor with no alias", "requirements:\n  - &a\n    id: SYS-1\n    type: system\n    status: approved\n    text: t\n"),
    ];
    for (what, body) in cases_ {
        let d = project(&toml("C"), &[("r.yaml", body)]);
        let r = run(&d, Profile::Development);
        assert!(r.findings.iter().any(|f| f.code == "TR-I-12" && f.severity == Severity::Error), "{what}: {}", check::render(&r));
        assert_eq!(r.exit, 3, "{what}");
    }
    let no_id = "requirements:\n  - type: system\n    status: approved\n    text: t\n";
    assert_eq!(rejected(no_id), pairs(&[("TR-I-03", "")]));
}

#[test]
fn a_value_a_field_does_not_allow_is_refused() {
    let bad_method = reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved").replace("[test]", "[inspection]")]);
    assert!(rejected(&bad_method).contains(&("TR-I-13".into(), "HLR-1".into())));
    let bad_category = format!("{}{}", reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved")]), cases(&[tc("TC-1", "HLR-1", "smoke", "approved")]));
    assert!(rejected(&bad_category).contains(&("TR-I-13".into(), "TC-1".into())));
}

#[test]
fn a_non_test_method_needs_verified_by() {
    let body = reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved").replace("[test]", "[analysis]")]);
    assert!(rejected(&body).contains(&("TR-I-03".into(), "HLR-1".into())));
}

#[test]
fn the_configured_container_keys_are_the_ones_read() {
    let d = project("[trace]\nlevel = \"C\"\n[trace.files]\nr = [\"*.yaml\"]\n[trace.containers]\nrequirements = \"reqs\"\n", &[("r.yaml", &format!("reqs:\n{}", sys("SYS-1")))]);
    let r = run(&d, Profile::Development);
    assert_eq!(r.records.len(), 1);
    assert!(r.findings.is_empty());
    let d = project(&toml("C"), &[("r.yaml", &format!("reqs:\n{}", sys("SYS-1")))]);
    assert!(codes(&run(&d, Profile::Development)).contains(&("TR-I-10".into(), "".into())));
}

#[test]
fn a_finding_names_the_file_and_line() {
    let d = project(&toml("C"), &[("sub/r.yaml", &reqs(&[sys("SYS-1"), llr("LLR-1", "HLR-404", "approved")]))]);
    let d2 = d.clone();
    std::fs::write(d.join("butterfly.toml"), "[trace]\nlevel = \"C\"\n[trace.files]\nr = [\"sub/*.yaml\"]\n").unwrap();
    let r = run(&d2, Profile::Development);
    let f = r.findings.iter().find(|f| f.code == "TR-L-01").unwrap();
    assert_eq!(f.file.as_deref(), Some("sub/r.yaml"));
    let text = std::fs::read_to_string(Path::new(&d).join("sub/r.yaml")).unwrap();
    assert_eq!(text.lines().nth(f.line.unwrap() - 1).map(str::trim), Some("parents: [HLR-404]"));
}

#[cfg(unix)]
#[test]
fn an_unreadable_directory_under_a_required_glob_is_an_error_even_beside_a_match() {
    use std::os::unix::fs::PermissionsExt;
    let d = project(
        "[trace]\nlevel = \"C\"\n[trace.files]\nrequirements = [\"req/**/*.yaml\"]\n",
        &[("req/a.yaml", &reqs(&[sys("SYS-1")])), ("req/locked/b.yaml", &reqs(&[sys("SYS-2")]))],
    );
    let locked = d.join("req/locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read_dir(&locked).is_ok() {
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        butterfly_testsupport::not_applicable("a directory with mode 000 is still readable here (running as root?)");
        return;
    }
    let r = run(&d, Profile::Development);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    let f = r.findings.iter().find(|f| f.code == "TR-I-09").unwrap_or_else(|| panic!("{}", check::render(&r)));
    assert!(f.message.contains("cannot read directory") && f.message.contains("locked"), "{}", f.message);
    assert_eq!(f.severity, Severity::Error);
    assert_eq!(r.exit, 3);
    // and what it did find is not read as if it were all of it
    assert!(r.records.is_empty(), "{:?}", r.records.iter().map(|x| &x.id).collect::<Vec<_>>());
}

/// Run `body` with `dir` made unreadable (mode 000), restoring it after.
/// `None` when this machine can read it anyway (running as root): the
/// premise of the test cannot be set up, which is a skip, never a pass.
#[cfg(unix)]
fn with_locked<T>(dir: &Path, body: impl FnOnce() -> T) -> Option<T> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read_dir(dir).is_ok() {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        butterfly_testsupport::not_applicable("a directory with mode 000 is still readable here (running as root?)");
        return None;
    }
    let out = body();
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    Some(out)
}

/// The glob's own finding, and that the glob contributed no file at all.
fn walk_error<'a>(r: &'a butterfly_trace::check::Report, glob: &str) -> &'a butterfly_trace::finding::Finding {
    let m = r.files.iter().find(|m| m.glob == glob).expect("the glob is reported");
    assert!(m.files.is_empty(), "no partial file list for {glob}: {:?}", m.files);
    assert_eq!(r.exit, 3, "{}", check::render(r));
    r.findings.iter().find(|f| f.code == "TR-I-09" && f.severity == Severity::Error).unwrap_or_else(|| panic!("{}", check::render(r)))
}

#[cfg(unix)]
#[test]
fn a_literal_name_after_a_wildcard_in_an_unreadable_directory_is_an_error_beside_a_match() {
    // the review of 17278ba: req/*/requirements.yaml, one readable, one not
    let d = project(
        "[trace]\nlevel = \"C\"\n[trace.files]\nrequirements = [\"req/*/requirements.yaml\"]\n",
        &[("req/a/requirements.yaml", &reqs(&[sys("SYS-1")])), ("req/locked/requirements.yaml", &reqs(&[sys("SYS-2")]))],
    );
    let Some(r) = with_locked(&d.join("req/locked"), || run(&d, Profile::Development)) else { return };
    let f = walk_error(&r, "req/*/requirements.yaml");
    // the inaccessible path is the directory: it cannot be opened to look inside
    assert!(f.message.contains("cannot read directory") && f.message.contains("req/locked"), "{}", f.message);
    assert!(r.records.is_empty(), "the readable sibling is not read as if it were all of it");
}

#[cfg(unix)]
#[test]
fn a_literal_directory_after_a_wildcard_in_an_unreadable_directory_is_an_error() {
    let d = project(
        "[trace]\nlevel = \"C\"\n[trace.files]\nrequirements = [\"req/*/sub/r.yaml\"]\n",
        &[("req/a/sub/r.yaml", &reqs(&[sys("SYS-1")])), ("req/locked/sub/r.yaml", &reqs(&[sys("SYS-2")]))],
    );
    let Some(r) = with_locked(&d.join("req/locked"), || run(&d, Profile::Development)) else { return };
    let m = &walk_error(&r, "req/*/sub/r.yaml").message;
    assert!(m.contains("cannot read directory") && m.contains("req/locked"), "{m}");
}

#[cfg(unix)]
#[test]
fn an_unreadable_path_is_an_error_even_for_an_optional_glob_with_no_wildcard() {
    let d = project(
        "[trace]\nlevel = \"C\"\n[trace.files]\nrequirements = [\"r.yaml\"]\nmore = { globs = [\"locked/m.yaml\"], required = false }\n",
        &[("r.yaml", &reqs(&[sys("SYS-1")])), ("locked/m.yaml", &reqs(&[sys("SYS-2")]))],
    );
    let Some(r) = with_locked(&d.join("locked"), || run(&d, Profile::Development)) else { return };
    assert!(walk_error(&r, "locked/m.yaml").message.contains("locked/m.yaml"));
}

#[test]
fn a_genuinely_missing_path_is_still_an_empty_match() {
    // optional globs that match nothing, by every route that means "absent"
    let d = project(
        "[trace]\nlevel = \"C\"\n[trace.files]\nrequirements = [\"r.yaml\"]\n\
         more = { globs = [\"nowhere/*.yaml\", \"*/nothing.yaml\", \"r.yaml/x.yaml\", \"missing.yaml\", \"*/x/y.yaml\"], required = false }\n",
        &[("r.yaml", &reqs(&[sys("SYS-1")])), ("sub/other.txt", "x")],
    );
    let r = run(&d, Profile::Development);
    assert!(r.findings.is_empty(), "{}", check::render(&r));
    assert_eq!(r.records.len(), 1);
}

#[cfg(unix)]
#[test]
fn a_link_a_glob_would_go_through_is_an_error_and_a_named_one_is_followed() {
    use std::os::unix::fs::symlink;
    // a linked directory under **
    let d = project(
        "[trace]\nlevel = \"C\"\n[trace.files]\nrequirements = [\"req/**/*.yaml\"]\n",
        &[("req/a.yaml", &reqs(&[sys("SYS-1")])), ("elsewhere/b.yaml", &reqs(&[sys("SYS-2")]))],
    );
    symlink(d.join("elsewhere"), d.join("req/linked")).unwrap();
    let r = run(&d, Profile::Development);
    let f = walk_error(&r, "req/**/*.yaml");
    assert!(f.message.contains("req/linked") && f.message.contains("symbolic link to a directory"), "{}", f.message);
    // a linked file a wildcard matches
    let d = project(
        "[trace]\nlevel = \"C\"\n[trace.files]\nrequirements = [\"req/*.yaml\"]\n",
        &[("req/a.yaml", &reqs(&[sys("SYS-1")])), ("elsewhere/b.yaml", &reqs(&[sys("SYS-2")]))],
    );
    symlink(d.join("elsewhere/b.yaml"), d.join("req/b.yaml")).unwrap();
    let r = run(&d, Profile::Development);
    assert!(walk_error(&r, "req/*.yaml").message.contains("req/b.yaml"));
    // the same file named whole by the operator is followed, as ingest does (#341)
    std::fs::write(d.join("butterfly.toml"), "[trace]\nlevel = \"C\"\n[trace.files]\nrequirements = [\"req/a.yaml\", \"req/b.yaml\"]\n").unwrap();
    let r = run(&d, Profile::Development);
    assert!(r.findings.is_empty(), "{}", check::render(&r));
    assert_eq!(r.records.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), vec!["SYS-1", "SYS-2"]);
}

#[cfg(unix)]
#[test]
fn a_hard_linked_file_a_glob_finds_is_refused_and_a_named_one_is_read() {
    let d =
        project("[trace]\nlevel = \"C\"\n[trace.files]\nrequirements = [\"req/*.yaml\"]\n", &[("req/a.yaml", &reqs(&[sys("SYS-1")])), ("outside.yaml", &reqs(&[sys("SYS-2")]))]);
    std::fs::hard_link(d.join("outside.yaml"), d.join("req/b.yaml")).unwrap();
    let r = run(&d, Profile::Development);
    let f = r.findings.iter().find(|f| f.code == "TR-I-12").unwrap_or_else(|| panic!("{}", check::render(&r)));
    assert!(f.message.contains("req/b.yaml") && f.message.contains("hard links"), "{}", f.message);
    assert_eq!(r.exit, 3);
    std::fs::write(d.join("butterfly.toml"), "[trace]\nlevel = \"C\"\n[trace.files]\nrequirements = [\"req/b.yaml\"]\n").unwrap();
    let r = run(&d, Profile::Development);
    assert!(r.findings.is_empty(), "{}", check::render(&r));
}

#[cfg(unix)]
#[test]
fn a_fifo_a_glob_finds_is_an_error_and_does_not_hang_the_check() {
    let d = project("[trace]\nlevel = \"C\"\n[trace.files]\nrequirements = [\"req/*.yaml\"]\n", &[("req/a.yaml", &reqs(&[sys("SYS-1")]))]);
    let made = std::process::Command::new("mkfifo").arg(d.join("req/pipe.yaml")).status();
    if !made.is_ok_and(|s| s.success()) {
        butterfly_testsupport::not_applicable("mkfifo is not available here");
        return;
    }
    let r = run(&d, Profile::Development);
    assert!(walk_error(&r, "req/*.yaml").message.contains("req/pipe.yaml") && walk_error(&r, "req/*.yaml").message.contains("not a regular file"));
}

/// The project of the replacement tests: `req/a/requirements.yaml` holds
/// SYS-1, the record the walk finds; `elsewhere/requirements.yaml` holds
/// SYS-9, the replacement's, which must never be read.
#[cfg(unix)]
fn swap_project() -> std::path::PathBuf {
    project(
        "[trace]\nlevel = \"C\"\n[trace.files]\nrequirements = [\"req/*/requirements.yaml\"]\n",
        &[("req/a/requirements.yaml", &reqs(&[sys("SYS-1")])), ("elsewhere/requirements.yaml", &reqs(&[sys("SYS-9")]))],
    )
}

/// Put something else at `name` (relative to `d`): a link to `elsewhere`'s
/// counterpart, or a real object holding SYS-9. What was there is moved
/// aside, not deleted, so a walk still holding it could still read it.
#[cfg(unix)]
fn replace(d: &Path, name: &str, with_link: bool) {
    let at = d.join(name);
    std::fs::rename(&at, d.join(format!("{name}.moved"))).unwrap();
    let is_dir = !name.ends_with(".yaml");
    match (with_link, is_dir) {
        (true, true) => std::os::unix::fs::symlink(d.join("elsewhere"), &at).unwrap(),
        (true, false) => std::os::unix::fs::symlink(d.join("elsewhere/requirements.yaml"), &at).unwrap(),
        (false, true) => {
            std::fs::create_dir(&at).unwrap();
            std::fs::write(at.join("requirements.yaml"), reqs(&[sys("SYS-9")])).unwrap();
        }
        (false, false) => {
            let tmp = at.with_extension("new");
            std::fs::write(&tmp, reqs(&[sys("SYS-9")])).unwrap();
            std::fs::rename(&tmp, &at).unwrap();
        }
    }
}

fn ids(r: &butterfly_trace::check::Report) -> Vec<&str> {
    r.records.iter().map(|x| x.id.as_str()).collect()
}

#[cfg(unix)]
#[test]
fn a_discovered_directory_replaced_after_the_walk_entered_it_is_read_from_the_one_it_entered() {
    use butterfly_trace::glob::Moment;
    use butterfly_trace::obligations::NoEvidence;
    // the review of 80d033e: a discovered parent replaced between its
    // enumeration and the read of the file in it
    for with_link in [true, false] {
        let d = swap_project();
        let cfg = load(&d);
        let mut swapped = false;
        let r = check::run_observed(&cfg, Profile::Development, &NoEvidence, &mut |m| {
            if let Moment::Holding(p) = m {
                if p.ends_with("req/a") && !swapped {
                    replace(&d, "req/a", with_link);
                    swapped = true;
                }
            }
        });
        assert!(swapped, "the walk held req/a");
        assert!(d.join("req/a/requirements.yaml").exists(), "the replacement is in place");
        // read through the descriptor it holds, from the directory it entered
        assert_eq!(ids(&r), vec!["SYS-1"], "with_link {with_link}: {}", check::render(&r));
        assert!(!r.findings.iter().any(|f| f.code.starts_with("TR-I")), "{}", check::render(&r));
        assert!(!serde_json::to_string(&r).unwrap().contains("SYS-9"), "the replacement's records never enter the report");
    }
}

#[cfg(unix)]
#[test]
fn a_discovered_name_replaced_between_its_look_and_its_open_fails_the_glob() {
    use butterfly_trace::glob::Moment;
    use butterfly_trace::obligations::NoEvidence;
    for target in ["req/a", "req/a/requirements.yaml"] {
        for with_link in [true, false] {
            let d = swap_project();
            let cfg = load(&d);
            let mut swapped = false;
            let r = check::run_observed(&cfg, Profile::Development, &NoEvidence, &mut |m| {
                if let Moment::WillOpen(p) = m {
                    if p.ends_with(target) && !swapped {
                        replace(&d, target, with_link);
                        swapped = true;
                    }
                }
            });
            let case = format!("{target}, with_link {with_link}");
            assert!(swapped, "{case}: the walk was about to open {target}");
            let f = walk_error(&r, "req/*/requirements.yaml");
            assert!(f.message.contains(target) && f.message.contains("changed while the glob was reading it"), "{case}: {}", f.message);
            // no partial list: neither the original nor the replacement is read
            assert!(ids(&r).is_empty(), "{case}: {:?}", ids(&r));
            assert!(!serde_json::to_string(&r).unwrap().contains("SYS-9"), "{case}: the replacement's records never enter the report");
        }
    }
}

/// Review of 23c9bba: a `type` given as something other than a value is not
/// a `type` left out; and a `traceability` that is not a mapping would lose
/// its parent, code and tests.
#[test]
fn a_type_or_traceability_of_the_wrong_shape_is_a_finding() {
    for ty in ["[test-case]", "{ kind: test-case }", "\"\""] {
        let t = tc("TC-1", "HLR-1", "normal", "approved").replace("    status:", &format!("    type: {ty}\n    status:"));
        let body = format!("{}{}", reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved")]), cases(&[t]));
        assert!(rejected(&body).contains(&("TR-I-13".into(), "TC-1".into())), "type: {ty}");
    }
    // left out, or written as what it is: no finding
    let t = tc("TC-1", "HLR-1", "normal", "approved").replace("    status:", "    type: test-case\n    status:");
    let body = format!("{}{}", reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved")]), cases(&[t]));
    assert!(errors(&run(&project(&toml("C"), &[("r.yaml", &body)]), Profile::Development)).is_empty());
    let listed = hlr("HLR-1", "SYS-1", "approved") + "    traceability: [SYS-1]\n";
    assert!(rejected(&reqs(&[sys("SYS-1"), listed])).contains(&("TR-I-12".into(), "HLR-1".into())));
}

/// Review of 23c9bba: a `doc` or `version` written on one line can still
/// decode to a line break (BF-TRACE-004 keeps it on one line), and a
/// document or version cannot hold one.
#[test]
fn verified_by_with_an_escaped_line_break_is_refused() {
    for v in ["{ doc: \"SVR-12\\nline two\", version: C }", "{ doc: SVR-12, version: \"C\\rD\" }"] {
        let a = hlr("HLR-1", "SYS-1", "approved").replace("[test]", "[analysis]") + &format!("    verified_by: {v}\n");
        assert!(rejected(&reqs(&[sys("SYS-1"), a])).contains(&("TR-I-13".into(), "HLR-1".into())), "{v}");
    }
    // the same escapes of ordinary characters stay on one line
    let a = hlr("HLR-1", "SYS-1", "approved").replace("[test]", "[analysis]") + "    verified_by: { doc: \"SVR-12\", version: \"rev \\u0043\" }\n";
    let r = run(&project(&toml("C"), &[("r.yaml", &reqs(&[sys("SYS-1"), a]))]), Profile::Development);
    assert!(errors(&r).is_empty(), "{:?}", errors(&r));
}

/// `[trace] derived_parents = "allow"` (DO-178C counts a requirement as
/// derived when it adds behaviour its parent does not state, not only when
/// it has none): a derived requirement may name a parent. Without the
/// setting it is TR-I-05 and an O-LLR-UP gap, as before; with it, it traces
/// up to that parent like any requirement, still shown as derived, its
/// rationale still required. A configuration that does not set the key
/// keeps its digest, so its sidecars stay current.
#[test]
fn a_derived_requirement_may_name_a_parent_where_the_project_allows_it() {
    let body = |rationale: &str| {
        format!(
            "requirements:
  - id: HLR-P
    type: high-level
    status: approved
    verification_method: [test]
    text: The software shall p.
  - id: LLR-P
    type: low-level
    derived: true
    status: approved
    verification_method: [test]
    text: The function shall p.
{rationale}    parents: [HLR-P]
"
        )
    };
    let reason = "    rationale: Adds a limit the parent does not state.\n";
    let up = |r: &check::Report| r.obligations.iter().find(|o| o.obligation.id() == "O-LLR-UP" && o.item == "LLR-P").map(|o| (o.outcome, o.reason.clone())).unwrap();
    let i05 = |r: &check::Report| r.findings.iter().filter(|f| f.code == "TR-I-05").map(|f| f.message.clone()).collect::<Vec<_>>();
    use butterfly_trace::model::Outcome;

    // refused by default, as before
    let d = project(&toml("C"), &[("r.yaml", &body(reason))]);
    let r = run(&d, Profile::Development);
    assert_eq!(i05(&r), ["LLR-P: a derived requirement has no parents; drop them, or drop `derived`, or set [trace] derived_parents = \"allow\""]);
    assert_eq!(up(&r), (Outcome::Gap, "derived, yet it declares parents".to_string()));
    let refused = load(&d).digest();
    let d2 = project(&toml("C").replace("\n\n[trace.files]", "\nderived_parents = \"refuse\"\n\n[trace.files]"), &[("r.yaml", &body(reason))]);
    assert_eq!(load(&d2).digest(), refused, "writing the default changes nothing");

    // allowed: traced up to its parent, still derived
    let allow = toml("C").replace("\n\n[trace.files]", "\nderived_parents = \"allow\"\n\n[trace.files]");
    let d = project(&allow, &[("r.yaml", &body(reason))]);
    let r = run(&d, Profile::Development);
    assert!(i05(&r).is_empty(), "{}", check::render(&r));
    assert_eq!(up(&r), (Outcome::Satisfied, "traces to HLR-P".to_string()));
    assert!(r.records.iter().any(|x| x.id == "LLR-P" && x.derived));
    assert_ne!(load(&d).digest(), refused, "the setting is part of the configuration");

    // allowed, but no rationale: TR-I-05 and a gap, as for any derived one
    let d = project(&allow, &[("r.yaml", &body(""))]);
    let r = run(&d, Profile::Development);
    assert_eq!(i05(&r), ["LLR-P: a derived requirement needs a `rationale`, the reason it exists (DO-178C 5.2.2.b)"]);
    assert_eq!(up(&r), (Outcome::Gap, "derived without a rationale".to_string()));

    // a value that is neither is refused, naming the key
    let bad = toml("C").replace("\n\n[trace.files]", "\nderived_parents = \"yes\"\n\n[trace.files]");
    let e = config::parse(&bad, &d.join("butterfly.toml")).unwrap_err();
    assert!(e.contains("[trace] derived_parents \"yes\" is not one of refuse, allow"), "{e}");
}

/// U6: a high-level requirement `specified` is in force where
/// `[trace.status.high-level]` says so, so its implemented low-level
/// requirements trace up to it; a low-level one `specified` stays planned.
/// An unknown status names the kind's statuses and its table.
#[test]
fn a_status_takes_the_class_its_kind_gives_it() {
    let cfg = format!("{}[trace.status]\nactive = [\"implemented\"]\nplanned = [\"specified\"]\n\n[trace.status.high-level]\nactive = [\"specified\"]\n", toml("C"));
    let body = "requirements:
  - id: HLR-S
    type: high-level
    status: specified
    verification_method: [test]
    text: The software shall s.
  - id: LLR-S
    type: low-level
    status: implemented
    verification_method: [test]
    text: The function shall s.
    parents: [HLR-S]
  - id: LLR-T
    type: low-level
    status: specified
    verification_method: [test]
    text: The function shall t.
    parents: [HLR-S]
  - id: LLR-U
    type: low-level
    status: reviewed
    verification_method: [test]
    text: The function shall u.
    parents: [HLR-S]
";
    let d = project(&cfg, &[("r.yaml", body)]);
    let r = run(&d, Profile::Development);
    let class = |id: &str| r.records.iter().find(|x| x.id == id).unwrap().class;
    assert_eq!((class("HLR-S"), class("LLR-S"), class("LLR-T")), (Class::Active, Class::Active, Class::Planned));
    let up = r.obligations.iter().find(|o| o.obligation.id() == "O-LLR-UP" && o.item == "LLR-S").unwrap();
    assert_eq!((up.outcome, up.reason.as_str()), (butterfly_trace::model::Outcome::Satisfied, "traces to HLR-S"));
    let i04: Vec<&str> = r.findings.iter().filter(|f| f.code == "TR-I-04").map(|f| f.message.as_str()).collect();
    assert_eq!(i04, ["LLR-U: unknown status \"reviewed\"; the statuses are deleted, implemented, in-work, obsolete, proposed, rejected, specified ([trace.status])"]);
    let d = project(&cfg.replace("[trace.status.high-level]", "[trace.status.low-level]"), &[("r.yaml", body)]);
    let r = run(&d, Profile::Development);
    let i04: Vec<&str> = r.findings.iter().filter(|f| f.code == "TR-I-04").map(|f| f.message.as_str()).collect();
    assert_eq!(
        i04,
        ["LLR-U: unknown status \"reviewed\"; the statuses are deleted, implemented, in-work, obsolete, proposed, rejected, specified ([trace.status], [trace.status.low-level])"]
    );
}

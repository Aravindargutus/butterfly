// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Contract 2, obligations, outcomes and profiles (design draft 3, §6): the
//! §6.5 acceptance list and the four §6.3.1 worked results.

mod common;
use butterfly_trace::check;
use butterfly_trace::model::{Obligation, Outcome, Profile, Setting};
use common::*;

fn complete() -> std::path::PathBuf {
    repo().join("crates/trace/tests/fixtures/trace-complete")
}

#[test]
fn a_yaml_only_development_check_over_a_complete_set_exits_0_and_lists_what_it_did_not_check() {
    let r = run(&complete(), Profile::Development);
    assert_eq!(r.exit, 0, "{}", check::render(&r));
    let text = check::render(&r);
    assert!(text.contains(&format!("{} not checked", r.counts.not_checked)), "{text}");
    assert!(text.contains("0 gaps"), "{text}");
    assert!(r.counts.not_checked > 0);
}

#[test]
fn the_same_set_under_release_with_no_evidence_exits_3() {
    let r = run(&complete(), Profile::Release);
    assert_eq!(r.exit, 3);
    // because what needs evidence is not checked, and release fails that
    let o = row(&r, "O-LLR-CODE", "LLR-LIM-001");
    assert_eq!((o.outcome, o.fails), (Outcome::NotChecked, true));
    assert_eq!(row(&r, "O-TC-RUN", "TC-LIM-ALT-N").outcome, Outcome::NotChecked);
}

#[test]
fn an_active_hlr_whose_only_llr_is_proposed_has_the_gap_only_draft_children() {
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved"), llr("LLR-1", "HLR-1", "proposed")]))]);
    let r = run(&d, Profile::Development);
    let o = row(&r, "O-HLR-DOWN", "HLR-1");
    assert_eq!(o.outcome, Outcome::Gap);
    assert_eq!(o.reason, "only draft children: LLR-1 (proposed)");
    assert!(o.fails);
    // a draft is shown but owed nothing
    assert!(r.obligations.iter().all(|o| o.item != "LLR-1"));
    assert!(r.records.iter().any(|x| x.id == "LLR-1"));
}

#[test]
fn a_requirements_glob_renamed_by_mistake_is_tr_i_09_under_both_profiles() {
    let d = project("[trace]\nlevel = \"C\"\n\n[trace.files]\nrequirements = [\"requirments.yaml\"]\n", &[("requirements.yaml", &reqs(&[sys("SYS-1")]))]);
    for p in [Profile::Development, Profile::Release] {
        let r = run(&d, p);
        let f = r.findings.iter().find(|f| f.code == "TR-I-09").unwrap_or_else(|| panic!("{p:?}"));
        assert!(f.message.contains("requirments.yaml"), "{}", f.message);
        assert_eq!(r.exit, 3, "{p:?}: an empty match cannot produce a clean, empty trace");
    }
    // an optional glob may match nothing
    let d = project("[trace]\nlevel = \"C\"\n[trace.files]\nr = [\"r.yaml\"]\nextra = { globs = [\"more/*.yaml\"], required = false }\n", &[("r.yaml", &reqs(&[sys("SYS-1")]))]);
    assert!(!codes(&run(&d, Profile::Development)).iter().any(|(c, _)| c == "TR-I-09"));
}

#[test]
fn an_analysis_requirement_is_a_gap_without_verified_by_and_declared_with_it() {
    let analysis = hlr("HLR-1", "SYS-1", "approved").replace("[test]", "[analysis]");
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[sys("SYS-1"), analysis.clone()]))]);
    let o = run(&d, Profile::Development);
    assert_eq!(row(&o, "O-REQ-OTHER", "HLR-1").outcome, Outcome::Gap);

    let with = analysis + "    verified_by: SVR-12 rev C\n";
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[sys("SYS-1"), with]))]);
    let r = run(&d, Profile::Release);
    let o = row(&r, "O-REQ-OTHER", "HLR-1");
    assert_eq!(o.outcome, Outcome::Declared);
    assert_eq!(o.reason, "analysis by SVR-12 rev C");
    assert!(!o.fails, "release accepts a declared O-REQ-OTHER by default");
    // and a project can withdraw that acceptance
    let strict = format!("{}[trace.profile.release]\naccept_declared = []\n", toml("C"));
    let d2 = project(&strict, &[("r.yaml", &std::fs::read_to_string(d.join("r.yaml")).unwrap())]);
    assert!(row(&run(&d2, Profile::Release), "O-REQ-OTHER", "HLR-1").fails);
}

/// A level C HLR with test cases of the given categories and statuses, each
/// implemented by an active procedure.
fn hlr_with_cases(cases_: &[(&str, &str, &str)]) -> std::path::PathBuf {
    hlr_with_cases_at("C", cases_)
}

fn hlr_with_cases_at(level: &str, cases_: &[(&str, &str, &str)]) -> std::path::PathBuf {
    let tcs: Vec<String> = cases_.iter().map(|(id, cat, st)| tc(id, "HLR-1", cat, st)).collect();
    let ids: Vec<&str> = cases_.iter().map(|c| c.0).collect();
    let body = format!("{}{}{}", reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved")]), cases(&tcs), procs(&[tp("TP-1", &ids)]));
    project(&toml(level), &[("r.yaml", &body)])
}

#[test]
fn a_robustness_case_cannot_stand_in_for_a_normal_one() {
    let r = run(&hlr_with_cases(&[("TC-R", "robustness", "approved")]), Profile::Release);
    assert_eq!(row(&r, "O-REQ-ROB", "HLR-1").outcome, Outcome::Satisfied);
    let n = row(&r, "O-REQ-NORMAL", "HLR-1");
    assert_eq!((n.outcome, n.fails), (Outcome::Gap, true));
    assert_eq!(n.reason, "no active normal-range test case");
    assert_eq!(r.exit, 3);

    // adding an active normal case clears it, and leaves O-REQ-ROB satisfied
    let r = run(&hlr_with_cases(&[("TC-R", "robustness", "approved"), ("TC-N", "normal", "approved")]), Profile::Release);
    assert_eq!(row(&r, "O-REQ-NORMAL", "HLR-1").outcome, Outcome::Satisfied);
    assert_eq!(row(&r, "O-REQ-ROB", "HLR-1").outcome, Outcome::Satisfied);

    // a draft normal case does not
    let r = run(&hlr_with_cases(&[("TC-R", "robustness", "approved"), ("TC-N", "normal", "proposed")]), Profile::Development);
    let n = row(&r, "O-REQ-NORMAL", "HLR-1");
    assert_eq!((n.outcome, n.reason.as_str()), (Outcome::Gap, "only draft cases: TC-N (proposed)"));
}

/// The project of the §6.3.1 worked results: complete, with HLRs and no
/// LLRs.
fn hlrs_no_llrs(extra_toml: &str, level: &str) -> std::path::PathBuf {
    let body = format!(
        "{}{}{}",
        reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved"), hlr("HLR-2", "SYS-1", "approved")]),
        cases(&[
            tc("TC-1N", "HLR-1", "normal", "approved"),
            tc("TC-1R", "HLR-1", "robustness", "approved"),
            tc("TC-2N", "HLR-2", "normal", "approved"),
            tc("TC-2R", "HLR-2", "robustness", "approved"),
        ]),
        procs(&[tp("TP-1", &["TC-1N", "TC-1R"]), tp("TP-2", &["TC-2N", "TC-2R"])])
    );
    project(&format!("{}{extra_toml}", toml(level)), &[("r.yaml", &body)])
}

// The worked results assume "bound evidence and results". T1 has neither,
// so `AllPassed` stands in for them; it decides only the evidence-based
// obligations, and every verdict below comes from the same engine and the
// same exit rule `trace check` uses.

#[test]
fn worked_result_1_level_d_release_defaults_exits_0() {
    let r = run_with(&hlrs_no_llrs("", "D"), Profile::Release, &AllPassed);
    for h in ["HLR-1", "HLR-2"] {
        let o = row(&r, "O-HLR-DOWN", h);
        assert_eq!((o.outcome, o.reason.as_str()), (Outcome::NotApplicable, "not required at level D"));
    }
    assert!(!codes(&r).iter().any(|(c, _)| c == "TR-S-02"), "{}", check::render(&r));
    assert_eq!(r.exit, 0, "{}", check::render(&r));
}

#[test]
fn worked_result_2_level_d_release_with_hlr_down_required_exits_3() {
    let r = run_with(&hlrs_no_llrs("[trace.profile.release]\nobligations = { \"O-HLR-DOWN\" = \"required\" }\n", "D"), Profile::Release, &AllPassed);
    for h in ["HLR-1", "HLR-2"] {
        let o = row(&r, "O-HLR-DOWN", h);
        assert_eq!((o.outcome, o.reason.as_str(), o.fails), (Outcome::Gap, "no active LLR", true));
    }
    let s02: Vec<&str> = r.findings.iter().filter(|f| f.code == "TR-S-02").map(|f| f.message.as_str()).collect();
    assert_eq!(s02, vec!["required kind low-level has no active records at level D"]);
    assert_eq!(r.exit, 3);
}

#[test]
fn worked_result_3_level_c_release_defaults_is_the_same_as_row_2_and_exits_3() {
    let r = run_with(&hlrs_no_llrs("", "C"), Profile::Release, &AllPassed);
    for h in ["HLR-1", "HLR-2"] {
        assert_eq!(row(&r, "O-HLR-DOWN", h).reason, "no active LLR");
    }
    assert_eq!(r.findings.iter().filter(|f| f.code == "TR-S-02").count(), 1);
    // "the LLR test obligations have nothing to apply to"
    assert!(!r.obligations.iter().any(|o| o.item.starts_with("LLR-")));
    assert_eq!(r.exit, 3);
}

#[test]
fn worked_result_4_level_d_development_defaults_exits_0() {
    let r = run_with(&hlrs_no_llrs("", "D"), Profile::Development, &AllPassed);
    assert_eq!(row(&r, "O-HLR-DOWN", "HLR-1").outcome, Outcome::NotApplicable);
    assert_eq!(r.exit, 0, "{}", check::render(&r));
    // and the same without the stand-in: development does not fail on not checked
    assert_eq!(run(&hlrs_no_llrs("", "D"), Profile::Development).exit, 0);
}

#[test]
fn development_lowers_only_robustness_and_undocumented_code_to_warn() {
    let r = run(&complete(), Profile::Development);
    assert_eq!(row(&r, "O-REQ-ROB", "LLR-LIM-001").setting, Setting::Warn);
    assert_eq!(row(&r, "O-CODE-REQ", "analysed functions").setting, Setting::Warn);
    assert_eq!(row(&r, "O-REQ-NORMAL", "LLR-LIM-001").setting, Setting::Required);
    let r = run(&complete(), Profile::Release);
    assert_eq!(row(&r, "O-REQ-ROB", "LLR-LIM-001").setting, Setting::Required);
    assert_eq!(row(&r, "O-CODE-REQ", "analysed functions").setting, Setting::Required);
}

#[test]
fn a_warned_gap_is_shown_and_does_not_fail() {
    // level D, so the HLR owes no LLR and the warned row is the only open one
    let r = run(&hlr_with_cases_at("D", &[("TC-N", "normal", "approved")]), Profile::Development);
    let o = row(&r, "O-REQ-ROB", "HLR-1");
    assert_eq!((o.outcome, o.setting, o.fails), (Outcome::Gap, Setting::Warn, false));
    assert_eq!(r.exit, 0, "{}", check::render(&r));
}

#[test]
fn the_projects_explicit_setting_wins_over_the_level_and_the_profile() {
    let off = "[trace.profile.release]\nobligations = { \"O-HLR-DOWN\" = \"off\" }\n";
    let r = run_with(&hlrs_no_llrs(off, "C"), Profile::Release, &AllPassed);
    let o = row(&r, "O-HLR-DOWN", "HLR-1");
    assert_eq!((o.outcome, o.reason.as_str()), (Outcome::NotApplicable, "turned off by the project"));
    // a profile's settings do not leak into the other profile
    let r = run(&hlrs_no_llrs(off, "C"), Profile::Development);
    assert_eq!(row(&r, "O-HLR-DOWN", "HLR-1").outcome, Outcome::Gap);
    // development's adjustment is itself overridable
    let req = "[trace.profile.development]\nobligations = { \"O-REQ-ROB\" = \"required\" }\n";
    let r = run(&hlrs_no_llrs(req, "C"), Profile::Development);
    assert_eq!(row(&r, "O-REQ-ROB", "HLR-1").setting, Setting::Required);
}

#[test]
fn draft_records_fail_release_and_planned_items_are_a_release_gap() {
    let body = reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved"), hlr("HLR-2", "SYS-1", "proposed"), hlr("HLR-3", "SYS-1", "planned")]);
    let d = project(&toml("D"), &[("r.yaml", &body)]);
    let dev = run(&d, Profile::Development);
    assert!(!codes(&dev).iter().any(|(c, _)| c == "TR-S-01"));
    assert_eq!(row(&dev, "O-HLR-UP", "HLR-3").outcome, Outcome::NotApplicable);
    let rel = run(&d, Profile::Release);
    assert!(errors(&rel).contains(&("TR-S-01".into(), "HLR-2".into())));
    let o = row(&rel, "O-HLR-UP", "HLR-3");
    assert_eq!((o.outcome, o.fails), (Outcome::Gap, true));
}

#[test]
fn procedure_case_lists_are_checked_in_both_directions() {
    // implements [A, B]; the only execution names A
    let p = tp("TP-1", &["TC-A"]).replace("implements: [TC-A]", "implements: [TC-A, TC-B]");
    let body = format!(
        "{}{}{}",
        reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved")]),
        cases(&[tc("TC-A", "HLR-1", "normal", "approved"), tc("TC-B", "HLR-1", "robustness", "approved")]),
        procs(&[p])
    );
    let d = project(&toml("C"), &[("r.yaml", &body)]);
    let r = run_with(&d, Profile::Release, &AllPassed);
    let c = row(&r, "O-TP-CASES", "TP-1");
    assert_eq!((c.outcome, c.reason.as_str()), (Outcome::Gap, "TC-B is implemented but no execution exercises it"));
    assert_eq!(row(&r, "O-TP-RUN", "TP-1").outcome, Outcome::Gap, "even with every listed entry passing");
    let b = row(&r, "O-TC-RUN", "TC-B");
    assert_eq!((b.outcome, b.reason.as_str()), (Outcome::Gap, "no declared execution"));
    assert_eq!(row(&r, "O-TC-RUN", "TC-A").outcome, Outcome::Satisfied);
}

#[test]
fn every_obligation_has_exactly_one_outcome_per_item() {
    let r = run(&complete(), Profile::Release);
    let mut seen = std::collections::BTreeSet::new();
    for o in &r.obligations {
        assert!(seen.insert((o.obligation, o.item.clone())), "{} on {} twice", o.obligation, o.item);
    }
}

#[test]
fn the_summary_counts_every_outcome() {
    let r = run(&complete(), Profile::Development);
    let c = &r.counts;
    assert_eq!(c.satisfied + c.declared + c.gap + c.not_checked + c.not_applicable, r.obligations.len());
}

#[test]
fn an_execution_beyond_what_a_procedure_implements_is_a_gap_on_o_tp_cases() {
    let p = tp("TP-1", &["TC-A", "TC-B"]).replace("implements: [TC-A, TC-B]", "implements: [TC-A]");
    let body = format!(
        "{}{}{}",
        reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved")]),
        cases(&[tc("TC-A", "HLR-1", "normal", "approved"), tc("TC-B", "HLR-1", "robustness", "approved")]),
        procs(&[p])
    );
    let r = run_with(&project(&toml("C"), &[("r.yaml", &body)]), Profile::Release, &AllPassed);
    let c = row(&r, "O-TP-CASES", "TP-1");
    assert_eq!((c.outcome, c.reason.as_str()), (Outcome::Gap, "executions exercise TC-B, which it does not implement"));
    assert_eq!(row(&r, "O-TP-RUN", "TP-1").outcome, Outcome::Gap);
    assert!(codes(&r).contains(&("TR-L-07".into(), "TP-1".into())));
}

#[test]
fn an_active_parent_whose_only_child_is_planned_waits_in_development_and_fails_release() {
    let body = reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved"), llr("LLR-1", "HLR-1", "planned")]);
    let d = project(&toml("C"), &[("r.yaml", &body)]);
    let o = run(&d, Profile::Development);
    let r = row(&o, "O-HLR-DOWN", "HLR-1");
    assert_eq!((r.outcome, r.fails), (Outcome::NotApplicable, false));
    assert!(r.reason.contains("LLR-1 (planned)"), "{}", r.reason);
    let rel = run(&d, Profile::Release);
    let r = row(&rel, "O-HLR-DOWN", "HLR-1");
    assert_eq!((r.outcome, r.fails), (Outcome::Gap, true));
    // a draft-only child is still a gap in development
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved"), llr("LLR-1", "HLR-1", "in-work")]))]);
    assert_eq!(row(&run(&d, Profile::Development), "O-HLR-DOWN", "HLR-1").outcome, Outcome::Gap);
}

#[test]
fn the_complete_fixtures_planned_llr_leaves_its_active_hlr_not_applicable_in_development() {
    let r = run(&complete(), Profile::Development);
    assert_eq!(row(&r, "O-HLR-DOWN", "HLR-LIM-002").outcome, Outcome::NotApplicable);
    assert_eq!(row(&r, "O-HLR-DOWN", "HLR-LIM-001").outcome, Outcome::Satisfied);
    let r = run(&complete(), Profile::Release);
    assert!(row(&r, "O-HLR-DOWN", "HLR-LIM-002").fails);
}

/// Copy the complete fixture, applying `edit` to one of its files and
/// `toml` to its configuration.
fn complete_edited(file: &str, edit: impl Fn(&str) -> String, toml: impl Fn(&str) -> String) -> std::path::PathBuf {
    let d = butterfly_testsupport::scratch_dir("trace-complete");
    for f in ["butterfly.toml", "requirements.yaml", "cases.yaml", "procedures.yaml"] {
        let body = std::fs::read_to_string(complete().join(f)).unwrap();
        let body = if f == file { edit(&body) } else { body };
        let body = if f == "butterfly.toml" { toml(&body) } else { body };
        std::fs::write(d.join(f), body).unwrap();
    }
    d
}

/// An analysis HLR at level D whose `verified_by` is written as `yaml`
/// (the text after `verified_by:`, which may run onto further lines),
/// checked under release with every evidence obligation passing. The rest
/// of the set is complete for level D, so `verified_by` is the only thing
/// that can fail it.
fn analysed(yaml: &str) -> butterfly_trace::check::Report {
    let h = hlr("HLR-1", "SYS-1", "approved").replace("[test]", "[analysis]") + &format!("    verified_by: {yaml}\n");
    let body = format!(
        "{}{}{}",
        reqs(&[sys("SYS-1"), h, hlr("HLR-2", "SYS-1", "approved")]),
        cases(&[tc("TC-2N", "HLR-2", "normal", "approved"), tc("TC-2R", "HLR-2", "robustness", "approved")]),
        procs(&[tp("TP-2", &["TC-2N", "TC-2R"])])
    );
    run_with(&project(&toml("D"), &[("r.yaml", &body)]), Profile::Release, &AllPassed)
}

#[test]
fn a_verified_by_naming_no_document_or_no_version_earns_no_credit() {
    for (vb, says) in [
        // the review's two probes: a document with no version, and a block
        ("SVR-12", "does not name a document and its version"),
        ("|\n      SVR-12\n      rev C", "does not name a document and its version"),
        // a block that folds to exactly a valid line is still not one line
        (">-\n      SVR-12\n      rev C", "does not name a document and its version"),
        // nor is a plain or quoted value continued onto the next line
        ("SVR-12\n      rev C", "does not name a document and its version"),
        ("'SVR-12\n      rev C'", "does not name a document and its version"),
        // free text, and near misses of `DOC rev VERSION`
        ("analysis report for the limiter", "does not name a document and its version"),
        ("SVR-12 rev", "does not name a document and its version"),
        ("rev C", "does not name a document and its version"),
        ("SVR-12 rev C draft", "does not name a document and its version"),
        ("SVR-12 C", "does not name a document and its version"),
        // the mapping: each value present, non-blank, and on one line
        ("{ doc: null, version: null }", "names no `doc`"),
        ("{ doc: SVR-12 }", "names no `version`"),
        ("{ doc: '', version: C }", "names no `doc`"),
        ("{ doc: SVR-12, version: ' ' }", "names no `version`"),
        ("{ doc: [SVR-12], version: C }", "names no `doc`"),
        ("\n      doc: |\n        SVR-12\n        draft\n      version: C", "`doc` is spread over more than one line"),
        ("[SVR-12, C]", "is a list"),
        // the review of 80d033e: a continued `version` whose folded text
        // already stands on its first line, in `doc`
        ("{ doc: SVR-12 rev C, version: SVR-12\n      rev C }", "`version` is spread over more than one line"),
        ("{ doc: \"C D\", version: \"C\n      D\" }", "`version` is spread over more than one line"),
    ] {
        let r = analysed(vb);
        let o = row(&r, "O-REQ-OTHER", "HLR-1");
        assert_eq!((o.outcome, o.fails), (Outcome::Gap, true), "{vb}");
        assert_eq!(o.reason, "analysis named, with no verified_by naming a document and its version", "{vb}");
        // one defect, one finding: TR-I-13, not also "verified_by is required"
        assert_eq!(errors(&r), pairs(&[("TR-I-13", "HLR-1")]), "{vb}: {}", check::render(&r));
        let f = r.findings.iter().find(|f| f.code == "TR-I-13").unwrap();
        assert!(f.message.contains(says), "{vb}: {}", f.message);
        assert!(f.message.contains("`DOC rev VERSION`"), "says how to write it: {}", f.message);
        assert_eq!(r.exit, 3, "{vb}");
    }
}

#[test]
fn every_supported_spelling_of_verified_by_is_declared_and_accepted_by_release() {
    for (vb, shown) in [
        ("SVR-12 rev C", "SVR-12 rev C"),
        ("SVR-12 Rev C", "SVR-12 rev C"),
        ("SVR-12  REV  C  # the limiter analysis", "SVR-12 rev C"),
        ("'SVR-12 rev C'", "SVR-12 rev C"),
        ("\"SVR-12 rev C\"", "SVR-12 rev C"),
        ("{ doc: SVR-12, version: C }", "SVR-12 rev C"),
        ("{ doc: Limiter stability analysis, version: 3 }", "Limiter stability analysis rev 3"),
        ("\n      doc: SVR-12\n      version: '1.0'", "SVR-12 rev 1.0"),
        // the review of 80d033e: one line, whatever its escapes decode to
        ("\"SVR-12 rev \\u0043\"", "SVR-12 rev C"),
        ("{ doc: 'SVR''12', version: \"\\u0043\" }", "SVR'12 rev C"),
    ] {
        let r = analysed(vb);
        let o = row(&r, "O-REQ-OTHER", "HLR-1");
        assert_eq!((o.outcome, o.reason.clone(), o.fails), (Outcome::Declared, format!("analysis by {shown}"), false), "{vb}: {}", check::render(&r));
        assert!(r.findings.is_empty(), "{vb}: {}", check::render(&r));
        assert_eq!(r.exit, 0, "{vb}");
        let rec = r.records.iter().find(|x| x.id == "HLR-1").unwrap();
        let v = rec.verified_by.as_ref().unwrap();
        assert_eq!(format!("{v}"), shown);
    }
}

#[test]
fn a_planned_record_fails_release_even_where_the_level_turns_its_obligations_off() {
    // level D: every obligation LLR-LIM-004 would carry is off
    let d = complete_edited("cases.yaml", |s| s.to_string(), |t| t.replace("level = \"C\"", "level = \"D\""));
    let r = run_with(&d, Profile::Release, &AllPassed);
    assert!(r.obligations.iter().filter(|o| o.item == "LLR-LIM-004").all(|o| o.outcome == Outcome::NotApplicable));
    let f = r.findings.iter().find(|f| f.code == "TR-S-03").unwrap_or_else(|| panic!("{}", check::render(&r)));
    assert_eq!(f.id.as_deref(), Some("LLR-LIM-004"));
    assert_eq!(errors(&r), pairs(&[("TR-S-03", "LLR-LIM-004")]), "it is the only thing that fails: {}", check::render(&r));
    assert_eq!(r.exit, 3);
    // development still waits for it
    assert_eq!(run_with(&d, Profile::Development, &AllPassed).exit, 0);
}

#[test]
fn a_procedure_that_implements_a_case_but_does_not_execute_it_opens_the_case() {
    // TP-LIM-ENV also claims TC-LIM-SET-N, which TP-LIM-SET does execute
    let d =
        complete_edited("procedures.yaml", |s| s.replace("implements: [TC-LIM-ENV-N, TC-LIM-ENV-R]", "implements: [TC-LIM-ENV-N, TC-LIM-ENV-R, TC-LIM-SET-N]"), |t| t.to_string());
    let r = run_with(&d, Profile::Release, &AllPassed);
    let o = row(&r, "O-TC-RUN", "TC-LIM-SET-N");
    assert_eq!((o.outcome, o.reason.as_str(), o.fails), (Outcome::Gap, "no declared execution in TP-LIM-ENV, which implements it", true));
    assert_eq!(row(&r, "O-TP-CASES", "TP-LIM-ENV").outcome, Outcome::Gap);
    // the untouched case is still credited
    assert_eq!(row(&r, "O-TC-RUN", "TC-LIM-SET-R").outcome, Outcome::Satisfied);
    let r = run(&d, Profile::Development);
    assert_eq!(row(&r, "O-TC-RUN", "TC-LIM-SET-N").outcome, Outcome::Gap, "no results needed to see it");
}

/// Stands in for results in which every execution failed and was waived:
/// what `O-TC-RUN` and `O-TP-RUN` come to under a profile that accepts
/// waivers (§8.3), decided here by the same engine and exit rule.
struct Waived;

impl butterfly_trace::obligations::Evidence for Waived {
    fn outcome(&self, o: Obligation, _: &str) -> Option<(Outcome, String)> {
        Some(match o {
            Obligation::TcRun | Obligation::TpRun => (Outcome::Declared, "waived: W-1".into()),
            _ => (Outcome::Satisfied, "bound and passed (test stand-in)".into()),
        })
    }
    fn functions(&self) -> Option<Vec<String>> {
        Some(Vec::new())
    }
}

#[test]
fn a_declared_run_fails_release_unless_the_profile_accepts_waivers() {
    let fails = |extra: &str, profile: Profile| {
        let r = run_with(&hlrs_no_llrs(extra, "D"), profile, &Waived);
        let (case, procedure) = (row(&r, "O-TC-RUN", "TC-1N"), row(&r, "O-TP-RUN", "TP-1"));
        assert_eq!((case.outcome, case.reason.as_str(), procedure.outcome), (Outcome::Declared, "waived: W-1", Outcome::Declared));
        (case.fails, procedure.fails, r.exit)
    };
    assert_eq!(fails("", Profile::Release), (true, true, 3), "release accepts no waiver unless told to");
    assert_eq!(fails("[trace.profile.release]\naccept_waivers = true\n", Profile::Release), (false, false, 0));
    assert_eq!(
        fails("[trace.profile.release]\naccept_declared = [\"O-TC-RUN\", \"O-TP-RUN\"]\n", Profile::Release),
        (false, false, 0),
        "accept_declared names them as it names any obligation"
    );
    assert_eq!(fails("", Profile::Development), (false, false, 0), "development accepts every declared outcome");

    // accepting waivers accepts no other declared outcome
    let analysis = hlr("HLR-1", "SYS-1", "approved").replace("[test]", "[analysis]") + "    verified_by: SVR-12 rev C\n";
    let strict = format!("{}[trace.profile.release]\naccept_declared = []\naccept_waivers = true\n", toml("C"));
    let d = project(&strict, &[("r.yaml", &reqs(&[sys("SYS-1"), analysis]))]);
    assert!(row(&run(&d, Profile::Release), "O-REQ-OTHER", "HLR-1").fails);
}

/// Review of 23c9bba: a case waiting on a planned procedure is not run yet,
/// as it is not implemented yet: not applicable in development, a gap in
/// release, on O-TC-RUN as on O-TC-TP.
#[test]
fn a_case_whose_only_procedure_is_planned_waits_for_its_run_in_development() {
    let planned = tp("TP-1", &["TC-1"]).replace("status: approved", "status: planned");
    let body = format!("{}{}{}", reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved")]), cases(&[tc("TC-1", "HLR-1", "normal", "approved")]), procs(&[planned]));
    let d = project(&toml("D"), &[("r.yaml", &body)]);
    let dev = run(&d, Profile::Development);
    for o in ["O-TC-TP", "O-TC-RUN"] {
        let r = row(&dev, o, "TC-1");
        assert_eq!((r.outcome, r.fails), (Outcome::NotApplicable, false), "{o}: {}", r.reason);
        assert!(r.reason.contains("TP-1 (planned)"), "{o}: {}", r.reason);
    }
    let rel = run(&d, Profile::Release);
    assert_eq!(row(&rel, "O-TC-RUN", "TC-1").outcome, Outcome::Gap);
}

/// Review of 23c9bba: an execution of a case its procedure does not
/// implement (TR-L-07) runs nothing for that case.
#[test]
fn a_case_no_procedure_implements_is_not_run_by_one_that_executes_it() {
    let p = tp("TP-1", &["TC-A", "TC-B"]).replace("implements: [TC-A, TC-B]", "implements: [TC-A]");
    let body = format!(
        "{}{}{}",
        reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved")]),
        cases(&[tc("TC-A", "HLR-1", "normal", "approved"), tc("TC-B", "HLR-1", "robustness", "approved")]),
        procs(&[p])
    );
    let r = run_with(&project(&toml("C"), &[("r.yaml", &body)]), Profile::Release, &AllPassed);
    let o = row(&r, "O-TC-RUN", "TC-B");
    assert_eq!((o.outcome, o.reason.as_str()), (Outcome::Gap, "no active procedure implements it"));
    assert_eq!(row(&r, "O-TC-RUN", "TC-A").outcome, Outcome::Satisfied, "the case it does implement");
    // With TP-2 implementing TC-B but executing only TC-C, TP-1's execution
    // of TC-B (which it does not implement) is still no run of it: the gap
    // is TP-2's missing execution, not one TP-1 seemed to give.
    let p2 = tp("TP-2", &["TC-C"]).replace("implements: [TC-C]", "implements: [TC-B, TC-C]");
    let body = format!(
        "{}{}{}",
        reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved")]),
        cases(&[tc("TC-A", "HLR-1", "normal", "approved"), tc("TC-B", "HLR-1", "robustness", "approved"), tc("TC-C", "HLR-1", "normal", "approved")]),
        procs(&[tp("TP-1", &["TC-A", "TC-B"]).replace("implements: [TC-A, TC-B]", "implements: [TC-A]"), p2])
    );
    let r = run_with(&project(&toml("C"), &[("r.yaml", &body)]), Profile::Release, &AllPassed);
    let o = row(&r, "O-TC-RUN", "TC-B");
    assert_eq!((o.outcome, o.reason.as_str()), (Outcome::Gap, "no declared execution"));
}

/// Review of 23c9bba: an unknown verification method (TR-I-13) is no way
/// of verifying the requirement, declared or not.
#[test]
fn an_unknown_verification_method_is_never_a_declared_one() {
    let inspected = hlr("HLR-1", "SYS-1", "approved").replace("[test]", "[inspection]") + "    verified_by: SVR-12 rev C\n";
    let r = run(&project(&toml("C"), &[("r.yaml", &reqs(&[sys("SYS-1"), inspected]))]), Profile::Release);
    assert!(r.obligations.iter().all(|o| !(o.obligation.id() == "O-REQ-OTHER" && o.item == "HLR-1")), "no O-REQ-OTHER row for an unknown method");
    let o = row(&r, "O-REQ-NORMAL", "HLR-1");
    assert_eq!(o.outcome, Outcome::Gap);
    assert!(o.reason.contains("no known verification_method"), "{}", o.reason);
    // beside a known one, it is left out
    let mixed = hlr("HLR-1", "SYS-1", "approved").replace("[test]", "[analysis, inspection]") + "    verified_by: SVR-12 rev C\n";
    let r = run(&project(&toml("C"), &[("r.yaml", &reqs(&[sys("SYS-1"), mixed]))]), Profile::Release);
    assert_eq!(row(&r, "O-REQ-OTHER", "HLR-1").reason, "analysis by SVR-12 rev C");
}

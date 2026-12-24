// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Contract 3, code (design draft 3, §7): the exact resolver, role-aware
//! tags, `O-LLR-CODE` under `code_link`, and `O-CODE-REQ` over the analysed
//! functions, decided from an evidence file.

mod common;
use butterfly_model::{Evidence, Function, SourceFile};
use butterfly_trace::check::{self, Report};
use butterfly_trace::code::Role;
use butterfly_trace::model::{Outcome, Profile};
use common::*;
use std::path::Path;

/// Evidence for sources under `root`: each file with its text, each function
/// as (file, name, first line, last line).
fn evidence(root: &Path, files: &[(&str, &[&str])], functions: &[(&str, &str, u32, u32)]) -> Evidence {
    let mut ev = Evidence::default();
    for (i, (rel, text)) in files.iter().enumerate() {
        ev.files.push(SourceFile {
            id: i,
            path: root.join(rel).display().to_string(),
            display: rel.to_string(),
            text: text.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        });
    }
    for (j, (rel, name, a, b)) in functions.iter().enumerate() {
        let file_id = files.iter().position(|f| f.0 == *rel).expect("a listed file");
        ev.functions.push(Function { id: j, name: name.to_string(), file_id, line_start: *a, line_end: *b, ..Default::default() });
    }
    ev
}

/// An active LLR with `text` and, when given, its `traceability.code` claims.
fn llr_claiming(id: &str, claims: &[&str]) -> String {
    let mut s = format!("  - id: {id}\n    type: low-level\n    status: approved\n    derived: true\n    rationale: r\n    verification_method: [review]\n    verified_by: SVR-1 rev A\n    text: The function shall do {id}.\n");
    if !claims.is_empty() {
        s.push_str(&format!("    traceability:\n      code: [{}]\n", claims.join(", ")));
    }
    s
}

fn run_ev(dir: &Path, profile: Profile, ev: &Evidence) -> Report {
    check::run_on(&load(dir), profile, Some(ev)).expect("the source root exists")
}

fn row_of<'a>(r: &'a Report, ob: &str, item: &str) -> (&'a Outcome, &'a str) {
    let o = row(r, ob, item);
    (&o.outcome, o.reason.as_str())
}

#[test]
fn a_suffix_two_files_share_is_ambiguous_and_an_exact_path_resolves() {
    // §7.2 acceptance
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &["guard.rs::check"]), llr_claiming("LLR-2", &["left/guard.rs::check"])]))]);
    let ev = evidence(&d, &[("left/guard.rs", &["fn check() {}"]), ("right/guard.rs", &["fn check() {}"])], &[("left/guard.rs", "check", 1, 1), ("right/guard.rs", "check", 1, 1)]);
    let r = run_ev(&d, Profile::Development, &ev);
    let f = r.findings.iter().find(|f| f.code == "TR-K-02").unwrap_or_else(|| panic!("{}", check::render(&r)));
    assert_eq!(f.id.as_deref(), Some("LLR-1"));
    assert!(f.message.contains("left/guard.rs::check") && f.message.contains("right/guard.rs::check"), "{}", f.message);
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1"), (&Outcome::Gap, "claim guard.rs::check ambiguous"));
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-2"), (&Outcome::Satisfied, "by claim left/guard.rs::check"));
    // the ambiguous claim credits neither function
    assert_eq!(row_of(&r, "O-CODE-REQ", "right/guard.rs::check").0, &Outcome::Gap);
    assert_eq!(row_of(&r, "O-CODE-REQ", "left/guard.rs::check"), (&Outcome::Satisfied, "implements LLR-2"));
}

#[test]
fn an_exact_path_is_preferred_to_a_longer_one_that_ends_with_it() {
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &["src/a.c::f"])]))]);
    let ev = evidence(&d, &[("src/a.c", &["int f(void) {}"]), ("vendor/src/a.c", &["int f(void) {}"])], &[("src/a.c", "f", 1, 1), ("vendor/src/a.c", "f", 1, 1)]);
    let r = run_ev(&d, Profile::Development, &ev);
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1"), (&Outcome::Satisfied, "by claim src/a.c::f"));
    assert!(!r.findings.iter().any(|f| f.code == "TR-K-02"), "{}", check::render(&r));
}

#[test]
fn a_unique_suffix_resolves_when_no_file_has_the_exact_path() {
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &["a.c::f"])]))]);
    let ev = evidence(&d, &[("src/a.c", &["int f(void) {}"]), ("src/b.c", &["int f(void) {}"])], &[("src/a.c", "f", 1, 1), ("src/b.c", "f", 1, 1)]);
    let r = run_ev(&d, Profile::Development, &ev);
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1"), (&Outcome::Satisfied, "by claim src/a.c::f"));
    // and only in that direction: a claim longer than any path names nothing
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &["lib/src/a.c::f"])]))]);
    let r = run_ev(&d, Profile::Development, &evidence(&d, &[("src/a.c", &["int f(void) {}"])], &[("src/a.c", "f", 1, 1)]));
    assert!(r.findings.iter().any(|f| f.code == "TR-K-01"), "{}", check::render(&r));
}

#[test]
fn copies_of_one_declaration_are_one_place_not_an_ambiguity() {
    // a generic's compiled copies: two functions at the same lines (#22)
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &["src/g.rs::id"])]))]);
    let ev = evidence(&d, &[("src/g.rs", &["fn id<T>(t: T) -> T { t }"])], &[("src/g.rs", "id", 1, 1), ("src/g.rs", "id", 1, 1)]);
    let r = run_ev(&d, Profile::Development, &ev);
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1").0, &Outcome::Satisfied, "{}", check::render(&r));
    assert_eq!(r.obligations.iter().filter(|o| o.obligation.id() == "O-CODE-REQ").count(), 1);
}

#[test]
fn an_unresolved_claim_is_tr_k_01_and_gives_no_credit() {
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &["src/a.c::missing", "src/nowhere.c::f", "no-separator"])]))]);
    let ev = evidence(&d, &[("src/a.c", &["int f(void) {}"])], &[("src/a.c", "f", 1, 1)]);
    let r = run_ev(&d, Profile::Development, &ev);
    let k01: Vec<&str> = r.findings.iter().filter(|f| f.code == "TR-K-01").map(|f| f.message.as_str()).collect();
    assert_eq!(k01.len(), 3, "{k01:?}");
    assert!(k01.iter().any(|m| m.contains("no function missing")), "{k01:?}");
    assert!(k01.iter().any(|m| m.contains("no analysed file is or ends with src/nowhere.c")), "{k01:?}");
    assert!(k01.iter().any(|m| m.contains("not written as path::symbol")), "{k01:?}");
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1").0, &Outcome::Gap);
}

/// A source file whose `f` carries `header` above it and `body` inside it.
fn tagged(header: &str, body: &str) -> Vec<String> {
    vec![format!("/* {header} */"), "int f(void) {".into(), format!("    return 0; /* {body} */"), "}".into(), "int g(void) { return 1; }".into()]
}

fn tag_project(records: &[String], header: &str, body: &str) -> (std::path::PathBuf, Evidence) {
    let d = project(&toml("C"), &[("r.yaml", &reqs(records))]);
    let text = tagged(header, body);
    let lines: Vec<&str> = text.iter().map(String::as_str).collect();
    let ev = evidence(&d, &[("src/a.c", &lines)], &[("src/a.c", "f", 2, 4), ("src/a.c", "g", 5, 5)]);
    (d, ev)
}

#[test]
fn a_header_tag_scopes_to_the_function_and_a_body_tag_to_its_line() {
    let (d, ev) = tag_project(&[llr_claiming("LLR-1", &[]), llr_claiming("LLR-2", &[])], "@satisfies LLR-1", "@satisfies LLR-2");
    let r = run_ev(&d, Profile::Development, &ev);
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1"), (&Outcome::Satisfied, "by tag at src/a.c::f"));
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-2"), (&Outcome::Satisfied, "by tag at src/a.c:3"));
    assert_eq!(row_of(&r, "O-CODE-REQ", "src/a.c::f"), (&Outcome::Satisfied, "implements LLR-1, LLR-2"));
    assert_eq!(row_of(&r, "O-CODE-REQ", "src/a.c::g"), (&Outcome::Gap, "implements no requirement"));
    let w = r.findings.iter().find(|f| f.code == "TR-U-03").expect("TR-U-03");
    assert_eq!(w.message, "1 of 2 analysed functions implement no requirement");
    // the header tag is placed on its own line
    let edge = r.edges.iter().find(|e| e.requirement == "LLR-1").unwrap();
    assert!(matches!(&edge.source, butterfly_trace::code::Source::Tag { line: 1, .. }), "{edge:?}");
}

#[test]
fn a_verifies_tag_never_implements() {
    // §7.3 acceptance: a requirement tagged only by @verifies still has a gap
    let (d, ev) = tag_project(&[llr_claiming("LLR-1", &[])], "@verifies LLR-1", "@verifies LLR-1");
    let r = run_ev(&d, Profile::Development, &ev);
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1"), (&Outcome::Gap, "no claim or implements tag names it"));
    assert_eq!(row_of(&r, "O-CODE-REQ", "src/a.c::f").0, &Outcome::Gap);
    // it is kept, as a citation
    assert!(r.edges.iter().any(|e| e.requirement == "LLR-1" && e.role == butterfly_trace::code::Role::Verifies));
}

#[test]
fn code_link_either_takes_a_claim_or_a_tag_and_both_needs_the_two_together() {
    let both = "code_link = \"both\"\n";
    let cases: &[(&str, &[&str], &str, Outcome, Outcome)] = &[
        // (what, claims, header tag, under either, under both)
        ("a claim alone", &["src/a.c::f"], "", Outcome::Satisfied, Outcome::Gap),
        ("a tag alone", &[], "@satisfies LLR-1", Outcome::Satisfied, Outcome::Gap),
        ("a claim and a tag on it", &["src/a.c::f"], "@satisfies LLR-1", Outcome::Satisfied, Outcome::Satisfied),
    ];
    for (what, claims, header, either, under_both) in cases {
        for (extra, want) in [("", either), (both, under_both)] {
            // code_link belongs under [trace], before [trace.files]
            let d = project(&format!("[trace]\nlevel = \"C\"\n{extra}[trace.files]\nrecords = [\"*.yaml\"]\n"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", claims)]))]);
            let text = tagged(header, "");
            let lines: Vec<&str> = text.iter().map(String::as_str).collect();
            let ev = evidence(&d, &[("src/a.c", &lines)], &[("src/a.c", "f", 2, 4), ("src/a.c", "g", 5, 5)]);
            let r = run_ev(&d, Profile::Development, &ev);
            assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1").0, want, "{what}, code_link {}: {}", if extra.is_empty() { "either" } else { "both" }, check::render(&r));
        }
    }
}

#[test]
fn a_claim_and_a_tag_that_disagree_dispute_the_link_under_either_setting() {
    // §7.3: the claim names f, the only implements tag is on g
    for extra in ["", "code_link = \"both\"\n"] {
        let d = project(&format!("[trace]\nlevel = \"C\"\n{extra}[trace.files]\nrecords = [\"*.yaml\"]\n"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &["src/a.c::f"])]))]);
        let text = ["int f(void) { return 0; }", "/* @satisfies LLR-1 */", "int g(void) { return 1; }"];
        let ev = evidence(&d, &[("src/a.c", &text)], &[("src/a.c", "f", 1, 1), ("src/a.c", "g", 3, 3)]);
        let r = run_ev(&d, Profile::Development, &ev);
        let f = r.findings.iter().find(|f| f.code == "TR-K-03").unwrap_or_else(|| panic!("{}", check::render(&r)));
        assert!(f.message.contains("src/a.c::f") && f.message.contains("src/a.c::g"), "{}", f.message);
        let (outcome, reason) = row_of(&r, "O-LLR-CODE", "LLR-1");
        assert_eq!(outcome, &Outcome::Gap);
        assert!(reason.starts_with("claim and tag disagree"), "{reason}");
        // and neither location is credited
        for fun in ["src/a.c::f", "src/a.c::g"] {
            assert_eq!(row_of(&r, "O-CODE-REQ", fun).0, &Outcome::Gap, "{fun}");
        }
    }
}

#[test]
fn functions_of_one_name_on_one_line_are_each_an_item_of_their_own() {
    let d = project("[trace]\nlevel = \"C\"\n[trace.files]\nrecords = [\"*.yaml\"]\n", &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &[])]))]);
    let line = "int f(void){return 0;} int f(void){return 1;} int f(void){/* @satisfies LLR-1 */ return 2;}";
    let mut ev = evidence(&d, &[("src/a.c", &[line])], &[]);
    // three, each at its own column; only the last holds the tag
    let starts: Vec<u32> = line.match_indices("int f").map(|(i, _)| i as u32 + 1).collect();
    for (j, &c) in starts.iter().enumerate() {
        let end = line[c as usize - 1..].find('}').unwrap() as u32 + c;
        ev.functions.push(Function { id: j, name: "f".into(), file_id: 0, line_start: 1, line_end: 1, col_start: Some(c), col_end: Some(end), ..Default::default() });
    }
    let r = run_ev(&d, Profile::Development, &ev);
    let rows: Vec<(&str, &Outcome)> = r.obligations.iter().filter(|o| o.obligation.id() == "O-CODE-REQ").map(|o| (o.item.as_str(), &o.outcome)).collect();
    let third = format!("src/a.c::f@1:{}", starts[2]);
    assert_eq!(rows, [("src/a.c::f", &Outcome::Gap), ("src/a.c::f@1", &Outcome::Gap), (third.as_str(), &Outcome::Satisfied)], "{}", check::render(&r));
}

#[test]
fn a_dispute_on_a_high_level_requirement_is_said_too() {
    // a claim on an HLR resolves like an LLR's, and disagrees the same way
    let hlr_claiming = hlr("HLR-1", "SYS-1", "approved") + "    traceability:\n      code: [src/a.c::f]\n";
    let d = project("[trace]\nlevel = \"C\"\n[trace.files]\nrecords = [\"*.yaml\"]\n", &[("r.yaml", &reqs(&[sys("SYS-1"), hlr_claiming]))]);
    let text = ["int f(void) { return 0; }", "/* @satisfies HLR-1 */", "int g(void) { return 1; }"];
    let ev = evidence(&d, &[("src/a.c", &text)], &[("src/a.c", "f", 1, 1), ("src/a.c", "g", 3, 3)]);
    let r = run_ev(&d, Profile::Development, &ev);
    let said: Vec<&str> = r.findings.iter().filter(|f| f.code == "TR-K-03").map(|f| f.message.as_str()).collect();
    assert_eq!(said, ["HLR-1: its claim names src/a.c::f, but its implements tags are only at src/a.c::g"], "{}", check::render(&r));
    assert!(r.exit != 0);
}

#[test]
fn a_claim_with_no_tag_anywhere_and_a_tag_with_no_claim_are_not_contradictions() {
    let (d, ev) = tag_project(&[llr_claiming("LLR-1", &["src/a.c::f"]), llr_claiming("LLR-2", &[])], "@satisfies LLR-2", "");
    let r = run_ev(&d, Profile::Development, &ev);
    assert!(!r.findings.iter().any(|f| f.code == "TR-K-03"), "{}", check::render(&r));
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1").0, &Outcome::Satisfied);
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-2").0, &Outcome::Satisfied);
}

#[test]
fn a_tag_naming_a_retired_an_undefined_or_a_non_requirement_id_is_a_finding() {
    let retired = "  - id: LLR-OLD\n    type: low-level\n    status: obsolete\n".to_string();
    let case = "  - id: TC-1\n    status: approved\n    verifies: [LLR-1]\n    category: normal\n    purpose: p\n    inputs: i\n    conditions: none\n    expected: e\n    pass_criteria: c\n";
    let d = project(&toml("C"), &[("r.yaml", &format!("{}test_cases:\n{case}", reqs(&[llr_claiming("LLR-1", &[]), retired])))]);
    let text = ["/* @satisfies LLR-OLD */", "int f(void) {", "  return 0; /* @satisfies LLR-404 */", "  /* @satisfies TC-1 */", "}"];
    let ev = evidence(&d, &[("src/a.c", &text)], &[("src/a.c", "f", 2, 5)]);
    let r = run_ev(&d, Profile::Development, &ev);
    let at = |code: &str| r.findings.iter().find(|f| f.code == code).map(|f| (f.file.clone().unwrap_or_default(), f.line.unwrap_or(0)));
    assert_eq!(at("TR-K-04"), Some(("src/a.c".to_string(), 1)), "{}", check::render(&r));
    assert_eq!(at("TR-K-05"), Some(("src/a.c".to_string(), 3)));
    assert_eq!(at("TR-L-02"), Some(("src/a.c".to_string(), 4)));
}

#[test]
fn o_code_req_counts_only_active_low_level_requirements() {
    let draft = "  - id: LLR-2\n    type: low-level\n    status: proposed\n    derived: true\n    rationale: r\n    verification_method: [review]\n    verified_by: SVR-1 rev A\n    text: The function shall do LLR-2.\n".to_string();
    let (d, ev) = tag_project(&[llr_claiming("LLR-1", &[]), draft], "@satisfies LLR-2", "");
    let r = run_ev(&d, Profile::Development, &ev);
    assert_eq!(row_of(&r, "O-CODE-REQ", "src/a.c::f"), (&Outcome::Gap, "implements no active low-level requirement: LLR-2 (proposed)"));
}

#[test]
fn excluded_and_outside_functions_are_not_applicable_and_none_inside_is_an_error() {
    let d = project("[trace]\nlevel = \"C\"\nexclude = [\"tests/**\"]\n[trace.files]\nrecords = [\"*.yaml\"]\n", &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &[])]))]);
    let mut ev = evidence(&d, &[("src/a.c", &["int f(void) {}"]), ("tests/t.c", &["void t(void) {}"])], &[("src/a.c", "f", 1, 1), ("tests/t.c", "t", 1, 1)]);
    // a third file outside the source root: an inlined system header
    ev.files.push(SourceFile {
        id: 2,
        path: "/usr/include/stdlib.h".into(),
        display: "stdlib.h".into(),
        text: vec!["static inline int abs_(int x) { return x; }".into()],
        ..Default::default()
    });
    ev.functions.push(Function { id: 2, name: "abs_".into(), file_id: 2, line_start: 1, line_end: 1, ..Default::default() });
    let r = run_ev(&d, Profile::Development, &ev);
    assert_eq!(row_of(&r, "O-CODE-REQ", "tests/t.c::t"), (&Outcome::NotApplicable, "excluded by [trace] exclude"));
    assert_eq!(row_of(&r, "O-CODE-REQ", "stdlib.h::abs_"), (&Outcome::NotApplicable, "outside the source root"));
    assert_eq!(row_of(&r, "O-CODE-REQ", "src/a.c::f").0, &Outcome::Gap);
    assert!(!r.findings.iter().any(|f| f.code == "TR-K-06"));

    // every file outside the root: nothing would be checked, so it is an error
    let mut other = ev.clone();
    other.files.clear();
    other.functions.clear();
    other.files.push(SourceFile { id: 0, path: "/elsewhere/src/a.c".into(), display: "a.c".into(), text: vec!["int f(void) {}".into()], ..Default::default() });
    other.functions.push(Function { id: 0, name: "f".into(), file_id: 0, line_start: 1, line_end: 1, ..Default::default() });
    let r = run_ev(&d, Profile::Development, &other);
    assert!(r.findings.iter().any(|f| f.code == "TR-K-06"), "{}", check::render(&r));
    assert_eq!(r.exit, 3);
}

#[test]
fn without_evidence_the_code_obligations_stay_not_checked() {
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &["src/a.c::f"])]))]);
    let r = check::run_on(&load(&d), Profile::Development, None).unwrap();
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1"), (&Outcome::NotChecked, "no evidence given"));
    assert!(r.edges.is_empty());
}

#[test]
fn a_missing_source_root_is_an_error_not_a_silent_empty_trace() {
    let d = project("[trace]\nlevel = \"C\"\nsource_root = \"no/such/dir\"\n[trace.files]\nrecords = [\"*.yaml\"]\n", &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &[])]))]);
    let e = check::run_on(&load(&d), Profile::Development, Some(&Evidence::default())).unwrap_err();
    assert!(e.contains("source_root") && e.contains("no/such/dir"), "{e}");
}

/// A project excluding `tests/**`, with `records` as its YAML.
fn excluding(records: &[String]) -> std::path::PathBuf {
    project("[trace]\nlevel = \"C\"\nexclude = [\"tests/**\"]\n[trace.files]\nrecords = [\"*.yaml\"]\n", &[("r.yaml", &reqs(records))])
}

#[test]
fn excluded_code_implements_nothing_and_disputes_nothing() {
    // the review of T2: a claim and a tag in excluded test code credited an LLR
    let d = excluding(&[llr_claiming("LLR-1", &["tests/t.c::t_band"]), llr_claiming("LLR-2", &["src/a.c::f"])]);
    let ev = evidence(
        &d,
        &[("src/a.c", &["int f(void) { return 0; }"]), ("tests/t.c", &["/* @satisfies LLR-2 */", "void t_band(void) {}"])],
        &[("src/a.c", "f", 1, 1), ("tests/t.c", "t_band", 2, 2)],
    );
    let r = run_ev(&d, Profile::Development, &ev);
    // the claim into test code: out of scope, an error, and no credit
    let k07: Vec<_> = r.findings.iter().filter(|f| f.code == "TR-K-07").collect();
    assert!(k07.iter().any(|f| f.id.as_deref() == Some("LLR-1") && f.severity == butterfly_trace::finding::Severity::Error), "{}", check::render(&r));
    let (o, why) = row_of(&r, "O-LLR-CODE", "LLR-1");
    assert_eq!(o, &Outcome::Gap);
    assert!(why.contains("out of scope") && why.contains("tests/t.c is excluded"), "{why}");
    // the tag in test code: a warning, no credit, and it does not dispute LLR-2's claim
    assert!(k07.iter().any(|f| f.severity == butterfly_trace::finding::Severity::Warning && f.message.contains("LLR-2")));
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-2"), (&Outcome::Satisfied, "by claim src/a.c::f"));
    assert!(!r.findings.iter().any(|f| f.code == "TR-K-03"), "{}", check::render(&r));
}

#[test]
fn an_excluded_stub_is_never_a_candidate_beside_the_projects_own_function() {
    let d = excluding(&[llr_claiming("LLR-1", &["a.c::f"])]);
    let ev = evidence(&d, &[("src/a.c", &["int f(void) {}"]), ("tests/stubs/a.c", &["int f(void) {}"])], &[("src/a.c", "f", 1, 1), ("tests/stubs/a.c", "f", 1, 1)]);
    let r = run_ev(&d, Profile::Development, &ev);
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1"), (&Outcome::Satisfied, "by claim src/a.c::f"), "{}", check::render(&r));
    assert!(!r.findings.iter().any(|f| f.code == "TR-K-02"));
}

#[test]
fn a_verifies_tag_in_test_code_is_still_a_citation() {
    let d = excluding(&[llr_claiming("LLR-1", &["src/a.c::f"])]);
    let ev = evidence(&d, &[("src/a.c", &["int f(void) {}"]), ("tests/t.c", &["/* @verifies LLR-1 */", "void t(void) {}"])], &[("src/a.c", "f", 1, 1), ("tests/t.c", "t", 2, 2)]);
    let r = run_ev(&d, Profile::Development, &ev);
    let e = r.edges.iter().find(|e| e.role == butterfly_trace::code::Role::Verifies).expect("the citation");
    assert!(matches!(e.resolution, butterfly_trace::code::Resolution::Resolved { .. }), "{e:?}");
    assert!(!r.findings.iter().any(|f| f.code == "TR-K-07"));
}

#[test]
fn code_link_both_decides_o_code_req_too() {
    // the review of T2: LLR-1 claims f and g, its only tag is on f
    for (link, g_outcome) in [("either", Outcome::Satisfied), ("both", Outcome::Gap)] {
        let d = project(
            &format!("[trace]\nlevel = \"C\"\ncode_link = \"{link}\"\n[trace.files]\nrecords = [\"*.yaml\"]\n"),
            &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &["src/a.c::f", "src/a.c::g"])]))],
        );
        let ev =
            evidence(&d, &[("src/a.c", &["/* @satisfies LLR-1 */", "int f(void) { return 0; }", "int g(void) { return 1; }"])], &[("src/a.c", "f", 2, 2), ("src/a.c", "g", 3, 3)]);
        let r = run_ev(&d, Profile::Development, &ev);
        assert_eq!(row_of(&r, "O-CODE-REQ", "src/a.c::f").0, &Outcome::Satisfied, "{link}");
        let (o, why) = row_of(&r, "O-CODE-REQ", "src/a.c::g");
        assert_eq!(o, &g_outcome, "{link}: {why}");
        if link == "both" {
            assert!(why.contains("code_link = both"), "{why}");
        }
    }
}

#[test]
fn excluding_everything_is_tr_k_06_not_a_pass() {
    let d = project("[trace]\nlevel = \"C\"\nexclude = [\"src/**\"]\n[trace.files]\nrecords = [\"*.yaml\"]\n", &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &[])]))]);
    let ev = evidence(&d, &[("src/a.c", &["int f(void) {}"])], &[("src/a.c", "f", 1, 1)]);
    let r = run_ev(&d, Profile::Development, &ev);
    let f = r.findings.iter().find(|f| f.code == "TR-K-06").unwrap_or_else(|| panic!("{}", check::render(&r)));
    assert!(f.message.contains("0 lie outside the source root") && f.message.contains("1 are excluded"), "{}", f.message);
    assert_eq!(r.exit, 3);
}

#[test]
fn a_relative_evidence_path_counts_only_when_the_file_there_is_the_one_read() {
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &["src/a.c::f"])]))]);
    let source = "int f(void) {}\n";
    let digest = |b: &str| {
        use sha2::Digest;
        format!("{:x}", sha2::Sha256::digest(b.as_bytes()))
    };
    let mut ev = evidence(&d, &[("src/a.c", &["int f(void) {}"])], &[("src/a.c", "f", 1, 1)]);
    ev.files[0].path = "src/a.c".into();
    ev.files[0].sha256 = digest(source);
    // no file there: it cannot be placed, so nothing is credited
    let r = run_ev(&d, Profile::Development, &ev);
    assert!(r.findings.iter().any(|f| f.code == "TR-K-06"), "{}", check::render(&r));
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1").0, &Outcome::Gap);
    // a different file there: still not the one the evidence read
    std::fs::create_dir_all(d.join("src")).unwrap();
    std::fs::write(d.join("src/a.c"), "int f(void) { return 1; }\n").unwrap();
    assert!(run_ev(&d, Profile::Development, &ev).findings.iter().any(|f| f.code == "TR-K-06"));
    // the very file: anchored, and the claim resolves
    std::fs::write(d.join("src/a.c"), source).unwrap();
    let r = run_ev(&d, Profile::Development, &ev);
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1"), (&Outcome::Satisfied, "by claim src/a.c::f"), "{}", check::render(&r));
}

#[test]
fn a_tag_on_a_closure_inside_the_claimed_function_is_on_that_function() {
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &["src/a.rs::outer"])]))]);
    let text = ["fn outer() {", "    // @satisfies LLR-1", "    let c = || {", "        1", "    };", "}"];
    let ev = evidence(&d, &[("src/a.rs", &text)], &[("src/a.rs", "outer", 1, 6), ("src/a.rs", "outer::{closure#0}", 3, 5)]);
    let r = run_ev(&d, Profile::Development, &ev);
    assert!(!r.findings.iter().any(|f| f.code == "TR-K-03"), "{}", check::render(&r));
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1").0, &Outcome::Satisfied);
}

#[test]
fn a_tag_placed_on_a_closure_and_its_function_is_reported_once() {
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &["src/a.rs::outer"])]))]);
    let text = ["fn outer() {", "    let c = || {", "        // @satisfies LLR-9", "    1 }; }"];
    let r = run_ev(&d, Profile::Development, &evidence(&d, &[("src/a.rs", &text)], &[("src/a.rs", "outer", 1, 4), ("src/a.rs", "outer::{closure#0}", 2, 4)]));
    let said: Vec<&str> = r.findings.iter().filter(|f| f.code == "TR-K-05").map(|f| f.message.as_str()).collect();
    assert_eq!(said, ["an implements tag names LLR-9, which no record defines"], "{}", check::render(&r));
}

// ---- the review of dbb43f9: tags only in comments; what is one function ----

/// A function's symbol as each kind of compiler writes it. It does not say
/// how the function was compiled, since the source sets it:
/// `#[export_name = "_Z1fv"]` gives a Rust function a C++ function's, and
/// `extern "C"` gives a C++ function a C function's.
const PLAIN: &str = "f";
const CPP: &str = "_Z1fv";
const RUST: &str = "_ZN1a1f17h05af221e174051e9E";
const SYMBOLS: [&str; 3] = [PLAIN, CPP, RUST];

/// Nor does a file's name: a `.c` file included from C++ is C++.
const NAMES: [&str; 4] = ["src/a.c", "src/a.cpp", "src/a.h", "src/a.rs"];

/// `LLR-1`, claimed by nothing, checked against one function `f` of `file`
/// at `lines`, whose symbol is `symbol`: whether a tag in `text` implements
/// it.
fn llr_1_by_tags_of(symbol: &str, file: &str, text: &[&str], lines: (u32, u32)) -> Report {
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &[])]))]);
    run_ev(&d, Profile::Development, &with_symbols(evidence(&d, &[(file, text)], &[(file, "f", lines.0, lines.1)]), &[symbol]))
}

/// The same for a function with a plain symbol.
fn llr_1_by_tags(file: &str, text: &[&str], lines: (u32, u32)) -> Report {
    llr_1_by_tags_of(PLAIN, file, text, lines)
}

/// Is `LLR-1` implemented by a tag in `text`, whose function `f` is at the
/// lines `at`, under every symbol and every file name? `None` when they do
/// not all give the one answer.
fn credited_every_way(text: &[&str], at: (u32, u32)) -> Option<bool> {
    let mut answers = SYMBOLS
        .iter()
        .flat_map(|symbol| NAMES.iter().map(move |file| (symbol, file)))
        .map(|(symbol, file)| row_of(&llr_1_by_tags_of(symbol, file, text, at), "O-LLR-CODE", "LLR-1").0 == &Outcome::Satisfied);
    let first = answers.next()?;
    answers.all(|a| a == first).then_some(first)
}

/// `ev` with these columns given to its functions, in order.
fn with_columns(mut ev: Evidence, cols: &[Option<(u32, u32)>]) -> Evidence {
    for (f, c) in ev.functions.iter_mut().zip(cols) {
        f.col_start = c.map(|c| c.0);
        f.col_end = c.map(|c| c.1);
    }
    ev
}

/// `ev` with these symbols given to its functions, in order.
fn with_symbols(mut ev: Evidence, symbols: &[&str]) -> Evidence {
    for (f, m) in ev.functions.iter_mut().zip(symbols) {
        f.mangled = m.to_string();
    }
    ev
}

/// The 1-based byte column at which `pat` first starts in `line`.
fn col(line: &str, pat: &str) -> u32 {
    line.find(pat).expect("in the line") as u32 + 1
}

fn code_req_rows(r: &Report) -> usize {
    r.obligations.iter().filter(|o| o.obligation.id() == "O-CODE-REQ").count()
}

#[test]
fn a_tag_in_a_string_names_nothing_and_the_same_tag_in_a_comment_does() {
    // the review's probe
    let r = llr_1_by_tags("src/a.c", &["int f(void) {", "    return \"@satisfies LLR-1\";", "}"], (1, 3));
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1"), (&Outcome::Gap, "no claim or implements tag names it"));
    assert_eq!(row_of(&r, "O-CODE-REQ", "src/a.c::f").0, &Outcome::Gap);
    assert!(r.edges.is_empty(), "{:?}", r.edges);
    let r = llr_1_by_tags("src/a.c", &["int f(void) {", "    return 0; /* @satisfies LLR-1 */", "}"], (1, 3));
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1"), (&Outcome::Satisfied, "by tag at src/a.c:2"));
    assert_eq!(row_of(&r, "O-CODE-REQ", "src/a.c::f"), (&Outcome::Satisfied, "implements LLR-1"));
    // @verifies alike: a comment cites, a string does not
    let cites = |line: &str| llr_1_by_tags("src/a.c", &["int f(void) {", line, "}"], (1, 3)).edges.iter().filter(|e| e.role == Role::Verifies).count();
    assert_eq!(cites("    puts(\"@verifies LLR-1\");"), 0);
    assert_eq!(cites("    check(); // @verifies LLR-1"), 1);
}

#[test]
fn a_tag_counts_only_where_every_way_the_file_may_have_been_compiled_reads_a_comment() {
    // (the lines inside f, whether a tag there implements LLR-1). Each is
    // checked under every symbol and every file name: neither may change it
    let probes: &[(&[&str], bool)] = &[
        // a comment in C, in C++ and in Rust
        (&["    /* @satisfies LLR-1 */"], true),
        (&["    // @satisfies LLR-1"], true),
        (&["    /// @satisfies LLR-1"], true),
        (&[r#"    c = '"'; // @satisfies LLR-1"#], true),
        (&[r#"    let c = '"'; // @satisfies LLR-1"#], true),
        // a literal in all three
        (&[r#"    s = "// @satisfies LLR-1";"#], false),
        (&[r#"    s = "/* @satisfies LLR-1 */";"#], false),
        (&[r#"    s = "\" @satisfies LLR-1";"#], false),
        (&["    s = \"a\\", "@satisfies LLR-1\";"], false),
        (&[r#"    s = R"(@satisfies LLR-1)";"#], false),
        (&[r###"    let s = r#"@satisfies LLR-1"#;"###], false),
        (&["    let s = \"a", "@satisfies LLR-1\";"], false),
        // the review's Rust fixture: a raw string in Rust; in C, a string and a comment
        (&[r###"    let s = r#"quote " // @satisfies LLR-1 "#;"###], false),
        // C ends the comment at the first `*/`; Rust's comments nest
        (&["    /* a /* b */ @satisfies LLR-1 */"], false),
        // without raw strings the `//` is inside a string
        (&[r#"    s = R"x(")x"; // @satisfies LLR-1"#], false),
        // before C++14 and C23 the quote opens a character constant
        (&["    n = 1'000; // @satisfies LLR-1"], false),
        (&["    s = S(1'a // @satisfies LLR-1 '", "    );"], false),
        // C reads from a lone quote to the line's end as a character constant
        (&["    let x: &'a str = y; // @satisfies LLR-1"], false),
        // Rust does not splice lines
        (&["    // a note that runs on \\", "    @satisfies LLR-1"], false),
        // `??/` is a backslash, and `??'` no quote, where trigraphs are replaced
        (&[r#"    s = "x??/"; // @satisfies LLR-1"#], false),
        (&["    // why??/", r#"    s = "@satisfies LLR-1";"#], false),
        (&["    // why??/", "    s = 0; // @satisfies LLR-1"], true),
        (&["    s = S(x = '??'; // @satisfies LLR-1 '", "    );"], false),
        // strict C90 reads `//*` as a division and a block comment
        (&["    x = 4 //* x */ 2 ; s = \"@satisfies LLR-1\"", "    ;"], false),
        // a lone carriage return ends a C line, and the comment with it
        (&["    // one \r s = \"@satisfies LLR-1\";"], false),
    ];
    for (body, credited) in probes {
        let mut text = vec!["int f(void) {"];
        text.extend_from_slice(body);
        text.push("}");
        assert_eq!(credited_every_way(&text, (1, text.len() as u32)), Some(*credited), "{body:?}");
    }
}

#[test]
fn a_header_tag_counts_only_in_a_comment_above_the_function() {
    // (the lines above f, whether a tag there implements LLR-1), under every
    // symbol and every file name
    let probes: &[(&[&str], bool)] = &[
        (&["// @satisfies LLR-1", "#ifdef CONFIG_X"], true),
        (&["/// @satisfies LLR-1", "#[inline]"], true),
        (&["/* @satisfies LLR-1 */", "", "#define LIMIT 10 /* why */"], true),
        (&[r#"#define NOTE "@satisfies LLR-1""#], false),
        (&[r#"const char *s = "x"; // @satisfies LLR-1"#], false),
        (&[r#"#[doc = "@satisfies LLR-1"]"#], false),
        // an include's file name is no comment
        (&["#include <x.h// @satisfies LLR-1>"], false),
        // GCC's strict C90 reads a `//` in a directive as the directive's text
        (&["#define LIMIT 10 // @satisfies LLR-1"], false),
        // a directive's continuation line is part of it in C, and code in Rust
        (&["/* @satisfies LLR-1 */", "#define X(a) \\", "    do { a; } while (0)"], false),
    ];
    for (above, credited) in probes {
        let mut text: Vec<&str> = above.to_vec();
        text.extend_from_slice(&["int f(void) {", "    0", "}"]);
        let start = above.len() as u32 + 1;
        assert_eq!(credited_every_way(&text, (start, start + 2)), Some(*credited), "{above:?}");
    }
}

#[test]
fn two_functions_on_one_line_are_two_items_and_a_claim_credits_only_its_own() {
    // the review's probe: f and g on one line, and evidence with no columns
    let line = "int f(void) { return 1; } int g(void) { return 2; }";
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &["src/a.c::f"])]))]);
    let plain = evidence(&d, &[("src/a.c", &[line])], &[("src/a.c", "f", 1, 1), ("src/a.c", "g", 1, 1)]);
    let placed = with_columns(plain.clone(), &[Some((col(line, "{"), col(line, "} int") + 1)), Some((col(line, "{ return 2"), line.len() as u32 + 1))]);
    for ev in [plain, placed] {
        let r = run_ev(&d, Profile::Development, &ev);
        assert_eq!(code_req_rows(&r), 2, "{}", check::render(&r));
        assert_eq!(row_of(&r, "O-CODE-REQ", "src/a.c::f"), (&Outcome::Satisfied, "implements LLR-1"));
        assert_eq!(row_of(&r, "O-CODE-REQ", "src/a.c::g"), (&Outcome::Gap, "implements no requirement"));
        assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1"), (&Outcome::Satisfied, "by claim src/a.c::f"));
    }
}

#[test]
fn a_templates_instances_are_items_of_their_own_and_a_tag_in_their_text_credits_each() {
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &[])]))]);
    // a generic's copies, named by their arguments: two items. With columns the
    // two share their text, so its tag credits both; without, it is ambiguous
    let g = ["fn largest<T: PartialOrd>(v: &[T]) -> &T {", "    // @satisfies LLR-1", "    &v[0]", "}"];
    let copies = evidence(&d, &[("src/g.rs", &g)], &[("src/g.rs", "largest::<i32>", 1, 4), ("src/g.rs", "largest::<u64>", 1, 4)]);
    let r = run_ev(&d, Profile::Development, &with_columns(copies.clone(), &[Some((42, 2)), Some((42, 2))]));
    assert_eq!(code_req_rows(&r), 2, "{}", check::render(&r));
    assert_eq!(row_of(&r, "O-CODE-REQ", "src/g.rs::largest::<i32>"), (&Outcome::Satisfied, "implements LLR-1"));
    assert_eq!(row_of(&r, "O-CODE-REQ", "src/g.rs::largest::<u64>"), (&Outcome::Satisfied, "implements LLR-1"));
    assert!(!r.findings.iter().any(|f| f.code == "TR-K-02"), "{}", check::render(&r));
    let r = run_ev(&d, Profile::Development, &copies);
    assert!(r.findings.iter().any(|f| f.code == "TR-K-02"), "{}", check::render(&r));
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1").0, &Outcome::Gap);
    // a template's instances, with the symbols LLVM gives them: two items
    let t = ["template <class T> T max_of(T a, T b) {", "    return a < b ? b : a;", "}"];
    let instances = evidence(&d, &[("src/t.cpp", &t)], &[("src/t.cpp", "int max_of<int>(int, int)", 1, 3), ("src/t.cpp", "double max_of<double>(double, double)", 1, 3)]);
    let instances = with_symbols(instances, &["_Z6max_ofIiET_S0_S0_", "_Z6max_ofIdET_S0_S0_"]);
    assert_eq!(code_req_rows(&run_ev(&d, Profile::Development, &with_columns(instances, &[Some((39, 2)), Some((39, 2))]))), 2);
    // and two functions a macro writes at one place are two, columns and all
    let ev = evidence(&d, &[("src/m.c", &["PAIR(f, g)"])], &[("src/m.c", "f", 1, 1), ("src/m.c", "g", 1, 1)]);
    assert_eq!(code_req_rows(&run_ev(&d, Profile::Development, &with_columns(ev, &[Some((1, 11)), Some((1, 11))]))), 2);
}

#[test]
fn a_tag_on_a_line_two_functions_share_is_placed_by_columns_or_credits_neither() {
    let l2 = "  return 1; } int g(void) { /* @satisfies LLR-1 */";
    let text = ["int f(void) {", l2, "  return 2;", "}"];
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &[])]))]);
    let fns = [("src/a.c", "f", 1, 2), ("src/a.c", "g", 2, 4)];
    // without columns it may be in either: ambiguous, and no credit
    let r = run_ev(&d, Profile::Development, &evidence(&d, &[("src/a.c", &text)], &fns));
    let k = r.findings.iter().find(|f| f.code == "TR-K-02").unwrap_or_else(|| panic!("{}", check::render(&r)));
    assert!(k.message.contains("src/a.c::f") && k.message.contains("src/a.c::g") && k.message.contains("no columns"), "{}", k.message);
    assert_eq!((k.file.as_deref(), k.line), (Some("src/a.c"), Some(2)));
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1"), (&Outcome::Gap, "tag at src/a.c:2 ambiguous"));
    assert_eq!(row_of(&r, "O-CODE-REQ", "src/a.c::f").0, &Outcome::Gap);
    assert_eq!(row_of(&r, "O-CODE-REQ", "src/a.c::g").0, &Outcome::Gap);
    // with columns it is in g alone
    let ev = with_columns(evidence(&d, &[("src/a.c", &text)], &fns), &[Some((col(text[0], "{"), col(l2, "}") + 1)), Some((col(l2, "{"), 2))]);
    let r = run_ev(&d, Profile::Development, &ev);
    assert!(!r.findings.iter().any(|f| f.code == "TR-K-02"), "{}", check::render(&r));
    assert_eq!(row_of(&r, "O-CODE-REQ", "src/a.c::g"), (&Outcome::Satisfied, "implements LLR-1"));
    assert_eq!(row_of(&r, "O-CODE-REQ", "src/a.c::f").0, &Outcome::Gap);
    // a header above two functions on one line names neither
    let text = ["// @satisfies LLR-1", "int f(void) { return 1; } int g(void) { return 2; }"];
    let r = run_ev(&d, Profile::Development, &evidence(&d, &[("src/a.c", &text)], &[("src/a.c", "f", 2, 2), ("src/a.c", "g", 2, 2)]));
    assert!(r.findings.iter().any(|f| f.code == "TR-K-02"), "{}", check::render(&r));
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1").0, &Outcome::Gap);
}

#[test]
fn a_tag_in_a_function_that_only_shares_a_line_with_the_claimed_one_disputes_the_claim() {
    // the claim names f; the tag is in g, on the line the two share
    let l2 = "  return 1; } int g(void) { /* @satisfies LLR-1 */";
    let text = ["int f(void) {", l2, "  return 2;", "}"];
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &["src/a.c::f"])]))]);
    let ev = with_columns(
        evidence(&d, &[("src/a.c", &text)], &[("src/a.c", "f", 1, 2), ("src/a.c", "g", 2, 4)]),
        &[Some((col(text[0], "{"), col(l2, "}") + 1)), Some((col(l2, "{"), 2))],
    );
    let r = run_ev(&d, Profile::Development, &ev);
    assert!(r.findings.iter().any(|f| f.code == "TR-K-03"), "{}", check::render(&r));
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1").0, &Outcome::Gap);
    assert_eq!(row_of(&r, "O-CODE-REQ", "src/a.c::f").0, &Outcome::Gap);
    assert_eq!(row_of(&r, "O-CODE-REQ", "src/a.c::g").0, &Outcome::Gap);
}

#[test]
fn a_closure_lies_within_its_function_only_by_evidence() {
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &["src/a.rs::outer"])]))]);
    let text = ["fn outer() {", "    let c = || {", "        // @satisfies LLR-1", "    1 }; }"];
    // named as outer's, it ends on outer's last line and still lies within it
    let r = run_ev(&d, Profile::Development, &evidence(&d, &[("src/a.rs", &text)], &[("src/a.rs", "outer", 1, 4), ("src/a.rs", "outer::{closure#0}", 2, 4)]));
    assert!(!r.findings.iter().any(|f| f.code == "TR-K-03" || f.code == "TR-K-02"), "{}", check::render(&r));
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1").0, &Outcome::Satisfied);
    assert_eq!(row_of(&r, "O-CODE-REQ", "src/a.rs::outer::{closure#0}").0, &Outcome::Satisfied);
    // the same lines under an unrelated name, without columns: nothing shows one within the other
    let r = run_ev(&d, Profile::Development, &evidence(&d, &[("src/a.rs", &text)], &[("src/a.rs", "outer", 1, 4), ("src/a.rs", "helper", 2, 4)]));
    assert!(r.findings.iter().any(|f| f.code == "TR-K-02"), "{}", check::render(&r));
    assert_eq!(row_of(&r, "O-CODE-REQ", "src/a.rs::helper").0, &Outcome::Gap);
}

#[test]
fn evidence_with_no_function_at_all_is_tr_k_06() {
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &[])]))]);
    for ev in [evidence(&d, &[("src/a.c", &["int x;"])], &[]), Evidence::default()] {
        let r = run_ev(&d, Profile::Development, &ev);
        let k = r.findings.iter().find(|f| f.code == "TR-K-06").unwrap_or_else(|| panic!("{}", check::render(&r)));
        assert!(k.message.contains("no analysed function at all"), "{}", k.message);
        assert_eq!(r.exit, 3, "{}", check::render(&r));
    }
}

#[test]
fn a_comment_in_one_function_is_not_the_header_of_the_next() {
    // line 4 is inside f; g begins on f's last line, just below it
    let text = ["int f(void) {", "    int x = 1;", "    x++;", "    // @satisfies LLR-1", "    return x; } int g(void) {", "    return 2;", "}"];
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &[])]))]);
    let r = run_ev(&d, Profile::Development, &evidence(&d, &[("src/a.c", &text)], &[("src/a.c", "f", 1, 5), ("src/a.c", "g", 5, 7)]));
    assert!(!r.findings.iter().any(|f| f.code == "TR-K-02"), "{}", check::render(&r));
    assert_eq!(row_of(&r, "O-CODE-REQ", "src/a.c::f"), (&Outcome::Satisfied, "implements LLR-1"));
    assert_eq!(row_of(&r, "O-CODE-REQ", "src/a.c::g"), (&Outcome::Gap, "implements no requirement"));
}

#[test]
fn overloads_one_macro_writes_at_one_place_are_two_items() {
    // the review's probe: LLVM gave f(int) and f(double) one region, (1,27)-(1,38)
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &["src/o.cpp::f(int)"])]))]);
    let ev = evidence(&d, &[("src/o.cpp", &["TWO_OVERLOADS(f, int, double)"])], &[("src/o.cpp", "f(int)", 1, 1), ("src/o.cpp", "f(double)", 1, 1)]);
    let ev = with_columns(ev, &[Some((27, 38)), Some((27, 38))]);
    for ev in [with_symbols(ev.clone(), &["_Z1fi", "_Z1fd"]), ev] {
        let r = run_ev(&d, Profile::Development, &ev);
        assert_eq!(code_req_rows(&r), 2, "{}", check::render(&r));
        assert_eq!(row_of(&r, "O-CODE-REQ", "src/o.cpp::f(int)"), (&Outcome::Satisfied, "implements LLR-1"));
        assert_eq!(row_of(&r, "O-CODE-REQ", "src/o.cpp::f(double)"), (&Outcome::Gap, "implements no requirement"));
        assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1"), (&Outcome::Satisfied, "by claim src/o.cpp::f(int)"));
    }
}

#[test]
fn a_c_line_splice_is_applied_before_a_comment_is_recognised() {
    // the review's fixture: `\\` ends line 2; the splice takes the last
    // backslash, the other escapes the quote that opens line 3, and the `//`
    // after it is string data
    let fixture = |line2: &str| llr_1_by_tags("src/a.c", &["int f(void) {", line2, "\"; // @satisfies LLR-1 \";", "    return s[0];", "}"], (1, 5));
    let r = fixture("    const char *s = \"a\\\\");
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1"), (&Outcome::Gap, "no claim or implements tag names it"), "{}", check::render(&r));
    // a third backslash closes the string before the same `//`, a comment
    // in C and in Rust alike
    let r = fixture("    const char *s = \"a\\\\\\");
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1"), (&Outcome::Satisfied, "by tag at src/a.c:3"), "{}", check::render(&r));
    // what only a splice makes a comment is not one in Rust, and is not
    // counted: a comment's opener split by one
    let r = llr_1_by_tags("src/a.c", &["int f(void) {", "    return 0; /\\", "/ @satisfies LLR-1", "}"], (1, 4));
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1").0, &Outcome::Gap, "{}", check::render(&r));
    assert!(r.findings.iter().any(|f| f.code == "TR-K-08" && f.message.contains("read as Rust")), "{}", check::render(&r));
    // nor is a tag's ID cut at a splice: C reads LLR-10 here and Rust LLR-1,
    // so neither is credited
    let r = llr_1_by_tags("src/a.c", &["int f(void) {", "    // @satisfies LLR-1\\", "0", "}"], (1, 4));
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1").0, &Outcome::Gap, "{}", check::render(&r));
    assert!(r.edges.is_empty(), "{:?}", r.edges);
    let disputed: Vec<&str> = r.findings.iter().filter(|f| f.code == "TR-K-08").map(|f| f.message.as_str()).collect();
    assert!(disputed.iter().any(|m| m.contains("naming LLR-10 ")) && disputed.iter().any(|m| m.contains("naming LLR-1 ")), "{disputed:?}");
}

#[test]
fn explicit_specializations_one_macro_writes_are_items_of_their_own() {
    // the review's probe: LLVM gave f<1>() and f<2>() one region, (2,38)-(2,51)
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[llr_claiming("LLR-1", &["src/s.cpp::int f<1>()"])]))]);
    let text = ["#define SPECIALIZE(N) template <> int f<N>() { return N; }", "template <int N> int f(); SPECIALIZE(1) SPECIALIZE(2)"];
    let ev = evidence(&d, &[("src/s.cpp", &text)], &[("src/s.cpp", "int f<1>()", 2, 2), ("src/s.cpp", "int f<2>()", 2, 2)]);
    let ev = with_symbols(with_columns(ev, &[Some((38, 51)), Some((38, 51))]), &["_Z1fILi1EEiv", "_Z1fILi2EEiv"]);
    let r = run_ev(&d, Profile::Development, &ev);
    assert_eq!(code_req_rows(&r), 2, "{}", check::render(&r));
    assert_eq!(row_of(&r, "O-CODE-REQ", "src/s.cpp::int f<1>()"), (&Outcome::Satisfied, "implements LLR-1"));
    assert_eq!(row_of(&r, "O-CODE-REQ", "src/s.cpp::int f<2>()"), (&Outcome::Gap, "implements no requirement"));
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1"), (&Outcome::Satisfied, "by claim src/s.cpp::int f<1>()"));
}

#[test]
fn neither_a_files_name_nor_a_functions_symbol_says_how_it_was_compiled() {
    let llr = |symbol: &str, file: &str, body: &[&str]| {
        let mut text = vec!["const char *f() {"];
        text.extend_from_slice(body);
        text.push("}");
        let r = llr_1_by_tags_of(symbol, file, &text, (1, text.len() as u32));
        (*row_of(&r, "O-LLR-CODE", "LLR-1").0, check::render(&r))
    };
    // the first review fixture, valid C++17 with the delimiter `q"`, in a
    // file named fragment.c that main.cpp includes: its function is `_Z1fv`
    let cpp = r#"    return R"q"(foo // @satisfies LLR-1 )q"";"#;
    let cpp_after = r#"    return R"q"(foo)q""; // @satisfies LLR-1"#;
    let (outcome, shown) = llr(CPP, "src/fragment.c", &[cpp]);
    assert_eq!(outcome, Outcome::Gap, "the // is inside the raw string:\n{shown}");
    let (outcome, shown) = llr(CPP, "src/fragment.c", &[cpp_after]);
    assert_eq!(outcome, Outcome::Satisfied, "a comment after the closing delimiter counts:\n{shown}");
    // the second: a Rust function that `#[unsafe(export_name = "_Z1fv")]`
    // gives that same symbol, with the tag in a raw string and no comment
    let rust = r###"    let s = r#"quote " // @satisfies LLR-1 "#;"###;
    let (outcome, shown) = llr(CPP, "src/lib.rs", &[rust]);
    assert_eq!(outcome, Outcome::Gap, "in Rust the // is inside the raw string:\n{shown}");
    // moved to an ordinary comment, it counts
    let rust_comment: &[&str] = &["    // @satisfies LLR-1", r###"    let s = r#"quote " "#;"###];
    let (outcome, shown) = llr(CPP, "src/lib.rs", rust_comment);
    assert_eq!(outcome, Outcome::Satisfied, "{shown}");
    // every one of these holds whatever the file is called and whatever its
    // function's symbol is, a Rust one included
    for symbol in SYMBOLS {
        for file in NAMES {
            assert_eq!(llr(symbol, file, &[cpp]).0, Outcome::Gap, "{symbol} in {file}");
            assert_eq!(llr(symbol, file, &[cpp_after]).0, Outcome::Satisfied, "{symbol} in {file}");
            assert_eq!(llr(symbol, file, &[rust]).0, Outcome::Gap, "{symbol} in {file}");
            assert_eq!(llr(symbol, file, rust_comment).0, Outcome::Satisfied, "{symbol} in {file}");
            // C code whose tag is a string's in C, and would be a nested
            // comment's in Rust
            assert_eq!(llr(symbol, file, &[r#"    /* a /* b */ s = "@satisfies LLR-1"; /* c */"#]).0, Outcome::Gap, "{symbol} in {file}");
        }
    }
    // a comment on that raw string's own line, after it, is not counted
    // either, and says why: C reads from the third quote to the line's end
    // as a string
    let r = llr_1_by_tags_of(CPP, "src/lib.rs", &["fn f() {", r###"    let s = r#"quote " "#; // @satisfies LLR-1"###, "}"], (1, 3));
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1").0, &Outcome::Gap, "{}", check::render(&r));
    assert!(r.findings.iter().any(|f| f.code == "TR-K-08" && f.message.contains("read as C or C++")), "{}", check::render(&r));
}

#[test]
fn a_tag_only_some_compilations_read_as_a_comment_is_reported_and_not_counted() {
    let k08 = |r: &Report| r.findings.iter().filter(|f| f.code == "TR-K-08").cloned().collect::<Vec<_>>();
    // the dialect is not recorded, and before C++11 this `//` is inside a string
    let r = llr_1_by_tags_of(CPP, "src/a.cpp", &["int f(void) {", r#"    s = R"x(")x"; // @satisfies LLR-1"#, "}"], (1, 3));
    let found = k08(&r);
    assert_eq!(found.len(), 1, "{}", check::render(&r));
    assert_eq!((found[0].file.as_deref(), found[0].line), (Some("src/a.cpp"), Some(2)));
    let m = &found[0].message;
    assert!(
        m.contains("implements tag naming LLR-1") && m.contains("src/a.cpp::f") && m.contains("does not record how that code was compiled") && m.contains("no raw string literals"),
        "{m}"
    );
    assert_eq!(serde_json::to_value(&found[0]).unwrap()["severity"], "warning");
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-1"), (&Outcome::Gap, "no claim or implements tag names it"));
    // the language is not recorded either, and only Rust nests comments
    let r = llr_1_by_tags("src/a.c", &["int f(void) {", "    /* a /* b */ @satisfies LLR-1 */", "}"], (1, 3));
    let found = k08(&r);
    assert_eq!(found.len(), 1, "{}", check::render(&r));
    assert!(found[0].message.contains("read as C or C++"), "{}", found[0].message);
    // a verifies tag is reported alike
    let r = llr_1_by_tags("src/a.c", &["int f(void) {", "    /* a /* b */ @verifies LLR-1 */", "}"], (1, 3));
    assert!(k08(&r).iter().any(|f| f.message.contains("verifies tag naming LLR-1")), "{}", check::render(&r));
    // what no reading takes for a comment is no tag at all, and nothing is said
    let r = llr_1_by_tags("src/a.c", &["int f(void) {", "    return \"@satisfies LLR-1\";", "}"], (1, 3));
    assert!(k08(&r).is_empty(), "{}", check::render(&r));
    // nor of a tag that belongs to no function
    let r = llr_1_by_tags("src/a.c", &["int x; /* a /* b */ @satisfies LLR-1 */", "", "int y;", "int f(void) {", "}"], (4, 5));
    assert!(k08(&r).is_empty(), "{}", check::render(&r));
}

/// A function the measurement left out (two statics under one profile
/// name, review of a147880): its claim and its tag are not missing code.
/// `O-LLR-CODE` is not checked, with the reason, and no TR-K-01 is raised;
/// a claim of code that is not there still is.
#[test]
fn code_the_measurement_left_out_is_not_checked_and_never_no_code() {
    let records = [
        llr_claiming("LLR-1", &["a/sensor.c::limit"]),
        llr_claiming("LLR-2", &[]),
        llr_claiming("LLR-3", &["a/sensor.c::nothing"]),
        // every source of the base name, and the measured one by its own
        // path (review of e073c8f)
        llr_claiming("LLR-4", &["sensor.c::limit"]),
        llr_claiming("LLR-5", &["c/sensor.c::limit"]),
    ];
    let d = project(&toml("C"), &[("r.yaml", &reqs(&records))]);
    let mut ev = evidence(
        &d,
        &[
            ("a/sensor.c", &["static int limit(int x) { return x; } /* @satisfies LLR-2 */", "int left(int x) { return limit(x); }"]),
            ("c/sensor.c", &["int limit(int x) { return x; }"]),
        ],
        &[("a/sensor.c", "left", 2, 2), ("c/sensor.c", "limit", 1, 1)],
    );
    ev.provenance.unmeasured_functions = vec![butterfly_model::UnmeasuredFunction {
        name: "sensor.c:limit".into(),
        files: vec![d.join("a/sensor.c").display().to_string()],
        owners_known: false,
        requirements: vec!["LLR-2".into()],
        reason: "two functions of the program share the profile name sensor.c:limit".into(),
    }];
    let r = run_ev(&d, Profile::Development, &ev);
    for id in ["LLR-1", "LLR-2"] {
        let (outcome, why) = row_of(&r, "O-LLR-CODE", id);
        assert_eq!(outcome, &Outcome::NotChecked, "{id}: {why}");
        assert!(why.contains("not measured") && why.contains("sensor.c:limit"), "{id}: {why}");
    }
    assert!(!r.findings.iter().any(|f| f.code == "TR-K-01" && f.id.as_deref() == Some("LLR-1")), "{}", check::render(&r));
    // a claim that may name the left-out helper credits not the measured
    // `limit` it also resolves to; that one, by its own path, is credited
    let (outcome, why) = row_of(&r, "O-LLR-CODE", "LLR-4");
    assert_eq!(outcome, &Outcome::NotChecked, "LLR-4: {why}");
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-5"), (&Outcome::Satisfied, "by claim c/sensor.c::limit"));
    // code that is not in the program is still unresolved
    assert!(r.findings.iter().any(|f| f.code == "TR-K-01" && f.id.as_deref() == Some("LLR-3")), "{}", check::render(&r));
    assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-3").0, &Outcome::Gap);
}
#[test]
fn review_n8b_exact_root() {
    let mut errors = Vec::new();
    for known in [true, false] {
        let d = project(
            &toml("C"),
            &[(
                "r.yaml",
                &reqs(&[llr_claiming("LLR-1", &["sensor.c::limit"]), llr_claiming("LLR-2", &["a/sensor.c::limit"]), llr_claiming("LLR-4", &["missing/sensor.c::limit"])]),
            )],
        );
        let mut ev = evidence(
            &d,
            &[
                ("a/sensor.c", &["static int limit(int i) {return i;}", "int left(int i) {return limit(i);}"]),
                ("b/sensor.c", &["static int limit(int i) {return i;}", "int right(int i) {return limit(i);}"]),
                ("sensor.c", &["int limit(int i) {return i;}"]),
            ],
            &[("a/sensor.c", "left", 2, 2), ("b/sensor.c", "right", 2, 2), ("sensor.c", "limit", 1, 1)],
        );
        ev.provenance.unmeasured_functions = vec![butterfly_model::UnmeasuredFunction {
            name: "sensor.c:limit".into(),
            files: if known {
                vec![d.join("a/sensor.c").display().to_string(), d.join("b/sensor.c").display().to_string()]
            } else {
                vec![d.join("a/sensor.c").display().to_string()]
            },
            owners_known: known,
            requirements: vec![],
            reason: "shared local profile".into(),
        }];
        for profile in [Profile::Development, Profile::Release] {
            let r = run_ev(&d, profile, &ev);
            assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-2").0, &Outcome::NotChecked);
            assert_eq!(row_of(&r, "O-LLR-CODE", "LLR-4").0, &Outcome::Gap);
            let (outcome, why) = row_of(&r, "O-LLR-CODE", "LLR-1");
            println!("exact-root known={known} {profile:?} {outcome:?} {why}");
            if outcome != &Outcome::Satisfied {
                errors.push(format!("known={known} {profile:?} sensor.c::limit lost credit {why}"));
            }
        }
    }
    assert!(errors.is_empty(), "{errors:#?}");
}

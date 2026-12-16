// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The trace view (T3): a report joined from the requirements and from the
//! code, with each row's and each function's obligations counted once.

mod common;
use butterfly_model::{Evidence, Function, LineCov, SourceFile};
use butterfly_trace::check::{self, Report};
use butterfly_trace::code::CodeScope;
use butterfly_trace::model::{Outcome, Profile};
use butterfly_trace::view::{self, Claim, Group, How, TagAt, View};
use common::*;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Evidence for sources under `root`: each file with its text, each function
/// as (file, name, first line, last line).
fn evidence(root: &Path, files: &[(&str, Vec<String>)], functions: &[(&str, &str, u32, u32)]) -> Evidence {
    let mut ev = Evidence::default();
    for (i, (rel, text)) in files.iter().enumerate() {
        ev.files.push(SourceFile { id: i, path: root.join(rel).display().to_string(), display: rel.to_string(), text: text.clone(), ..Default::default() });
    }
    for (j, (rel, name, a, b)) in functions.iter().enumerate() {
        let file_id = files.iter().position(|f| f.0 == *rel).expect("a listed file");
        ev.functions.push(Function { id: j, name: name.to_string(), file_id, line_start: *a, line_end: *b, ..Default::default() });
    }
    ev
}

/// The complete fixture's records over examples/c-per-test's limits.c, with
/// the default tags: LLR-LIM-001..003 are claimed and tagged, band_of's
/// tags name LLR-LIM-005 and -006, which no record defines, and
/// bank_angle_ok is tagged with nothing.
fn complete() -> (PathBuf, Report) {
    let fixture = repo().join("crates/trace/tests/fixtures/trace-complete");
    let read = |f: &str| std::fs::read_to_string(fixture.join(f)).unwrap();
    let limits = std::fs::read_to_string(repo().join("examples/c-per-test/src/limits.c")).unwrap();
    let d = project(
        "[trace]\nlevel = \"C\"\nsource_root = \"code\"\n\n[trace.files]\nrequirements = [\"requirements.yaml\"]\ncases = [\"cases.yaml\"]\nprocedures = [\"procedures.yaml\"]\n",
        &[("requirements.yaml", &read("requirements.yaml")), ("cases.yaml", &read("cases.yaml")), ("procedures.yaml", &read("procedures.yaml")), ("code/src/limits.c", &limits)],
    );
    let root = d.join("code").canonicalize().unwrap();
    let ev = evidence(
        &root,
        &[("src/limits.c", limits.lines().map(str::to_string).collect())],
        &[
            ("src/limits.c", "clamp_alt", 6, 10),
            ("src/limits.c", "rate_ok", 13, 17),
            ("src/limits.c", "band_of", 23, 27),
            ("src/limits.c", "bank_angle_ok", 33, 36),
            ("src/limits.c", "fault_name", 39, 46),
        ],
    );
    let r = check::run_on(&load(&d), Profile::Development, Some(&ev)).expect("the source root exists");
    (d, r)
}

/// `[trace]` at level C over every `*.yaml`, with the code under `code/`.
fn rooted(extra: &str) -> String {
    format!("[trace]\nlevel = \"C\"\nsource_root = \"code\"\n\n[trace.files]\nrecords = [\"*.yaml\"]\n{extra}")
}

fn row<'a>(v: &'a View, id: &str) -> &'a view::ReqRow {
    v.rows.iter().find(|w| w.id == id).unwrap_or_else(|| panic!("no row {id}"))
}

fn func<'a>(v: &'a View, item: &str) -> &'a view::FnTrace {
    v.functions.iter().find(|f| f.item == item).unwrap_or_else(|| panic!("no function {item}: {:?}", v.functions.iter().map(|f| &f.item).collect::<Vec<_>>()))
}

/// The (obligation, item) pairs of `obligations`.
fn pairs_of(r: &Report, obligations: &[usize]) -> BTreeSet<(String, String)> {
    obligations.iter().map(|&i| (r.obligations[i].obligation.id().to_string(), r.obligations[i].item.clone())).collect()
}

fn set(v: &[(&str, &str)]) -> BTreeSet<(String, String)> {
    v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

fn ids(r: &Report, records: &[usize]) -> Vec<String> {
    records.iter().map(|&i| r.records[i].id.clone()).collect()
}

#[test]
fn rows_run_down_the_hierarchy_then_the_derived() {
    let (_, r) = complete();
    let v = view::build(&r);
    let order: Vec<(&str, Group, usize)> = v.rows.iter().map(|w| (w.id.as_str(), w.group, w.depth)).collect();
    assert_eq!(
        order,
        vec![
            ("SYS-LIM-001", Group::Hierarchy, 0),
            ("HLR-LIM-001", Group::Hierarchy, 1),
            ("LLR-LIM-001", Group::Hierarchy, 2),
            ("LLR-LIM-002", Group::Hierarchy, 2),
            ("HLR-LIM-002", Group::Hierarchy, 1),
            ("LLR-LIM-004", Group::Hierarchy, 2),
            ("LLR-LIM-003", Group::Derived, 0),
        ]
    );
    assert_eq!(ids(&r, &row(&v, "SYS-LIM-001").down), ["HLR-LIM-001", "HLR-LIM-002"]);
    let up = &row(&v, "LLR-LIM-002").up;
    assert_eq!(up.len(), 1);
    assert_eq!(up[0].id, "HLR-LIM-001");
    assert_eq!(up[0].record.map(|i| r.records[i].id.as_str()), Some("HLR-LIM-001"));
}

#[test]
fn a_row_holds_its_own_obligations_its_cases_its_procedures_and_its_functions() {
    let (_, r) = complete();
    let v = view::build(&r);

    let rate = row(&v, "LLR-LIM-002");
    assert_eq!(ids(&r, &rate.cases), ["TC-LIM-RATE-N", "TC-LIM-RATE-R"]);
    assert_eq!(ids(&r, &rate.procedures), ["TP-LIM-RATE"]);
    assert_eq!(rate.functions.iter().map(|&f| v.functions[f].item.as_str()).collect::<Vec<_>>(), ["src/limits.c::rate_ok"]);
    assert_eq!(
        pairs_of(&r, &rate.obligations),
        set(&[
            ("O-LLR-UP", "LLR-LIM-002"),
            ("O-LLR-CODE", "LLR-LIM-002"),
            ("O-REQ-NORMAL", "LLR-LIM-002"),
            ("O-REQ-ROB", "LLR-LIM-002"),
            ("O-TC-TP", "TC-LIM-RATE-N"),
            ("O-TC-RUN", "TC-LIM-RATE-N"),
            ("O-TC-TP", "TC-LIM-RATE-R"),
            ("O-TC-RUN", "TC-LIM-RATE-R"),
            ("O-TP-CASES", "TP-LIM-RATE"),
            ("O-TP-RUN", "TP-LIM-RATE"),
            ("O-CODE-REQ", "src/limits.c::rate_ok"),
        ])
    );
    // the executions of its procedure that list its cases, in the report's order
    let tests: Vec<&str> = rate.executions.iter().map(|&x| r.executions[x].test.as_str()).collect();
    assert_eq!(tests, ["limits::rate_normal", "limits::rate_robust"]);
    // with no results, the cases' runs and the procedure's are not checked,
    // and the counts say so
    let c = &rate.counts;
    assert_eq!((c.satisfied, c.gap, c.not_checked, c.declared, c.not_applicable), (8, 0, 3, 0, 0), "{c:?}");

    // an HLR's own cases sit in its row, and its LLRs' do not
    let hlr = row(&v, "HLR-LIM-001");
    assert_eq!(ids(&r, &hlr.cases), ["TC-LIM-SET-N", "TC-LIM-SET-R"]);
    assert_eq!(hlr.obligations.len(), 10);
    assert!(hlr.functions.is_empty(), "code implements LLRs, and an HLR's row lists none");

    // a system requirement's row is its one obligation
    assert_eq!(pairs_of(&r, &row(&v, "SYS-LIM-001").obligations), set(&[("O-SYS-DOWN", "SYS-LIM-001")]));

    // a planned LLR's own obligations are not applicable under development
    let planned = row(&v, "LLR-LIM-004");
    for &o in planned.obligations.iter().filter(|&&o| r.obligations[o].item == "LLR-LIM-004") {
        assert_eq!(r.obligations[o].outcome, Outcome::NotApplicable, "{:?}", r.obligations[o]);
    }
    assert!(planned.functions.is_empty() && planned.code.is_empty());
}

#[test]
fn a_function_holds_its_own_obligation_and_its_requirements_rows() {
    let (_, r) = complete();
    let v = view::build(&r);
    assert_eq!(v.functions.len(), 5);

    let rate_ok = func(&v, "src/limits.c::rate_ok");
    assert_eq!(rate_ok.requirements, ["LLR-LIM-002"]);
    assert_eq!(rate_ok.scope, CodeScope::In);
    assert_eq!(rate_ok.lines, (13, 17));
    assert_eq!(rate_ok.file.as_deref(), Some("src/limits.c"));
    // its claim and its tag both land on it
    assert_eq!(rate_ok.edges.len(), 2, "{:?}", rate_ok.edges.iter().map(|&e| &r.edges[e]).collect::<Vec<_>>());
    // the function's own O-CODE-REQ is in its requirement's row, and counted once
    assert_eq!(rate_ok.obligations, row(&v, "LLR-LIM-002").obligations);
    assert_eq!(r.obligations[rate_ok.obligation.unwrap()].outcome, Outcome::Satisfied);

    // tags that name records no one defined: listed, and credit nothing
    let band = func(&v, "src/limits.c::band_of");
    assert!(band.requirements.is_empty());
    let named: BTreeSet<&str> = band.edges.iter().map(|&e| r.edges[e].requirement.as_str()).collect();
    assert_eq!(named, BTreeSet::from(["LLR-LIM-005", "LLR-LIM-006"]));
    assert!(band.edges.iter().all(|&e| r.edges[e].no_credit.is_some()));
    assert_eq!(pairs_of(&r, &band.obligations), set(&[("O-CODE-REQ", "src/limits.c::band_of")]));
    assert_eq!(band.counts.gap, 1);

    // no tag and no claim: its own obligation alone, a gap
    let bank = func(&v, "src/limits.c::bank_angle_ok");
    assert!(bank.edges.is_empty() && bank.requirements.is_empty());
    assert_eq!(r.obligations[bank.obligation.unwrap()].outcome, Outcome::Gap);
}

#[test]
fn the_view_counts_only_what_the_report_holds_and_every_row_once_per_place() {
    let (_, r) = complete();
    let v = view::build(&r);
    for w in &v.rows {
        let c = &w.counts;
        assert_eq!(c.satisfied + c.declared + c.gap + c.not_checked + c.not_applicable, w.obligations.len(), "{}", w.id);
        assert!(w.obligations.windows(2).all(|p| p[0] < p[1]), "{}: sorted and each once", w.id);
    }
    for f in &v.functions {
        let c = &f.counts;
        assert_eq!(c.satisfied + c.declared + c.gap + c.not_checked + c.not_applicable, f.obligations.len(), "{}", f.item);
    }
    // every obligation of every non-retired requirement, case, procedure and
    // analysed function is in some row or some function
    let mut seen: BTreeSet<usize> = v.rows.iter().flat_map(|w| w.obligations.iter().copied()).collect();
    seen.extend(v.functions.iter().flat_map(|f| f.obligations.iter().copied()));
    assert_eq!(seen.len(), r.obligations.len(), "{:?}", (0..r.obligations.len()).filter(|i| !seen.contains(i)).map(|i| &r.obligations[i]).collect::<Vec<_>>());
}

#[test]
fn a_case_shared_by_two_requirements_is_in_both_rows_and_once_in_their_function() {
    let d = project(
        &rooted(""),
        &[
            ("r.yaml", &reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved"), llr("LLR-1", "HLR-1", "implemented"), llr("LLR-2", "HLR-1", "implemented")])),
            ("c.yaml", &cases(&[tc("TC-N", "LLR-1, LLR-2", "normal", "approved")])),
            ("p.yaml", &procs(&[tp("TP-1", &["TC-N"])])),
            ("code/f.c", "/* @satisfies LLR-1 */\n/* @satisfies LLR-2 */\nint f(void) {\n  return 0;\n}\n"),
        ],
    );
    let root = d.join("code").canonicalize().unwrap();
    let ev = evidence(
        &root,
        &[("f.c", vec!["/* @satisfies LLR-1 */".into(), "/* @satisfies LLR-2 */".into(), "int f(void) {".into(), "  return 0;".into(), "}".into()])],
        &[("f.c", "f", 3, 5)],
    );
    let r = check::run_on(&load(&d), Profile::Development, Some(&ev)).expect("root");
    let v = view::build(&r);
    let (one, two) = (row(&v, "LLR-1"), row(&v, "LLR-2"));
    assert_eq!(ids(&r, &one.cases), ["TC-N"]);
    assert_eq!(ids(&r, &two.cases), ["TC-N"]);
    let case_rows: BTreeSet<usize> = one.obligations.iter().copied().filter(|&o| r.obligations[o].item == "TC-N").collect();
    assert_eq!(case_rows.len(), 2);
    assert!(case_rows.iter().all(|o| two.obligations.contains(o)), "the case's obligations are in both rows");

    let f = func(&v, "f.c::f");
    assert_eq!(f.requirements, ["LLR-1", "LLR-2"]);
    let union: BTreeSet<usize> = one.obligations.iter().chain(&two.obligations).copied().collect();
    assert_eq!(f.obligations, union.into_iter().collect::<Vec<_>>(), "each obligation once, the shared case's included");
}

#[test]
fn an_ambiguous_claim_is_listed_beside_each_function_it_could_mean_and_credits_none() {
    let d = project(
        &rooted("\n[trace.tags]\nimplements = []\n"),
        &[
            ("r.yaml", &reqs(&[format!("{}    traceability:\n      code: [x.c::f]\n", llr("LLR-1", "HLR-X", "implemented"))])),
            ("code/a/x.c", "int f(void) { return 0; }\n"),
            ("code/b/x.c", "int f(void) { return 1; }\n"),
        ],
    );
    let root = d.join("code").canonicalize().unwrap();
    let ev =
        evidence(&root, &[("a/x.c", vec!["int f(void) { return 0; }".into()]), ("b/x.c", vec!["int f(void) { return 1; }".into()])], &[("a/x.c", "f", 1, 1), ("b/x.c", "f", 1, 1)]);
    let r = check::run_on(&load(&d), Profile::Development, Some(&ev)).expect("root");
    let v = view::build(&r);
    for item in ["a/x.c::f", "b/x.c::f"] {
        let f = func(&v, item);
        assert_eq!(f.ambiguous.len(), 1, "{item}");
        assert!(f.edges.is_empty() && f.requirements.is_empty(), "{item}: an ambiguous claim credits nothing");
    }
    let llr = row(&v, "LLR-1");
    assert_eq!(llr.code.len(), 1, "the claim is listed on its requirement");
    assert!(llr.functions.is_empty());
    // its parent is not defined: it is unparented, and says so
    assert_eq!((llr.group, llr.depth), (Group::Unparented, 0));
    assert_eq!(llr.up[0].record, None);
}

#[test]
fn a_retired_record_is_no_row_and_no_case_and_a_draft_case_is_listed() {
    // `obsolete` is one of the default retired statuses
    let retired = tc("TC-OLD", "LLR-1", "normal", "obsolete");
    let d = project(
        &toml("C"),
        &[
            ("r.yaml", &reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved"), llr("LLR-1", "HLR-1", "implemented"), llr("LLR-9", "HLR-1", "obsolete")])),
            ("c.yaml", &cases(&[tc("TC-N", "LLR-1", "normal", "draft"), retired])),
        ],
    );
    let r = run(&d, Profile::Development);
    let v = view::build(&r);
    assert!(v.rows.iter().all(|w| w.id != "LLR-9"), "a retired requirement is a tombstone");
    assert_eq!(ids(&r, &row(&v, "HLR-1").down), ["LLR-1"]);
    assert_eq!(ids(&r, &row(&v, "LLR-1").cases), ["TC-N"], "the draft case is listed; the retired one is not");
    // no evidence: no function, and the view says nothing of code
    assert!(v.functions.is_empty());
}

#[test]
fn the_report_and_what_a_sidecar_records_are_unchanged_by_the_view() {
    let (_, r) = complete();
    assert_eq!(r.functions.len(), 5, "the report carries the analysed functions for the view");
    let json = serde_json::to_value(&r).unwrap();
    assert!(json.get("functions").is_none(), "but never writes them: {:?}", json.as_object().unwrap().keys().collect::<Vec<_>>());

    let v = serde_json::to_value(view::build(&r)).unwrap();
    assert_eq!(v["schema"], view::VIEW_SCHEMA);
    let f = &v["functions"][1];
    for key in ["item", "functionId", "fileId", "file", "scope", "lines", "obligation", "edges", "requirements", "obligations", "counts"] {
        assert!(f.get(key).is_some(), "{key} in {f}");
    }
    assert_eq!(f["scope"], "in");
    assert_eq!(v["rows"][0]["group"], "hierarchy");
    assert_eq!(v["rows"][0]["counts"]["notChecked"], 0);
}

#[test]
fn under_a_retired_parent_a_requirement_is_unparented_with_what_is_developed_from_it() {
    let d = project(
        &toml("C"),
        &[(
            "r.yaml",
            &reqs(&[
                llr("LLR-1", "HLR-1", "implemented"),
                sys("SYS-OLD").replace("status: approved", "status: obsolete"),
                hlr("HLR-1", "SYS-OLD", "approved"),
                sys("SYS-2"),
                hlr("HLR-2", "SYS-2", "approved"),
            ]),
        )],
    );
    let r = run(&d, Profile::Development);
    let v = view::build(&r);
    let order: Vec<(&str, Group, usize)> = v.rows.iter().map(|w| (w.id.as_str(), w.group, w.depth)).collect();
    // the LLR is written first, and still sits under its HLR
    assert_eq!(order, vec![("SYS-2", Group::Hierarchy, 0), ("HLR-2", Group::Hierarchy, 1), ("HLR-1", Group::Unparented, 0), ("LLR-1", Group::Unparented, 1)]);
    let up = &row(&v, "HLR-1").up;
    assert_eq!((up[0].id.as_str(), up[0].record), ("SYS-OLD", None), "a retired parent is named, and is no record to open");
}

/// A function is credited only as its `O-CODE-REQ` credits it: with an
/// active low-level requirement. A tag naming a high-level requirement, a
/// planned or a draft one is listed on the function and on the requirement,
/// and credits neither: the high-level requirement's row does not take in
/// the function, and the function is among those implementing none.
#[test]
fn a_link_to_anything_but_an_active_low_level_requirement_credits_no_function() {
    let src = "/* @satisfies HLR-1 */\nint f(void) { return 0; }\n/* @satisfies LLR-P */\nint g(void) { return 1; }\n/* @satisfies LLR-D */\nint h(void) { return 2; }\n/* @satisfies LLR-1 */\nint k(void) { return 3; }\n";
    let d = project(
        &rooted(""),
        &[
            (
                "r.yaml",
                &reqs(&[
                    sys("SYS-1"),
                    hlr("HLR-1", "SYS-1", "approved"),
                    llr("LLR-1", "HLR-1", "implemented"),
                    llr("LLR-P", "HLR-1", "planned"),
                    llr("LLR-D", "HLR-1", "proposed"),
                ]),
            ),
            ("code/x.c", src),
        ],
    );
    let root = d.join("code").canonicalize().unwrap();
    let ev = evidence(&root, &[("x.c", src.lines().map(str::to_string).collect())], &[("x.c", "f", 2, 2), ("x.c", "g", 4, 4), ("x.c", "h", 6, 6), ("x.c", "k", 8, 8)]);
    let r = check::run_on(&load(&d), Profile::Development, Some(&ev)).expect("root");
    let v = view::build(&r);
    for (item, linked) in [("x.c::f", "HLR-1"), ("x.c::g", "LLR-P"), ("x.c::h", "LLR-D")] {
        let f = func(&v, item);
        assert!(f.requirements.is_empty(), "{item} is credited with nothing: {:?}", f.requirements);
        assert_eq!(f.edges.iter().map(|&e| r.edges[e].requirement.as_str()).collect::<Vec<_>>(), [linked], "{item}: its link is listed");
        assert_eq!(r.obligations[f.obligation.unwrap()].outcome, Outcome::Gap, "{item}: as O-CODE-REQ says");
        let w = row(&v, linked);
        assert_eq!(w.code.len(), 1, "{linked}: the link is listed on the requirement");
        assert!(w.functions.is_empty(), "{linked}: and no function is credited with it");
        assert!(!pairs_of(&r, &w.obligations).iter().any(|(o, _)| o == "O-CODE-REQ"), "{linked}: nor its code obligation counted in the row");
    }
    let k = func(&v, "x.c::k");
    assert_eq!(k.requirements, ["LLR-1"]);
    assert_eq!(row(&v, "LLR-1").functions.len(), 1);
}

/// A parent of the wrong kind is no parent: the row is unparented, as the
/// obligations take it, and its `up` names the ID with no record to open.
#[test]
fn a_parent_of_the_wrong_kind_is_named_and_is_no_record() {
    let d =
        project(&toml("C"), &[("r.yaml", &reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved"), llr("LLR-1", "HLR-1", "implemented"), hlr("HLR-ODD", "LLR-1", "approved")]))]);
    let r = run(&d, Profile::Development);
    let v = view::build(&r);
    let odd = row(&v, "HLR-ODD");
    assert_eq!((odd.group, odd.depth), (Group::Unparented, 0));
    assert_eq!((odd.up[0].id.as_str(), odd.up[0].record), ("LLR-1", None));
    assert!(row(&v, "LLR-1").up[0].record.is_some(), "a parent of the right kind is a record");
}

/// The sensor example's shape, with tags of the project's own pattern,
/// which the ingest does not read: the trace's links place each
/// requirement's lines in a function, and nothing else does.
#[test]
fn each_requirement_claims_the_lines_its_crediting_links_place_and_no_others() {
    // After an include the apparent name may be a macro. Put the
    // whole-function tag between the complete signature and the body.
    let src = [
        "#include <stdint.h>",                                             // 1
        "",                                                                // 2
        "enum { SAFE = 0, ACTIVE = 1 };",                                  // 3
        "static int32_t enter_safe_state(void) /* IMPLEMENTS LLR-S-04 */", // 4: on the function
        "{",                                                               // 5
        "    return SAFE;",                                                // 6
        "}",                                                               // 7
        "",                                                                // 8
        "int32_t process_reading(int32_t value) {",                        // 9
        "    if (value < 0) {",                                            // 10
        "        return enter_safe_state();  /* IMPLEMENTS LLR-S-01 */",   // 11: its own line
        "    }  /* CHECKS LLR-S-01 */",                                    // 12: verifies, places nothing
        "    /* IMPLEMENTS LLR-S-03 */",                                   // 13: a line of its own
        "    return ACTIVE;",                                              // 14: what 13 is about
        "}",                                                               // 15
    ];
    let claimed = |id: &str| format!("{}    traceability:\n      code: [s.c::process_reading]\n", llr(id, "HLR-S", "implemented"));
    let d = project(
        &rooted("\n[trace.tags]\nimplements = ['IMPLEMENTS\\s+([A-Z0-9-]+)']\nverifies = ['CHECKS\\s+([A-Z0-9-]+)']\n"),
        &[
            (
                "r.yaml",
                &reqs(&[
                    sys("SYS-S"),
                    hlr("HLR-S", "SYS-S", "approved"),
                    claimed("LLR-S-01"),
                    claimed("LLR-S-02"),
                    llr("LLR-S-03", "HLR-S", "implemented"),
                    llr("LLR-S-04", "HLR-S", "implemented"),
                ]),
            ),
            ("code/s.c", &(src.join("\n") + "\n")),
        ],
    );
    let root = d.join("code").canonicalize().unwrap();
    let mut ev = evidence(&root, &[("s.c", src.iter().map(|l| l.to_string()).collect())], &[("s.c", "enter_safe_state", 5, 7), ("s.c", "process_reading", 9, 15)]);
    // the compiler emitted code for every line but the blank, the comment and the declarations
    ev.files[0].lines = (1..=15).map(|ln| LineCov { count: (![1, 2, 3, 4, 8, 13].contains(&ln)).then_some(1) }).collect();
    let r = check::run_on(&load(&d), Profile::Development, Some(&ev)).expect("root");

    let v = view::build_with(&r, Some(&ev));
    let f = func(&v, "s.c::process_reading");
    assert_eq!(f.requirements, ["LLR-S-01", "LLR-S-02", "LLR-S-03"], "{:?}", f.requirements);
    let want = |lines: &[u32], how: How| Claim { lines: lines.to_vec(), how };
    // its tag places it on line 11, whatever the record names
    assert_eq!(f.claims["LLR-S-01"], want(&[11], How::Tags { tags: vec![TagAt { line: 11, at: 11 }] }));
    // a record alone: the function's instrumented lines
    assert_eq!(f.claims["LLR-S-02"], want(&[9, 10, 11, 12, 14, 15], How::Record));
    // a tag on a comment line of its own is about the code under it, as the
    // ingest places it
    assert_eq!(f.claims["LLR-S-03"], want(&[14], How::Tags { tags: vec![TagAt { line: 13, at: 14 }] }));
    let g = func(&v, "s.c::enter_safe_state");
    assert_eq!(g.claims["LLR-S-04"], want(&[5, 6, 7], How::Function));
    // and only where the view is given the evidence
    assert!(view::build(&r).functions.iter().all(|f| f.claims.is_empty()));
    let json = serde_json::to_value(&v).unwrap();
    let fj = json["functions"].as_array().unwrap().iter().find(|x| x["item"] == "s.c::process_reading").unwrap();
    assert_eq!(fj["claims"]["LLR-S-03"], serde_json::json!({ "lines": [14], "how": { "kind": "tags", "tags": [{ "line": 13, "at": 14 }] } }));
    assert_eq!(fj["claims"]["LLR-S-02"]["how"], serde_json::json!({ "kind": "record" }));
}

#[test]
fn a_row_lists_each_case_and_child_once_and_no_run_of_a_case_its_procedure_does_not_implement() {
    let (_, mut r) = complete();
    let rec = |r: &mut Report, id: &str| r.records.iter().position(|x| x.id == id).unwrap_or_else(|| panic!("no record {id}"));
    // a case naming its requirement twice, a requirement its parent twice
    let k = rec(&mut r, "TC-LIM-RATE-N");
    let again = r.records[k].verifies[0].clone();
    r.records[k].verifies.push(again);
    let k = rec(&mut r, "LLR-LIM-002");
    let again = r.records[k].parents[0].clone();
    r.records[k].parents.push(again);
    // the procedure no longer implements the robust case its execution runs
    // (TR-L-07): that run is no run of the case (#35 review)
    let k = rec(&mut r, "TP-LIM-RATE");
    r.records[k].implements.retain(|c| c.id != "TC-LIM-RATE-R");
    let v = view::build(&r);

    let rate = row(&v, "LLR-LIM-002");
    assert_eq!(ids(&r, &rate.cases), ["TC-LIM-RATE-N", "TC-LIM-RATE-R"]);
    let tests: Vec<&str> = rate.executions.iter().map(|&x| r.executions[x].test.as_str()).collect();
    assert_eq!(tests, ["limits::rate_normal"]);
    let hlr = row(&v, "HLR-LIM-001");
    let down = ids(&r, &hlr.down);
    assert_eq!(down.iter().filter(|d| *d == "LLR-LIM-002").count(), 1, "{down:?}");
    assert_eq!(rate.up.iter().map(|u| u.id.as_str()).collect::<Vec<_>>(), ["HLR-LIM-001"], "each parent once");
}

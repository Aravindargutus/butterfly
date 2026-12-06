// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! LLVM and object-trace MC/DC of one decision that disagree give a caveat
//! (object-mcdc-cli-and-viewer.md §8, BF-OMCDC-070).

mod common;

use butterfly_ingest::object_mcdc::disagreements;
use butterfly_model::object_mcdc as m;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The source root ingest was given.
/// Each evidence file's identity as ingest resolves it: the recorded path
/// relative to the source root `/src root`, or none outside it.
fn resolved(ev: &butterfly_model::Evidence) -> HashMap<String, PathBuf> {
    ev.files.iter().filter_map(|f| Some((f.path.clone(), Path::new(&f.path).strip_prefix("/src root").ok()?.to_path_buf()))).collect()
}

/// An LLVM record of `a && b`: each condition's (line, start column, end
/// column one past its last byte, `None` when the export gave no region),
/// and the decision's end.
fn llvm_spans(proven: [bool; 2], spans: [(u32, u32, Option<u32>); 2], end: (u32, u32)) -> butterfly_model::Decision {
    let cond = |index: usize, (line, col, e): (u32, u32, Option<u32>), independence_covered: bool| butterfly_model::Condition {
        index,
        line,
        col,
        end: e.map(|e| (line, e)),
        true_count: 1,
        false_count: 1,
        independence_covered,
        pair: None,
    };
    butterfly_model::Decision {
        line: spans[0].0,
        col: spans[0].1,
        line_end: end.0,
        col_end: end.1,
        conditions: vec![cond(0, spans[0], proven[0]), cond(1, spans[1], proven[1])],
        mcdc_covered: proven[0] && proven[1],
        ..Default::default()
    }
}

/// The LLVM record of the declared decision: conditions 28:8-12 and
/// 28:17-22 (inclusive), so regions ending at 13 and 23.
fn llvm(proven: [bool; 2]) -> butterfly_model::Decision {
    llvm_spans(proven, [(28, 8, Some(13)), (28, 17, Some(23))], (28, 23))
}

fn section(proven: [bool; 2]) -> m::ObjectMcdc {
    let result = |c: usize, p: bool| m::ConditionResult { form: "masking".into(), condition: c, result: if p { m::Outcome::Proven } else { m::Outcome::Unproven } };
    let mut o: m::ObjectMcdc = serde_json::from_value(serde_json::json!({
        "policy": {"source": "object-trace", "form": "masking", "scope": "declared", "justifications": [], "testImageEquivalence": false},
        "campaign": {"invocation": "", "elfSha256": "", "decisionsSha256": "", "declaredSetSha256": "", "planSha256": "", "campaignSha256": "", "manifestSha256": "", "resultsSha256": "", "decoderVersion": "", "decoderSha256": "", "optLevel": "0", "optLevelFrom": "", "archiveIndexSha256": ""},
        "exclusions": [], "boots": [], "decisions": [], "ignoredFiles": [],
        "deciding": {"numerator": 0, "denominator": 0, "conditionallyWitnessed": 0}, "caveats": []
    }))
    .unwrap();
    o.decisions.push(m::Decision {
        id: "in_range#if".into(),
        file: "monarch/src/main.rs".into(),
        text: "a && b".into(),
        conditions: vec![m::Condition { index: 0, line: 28, cols: (8, 12) }, m::Condition { index: 1, line: 28, cols: (17, 22) }],
        function_id: None,
        anchor: None,
        refused: None,
        relied_on: vec![],
        copies: vec![],
        evaluations: vec![],
        results: vec![result(0, proven[0]), result(1, proven[1])],
    });
    o
}

fn evidence(decision: butterfly_model::Decision) -> butterfly_model::Evidence {
    evidence_in(&["/src root/monarch/src/main.rs"], vec![decision])
}

/// Evidence with one function per path, each holding the given decisions
/// (all in the first).
fn evidence_in(paths: &[&str], decisions: Vec<butterfly_model::Decision>) -> butterfly_model::Evidence {
    let mut files = Vec::new();
    let mut funcs = Vec::new();
    for (i, p) in paths.iter().enumerate() {
        let mut f = common::file(&["fn in_range() {}"], &[Some(1)]);
        f.path = p.to_string();
        f.display = p.trim_start_matches("/src root/").to_string();
        f.function_ids = vec![i];
        let mut func = common::function(i, "in_range", 1, 1);
        func.file_id = i;
        if i == 0 {
            func.decisions = decisions.clone();
        }
        files.push(f);
        funcs.push(func);
    }
    common::evidence(files, funcs)
}

#[test]
fn the_same_decision_proven_differently_by_the_two_sources_is_a_caveat() {
    // LLVM proves only the first condition; the trace proves both.
    let c = {
        let ev = evidence(llvm([true, false]));
        disagreements(&ev, &section([true, true]), &resolved(&ev))
    };
    assert_eq!(c.len(), 1, "{c:?}");
    assert!(
        c[0].starts_with("mcdc-disagreement: decision in_range#if at monarch/src/main.rs:28")
            && c[0].contains("LLVM proves condition(s) [1]")
            && c[0].contains("proves [1, 2]")
            && c[0].contains("differ on condition(s) [2]"),
        "{}",
        c[0]
    );
    // Agreement is not.
    assert!({
        let ev = evidence(llvm([true, true]));
        disagreements(&ev, &section([true, true]), &resolved(&ev))
    }
    .is_empty());
}

/// Identity before disagreement (review of 8c0fbef, A11.5): a record that is
/// not the declared decision, or that cannot be told apart, asserts nothing.
#[test]
fn only_a_decision_matched_span_for_span_can_disagree() {
    let object = section([true, true]);
    let none = |ev: butterfly_model::Evidence, why: &str| {
        let c = disagreements(&ev, &object, &resolved(&ev));
        assert!(c.is_empty(), "{why}: {c:?}");
    };
    // Condition two at line 77 in the LLVM record, its first condition matching.
    none(evidence(llvm_spans([true, false], [(28, 8, Some(13)), (77, 17, Some(23))], (77, 23))), "condition two moved");
    // Only the decision's end column differs.
    none(evidence(llvm_spans([true, false], [(28, 8, Some(13)), (28, 17, Some(23))], (28, 24))), "decision end column");
    // Only condition two's end column differs (and the decision's with it).
    none(evidence(llvm_spans([true, false], [(28, 8, Some(13)), (28, 17, Some(24))], (28, 24))), "condition two's end");
    // Only the first condition's end column differs (review of d61be5e).
    none(evidence(llvm_spans([true, false], [(28, 8, Some(14)), (28, 17, Some(23))], (28, 23))), "condition one's end");
    // Only condition two's start differs.
    none(evidence(llvm_spans([true, false], [(28, 8, Some(13)), (28, 18, Some(23))], (28, 23))), "start column");
    // A condition whose region the export did not give: its span is unknown.
    none(evidence(llvm_spans([true, false], [(28, 8, None), (28, 17, Some(23))], (28, 23))), "unknown end");
    // Another package's file whose path ends with the declared one (review
    // of 5404fcd): only `other-package/monarch/src/main.rs` holds the LLVM
    // record; it is not the declared file.
    none(evidence_in(&["/src root/other-package/monarch/src/main.rs"], vec![llvm([true, false])]), "other package");
    // Equal relative paths from two other roots: neither is under this one.
    none(evidence_in(&["/a/monarch/src/main.rs", "/b/monarch/src/main.rs"], vec![llvm([true, false])]), "two files");
    // A file ingest did not resolve inside the root (no source root, outside
    // it, or other hard links) has no identity: nothing is asserted.
    assert!(disagreements(&evidence(llvm([true, false])), &object, &HashMap::new()).is_empty());
    // Two LLVM records with the same spans: ambiguous.
    none(evidence_in(&["/src root/monarch/src/main.rs"], vec![llvm([true, false]), llvm([true, false])]), "two records");
    // A record with a different condition count.
    let mut three = llvm([true, false]);
    three.conditions.push(butterfly_model::Condition { end: None, index: 2, line: 28, col: 20, true_count: 1, false_count: 1, independence_covered: false, pair: None });
    none(evidence(three), "condition count");
    // The section is unchanged: both records stay as they were.
    assert_eq!(object.decisions[0].results, section([true, true]).decisions[0].results);
}

/// Given the identity ingest resolved for each spelling, an absolute and a
/// relative name for the same in-root file each give the caveat, and a file
/// with no identity gives none (review of be8cc98). How ingest resolves the
/// identities -- in the root, outside it under --allow-external-source,
/// hard-linked -- is tested on real files in the ingest crate
/// (`a_source_has_an_identity_only_as_read_inside_the_root_it_was_given`).
#[test]
fn the_file_is_identified_as_ingest_resolved_it() {
    let object = section([true, true]);
    for spelling in ["/src root/monarch/src/main.rs", "monarch/src/main.rs", "./monarch/src/main.rs"] {
        let ev = evidence_in(&[spelling], vec![llvm([true, false])]);
        let identity: HashMap<String, PathBuf> = [(spelling.to_string(), PathBuf::from("monarch/src/main.rs"))].into();
        let c = disagreements(&ev, &object, &identity);
        assert_eq!(c.len(), 1, "{spelling}: {c:?}");
        assert!(c[0].contains("differ on condition(s) [2]"), "{}", c[0]);
    }
    // Outside the root: ingest records no identity for it.
    let ev = evidence_in(&["/elsewhere/monarch/src/main.rs"], vec![llvm([true, false])]);
    assert!(disagreements(&ev, &object, &HashMap::new()).is_empty());
}

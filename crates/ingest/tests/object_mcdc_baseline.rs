// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `check --no-regression` with object-code MC/DC (object-mcdc-cli-and-viewer.md
//! §8, BF-OMCDC-076): only the source the policy selects can regress; a
//! changed policy or a removed declared decision is a breach; a different
//! schema, an added decision or another declared-set digest is disclosed.

mod common;

use butterfly_ingest::gate::{comparison_notes, regressions};
use butterfly_model::object_mcdc as m;
use butterfly_model::{Evidence, Resolutions};

fn policy(source: &str) -> m::Policy {
    m::Policy { source: source.into(), form: "masking".into(), scope: "declared".into(), justifications: vec![], test_image_equivalence: false, threshold: Some(90.0) }
}

/// An object section deciding `proven`/2 for each listed decision id.
fn section(source: &str, decisions: &[(&str, usize)], set: &str) -> m::ObjectMcdc {
    let mut o: m::ObjectMcdc = serde_json::from_value(serde_json::json!({
        "policy": policy(source),
        "campaign": {"invocation": "", "elfSha256": "", "decisionsSha256": "", "declaredSetSha256": set, "planSha256": "", "campaignSha256": "", "manifestSha256": "", "resultsSha256": "", "decoderVersion": "", "decoderSha256": "", "optLevel": "0", "optLevelFrom": "", "archiveIndexSha256": ""},
        "exclusions": [], "boots": [], "decisions": [], "ignoredFiles": [],
        "deciding": {"numerator": 0, "denominator": 0, "conditionallyWitnessed": 0}, "caveats": []
    }))
    .unwrap();
    for (id, proven) in decisions {
        let results =
            (0..2).map(|c| m::ConditionResult { form: "masking".into(), condition: c, result: if c < *proven { m::Outcome::Proven } else { m::Outcome::Unproven } }).collect();
        o.decisions.push(m::Decision {
            id: id.to_string(),
            file: "src/main.rs".into(),
            text: "a && b".into(),
            conditions: vec![m::Condition { index: 0, line: 1, cols: (1, 1) }, m::Condition { index: 1, line: 1, cols: (6, 6) }],
            function_id: None,
            anchor: None,
            refused: None,
            relied_on: vec![],
            copies: vec![],
            evaluations: vec![],
            results,
        });
    }
    o.deciding = o.deciding_of();
    o
}

/// Evidence with an LLVM decision proving `llvm` of 2 conditions, and the
/// object section under the policy selecting `source`.
fn evidence(source: &str, llvm: usize, object: m::ObjectMcdc) -> Evidence {
    let f = common::file(&["fn f() {}"], &[Some(1)]);
    let mut func = common::function(0, "f", 1, 1);
    let cond = |index: usize| butterfly_model::Condition {
        end: None,
        index,
        line: 1,
        col: 1 + 5 * index as u32,
        true_count: 1,
        false_count: 1,
        independence_covered: index < llvm,
        pair: None,
    };
    func.decisions = vec![butterfly_model::Decision { line: 1, col: 1, line_end: 1, col_end: 7, conditions: vec![cond(0), cond(1)], ..Default::default() }];
    let mut ev = common::evidence(vec![f], vec![func]);
    ev.schema = butterfly_model::SCHEMA.into();
    ev.mcdc_policy = Some(policy(source));
    ev.object_mcdc = Some(object);
    ev
}

fn kinds(now: &Evidence, prior: &Evidence) -> Vec<String> {
    let r = Resolutions::default();
    regressions(now, &r, prior, &r).into_iter().map(|b| b.kind).collect()
}

fn notes(now: &Evidence, prior: &Evidence) -> Vec<String> {
    let r = Resolutions::default();
    comparison_notes(now, &r, prior, &r)
}

/// Source ownership in both directions (review of 8c0fbef, A11.4).
#[test]
fn only_the_selected_source_can_regress() {
    let obj = || section("object-trace", &[("d", 2)], "s");
    // Object selected, object 2/2 both times, LLVM 2/2 -> 0/2: informational.
    let (prior, now) = (evidence("object-trace", 2, obj()), evidence("object-trace", 0, obj()));
    assert!(kinds(&now, &prior).is_empty(), "{:?}", kinds(&now, &prior));
    assert!(notes(&now, &prior).iter().any(|n| n.starts_with("LLVM MC/DC fell") && n.contains("informational")), "{:?}", notes(&now, &prior));
    // Object selected, object 2/2 -> 1/2, LLVM unchanged: a regression.
    let now = evidence("object-trace", 2, section("object-trace", &[("d", 1)], "s"));
    let prior = evidence("object-trace", 2, obj());
    assert_eq!(kinds(&now, &prior), ["regression-mcdc-object"]);
    // LLVM selected: LLVM 2/2 -> 0/2 regresses, object unchanged.
    let llvm_obj = |p| section("llvm", &[("d", p)], "s");
    assert_eq!(kinds(&evidence("llvm", 0, llvm_obj(2)), &evidence("llvm", 2, llvm_obj(2))), ["regression-mcdc"]);
    // LLVM selected: object 2/2 -> 1/2 with LLVM unchanged is informational.
    let (now, prior) = (evidence("llvm", 2, llvm_obj(1)), evidence("llvm", 2, llvm_obj(2)));
    assert!(kinds(&now, &prior).is_empty(), "{:?}", kinds(&now, &prior));
    assert!(notes(&now, &prior).iter().any(|n| n.starts_with("object-trace MC/DC fell") && n.contains("informational")), "{:?}", notes(&now, &prior));
}

/// Identity before numbers (review of 8c0fbef, A11.2-A11.3).
#[test]
fn schema_policy_and_declared_set_changes_are_named() {
    let ev = |set: &str, ids: &[(&str, usize)]| evidence("object-trace", 2, section("object-trace", ids, set));
    // Identical evidence: nothing.
    let a = ev("s1", &[("d", 2)]);
    assert!(kinds(&a, &a).is_empty() && notes(&a, &a).is_empty());
    // Another schema: disclosed, in both directions, no breach of its own.
    let mut v1 = a.clone();
    v1.schema = butterfly_model::SCHEMA_V1.into();
    for (now, prior) in [(&a, &v1), (&v1, &a)] {
        assert!(notes(now, prior).iter().any(|n| n.starts_with("the evidence schema differs")), "{:?}", notes(now, prior));
    }
    assert!(kinds(&a, &v1).is_empty());
    // A changed policy (form, source or threshold) is a breach.
    for change in [|p: &mut m::Policy| p.form = "unique-cause".into(), |p: &mut m::Policy| p.source = "llvm".into(), |p: &mut m::Policy| p.threshold = Some(50.0)] {
        let mut b = a.clone();
        change(b.mcdc_policy.as_mut().unwrap());
        assert!(kinds(&b, &a).contains(&"regression-policy".to_string()), "{:?}", kinds(&b, &a));
    }
    // The same IDs under another declared-set digest: disclosed, numbers unchanged.
    let b = ev("s2", &[("d", 2)]);
    assert!(kinds(&b, &a).is_empty());
    assert!(notes(&b, &a).iter().any(|n| n.contains("declared object-trace set differs") && n.contains("the same decision IDs")), "{:?}", notes(&b, &a));
    // A removed decision is a breach naming it, even when the fraction rose.
    let prior = ev("s1", &[("d", 1), ("gone", 0)]);
    let now = ev("s2", &[("d", 2)]);
    let r = Resolutions::default();
    let br = regressions(&now, &r, &prior, &r);
    assert!(br.iter().any(|b| b.kind == "regression-declared-set" && b.message.contains("gone")), "{br:?}");
    // An added decision is disclosed.
    let now = ev("s3", &[("d", 2), ("new", 2)]);
    assert!(notes(&now, &a).iter().any(|n| n.contains("added") && n.contains("new")), "{:?}", notes(&now, &a));
}

/// An LLVM record that could not be placed judges only an LLVM verdict
/// (review of d61be5e): under the object policy it is a note.
#[test]
fn unplaced_llvm_records_judge_only_an_llvm_verdict() {
    let obj = || section("object-trace", &[("d", 2)], "s");
    let prior = evidence("object-trace", 2, obj());
    let mut now = evidence("object-trace", 2, obj());
    now.summary.decisions_unplaced = 1;
    assert!(kinds(&now, &prior).is_empty(), "{:?}", kinds(&now, &prior));
    assert!(notes(&now, &prior).iter().any(|n| n.contains("could not be placed") && n.contains("informational")), "{:?}", notes(&now, &prior));
    // Under the LLVM policy it still keeps non-regression from being attested.
    let llvm = |p| section("llvm", &[("d", p)], "s");
    let prior = evidence("llvm", 2, llvm(2));
    let mut now = evidence("llvm", 2, llvm(2));
    now.summary.decisions_unplaced = 1;
    assert_eq!(kinds(&now, &prior), ["mcdc-incomplete"]);
}

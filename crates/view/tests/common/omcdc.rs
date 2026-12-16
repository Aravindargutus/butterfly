// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Object-code MC/DC evidence for the report and the viewer
//! (object-mcdc-cli-and-viewer.md §5, §9; review checklist B1-B3).
//!
//! One Rust function, `guard`, whose `a && b` LLVM proves in full, and three
//! object-trace sections over it:
//!
//! - **mixed**: LLVM 2/2, object trace 1/2 under masking, the saved policy
//!   object-trace at 90%: every deciding display shows "1/2 (50%), failed
//!   against 90% (butterfly.toml)";
//! - **image G**: two compiled copies, each with a pair for both conditions,
//!   and an inventory that relied on an exclusion: 0/2, with 2 conditionally
//!   witnessed beside it, never inside it; not anchored to one function;
//! - **states**: the mixed section plus a decision refused at mapping, a
//!   start in which the copy never ran, one in which it was contradicted, and
//!   an incomplete evaluation, so the four states can be told apart.
//!
//! Each is real evidence: it passes `Evidence::validate` (which re-derives
//! every pair, result and the fraction) and the summary derivation. The
//! viewer's tests read the same documents, written to tests/fixtures by
//! `object_mcdc_fixtures_are_the_committed_documents`.

#![allow(dead_code)]

use butterfly_model::object_mcdc::{
    Boot, Campaign, Check, Checks, Condition, Configuration, Copy, CopyBoot, Deciding, Decision, EvalRef, Evaluation, Exclusion, ObjectMcdc, Point, Policy, Refusal, Value, Witness,
};
use butterfly_model::{Block, BlockKind, Complexity, Evidence, Function, Instr, LineCov, ObjectFn, Provenance, SourceFile, Status, Summary, SCHEMA};
use std::collections::BTreeMap;

pub const BASE: u64 = 0x4008_0000;

fn chk(state: &str, count: u64) -> Check {
    Check { state: state.into(), count, reason: (state != "passed").then(|| format!("{state} in the fixture")) }
}

fn eval(run: &str, ordinal: u32, test: &str, copy: &str, at: u64, values: [Value; 2], outcome: bool) -> Evaluation {
    Evaluation {
        id: EvalRef { run_id: run.into(), copy: copy.into(), records: (at, at + 3) },
        ordinal,
        test: test.into(),
        values: values.to_vec(),
        outcome,
        passed: true,
        traced: true,
        eligible: true,
        reason: None,
    }
}

fn exclusion() -> Exclusion {
    let e = butterfly_omcdc::map::Exclusion {
        addr: BASE + 0x200,
        len: 64,
        sha256: "b".repeat(64),
        reason: "library object without debug information; holds no decision".into(),
        evidence: "REVIEW-0042".into(),
        author: "an author".into(),
        reviewer: "a reviewer".into(),
        date: "2026-12-02".into(),
    };
    Exclusion {
        identity: butterfly_omcdc::project::exclusion_identity(&e),
        addr: e.addr,
        len: e.len,
        sha256: e.sha256,
        reason: e.reason,
        evidence: e.evidence,
        author: e.author,
        reviewer: e.reviewer,
        date: e.date,
    }
}

fn boot(ordinal: u32, test: Option<&str>) -> Boot {
    Boot {
        run_id: format!("inv-{ordinal}"),
        ordinal,
        test: test.map(str::to_string),
        status: test.map(|_| "pass".to_string()),
        traced: test.is_some(),
        reconstructed: test.is_some(),
        note: if test.is_some() { "reconstructed".into() } else { "the listing start".into() },
    }
}

fn conditions() -> Vec<Condition> {
    vec![Condition { index: 0, line: 2, cols: (8, 8) }, Condition { index: 1, line: 2, cols: (13, 13) }]
}

/// The points of a copy whose code starts at `at`.
fn points(at: u64) -> Vec<Point> {
    vec![
        Point { addr: at + 4, role: "condition".into(), condition: Some(0) },
        Point { addr: at + 12, role: "condition".into(), condition: Some(1) },
        Point { addr: at + 16, role: "outcome".into(), condition: None },
    ]
}

fn ran(complete: u64, incomplete: u64) -> CopyBoot {
    CopyBoot {
        run_id: "inv-1".into(),
        executed: true,
        complete,
        incomplete,
        contradicted: None,
        checks: Checks {
            outcome: chk("passed", complete),
            operands: chk("passed", complete + 1),
            path: chk("passed", complete),
            template: chk("inapplicable", 0),
            entry: chk("passed", complete + 1),
        },
    }
}

fn policy(threshold: Option<f64>) -> Policy {
    Policy { source: "object-trace".into(), form: "masking".into(), scope: "declared".into(), justifications: vec![], test_image_equivalence: false, threshold }
}

fn section(policy: Policy, decisions: Vec<Decision>, boots: Vec<Boot>, exclusions: Vec<Exclusion>) -> ObjectMcdc {
    let mut o = ObjectMcdc {
        policy,
        campaign: Campaign {
            invocation: "inv".into(),
            elf_sha256: "e".repeat(64),
            decisions_sha256: "d".repeat(64),
            exclusions_sha256: (!exclusions.is_empty()).then(|| "x".repeat(64)),
            declared_set_sha256: "s".repeat(64),
            plan_sha256: "p".repeat(64),
            campaign_sha256: "c".repeat(64),
            manifest_sha256: "m".repeat(64),
            results_sha256: "r".repeat(64),
            decoder_version: "LLVM version 22".into(),
            decoder_sha256: "o".repeat(64),
            opt_level: "0".into(),
            opt_level_from: "the recorded rustc 1.97.1 arguments of the 3 crate(s) linked into the flight ELF".into(),
            archive_index_sha256: "a".repeat(64),
        },
        configuration: Some(Configuration {
            qemu_sha256: "q".repeat(64),
            plugin_sha256: "g".repeat(64),
            machine: "virt".into(),
            cpu: "cortex-a57".into(),
            options: "M;cpu".into(),
            plugin_api: 6,
            approval: Some("omcdc-approved.toml entry 1".into()),
        }),
        exclusions,
        boots,
        decisions,
        refused_input: None,
        ignored_files: Vec::new(),
        deciding: Deciding { numerator: 0, denominator: 0, conditionally_witnessed: 0, unknown: None },
        caveats: vec!["Object-code MC/DC is measured from a QEMU trace: an emulator, not the target computer.".into()],
    };
    for d in &mut o.decisions {
        d.results = ObjectMcdc::derive(d, true, false);
    }
    o.deciding = o.deciding_of();
    o
}

/// `guard`'s decision as one copy proves it: condition 1 by [T,T] and
/// [F,—]; condition 2 has no pair ([T,F] never ran).
fn mixed_decision(incomplete: u64) -> Decision {
    use Value::*;
    let copy = "guard#if@guard";
    let tt = eval("inv-1", 1, "t::guard", copy, 10, [Observed(true), Observed(true)], true);
    let fx = eval("inv-1", 1, "t::guard", copy, 20, [Observed(false), NotEvaluated], false);
    let mut witnesses = Vec::new();
    for form in ["unique-cause", "masking"] {
        witnesses.push(Witness { form: form.into(), condition: 0, pair: Some((tt.id.clone(), fx.id.clone())) });
        witnesses.push(Witness { form: form.into(), condition: 1, pair: None });
    }
    Decision {
        id: "guard#if".into(),
        file: "src/main.rs".into(),
        text: "a && b".into(),
        conditions: conditions(),
        function_id: Some(0),
        anchor: None,
        refused: None,
        relied_on: vec![],
        copies: vec![Copy { id: copy.into(), symbol: "guard".into(), points: points(BASE), boots: vec![ran(2, incomplete)], witnesses }],
        evaluations: vec![tt, fx],
        results: vec![],
    }
}

/// The evidence: `guard` in src/main.rs, its LLVM decision proven 2/2, and
/// `object` as its object-trace section.
pub fn evidence(object: ObjectMcdc) -> Evidence {
    let text = ["fn guard(a: bool, b: bool) -> bool {", "    if a && b { return true; }", "    false", "}"];
    let file = SourceFile {
        id: 0,
        path: "/src root/src/main.rs".into(),
        display: "src/main.rs".into(),
        sha256: String::new(),
        text: text.iter().map(|s| s.to_string()).collect(),
        lines: [3, 3, 2, 3].iter().map(|c| LineCov { count: Some(*c) }).collect(),
        function_ids: vec![0],
        lines_total: 4,
        lines_covered: 4,
    };
    let cond =
        |index: usize, col: u32| butterfly_model::Condition { index, line: 2, col, end: Some((2, col + 1)), true_count: 2, false_count: 1, independence_covered: true, pair: None };
    let instr = |addr: u64, m: &str, o: &str, line: u32| Instr {
        addr,
        mnemonic: m.into(),
        operands: o.into(),
        line: Some(line),
        file_id: Some(0),
        is_stmt: true,
        projected: Status::Covered,
        ..Default::default()
    };
    let instrs = vec![
        instr(BASE, "cmp", "w0, #0x0", 2),
        instr(BASE + 4, "b.eq", "0x40080014", 2),
        instr(BASE + 8, "cmp", "w1, #0x0", 2),
        instr(BASE + 12, "b.eq", "0x40080014", 2),
        instr(BASE + 16, "mov", "w0, #0x1", 2),
        instr(BASE + 20, "ret", "", 3),
    ];
    let n = instrs.len();
    let f = Function {
        id: 0,
        name: "guard".into(),
        mangled: "_ZN4demo5guard17h0123456789abcdefE".into(),
        file_id: 0,
        line_start: 1,
        line_end: 4,
        count: 3,
        instantiations: 1,
        tests: Vec::new(),
        requirements: vec![],
        line_requirements: BTreeMap::new(),
        verifies: Vec::new(),
        line_verifies: BTreeMap::new(),
        lines_total: 4,
        lines_covered: 4,
        branches: vec![],
        decisions: vec![butterfly_model::Decision {
            line: 2,
            col: 8,
            line_end: 2,
            col_end: 14,
            true_count: 1,
            false_count: 2,
            conditions: vec![cond(0, 8), cond(1, 13)],
            mcdc_covered: true,
            ..Default::default()
        }],
        complexity: Complexity::default(),
        callees: vec![],
        callers: vec![],
        object: Some(ObjectFn {
            symbol: "guard".into(),
            address: BASE,
            size: 24,
            blocks: vec![Block { id: 0, address: BASE, kind: BlockKind::Entry, instrs, lines: vec![2, 3], projected: Status::Covered, ..Default::default() }],
            instr_total: n,
            instr_projected_covered: n,
            // the campaign's flight ELF (`Campaign::elf_sha256` below)
            object_sha256: Some("e".repeat(64)),
            ..Default::default()
        }),
        variants: vec![],
        symbol_id: None,
        data_refs: vec![],
        variables: Vec::new(),
        constructs: BTreeMap::new(),
        inlined: vec![],
        own_lines: None,
        compiled_arms: None,
        col_start: None,
        col_end: None,
        folded_calls: vec![],
        indirect_calls: vec![],
        pointer_callers: vec![],
        commits: vec![],
        origin: None,
        unrecorded_within: None,
        object_fingerprint: None,
    };
    Evidence {
        schema: SCHEMA.into(),
        provenance: Provenance {
            tool: "butterfly".into(),
            tool_version: "t".into(),
            object_format: "elf64-littleaarch64".into(),
            caveats: object.caveats.clone(),
            ..Default::default()
        },
        summary: Summary {
            files: 1,
            functions: 1,
            functions_executed: 1,
            lines_total: 4,
            lines_covered: 4,
            decisions_total: 1,
            decisions_mcdc_covered: 1,
            conditions_total: 2,
            conditions_independence_covered: 2,
            instructions_total: n,
            instructions_projected_covered: n,
            ..Default::default()
        },
        files: vec![file],
        functions: vec![f],
        mcdc_policy: Some(object.policy.clone()),
        object_mcdc: Some(object),
        ..Default::default()
    }
}

/// LLVM 2/2; object trace 1/2 under masking; policy object-trace at 90%.
pub fn mixed() -> Evidence {
    evidence(section(policy(Some(90.0)), vec![mixed_decision(0)], vec![boot(0, None), boot(1, Some("t::guard"))], vec![]))
}

/// Image G: 0/2, 2 conditionally witnessed; no threshold saved.
pub fn image_g() -> Evidence {
    two_copies([("guard#if@guard", "guard"), ("guard#if@guard_cold", "guard_cold")], true)
}

/// Two compiled copies that share one symbol (two instances in one body),
/// each proving both conditions: 2/2, told apart by copy identity alone.
pub fn same_symbol() -> Evidence {
    two_copies([("guard#if@guard", "guard"), ("guard#if@guard@0x10", "guard")], false)
}

fn two_copies(which: [(&str, &str); 2], relied: bool) -> Evidence {
    use Value::*;
    let same = which[0].1 == which[1].1;
    let mut evaluations = Vec::new();
    let mut copies = Vec::new();
    for (n, (copy, symbol)) in which.into_iter().enumerate() {
        let base = 100 * (n as u64 + 1);
        let tt = eval("inv-1", 1, "t::guard", copy, base, [Observed(true), Observed(true)], true);
        let tf = eval("inv-1", 1, "t::guard", copy, base + 10, [Observed(true), Observed(false)], false);
        let fx = eval("inv-1", 1, "t::guard", copy, base + 20, [Observed(false), NotEvaluated], false);
        let mut witnesses = Vec::new();
        for form in ["unique-cause", "masking"] {
            witnesses.push(Witness { form: form.into(), condition: 0, pair: Some((tt.id.clone(), fx.id.clone())) });
            witnesses.push(Witness { form: form.into(), condition: 1, pair: Some((tt.id.clone(), tf.id.clone())) });
        }
        copies.push(Copy {
            id: copy.into(),
            symbol: symbol.into(),
            points: points(if same { BASE + 4 * n as u64 } else { BASE + 0x100 * n as u64 }),
            boots: vec![ran(3, 0)],
            witnesses,
        });
        evaluations.extend([tt, tf, fx]);
    }
    evaluations.sort_by(|a, b| a.id.cmp(&b.id));
    let d = Decision {
        id: "guard#if".into(),
        file: "src/main.rs".into(),
        text: "a && b".into(),
        conditions: conditions(),
        function_id: same.then_some(0),
        anchor: (!same).then(|| "its copies are in 2 functions: not anchored to one".into()),
        refused: None,
        relied_on: if relied { vec![exclusion().identity] } else { vec![] },
        copies,
        evaluations,
        results: vec![],
    };
    evidence(section(policy(None), vec![d], vec![boot(0, None), boot(1, Some("t::guard"))], if relied { vec![exclusion()] } else { vec![] }))
}

/// The mixed section with every state a reader must tell apart.
pub fn states() -> Evidence {
    let mut d = mixed_decision(1);
    let copy = &mut d.copies[0];
    // inv-2: the copy never ran. Nothing passed or failed.
    let mut never = ran(0, 0);
    never.run_id = "inv-2".into();
    never.executed = false;
    never.checks =
        Checks { outcome: chk("unavailable", 0), operands: chk("unavailable", 0), path: chk("unavailable", 0), template: chk("inapplicable", 0), entry: chk("unavailable", 0) };
    // inv-3: contradicted by a failed entry check; it keeps no evaluation.
    let mut contra = never.clone();
    contra.run_id = "inv-3".into();
    contra.executed = true;
    contra.contradicted = Some("the entry check failed at 0x40080004: the branch is not the plan's".into());
    contra.checks.entry = Check { state: "failed".into(), count: 0, reason: Some("the branch at 0x40080004 is not the plan's".into()) };
    copy.boots.extend([never, contra]);
    let refused = Decision {
        id: "limit#if".into(),
        file: "src/main.rs".into(),
        text: "c".into(),
        conditions: vec![Condition { index: 0, line: 3, cols: (5, 10) }],
        function_id: None,
        anchor: Some("refused at mapping: no copy".into()),
        refused: Some(Refusal { code: "shape-differs".into(), detail: "edge to 0x40080400 leaves the function".into() }),
        relied_on: vec![],
        copies: vec![],
        evaluations: vec![],
        results: vec![],
    };
    let mut ev =
        evidence(section(policy(Some(50.0)), vec![d, refused], vec![boot(0, None), boot(1, Some("t::guard")), boot(2, Some("t::other")), boot(3, Some("t::third"))], vec![]));
    ev.object_mcdc.as_mut().unwrap().decisions.sort_by(|a, b| a.id.cmp(&b.id));
    ev
}

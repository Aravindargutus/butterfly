//! Regression tests for the review of d75bb85 (2026-12-02). The register
//! read width is checked in the plugin (exact 8 bytes for xN/sp, 4 for cpsr).

use butterfly_omcdc::cc::{Cc, IntTy, Rel, ValueFn};
use butterfly_omcdc::decision::parse;
use butterfly_omcdc::map::{map, parse_objdump, CondSpec, DecisionSpec};
use butterfly_omcdc::reconstruct::{ImageRegion, Plan, Role};

/// `a || b` where a's false edge skips b's compare: b's branch would read
/// a's flags. `jump` is the unconditional branch spelling at 0x8.
fn skipped_compare(jump: &str) -> String {
    format!(
        "   0: cmp\tw0, #0x0\n   4: b.gt\t0x20 <f+0x20>\n   8: {jump}\t0x10 <f+0x10>\n   c: cmp\tw1, #0xa\n  10: b.lt\t0x20 <f+0x20>\n  14: mov\tw0, #0x7\n  18: ret\n  20: mov\tw0, #0x1\n  24: ret"
    )
}

fn spec() -> DecisionSpec {
    DecisionSpec {
        copy: "f#0".into(),
        text: "a || b".into(),
        conds: vec![CondSpec { line: 1, cols: (1, 5), ty: IntTy::I32, rel: Rel::Gt, k: 0 }, CondSpec { line: 1, cols: (10, 15), ty: IntTy::I32, rel: Rel::Lt, k: 10 }],
    }
}

fn col(a: u64) -> Option<(u32, u32)> {
    match a {
        0x0 | 0x4 => Some((1, 1)),
        0xc | 0x10 => Some((1, 10)),
        _ => None,
    }
}

#[test]
fn every_unconditional_branch_spelling_is_a_jump() {
    for jump in ["b", "b.al", "b.nv"] {
        let e = map(&spec(), &parse_objdump(&skipped_compare(jump)), col).unwrap_err();
        assert_eq!(e.code, "slice-unknown", "{jump}: {e:?}");
        assert!(e.detail.contains("branch target"), "{jump}: {e:?}");
    }
    // Without the bypass the decision maps.
    assert!(map(&spec(), &parse_objdump(&skipped_compare("b").replace("8: b\t0x10 <f+0x10>", "8: nop")), col).is_ok());
}

#[test]
fn unmodelled_control_transfers_are_refused() {
    for x in ["eret", "braaz\tx9", "b.xx\t0x10 <f+0x10>", "drps"] {
        let asm = skipped_compare("b").replace("8: b\t0x10 <f+0x10>", &format!("8: {x}"));
        assert_eq!(map(&spec(), &parse_objdump(&asm), col).unwrap_err().code, "indirect-jump", "{x}");
    }
}

fn plan(copy: &str, sha: &str) -> Plan {
    let mut p = Plan::default();
    p.decisions.insert(copy.into(), parse("a").unwrap());
    p.add(0x10, Role::Condition { copy: copy.into(), cond: 0, value: ValueFn::Flags(Cc::Gt), reg: 0, control_dependent: true });
    p.add(0x20, Role::Outcome { copy: copy.into(), value: ValueFn::Const(true), reg: 0, sp_delta: 0 });
    p.image = Some(ImageRegion { sha256: sha.into(), addr: 0, len: 0x100 });
    p
}

#[test]
fn merging_a_plan_from_another_image_is_refused_and_changes_nothing() {
    let mut a = plan("a#0", &"aa".repeat(32));
    let before = (a.digest(), a.decisions.len(), a.roles.clone(), a.image.clone());
    let b = plan("b#0", &"bb".repeat(32));
    let e = a.merge(b).unwrap_err();
    assert!(e.0.contains("different images"), "{e:?}");
    assert_eq!((a.digest(), a.decisions.len(), a.roles.clone(), a.image.clone()), before, "a refused merge leaves the plan unchanged");
    // Same image: merges.
    assert!(a.merge(plan("c#0", &"aa".repeat(32))).is_ok());
    assert_eq!(a.decisions.len(), 2);
    // A copy conflict is also refused before any change.
    let before = a.digest();
    assert!(a.merge(plan("a#0", &"aa".repeat(32))).is_err());
    assert_eq!(a.digest(), before);
    // A plan without an image cannot be merged into one with an image.
    let mut none = plan("d#0", "");
    none.image = None;
    assert!(a.merge(none).is_err());
    assert_eq!(a.digest(), before);
}

#[test]
fn compare_and_branch_families_and_traps_are_never_fall_through() {
    // FEAT_CMPBR at 0x8 would let b's branch read a's flags if it fell through.
    for x in
        ["cbgt\tw2, #0x0, 0x10 <f+0x10>", "cbne\tw2, w3, 0x10 <f+0x10>", "cbbeq\tw2, w3, 0x10 <f+0x10>", "cbhne\tw2, w3, 0x10 <f+0x10>", "udf\t#0x0", "brk\t#0x1", "hlt\t#0xf000"]
    {
        let asm = skipped_compare("b").replace("8: b\t0x10 <f+0x10>", &format!("8: {x}"));
        assert_eq!(map(&spec(), &parse_objdump(&asm), col).unwrap_err().code, "indirect-jump", "{x}");
    }
    // Table lookups and bit operations are not branches.
    for x in ["tbl\tv0.16b, { v1.16b }, v2.16b", "bic\tw3, w3, w4", "bfi\tw3, w4, #0x0, #0x1"] {
        let asm = skipped_compare("b").replace("8: b\t0x10 <f+0x10>", &format!("8: {x}"));
        assert!(map(&spec(), &parse_objdump(&asm), col).is_ok(), "{x}");
    }
}

#[test]
fn pointer_authenticated_returns_get_return_roles() {
    let asm = skipped_compare("b").replace("8: b\t0x10 <f+0x10>", "8: nop").replace("ret", "retaa");
    let p = map(&spec(), &parse_objdump(&asm), col).unwrap();
    let returns = p.roles.values().flatten().filter(|r| matches!(r, Role::Return { .. })).count();
    assert_eq!(returns, 2);
}

#[test]
fn merge_image_check_covers_roles_and_captures() {
    // (A) roles without decisions or image, then an imaged plan.
    let mut a = Plan::default();
    a.add(0x40, Role::Outcome { copy: "x#0".into(), value: ValueFn::Const(true), reg: 0, sp_delta: 0 });
    let before = a.digest();
    assert!(a.merge(plan("x#1", &"aa".repeat(32))).is_err());
    assert_eq!(a.digest(), before);
    // (B) an imaged plan, then roles and a capture without image, at an
    // address of their own, so that only the missing image refuses them
    // (review of cb634ae: at 0x10 the capture conflicted with b's).
    let mut b = plan("b#0", &"aa".repeat(32));
    let mut c = Plan::default();
    c.add(0x50, Role::Outcome { copy: "b#0".into(), value: ValueFn::Const(true), reg: 0, sp_delta: 0 });
    c.capture.insert(0x50, 7);
    let before = b.digest();
    let e = b.merge(c).unwrap_err();
    assert!(e.0.contains("without an image"), "{e:?}");
    assert_eq!(b.digest(), before);
    // An implicit x0 capture conflicts with an explicit x7 at the same address.
    let mut d = plan("d#0", &"aa".repeat(32));
    let mut e = plan("e#0", &"aa".repeat(32));
    e.capture.insert(0x10, 7);
    assert!(d.merge(e).is_err());
}

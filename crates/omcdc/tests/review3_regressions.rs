//! Regression tests for the re-review of 9e11032 (2026-12-02). The image
//! binding (P2-1) is reproduced in milestone_e2e.rs.

use butterfly_omcdc::cc::{IntTy, Rel};
use butterfly_omcdc::decision::parse;
use butterfly_omcdc::map::{map, parse_objdump, CondSpec, DecisionSpec};
use butterfly_omcdc::pairs::{is_pair, Form};

fn masking(text: &str, i: usize, p: &[bool], q: &[bool]) -> bool {
    let d = parse(text).unwrap();
    let (wp, wq) = (d.walk_inputs(p).unwrap(), d.walk_inputs(q).unwrap());
    is_pair(Form::Masking, &d, i, &wp.values, wp.outcome, &wq.values, wq.outcome)
}

#[test]
fn n1_xor_siblings_that_change_are_never_masked() {
    // a ^ (b ^ c) from (F,F,F)->F and (T,T,T)->T: a and b changed and
    // cancelled each other; c is not proven.
    assert!(!masking("a ^ (b ^ c)", 2, &[false, false, false], &[true, true, true]));
    // With a and b unchanged, c is proven.
    assert!(masking("a ^ (b ^ c)", 2, &[false, false, false], &[false, false, true]));
}

#[test]
fn p3_2_a_masked_sibling_may_change() {
    // a | (b && c) from (F,F,–)->F and (T,T,F)->T: b&&c is false in both,
    // so a is proven although b changed.
    assert!(masking("a | (b && c)", 0, &[false, false, false], &[true, true, false]));
}

#[test]
fn v1_credits_masking_only_when_both_formulations_agree() {
    // a & (b | c) from (F,T,F)->F and (T,F,T)->T: the sibling b|c is true in
    // both (gate level passes), but at the second half c alone still
    // controls (per-condition fails). v1 does not credit a.
    assert!(!masking("a & (b | c)", 0, &[false, true, false], &[true, false, true]));
    // The same sibling value reached by unchanged conditions: credited.
    assert!(masking("a & (b | c)", 0, &[false, true, false], &[true, true, false]));
}

#[test]
fn p1_2_a_point_reachable_without_its_producer_is_refused() {
    // a || b where a's false edge jumps straight to b's b.lt, skipping
    // `cmp w1, #0xa`: b would read a's flags.
    let asm = "\
           0: cmp\tw0, #0x0
           4: b.gt\t0x20 <f+0x20>
           8: b\t0x10 <f+0x10>
           c: cmp\tw1, #0xa
          10: b.lt\t0x20 <f+0x20>
          14: mov\tw0, #0x7
          18: ret
          20: mov\tw0, #0x1
          24: ret";
    let spec = DecisionSpec {
        copy: "f#0".into(),
        text: "a || b".into(),
        conds: vec![CondSpec { line: 1, cols: (1, 5), ty: IntTy::I32, rel: Rel::Gt, k: 0 }, CondSpec { line: 1, cols: (10, 15), ty: IntTy::I32, rel: Rel::Lt, k: 10 }],
    };
    let col = |a: u64| match a {
        0x0 | 0x4 => Some((1, 1)),
        0xc | 0x10 => Some((1, 10)),
        _ => None,
    };
    let e = map(&spec, &parse_objdump(asm), col).unwrap_err();
    assert_eq!(e.code, "slice-unknown", "{e:?}");
    assert!(e.detail.contains("branch target"), "{e:?}");
    // The same code without the bypass (a's false edge falls into the cmp)
    // maps.
    let ok = asm.replace("8: b\t0x10 <f+0x10>", "8: nop");
    assert!(map(&spec, &parse_objdump(&ok), col).is_ok());
}

#[test]
fn a_register_test_needs_a_dominating_definition() {
    // `!(p0 == 0)` as `cbz w0` on the incoming argument: the caller defined
    // w0 and the entry dominates (fuzz d30, rustc 1.97.1 -O0). Accepted.
    let spec = DecisionSpec { copy: "f#0".into(), text: "a".into(), conds: vec![CondSpec { line: 1, cols: (1, 6), ty: IntTy::I32, rel: Rel::Eq, k: 0 }] };
    let col = |a: u64| (a == 0x8).then_some((1, 1));
    let ok = "   0: sub\tsp, sp, #0x10\n   4: str\tw0, [sp, #0x8]\n   8: cbz\tw0, 0x14 <f+0x14>\n   c: mov\tw0, #0x7\n  10: ret\n  14: mov\tw0, #0x1\n  18: ret";
    assert!(map(&spec, &parse_objdump(ok), col).is_ok(), "{:?}", map(&spec, &parse_objdump(ok), col));
    // w8 loaded, then a branch target between the load and the cbz: another
    // path reaches the cbz with whatever w8 held there. Refused.
    let bad = "   0: ldr\tw8, [sp]\n   4: b.eq\t0x8 <f+0x8>\n   8: cbz\tw8, 0x14 <f+0x14>\n   c: mov\tw0, #0x7\n  10: ret\n  14: mov\tw0, #0x1\n  18: ret";
    let e = map(&spec, &parse_objdump(bad), col).unwrap_err();
    assert_eq!(e.code, "slice-unknown", "{e:?}");
    // w8 (not an argument register) with no definition before it: refused.
    let undefined = "   0: nop\n   4: nop\n   8: cbz\tw8, 0x14 <f+0x14>\n   c: mov\tw0, #0x7\n  10: ret\n  14: mov\tw0, #0x1\n  18: ret";
    assert_eq!(map(&spec, &parse_objdump(undefined), col).unwrap_err().code, "slice-unknown");
}

/// (a || b) && c with c as `cbz w0`: a's true edge jumps to the join at
/// 0x14, skipping `ldr w0, [sp, #8]` at 0x10. `join` is the instruction
/// placed at the join (focused re-review N1).
fn join_probe(join: &str) -> Result<(), String> {
    let asm = format!(
        // b false (b.gt taken) and c false (cbz not taken) reach the false
        // block at 0x1c; c true (cbz taken) reaches the true block at 0x24.
        "   0: subs\tw8, w0, #0x0\n   4: b.gt\t0x14 <f+0x14>\n   8: subs\tw8, w1, #0x9\n   c: b.gt\t0x1c <f+0x1c>\n  10: ldr\tw0, [sp, #0x8]\n  14: {join}\n  18: cbz\tw0, 0x24 <f+0x24>\n  1c: mov\tw0, #0x7\n  20: ret\n  24: mov\tw0, #0x1\n  28: ret"
    );
    let spec = DecisionSpec {
        copy: "f#0".into(),
        text: "(a || b) && c".into(),
        conds: vec![
            CondSpec { line: 1, cols: (1, 5), ty: IntTy::I32, rel: Rel::Gt, k: 0 },
            CondSpec { line: 1, cols: (10, 15), ty: IntTy::I32, rel: Rel::Lt, k: 10 },
            CondSpec { line: 1, cols: (20, 25), ty: IntTy::I32, rel: Rel::Eq, k: 0 },
        ],
    };
    let col = |a: u64| match a {
        0x0 | 0x4 => Some((1, 1)),
        0x8 | 0xc => Some((1, 10)),
        0x18 => Some((1, 20)),
        _ => None,
    };
    map(&spec, &parse_objdump(&asm), col).map(|_| ()).map_err(|e| e.code.to_string())
}

#[test]
fn n1_only_an_exact_full_write_defines_the_tested_register() {
    for join in ["nop", "fmov\ts0, #1.00000000", "ldr\td0, [sp, #0x10]", "fcmp\ts0, #0.0", "ccmp\tw0, #0x0, #0x0, ne", "movk\tw0, #0x1, lsl #16"] {
        assert_eq!(join_probe(join), Err("slice-unknown".into()), "{join} at the join must not count as a definition of w0");
    }
    // A full definition at the join itself dominates the test: accepted.
    assert_eq!(join_probe("ldr\tw0, [sp, #0x8]"), Ok(()));
}

#[test]
fn n2_n3_calls_returns_and_indirect_branches_stop_the_walk() {
    let spec = DecisionSpec { copy: "f#0".into(), text: "a".into(), conds: vec![CondSpec { line: 1, cols: (1, 6), ty: IntTy::I32, rel: Rel::Eq, k: 0 }] };
    let col = |a: u64| (a == 0x8).then_some((1, 1));
    for between in ["blraaz\tx8", "svc\t#0x0", "bl\t0x100 <g>"] {
        let asm = format!("   0: nop\n   4: {between}\n   8: cbz\tw0, 0x14 <f+0x14>\n   c: mov\tw0, #0x7\n  10: ret\n  14: mov\tw0, #0x1\n  18: ret");
        assert_eq!(map(&spec, &parse_objdump(&asm), col).unwrap_err().code, "slice-unknown", "{between}");
    }
    // A definer before a `ret` is not a predecessor.
    let after_ret = "   0: mov\tw0, #0x1\n   4: ret\n   8: cbz\tw0, 0x14 <f+0x14>\n   c: mov\tw0, #0x7\n  10: ret\n  14: mov\tw0, #0x1\n  18: ret";
    assert_eq!(map(&spec, &parse_objdump(after_ret), col).unwrap_err().code, "slice-unknown");
    // An indirect branch anywhere in the function: refused outright.
    let jt = "   0: nop\n   4: nop\n   8: cbz\tw0, 0x14 <f+0x14>\n   c: br\tx9\n  10: ret\n  14: mov\tw0, #0x1\n  18: ret";
    assert_eq!(map(&spec, &parse_objdump(jt), col).unwrap_err().code, "indirect-jump");
}

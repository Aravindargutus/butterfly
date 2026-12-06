//! Regression tests for the local review of cb634ae (2026-12-06).

use butterfly_omcdc::cc::{IntTy, Rel};
use butterfly_omcdc::map::{map, parse_objdump, CondSpec, DecisionSpec};

/// `cbz w8` at 0x8, with w8 loaded at 0x0 and `between` at 0x4.
fn w8_test(between: &str) -> Result<(), String> {
    let spec = DecisionSpec { copy: "f#0".into(), text: "a".into(), conds: vec![CondSpec { line: 1, cols: (1, 6), ty: IntTy::I32, rel: Rel::Eq, k: 0 }] };
    let col = |a: u64| (a == 0x8).then_some((1, 1));
    let asm = format!("   0: ldr\tw8, [sp]\n   4: {between}\n   8: cbz\tw8, 0x14 <f+0x14>\n   c: mov\tw0, #0x7\n  10: ret\n  14: mov\tw0, #0x1\n  18: ret");
    map(&spec, &parse_objdump(&asm), col).map(|_| ()).map_err(|e| e.code.to_string())
}

#[test]
fn an_instruction_that_may_write_the_tested_register_breaks_dominance() {
    // control: these read w8, so the load still defines what cbz tests
    for read in ["str\tw8, [x2]", "stadd\tw8, [x2]", "stlr\tw8, [x2]", "ldr\tw1, [x8]", "add\tw1, w8, #0x1", "cmp\tw8, #0x3"] {
        assert_eq!(w8_test(read), Ok(()), "{read} only reads w8");
    }
    for between in [
        "stxr\tw8, w1, [x2]",
        "stlxr\tw8, x1, [x2]",
        "stxp\tw8, x1, x3, [x2]",
        "ldadd\tw1, w8, [x2]",
        "ldsetal\tw1, w8, [x2]",
        "swp\tw1, w8, [x2]",
        "cas\tw8, w1, [x2]",
        "st64bv\tx8, x0, [x2]",
        "ldiapp\tw1, w8, [x2]",
        "rcwswp\tx1, x8, [x2]",
        "cpyfp\t[x0]!, [x1]!, x8!",
        "ldp\tw1, w8, [x2]",
        "ld64b\tx8, [x2]",
        "movk\tw8, #0x1, lsl #16",
    ] {
        assert_eq!(w8_test(between), Err("slice-unknown".into()), "{between} writes w8 between its load and the cbz");
    }
    // Instructions that write registers they do not name: ld64b writes
    // x8-x15 naming x8 alone, autiasp writes x30, autia1716 x17. Each is
    // refused where a nop is not (review of cb634ae).
    let spec = DecisionSpec { copy: "f#0".into(), text: "a".into(), conds: vec![CondSpec { line: 1, cols: (1, 6), ty: IntTy::I64, rel: Rel::Eq, k: 0 }] };
    let x_test = |reg: u8, between: &str| {
        let asm = format!("   0: ldr\tx{reg}, [sp]\n   4: {between}\n   8: cbz\tx{reg}, 0x14 <f+0x14>\n   c: mov\tw0, #0x7\n  10: ret\n  14: mov\tw0, #0x1\n  18: ret");
        map(&spec, &parse_objdump(&asm), |a| (a == 0x8).then_some((1, 1))).map(|_| ()).map_err(|e| (e.code.to_string(), e.detail))
    };
    for (reg, between) in [(9, "ld64b\tx8, [x2]"), (30, "autiasp"), (17, "autia1716")] {
        assert_eq!(x_test(reg, "nop"), Ok(()), "x{reg}: the control");
        let (code, detail) = x_test(reg, between).unwrap_err();
        assert_eq!(code, "slice-unknown", "{between}: {detail}");
        assert!(detail.contains(&format!("x{reg}")) && !detail.contains("width"), "{between}: refused for another reason: {detail}");
    }
}

#[test]
fn two_plans_that_lead_into_one_point_differently_are_not_merged() {
    use butterfly_omcdc::decision::parse;
    use butterfly_omcdc::reconstruct::{ImageRegion, Lead, Plan};
    let plan = |copy: &str, lead: &[u64]| {
        let mut p = Plan::default();
        p.decisions.insert(copy.into(), parse("a").unwrap());
        p.image = Some(ImageRegion { sha256: "aa".repeat(32), addr: 0, len: 0x100 });
        p.leads.insert(0x10, Lead { addrs: lead.to_vec(), compare: None });
        p
    };
    let mut a = plan("a#0", &[0x8, 0xc]);
    let before = a.digest();
    let e = a.merge(plan("b#0", &[0xc])).unwrap_err();
    assert!(e.0.contains("lead into 0x10"), "{e:?}");
    assert_eq!(a.digest(), before, "a refused merge leaves the plan unchanged");
    // the same lead: merged
    assert!(a.merge(plan("c#0", &[0x8, 0xc])).is_ok());
}

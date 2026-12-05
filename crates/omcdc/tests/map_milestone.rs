//! M6: static mapping of the §11 milestone decision, `a > 0 && b < 10` in
//! `decide`, from the real rustc 1.97.1 `-O0` output for
//! aarch64-unknown-none-softfloat recorded in
//! examples/object-mcdc/milestone/expected/ (rebuilt by its build.sh).
//!
//! Every expected value comes from reading that disassembly by hand:
//! - `subs w8, w0, #0; b.gt` is a > 0, true when taken;
//! - `subs w8, w8, #9; b.gt` is b < 10, *false* when taken, so its value is `le`;
//! - the then-block (true) starts at 0x400803bc, the else-block (false) at
//!   0x400803a0;
//! - `ret` is at 0x400803d0.

use butterfly_omcdc::cc::{Cc, IntTy, Rel, ValueFn};
use butterfly_omcdc::map::{map, parse_objdump, CondSpec, DecisionSpec, Insn};
use butterfly_omcdc::reconstruct::Role;
use std::collections::BTreeMap;
use std::path::PathBuf;

fn fixture(name: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/object-mcdc/milestone/expected").join(name);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn lines() -> BTreeMap<u64, (u32, u32)> {
    fixture("decide.lines")
        .lines()
        .map(|l| {
            let v: Vec<&str> = l.split_whitespace().collect();
            (u64::from_str_radix(v[0], 16).unwrap(), (v[1].parse().unwrap(), v[2].parse().unwrap()))
        })
        .collect()
}

/// `    if a > 0 && b < 10 {` on line 24: a > 0 at columns 8..=12, b < 10 at 17..=22.
fn spec() -> DecisionSpec {
    DecisionSpec {
        copy: "decide#0".into(),
        text: "a && b".into(),
        conds: vec![CondSpec { line: 24, cols: (8, 12), ty: IntTy::I32, rel: Rel::Gt, k: 0 }, CondSpec { line: 24, cols: (17, 22), ty: IntTy::I32, rel: Rel::Lt, k: 10 }],
    }
}

fn insns() -> Vec<Insn> {
    parse_objdump(&fixture("decide.objdump"))
}

#[test]
fn source_line_columns_match_the_spec() {
    // Guard the spec against the source it describes.
    let src = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/object-mcdc/milestone/src/main.rs")).unwrap();
    let line = src.lines().nth(23).unwrap();
    assert_eq!(&line[7..12], "a > 0");
    assert_eq!(&line[16..22], "b < 10");
}

#[test]
fn milestone_decision_maps_to_points_outcomes_and_return() {
    let l = lines();
    let plan = map(&spec(), &insns(), |a| l.get(&a).copied()).unwrap();
    let role = |a: u64| plan.roles.get(&a).cloned();
    let one = |r: Role| Some(vec![r]);
    assert_eq!(role(0x40080398), one(Role::Condition { copy: "decide#0".into(), cond: 0, value: ValueFn::Flags(Cc::Gt), reg: 0, control_dependent: true }));
    assert_eq!(
        role(0x400803b4),
        one(Role::Condition { copy: "decide#0".into(), cond: 1, value: ValueFn::Flags(Cc::Le), reg: 0, control_dependent: true }),
        "b.gt is taken when b < 10 is false, so b's value is le"
    );
    assert_eq!(role(0x400803bc), one(Role::Outcome { copy: "decide#0".into(), value: ValueFn::Const(true), reg: 0, sp_delta: 0 }));
    assert_eq!(role(0x400803a0), one(Role::Outcome { copy: "decide#0".into(), value: ValueFn::Const(false), reg: 0, sp_delta: 0 }));
    assert_eq!(role(0x400803d0), one(Role::Return { copies: vec!["decide#0".into()], frameless: false }), "decide has `sub sp, sp, #0x10`: a frame");
    assert_eq!(plan.roles.len(), 5);
}

#[test]
fn wrong_spans_or_types_are_refused_not_guessed() {
    let l = lines();
    // b's span moved off its producer: b has no point.
    let mut s = spec();
    s.conds[1].cols = (24, 30);
    assert_eq!(map(&s, &insns(), |a| l.get(&a).copied()).unwrap_err().code, "not-branch-observable");
    // Overlapping spans: one producer in two conditions.
    let mut s = spec();
    s.conds[1].cols = (8, 22);
    assert_eq!(map(&s, &insns(), |a| l.get(&a).copied()).unwrap_err().code, "merged-condition");
    // A different relation than the code implements: b <= 10 is not `cmp #9; le`.
    let mut s = spec();
    s.conds[1].rel = Rel::Le;
    assert_eq!(map(&s, &insns(), |a| l.get(&a).copied()).unwrap_err().code, "slice-unknown");
    // Unsigned a: `subs #0; gt` (signed) is not u32 > 0 (H87's lesson).
    let mut s = spec();
    s.conds[0].ty = IntTy::U32;
    assert_eq!(map(&s, &insns(), |a| l.get(&a).copied()).unwrap_err().code, "slice-unknown");
    // No DWARF at all: nothing maps.
    assert_eq!(map(&spec(), &insns(), |_| None).unwrap_err().code, "not-branch-observable");
}

#[test]
fn a_source_tree_the_code_does_not_implement_is_refused() {
    let l = lines();
    // The code is a && b; claim a || b. The static walk must notice.
    let mut s = spec();
    s.text = "a || b".into();
    let e = map(&s, &insns(), |a| l.get(&a).copied()).unwrap_err();
    assert_eq!(e.code, "shape-differs", "{e:?}");
}

#[test]
fn a_tampered_edge_is_refused() {
    let l = lines();
    // Redirect b's taken edge (b false -> else-block) to the then-block: the
    // true outcome block would then be reached for both outcomes.
    let mut ins = insns();
    let i = ins.iter().position(|x| x.addr == 0x400803b4).unwrap();
    ins[i].ops = "0x400803bc <decide+0x38>".into();
    let e = map(&spec(), &ins, |a| l.get(&a).copied()).unwrap_err();
    assert_eq!(e.code, "shape-differs", "{e:?}");
}

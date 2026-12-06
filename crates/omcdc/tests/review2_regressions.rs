//! Regression tests for the second prototype review (2026-12-02), each the
//! reviewer's exact reproduction. The end-to-end findings (a renamed copy's
//! plan, QEMU `-smp 2`) are reproduced in milestone_e2e.rs.

use butterfly_omcdc::cc::{check_rewrite, Cc, IntTy, Rel, Rewrite, RewriteError};
use butterfly_omcdc::decision::parse;
use butterfly_omcdc::pairs::{is_pair, pairs, EvalId, Evaluation, Form};
use butterfly_omcdc::patterns::Pat;
use butterfly_omcdc::reconstruct::{reconstruct_records, Plan, Role};
use butterfly_omcdc::trace::{Boundary, Record, ResultRecord, Results};

#[test]
fn masking_never_credits_a_condition_that_did_not_matter_at_the_witnesses() {
    // a ^ (b & c) from (F,F,F) and (T,T,F): c is false in both, so b never
    // mattered; only a explains the change.
    let d = parse("a ^ (b & c)").unwrap();
    let p = d.walk_inputs(&[false, false, false]).unwrap();
    let q = d.walk_inputs(&[true, true, false]).unwrap();
    assert_ne!(p.outcome, q.outcome);
    for form in [Form::Masking, Form::UniqueCause] {
        assert!(!is_pair(form, &d, 1, &p.values, p.outcome, &q.values, q.outcome), "b under {form:?}");
    }
    let ev = |t: &str, w: &butterfly_omcdc::decision::Walk| Evaluation {
        id: EvalId { run: "r".into(), ordinal: 1, test: t.into(), copy: "c".into(), records: (0, 1) },
        values: w.values.clone(),
        outcome: w.outcome,
        passed: true,
        traced: true,
    };
    let ps = pairs(Form::Masking, &d, &[ev("p", &p), ev("q", &q)]).unwrap();
    assert!(ps[1].is_none(), "zero credit for b");
    // With c true in both, b does matter at the witnesses: a positive case.
    let p2 = d.walk_inputs(&[false, false, true]).unwrap();
    let q2 = d.walk_inputs(&[false, true, true]).unwrap();
    assert!(is_pair(Form::Masking, &d, 1, &p2.values, p2.outcome, &q2.values, q2.outcome));
    // The textbook short-circuit masking pair still holds: (a||b)&&(c||d),
    // c from (T,–,T,–) and (F,T,F,F); p's short-circuited d takes q's value.
    let d = parse("(a || b) && (c || d)").unwrap();
    let p = d.walk_inputs(&[true, false, true, false]).unwrap();
    let q = d.walk_inputs(&[false, true, false, false]).unwrap();
    assert!(is_pair(Form::Masking, &d, 2, &p.values, p.outcome, &q.values, q.outcome));
}

#[test]
fn rewrites_are_proven_not_sampled() {
    // Unsigned x >= 0 is always true; `cmn w0, #21; b.ne` is false at
    // x = 2^32 - 21. Sampling missed it; the breakpoint proof finds it.
    let r = check_rewrite(IntTy::U32, Rel::Ge, 0, Rewrite::CmnImm { imm: 21, cc: Cc::Ne, width: 32 });
    assert_eq!(r, Err(RewriteError::Counterexample(0x1_0000_0000 - 21)));
    // A 32-bit compare for a 64-bit equality: refused by width.
    let r = check_rewrite(IntTy::I64, Rel::Eq, 5, Rewrite::CmpImm { imm: 5, cc: Cc::Eq, width: 32 });
    assert_eq!(r, Err(RewriteError::WidthMismatch));
    // ...and at the right width it is proven.
    assert_eq!(check_rewrite(IntTy::I64, Rel::Eq, 5, Rewrite::CmpImm { imm: 5, cc: Cc::Eq, width: 64 }), Ok(()));
    // The milestone's and the fuzz test's real shapes are still proven.
    assert_eq!(check_rewrite(IntTy::I32, Rel::Lt, 10, Rewrite::CmpImm { imm: 9, cc: Cc::Le, width: 32 }), Ok(()));
    assert_eq!(check_rewrite(IntTy::I32, Rel::Le, 10, Rewrite::CmpImm { imm: 11, cc: Cc::Lt, width: 32 }), Ok(()));
    assert_eq!(check_rewrite(IntTy::I32, Rel::Ge, (-1i64) as u64, Rewrite::CmnImm { imm: 2, cc: Cc::Gt, width: 32 }), Ok(()));
    // An exhaustive cross-check of the proof on every 16-bit-reachable
    // corner is not possible at 32 bits, so check the proof's soundness
    // claim directly: whenever it accepts, no value in a dense sweep of the
    // whole range disagrees.
    for (rel, k) in [(Rel::Lt, 0u64), (Rel::Ge, 7), (Rel::Gt, 0xffff_fff0), (Rel::Eq, 3), (Rel::Ne, 0)] {
        for imm in [0u64, 1, 3, 7, 8, 0xfff] {
            for cc in Cc::ALL {
                for rw in [Rewrite::CmpImm { imm, cc, width: 32 }, Rewrite::CmnImm { imm, cc, width: 32 }] {
                    if check_rewrite(IntTy::U32, rel, k, rw).is_ok() {
                        let mut x: u64 = 0;
                        while x <= 0xffff_ffff {
                            assert_eq!(rw.eval(IntTy::U32, x), butterfly_omcdc::cc::source_rel(IntTy::U32, x, rel, k), "{rw:?} {rel:?} {k} at {x:#x}");
                            x += 0x0001_0001; // 65537 points across the range
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_boundary_without_both_arguments_is_not_decoded() {
    let mut r = Record::boundary(0x1000, Boundary::Begin(1));
    r.nregs = 0;
    r.regs = [0; 4];
    assert_eq!(r.as_boundary(), None, "never Begin(0)");
    let mut p = Plan::default();
    p.decisions.insert("c".into(), parse("a").unwrap());
    p.add(0x2000, Role::Outcome { copy: "c".into(), value: butterfly_omcdc::cc::ValueFn::Const(true), reg: 0, sp_delta: 0 });
    let res = Results { run_id: "r".into(), records: vec![ResultRecord { ordinal: 0, test: "zero".into(), status: "pass".into(), requirements: vec!["R".into()] }] };
    let end = Record::boundary(0x1000, Boundary::RunEnd);
    assert!(reconstruct_records(&p, 0x1000, &[r, end], &res).is_err());
}

#[test]
fn a_bound_rest_is_still_a_rest() {
    // let [tail @ ..] = slice is irrefutable, even for an empty slice.
    let p = Pat::Slice { fixed: false, elems: vec![Pat::Bind(Box::new(Pat::Rest))] };
    assert_eq!(p.conditions(), 0);
    assert!(!p.refutable());
    // [x, tail @ ..] needs len >= 1.
    let p = Pat::Slice { fixed: false, elems: vec![Pat::Ident, Pat::Bind(Box::new(Pat::Rest))] };
    assert_eq!(p.conditions(), 1);
}

#[test]
fn the_plan_digest_covers_meaning_not_only_addresses() {
    let mk = |copy: &str, cc: Cc| {
        let mut p = Plan::default();
        p.decisions.insert(copy.into(), parse("a").unwrap());
        p.add(0x10, Role::Condition { copy: copy.into(), cond: 0, value: butterfly_omcdc::cc::ValueFn::Flags(cc), reg: 0, control_dependent: true });
        p.add(0x20, Role::Outcome { copy: copy.into(), value: butterfly_omcdc::cc::ValueFn::Const(true), reg: 0, sp_delta: 0 });
        p
    };
    let base = mk("c#0", Cc::Gt);
    assert_ne!(base.digest(), mk("c#1", Cc::Gt).digest(), "another copy identity");
    assert_ne!(base.digest(), mk("c#0", Cc::Le).digest(), "another value function");
    assert_eq!(base.digest(), mk("c#0", Cc::Gt).digest(), "deterministic");
    assert!(base.file_text().starts_with("# semantic "));
}

//! Regression tests for the adversarial review of M1–M5 (2026-12-02). Each
//! test reproduces the reviewer's failing probe and asserts the corrected
//! behaviour. Finding IDs (B1–B6, D1–D5, M1–M7) are the review's.

use butterfly_omcdc::cc::{check_rewrite, Cc, IntTy, Rel, Rewrite, RewriteError, ValueFn};
use butterfly_omcdc::decision::{parse, Val};
use butterfly_omcdc::pairs::{pairs, EvalId, Evaluation, Form};
use butterfly_omcdc::reconstruct::{reconstruct_records, Incomplete, Plan, Role};
use butterfly_omcdc::trace::{bind, read, sha256_hex, Boundary, Header, Manifest, Record, ResultRecord, Results, Writer};

const BOUNDARY: u64 = 0x1000;
const A: u64 = 0x2010;
const A2: u64 = 0x2014; // a second point of condition a (B3)
const B: u64 = 0x2020;
const OUT: u64 = 0x2030;
const RET: u64 = 0x2040;
const SP: u64 = 0x8000;
const EL1: u64 = 0b0101;
const GT_T: u64 = EL1;
const GT_F: u64 = 0b0100 << 28 | EL1;
const LT_T: u64 = 0b1000 << 28 | EL1;

fn plan(frameless: bool) -> Plan {
    let mut p = Plan::default();
    p.decisions.insert("c".into(), parse("a && b").unwrap());
    let cond = |cond, cc| Role::Condition { copy: "c".into(), cond, value: ValueFn::Flags(cc), reg: 0, control_dependent: true };
    p.add(A, cond(0, Cc::Gt));
    p.add(A2, cond(0, Cc::Gt));
    p.add(B, cond(1, Cc::Lt));
    p.add(OUT, Role::Outcome { copy: "c".into(), value: ValueFn::Zero { when_zero: false, bits: 32 }, reg: 0, sp_delta: 0 });
    p.add(RET, Role::Return { copies: vec!["c".into()], frameless });
    p
}

fn pt(addr: u64, cpsr: u64) -> Record {
    Record::point(addr, cpsr, SP, &[0])
}
fn out(v: bool) -> Record {
    Record::point(OUT, EL1, SP, &[v as u64])
}
fn b(k: u32) -> Record {
    Record::boundary(BOUNDARY, Boundary::Begin(k))
}
fn e(k: u32) -> Record {
    Record::boundary(BOUNDARY, Boundary::End(k))
}
fn run_end() -> Record {
    Record::boundary(BOUNDARY, Boundary::RunEnd)
}
fn results(recs: &[(u32, &str)]) -> Results {
    Results { run_id: "r".into(), records: recs.iter().map(|&(o, t)| ResultRecord { ordinal: o, test: t.into(), status: "pass".into(), requirements: vec!["R".into()] }).collect() }
}

#[test]
fn b1_a_register_the_record_did_not_carry_is_refused() {
    let mut p = plan(false);
    p.roles.get_mut(&OUT).unwrap()[0] = Role::Outcome { copy: "c".into(), value: ValueFn::Zero { when_zero: false, bits: 32 }, reg: 1, sp_delta: 0 };
    let recs = vec![b(1), pt(A, GT_T), pt(B, LT_T), out(true), e(1), run_end()];
    let err = reconstruct_records(&p, BOUNDARY, &recs, &results(&[(1, "t")])).unwrap_err();
    assert!(err.0.contains("reads register 1"), "{err:?}");
    // A register past 4 is refused by the plan check, not by a panic.
    p.roles.get_mut(&OUT).unwrap()[0] = Role::Outcome { copy: "c".into(), value: ValueFn::Zero { when_zero: false, bits: 32 }, reg: 4, sp_delta: 0 };
    assert!(p.validate().is_err());
    // read() refuses non-zero bytes past the carried registers.
    let mut w = Writer::new(&header());
    let mut r = pt(A, GT_T);
    r.regs[2] = 7; // nregs = 1
    w.push(&r);
    assert!(read(&w.finish()).is_err());
}

#[test]
fn b2_frameless_return_ends_the_open_evaluation() {
    // One SP throughout. Call 1 observes a = T and returns early; call 2
    // observes b = T and reaches the outcome. Never one evaluation.
    let recs = vec![b(1), pt(A, GT_T), Record::point(RET, EL1, SP, &[]), pt(B, LT_T), out(true), e(1), run_end()];
    let rec = reconstruct_records(&plan(true), BOUNDARY, &recs, &results(&[(1, "t")])).unwrap();
    assert!(rec.evaluations.is_empty(), "{:?}", rec.evaluations);
    assert!(rec.incomplete.contains(&("c".into(), Incomplete::Return)));
}

#[test]
fn b3_two_points_of_one_condition_must_agree() {
    let r = results(&[(1, "t")]);
    let disagree = vec![b(1), pt(A, GT_T), pt(A2, GT_F), pt(B, LT_T), out(false), e(1), run_end()];
    let rec = reconstruct_records(&plan(false), BOUNDARY, &disagree, &r).unwrap();
    assert!(rec.contradicted["c"].contains("disagree"), "{:?}", rec.contradicted);
    assert!(matches!(&rec.checks["c"].path, butterfly_omcdc::reconstruct::CheckState::Failed(why) if why.contains("disagree")), "{:?}", rec.checks);
    assert!(rec.evaluations.is_empty());
    let agree = vec![b(1), pt(A, GT_T), pt(A2, GT_T), pt(B, LT_T), out(true), e(1), run_end()];
    let rec = reconstruct_records(&plan(false), BOUNDARY, &agree, &r).unwrap();
    assert_eq!(rec.evaluations.len(), 1);
    assert!(rec.incomplete.is_empty() && rec.contradicted.is_empty());
}

#[test]
fn b4_duplicate_ordinals_are_refused() {
    let r = Results {
        run_id: "r".into(),
        records: vec![
            ResultRecord { ordinal: 1, test: "x".into(), status: "fail".into(), requirements: vec!["R".into()] },
            ResultRecord { ordinal: 1, test: "y".into(), status: "pass".into(), requirements: vec!["R".into()] },
        ],
    };
    let recs = vec![b(1), pt(A, GT_T), pt(B, LT_T), out(true), e(1), run_end()];
    assert!(reconstruct_records(&plan(false), BOUNDARY, &recs, &r).is_err());
    let mut w = Writer::new(&header());
    for x in &recs {
        w.push(x);
    }
    let trace = w.finish();
    let rb = serde_json::to_vec(&r).unwrap();
    let m = Manifest {
        run_id: "r".into(),
        trace_sha256: sha256_hex(&trace),
        results_sha256: sha256_hex(&rb),
        plan_digest: "p".into(),
        map: vec![(1, "x".into()), (1, "y".into())],
        seal: String::new(),
    }
    .sealed();
    let err = bind(&trace, &rb, Some(&m)).unwrap_err();
    assert!(err.0.contains("twice"), "{err}");
}

fn ev(id: &str, values: Vec<Val>, outcome: bool) -> Evaluation {
    Evaluation { id: EvalId { run: "r".into(), ordinal: 1, test: id.into(), copy: "c".into(), records: (0, 1) }, values, outcome, passed: true, traced: true }
}

#[test]
fn b5_impossible_vectors_are_refused() {
    let d = parse("a && b").unwrap();
    // b evaluated after a = F, and wrong outcomes: no decision produces these.
    let p = ev("p", vec![Val::Observed(false), Val::Observed(true)], true);
    let q = ev("q", vec![Val::Observed(true), Val::Observed(true)], false);
    assert!(pairs(Form::UniqueCause, &d, &[p, q]).is_err());
}

#[test]
fn b6_conflicting_duplicate_identity_is_refused_and_order_does_not_matter() {
    let d = parse("a && b").unwrap();
    let t = ev("same", vec![Val::Observed(true), Val::Observed(true)], true);
    let f = ev("same", vec![Val::Observed(false), Val::NotEvaluated], false);
    let other = ev("other", vec![Val::Observed(true), Val::Observed(true)], true);
    assert!(pairs(Form::UniqueCause, &d, &[t.clone(), f.clone(), other.clone()]).is_err());
    assert!(pairs(Form::UniqueCause, &d, &[other.clone(), f, t.clone()]).is_err());
    // Exact duplicates are one evaluation.
    assert!(pairs(Form::UniqueCause, &d, &[t.clone(), t, other]).is_ok());
}

#[test]
fn d1_narrow_rewrites_hold_whatever_the_upper_register_bits_are() {
    // tbnz x0, #63 is not an i32 sign test: bits 63:32 are unspecified.
    let bit63 = Rewrite::Test(ValueFn::Bit { bit: 63, when_set: true });
    // Refused before any search: only the type's own sign bit has a proof
    // (prototype review 2 made the check a proof, not a sample).
    assert_eq!(check_rewrite(IntTy::I32, Rel::Lt, 0, bit63), Err(RewriteError::NotProvable));
    // Bit 31 is (H72's positive case).
    assert_eq!(check_rewrite(IntTy::I32, Rel::Lt, 0, Rewrite::Test(ValueFn::Bit { bit: 31, when_set: true })), Ok(()));
    // cbz x0 (64-bit) is not a 32-bit zero test; cbz w0 is.
    for ty in [IntTy::I32, IntTy::U32] {
        assert!(check_rewrite(ty, Rel::Eq, 0, Rewrite::Test(ValueFn::Zero { when_zero: true, bits: 64 })).is_err());
        assert_eq!(check_rewrite(ty, Rel::Eq, 0, Rewrite::Test(ValueFn::Zero { when_zero: true, bits: 32 })), Ok(()));
    }
    // An immediate no `cmp w` encodes.
    let wide = Rewrite::CmpImm { imm: 0x1_0000_0001, cc: Cc::Ge, width: 32 };
    assert_eq!(check_rewrite(IntTy::I32, Rel::Gt, 0, wide), Err(RewriteError::NotEncodable));
    let unencodable = Rewrite::CmpImm { imm: 0x1001, cc: Cc::Ge, width: 32 };
    assert_eq!(check_rewrite(IntTy::I32, Rel::Gt, 0x1000, unencodable), Err(RewriteError::NotEncodable));
}

#[test]
fn d3_a_returned_bool_outcome_at_ret_finds_its_frame() {
    // The outcome is read at `ret`, with the caller's SP (frame size 16), at
    // the same address as the function's return.
    let mut p = Plan::default();
    p.decisions.insert("c".into(), parse("a && b").unwrap());
    p.add(A, Role::Condition { copy: "c".into(), cond: 0, value: ValueFn::Flags(Cc::Gt), reg: 0, control_dependent: true });
    p.add(B, Role::Condition { copy: "c".into(), cond: 1, value: ValueFn::Flags(Cc::Lt), reg: 0, control_dependent: true });
    p.add(RET, Role::Outcome { copy: "c".into(), value: ValueFn::Zero { when_zero: false, bits: 32 }, reg: 0, sp_delta: 16 });
    p.add(RET, Role::Return { copies: vec!["c".into()], frameless: false });
    let recs = vec![b(1), pt(A, GT_T), pt(B, LT_T), Record::point(RET, EL1, SP + 16, &[1]), e(1), run_end()];
    let rec = reconstruct_records(&p, BOUNDARY, &recs, &results(&[(1, "t")])).unwrap();
    assert_eq!(rec.evaluations.len(), 1, "{:?} {:?}", rec.orphans, rec.incomplete);
    assert!(rec.evaluations[0].outcome);
}

#[test]
fn d4_a_test_with_no_window_is_refused() {
    let recs = vec![b(1), e(1), b(3), e(3), run_end()];
    let err = reconstruct_records(&plan(false), BOUNDARY, &recs, &results(&[(1, "x"), (2, "y"), (3, "z")])).unwrap_err();
    assert!(err.0.contains("ordinal 2"), "{err:?}");
}

fn header() -> Header {
    Header {
        format: "butterfly-cond-trace/1".into(),
        run_id: "r".into(),
        plan_digest: "p".into(),
        image_digests: vec![],
        qemu_sha256: "q".into(),
        machine: "m".into(),
        cpu: "c".into(),
        options: String::new(),
        plugin_api: 6,
        plugin_sha256: "d".into(),
        vcpus: 1,
        boundary_addr: BOUNDARY,
        text_addr: 0,
        text_len: 0,
        segments: Vec::new(),
        guarded: Vec::new(),
        confined: true,
    }
}

#[test]
fn d5_vcpus_and_plugin_api_are_enforced() {
    let mut h = header();
    h.vcpus = 8;
    assert!(read(&Writer::new(&h).finish()).is_err());
    let mut h = header();
    h.plugin_api = 1;
    assert!(read(&Writer::new(&h).finish()).is_err());
    let mut w = Writer::new(&header());
    let mut r = pt(A, GT_T);
    r.vcpu = 3;
    w.push(&r);
    assert!(read(&w.finish()).is_err());
    let recs = vec![b(1), r, e(1), run_end()];
    assert!(reconstruct_records(&plan(false), BOUNDARY, &recs, &results(&[(1, "t")])).is_err());
}

#[test]
fn m1_masking_beyond_its_limit_is_an_error_not_a_panic() {
    let text: String = (b'a'..=b'u').map(|c| (c as char).to_string()).collect::<Vec<_>>().join(" && ");
    let d = parse(&text).unwrap();
    assert_eq!(d.conditions, 21);
    assert!(pairs(Form::Masking, &d, &[]).is_err());
    assert!(pairs(Form::UniqueCause, &d, &[]).is_ok());
}

#[test]
fn m2_plan_with_an_out_of_range_condition_is_refused() {
    let mut p = Plan::default();
    p.decisions.insert("c".into(), parse("a").unwrap());
    p.add(A, Role::Condition { copy: "c".into(), cond: 7, value: ValueFn::Flags(Cc::Gt), reg: 0, control_dependent: true });
    p.add(OUT, Role::Outcome { copy: "c".into(), value: ValueFn::Const(true), reg: 0, sp_delta: 0 });
    assert!(p.validate().is_err());
    let recs = vec![b(1), pt(A, GT_T), e(1), run_end()];
    assert!(reconstruct_records(&p, BOUNDARY, &recs, &results(&[(1, "t")])).is_err());
}

#[test]
fn m3_no_panics_on_edge_inputs() {
    assert!(!ValueFn::Bit { bit: 64, when_set: true }.eval(butterfly_omcdc::cc::Nzcv::from_cpsr(0), u64::MAX));
    assert!(ValueFn::Bit { bit: 64, when_set: false }.eval(butterfly_omcdc::cc::Nzcv::from_cpsr(0), u64::MAX));
}

#[test]
fn m4_end_padding_unknown_fields_and_ordinal_range() {
    let bytes = Writer::new(&header()).finish();
    let n = bytes.len();
    let mut padded = bytes.clone();
    padded[n - 64 + 20] = 1; // end record padding
    assert!(read(&padded).is_err());
    let mut extra = String::from_utf8(bytes[..bytes.iter().position(|&b| b == b'\n').unwrap()].to_vec()).unwrap();
    extra.insert_str(1, "\"surprise\":1,");
    let mut w2 = extra.into_bytes();
    w2.push(b'\n');
    // Refused as a header, not for the records it lacks (review of cb634ae).
    assert!(matches!(read(&w2), Err(butterfly_omcdc::trace::TraceError::Header(_))), "unknown header fields are refused (before the seal): {:?}", read(&w2).err());
    let mut big = Record::boundary(BOUNDARY, Boundary::Begin(1));
    big.regs[1] = u64::from(u32::MAX) + 1;
    assert_eq!(big.as_boundary(), None);
    assert!(reconstruct_records(&plan(false), BOUNDARY, &[big, run_end()], &results(&[(1, "t")])).is_err());
}

#[test]
fn m7_whitespace_separates_tokens_and_empty_requirements_do_not_trace() {
    assert!(parse("a & & b").is_err());
    assert!(parse("a && b").is_ok());
    assert!(parse("a ^ b & c").is_ok());
    let r = Results { run_id: "r".into(), records: vec![ResultRecord { ordinal: 1, test: "t".into(), status: "pass".into(), requirements: vec!["  ".into()] }] };
    let recs = vec![b(1), pt(A, GT_T), pt(B, LT_T), out(true), e(1), run_end()];
    let rec = reconstruct_records(&plan(false), BOUNDARY, &recs, &r).unwrap();
    assert!(!rec.evaluations[0].traced);
}

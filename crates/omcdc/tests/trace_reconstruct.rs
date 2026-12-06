//! M4/M5: the sealed trace, run binding, and reconstruction (design §4.4,
//! §4.5; H67, H73, H74, H79, H82, plus tamper cases). Traces here are built
//! by hand, record by record, as the plugin would write them for
//! `if a > 0 && b < 10` compiled at O0 as two `b.cc` points and an outcome
//! point.

use butterfly_omcdc::cc::{Cc, ValueFn};
use butterfly_omcdc::decision::parse;
use butterfly_omcdc::pairs::{pairs, Form};
use butterfly_omcdc::reconstruct::{reconstruct_records as reconstruct, CheckState, Incomplete, Plan, Role};
use butterfly_omcdc::trace::{bind, read, sha256_hex, Boundary, Header, Manifest, Qualified, Record, ResultRecord, Results, TraceError, Writer};

const BOUNDARY: u64 = 0x4000_1000;
const A: u64 = 0x4008_0010; // b.cc for a > 0: "gt" true means a is true
const B: u64 = 0x4008_0020; // b.cc for b < 10: "lt" true means b is true
const OUT: u64 = 0x4008_0030; // outcome point: cbnz w0 (decision value in w0)
const RET: u64 = 0x4008_0040;
const SP: u64 = 0x4010_0000;

// NZCV patterns (cpsr bits 31:28) that make gt/lt true or false; EL1, SPSel 1.
const EL1: u64 = 0b0101;
const GT_TRUE: u64 = EL1; // NZCV = 0000: N=V, Z=0
const GT_FALSE: u64 = 0b0100 << 28 | EL1; // Z=1
const LT_TRUE: u64 = 0b1000 << 28 | EL1; // N!=V
const LT_FALSE: u64 = EL1; // NZCV = 0000: N=V

fn plan() -> Plan {
    let mut p = Plan::default();
    p.decisions.insert("copy-0".into(), parse("a && b").unwrap());
    p.add(A, Role::Condition { copy: "copy-0".into(), cond: 0, value: ValueFn::Flags(Cc::Gt), reg: 0, control_dependent: true });
    p.add(B, Role::Condition { copy: "copy-0".into(), cond: 1, value: ValueFn::Flags(Cc::Lt), reg: 0, control_dependent: true });
    p.add(OUT, Role::Outcome { copy: "copy-0".into(), value: ValueFn::Zero { when_zero: false, bits: 32 }, reg: 0, sp_delta: 0 });
    p.add(RET, Role::Return { copies: vec!["copy-0".into()], frameless: false });
    p
}

fn header(run: &str) -> Header {
    Header {
        format: "butterfly-cond-trace/1".into(),
        run_id: run.into(),
        plan_digest: "plan-1".into(),
        image_digests: vec![("flight.text".into(), "ab".repeat(32))],
        qemu_sha256: "ef".repeat(32),
        machine: "virt".into(),
        cpu: "cortex-a57".into(),
        options: "semihosting".into(),
        plugin_api: 6,
        plugin_sha256: "cd".repeat(32),
        vcpus: 1,
        boundary_addr: BOUNDARY,
        text_addr: 0,
        text_len: 0,
        segments: Vec::new(),
        guarded: Vec::new(),
        confined: true,
    }
}

/// The qualified configuration [`header`] is of.
fn qualified() -> Qualified {
    Qualified {
        name: "virt cortex-a57".into(),
        qemu_version: "QEMU emulator version 11.0.3".into(),
        qemu_sha256: "ef".repeat(32),
        machine: "virt".into(),
        cpu: "cortex-a57".into(),
        options: "semihosting".into(),
        plugin_api: 6,
        plugin_sha256: "cd".repeat(32),
    }
}

fn pt(addr: u64, cpsr: u64) -> Record {
    Record::point(addr, cpsr, SP, &[0])
}
fn out(v: bool) -> Record {
    Record::point(OUT, EL1, SP, &[v as u64])
}
fn begin(k: u32) -> Record {
    Record::boundary(BOUNDARY, Boundary::Begin(k))
}
fn end(k: u32) -> Record {
    Record::boundary(BOUNDARY, Boundary::End(k))
}
fn run_end() -> Record {
    Record::boundary(BOUNDARY, Boundary::RunEnd)
}

/// One evaluation of `a && b` at the given inputs, as O0 code executes it.
fn eval_records(a: bool, b: bool) -> Vec<Record> {
    let mut v = vec![pt(A, if a { GT_TRUE } else { GT_FALSE })];
    if a {
        v.push(pt(B, if b { LT_TRUE } else { LT_FALSE }));
    }
    v.push(out(a && b));
    v
}

fn results(run: &str, recs: &[(u32, &str, &str)]) -> Results {
    Results {
        run_id: run.into(),
        records: recs.iter().map(|&(o, t, s)| ResultRecord { ordinal: o, test: t.into(), status: s.into(), requirements: vec!["LLR-1".into()] }).collect(),
    }
}

fn seal(run: &str, records: &[Record]) -> Vec<u8> {
    let mut w = Writer::new(&header(run));
    for r in records {
        w.push(r);
    }
    w.finish()
}

fn manifest(run: &str, trace: &[u8], res: &Results) -> Manifest {
    Manifest {
        run_id: run.into(),
        trace_sha256: sha256_hex(trace),
        results_sha256: sha256_hex(&serde_json::to_vec(res).unwrap()),
        plan_digest: "plan-1".into(),
        map: res.records.iter().map(|r| (r.ordinal, r.test.clone())).collect(),
        seal: String::new(),
    }
    .sealed()
}

/// Two tests: P runs (a=F, b=T), Q runs (a=T, b=T).
fn two_test_run(_run: &str) -> Vec<Record> {
    let mut v = vec![begin(1)];
    v.extend(eval_records(false, true));
    v.push(end(1));
    v.push(begin(2));
    v.extend(eval_records(true, true));
    v.push(end(2));
    v.push(run_end());
    v
}

#[test]
fn sealed_trace_round_trips_and_refuses_tampering() {
    let recs = two_test_run("run-1");
    let bytes = seal("run-1", &recs);
    let t = read(&bytes).unwrap();
    assert_eq!(t.records, recs);
    assert_eq!(t.header.run_id, "run-1");

    // Truncated: the end record is gone.
    assert_eq!(read(&bytes[..bytes.len() - 64]), Err(TraceError::NoEndRecord));
    // Ragged.
    assert!(matches!(read(&bytes[..bytes.len() - 1]), Err(TraceError::Ragged(_))));
    // Appended after the end record.
    let mut appended = bytes.clone();
    appended.extend_from_slice(&bytes[bytes.len() - 128..bytes.len() - 64]);
    assert_eq!(read(&appended), Err(TraceError::DataAfterEnd));
    // Edited: one bit of one record.
    let nl = bytes.iter().position(|&b| b == b'\n').unwrap();
    let mut edited = bytes.clone();
    edited[nl + 1 + 64 + 16] ^= 0x10; // cpsr of record 1
    assert_eq!(read(&edited), Err(TraceError::Seal));
    // Edited header.
    let mut hdr = bytes.clone();
    let at = hdr.windows(5).position(|w| w == b"run-1").unwrap();
    hdr[at + 4] = b'2';
    assert_eq!(read(&hdr), Err(TraceError::Seal));
}

#[test]
fn h67_crossed_runs_are_refused_before_pairing() {
    // Two otherwise identical runs (same image, plan, ordinals, tests): in
    // run-1 Q passes, in run-2 Q fails. Crossing trace and results fails.
    let t1 = seal("run-1", &two_test_run("run-1"));
    let t2 = seal("run-2", &two_test_run("run-2"));
    let r1 = results("run-1", &[(1, "P", "pass"), (2, "Q", "pass")]);
    let r2 = results("run-2", &[(1, "P", "pass"), (2, "Q", "fail")]);
    let (rb1, rb2) = (serde_json::to_vec(&r1).unwrap(), serde_json::to_vec(&r2).unwrap());
    let m1 = manifest("run-1", &t1, &r1);
    let m2 = manifest("run-2", &t2, &r2);
    assert!(bind(&t1, &rb1, Some(&m1)).is_ok());
    assert!(bind(&t2, &rb2, Some(&m2)).is_ok());
    // Crossed: run-1's trace with run-2's results, under either manifest.
    assert!(bind(&t1, &rb2, Some(&m1)).is_err());
    assert!(bind(&t1, &rb2, Some(&m2)).is_err());
    // A manifest naming run-1 over run-2's (renamed) results still fails on digest.
    let mut r2_renamed = r2.clone();
    r2_renamed.run_id = "run-1".into();
    let rb2r = serde_json::to_vec(&r2_renamed).unwrap();
    assert!(bind(&t1, &rb2r, Some(&m1)).is_err());
    // No manifest (H86's last step).
    assert!(bind(&t1, &rb1, None).is_err());
}

#[test]
fn h82_transposed_map_is_refused_even_when_sealed() {
    let t = seal("run-1", &two_test_run("run-1"));
    let r = results("run-1", &[(1, "P", "pass"), (2, "Q", "fail")]);
    let rb = serde_json::to_vec(&r).unwrap();
    let mut m = manifest("run-1", &t, &r);
    m.map = vec![(1, "Q".into()), (2, "P".into())];
    let m = m.sealed(); // internally consistent seal over a wrong map
    assert!(m.seal_ok());
    let e = bind(&t, &rb, Some(&m)).unwrap_err();
    assert!(e.0.contains("ordinal-to-test map"), "{e}");
    // The correctly mapped manifest over the same files binds.
    assert!(bind(&t, &rb, Some(&manifest("run-1", &t, &r))).is_ok());
    // A tampered manifest (seal no longer matches).
    let mut bad = manifest("run-1", &t, &r);
    bad.plan_digest = "plan-2".into();
    assert!(bind(&t, &rb, Some(&bad)).is_err());
}

#[test]
fn reconstruction_names_each_half_and_pairs_a() {
    let r = results("run-1", &[(1, "P", "pass"), (2, "Q", "pass")]);
    let rec = reconstruct(&plan(), BOUNDARY, &two_test_run("run-1"), &r).unwrap();
    assert_eq!(rec.evaluations.len(), 2);
    assert!(rec.incomplete.is_empty() && rec.orphans.is_empty() && rec.contradicted.is_empty());
    let ps = pairs(Form::UniqueCause, &parse("a && b").unwrap(), &rec.evaluations).unwrap();
    let a = ps[0].as_ref().expect("a proven by P and Q");
    assert_eq!((a.halves.0.test.as_str(), a.halves.1.test.as_str()), ("P", "Q"));
    assert_eq!((a.halves.0.run.as_str(), a.halves.0.ordinal, a.halves.1.ordinal), ("run-1", 1, 2));
    assert_eq!(a.halves.0.records, (1, 2)); // a-point, outcome
    assert_eq!(a.halves.1.records, (5, 7)); // a-point, b-point, outcome
    assert!(ps[1].is_none());
}

#[test]
fn h74_failing_test_and_retry_never_lend_credit() {
    // Run 1: P observes a=F and passes; Q observes a=T and fails. No pair.
    let r1 = results("run-1", &[(1, "P", "pass"), (2, "Q", "fail")]);
    let e1 = reconstruct(&plan(), BOUNDARY, &two_test_run("run-1"), &r1).unwrap().evaluations;
    assert!(pairs(Form::UniqueCause, &parse("a && b").unwrap(), &e1).unwrap().iter().all(Option::is_none));
    // Run 2 (retry): both pass but both observe only a=F.
    let mut only_false = vec![begin(1)];
    only_false.extend(eval_records(false, true));
    only_false.extend([end(1), begin(2)]);
    only_false.extend(eval_records(false, true));
    only_false.extend([end(2), run_end()]);
    let r2 = results("run-2", &[(1, "P", "pass"), (2, "Q", "pass")]);
    let e2 = reconstruct(&plan(), BOUNDARY, &only_false, &r2).unwrap().evaluations;
    assert!(pairs(Form::UniqueCause, &parse("a && b").unwrap(), &e2).unwrap().iter().all(Option::is_none));
    // Mixing the runs is refused, never paired.
    let mixed: Vec<_> = e1.iter().chain(&e2).cloned().collect();
    assert!(pairs(Form::UniqueCause, &parse("a && b").unwrap(), &mixed).is_err());
    // Run 2 with Q observing a=T: one pair, both witnesses in run 2.
    let r2b = results("run-2", &[(1, "P", "pass"), (2, "Q", "pass")]);
    let e2b = reconstruct(&plan(), BOUNDARY, &two_test_run("run-2"), &r2b).unwrap().evaluations;
    let p = pairs(Form::UniqueCause, &parse("a && b").unwrap(), &e2b).unwrap()[0].clone().unwrap();
    assert_eq!((p.halves.0.run.as_str(), p.halves.1.run.as_str()), ("run-2", "run-2"));
}

#[test]
fn h73_boundaries_close_evaluations_and_orphans_earn_nothing() {
    // A times out after its first condition (a=T); its window ends. In B's
    // window: an outcome at the same key (orphan), then a fresh evaluation.
    let recs = vec![begin(1), pt(A, GT_TRUE), end(1), begin(2), out(true), pt(A, GT_TRUE), pt(B, LT_TRUE), out(true), end(2), run_end()];
    let r = results("run-1", &[(1, "A", "timeout"), (2, "B", "pass")]);
    let rec = reconstruct(&plan(), BOUNDARY, &recs, &r).unwrap();
    assert_eq!(rec.incomplete, vec![("copy-0".to_string(), Incomplete::Boundary)]);
    assert_eq!(rec.orphans, vec![("copy-0".to_string(), 4)]);
    assert_eq!(rec.evaluations.len(), 1);
    let e = &rec.evaluations[0];
    assert_eq!((e.id.test.as_str(), e.id.records), ("B", (5, 7)), "both ends in B's window");
    // Without A's end boundary the trace is refused.
    let mut no_end = recs.clone();
    no_end.remove(2);
    assert!(reconstruct(&plan(), BOUNDARY, &no_end, &r).is_err());
}

#[test]
fn boundary_order_and_plan_violations_are_refused() {
    let r = results("run-1", &[(1, "P", "pass"), (2, "Q", "pass")]);
    // Each case is a whole trace but for the one violation it names, and is
    // refused for that violation (review of cb634ae: a case missing ordinal
    // 2 was refused for that alone, whatever it was meant to show).
    let whole = vec![begin(1), end(1), begin(2), end(2), run_end()];
    assert!(reconstruct(&plan(), BOUNDARY, &whole, &r).is_ok(), "the control");
    let bad: Vec<(Vec<Record>, &str)> = vec![
        (vec![begin(2), end(2), begin(1), end(1), run_end()], "out of order or repeated"),
        (vec![begin(1), end(1), begin(1), end(1), begin(2), end(2), run_end()], "out of order or repeated"),
        (vec![begin(1), end(1), begin(2), end(2), begin(3), end(3), run_end()], "ordinal 3 is not in the results"),
        (vec![begin(1), begin(2), end(2), end(1), run_end()], "inside an open test window"),
        (vec![begin(1), end(1), begin(2), end(2)], "no run-end boundary"),
        (vec![begin(1), end(1), begin(2), end(2), run_end(), begin(2)], "after the run's end boundary"),
        (vec![begin(1), Record::point(0xdead, EL1, SP, &[0]), end(1), begin(2), end(2), run_end()], "0xdead is not in the plan"),
        (vec![Record::boundary(0x9999, Boundary::Begin(1)), end(1), begin(2), end(2), run_end()], "the plan's boundary is"),
    ];
    for (i, (recs, why)) in bad.iter().enumerate() {
        let e = reconstruct(&plan(), BOUNDARY, recs, &r).unwrap_err();
        assert!(e.0.contains(why), "case {i} must be refused for {why:?}: {e:?}");
    }
}

#[test]
fn outcome_and_path_checks_contradict_a_wrong_mapping() {
    let r = results("run-1", &[(1, "P", "pass")]);
    // Outcome check: a=T, b=T observed, but the outcome point says false
    // (e.g. a flipped polarity at the outcome).
    let recs = vec![begin(1), pt(A, GT_TRUE), pt(B, LT_TRUE), out(false), end(1), run_end()];
    let rec = reconstruct(&plan(), BOUNDARY, &recs, &r).unwrap();
    assert!(rec.contradicted["copy-0"].starts_with("outcome check"));
    assert!(rec.evaluations.is_empty());
    // Each check's result is kept (object-mcdc-cli-and-viewer.md §9.2): the
    // path held, the outcome check failed, the template does not apply.
    let c = &rec.checks["copy-0"];
    assert_eq!(c.path, CheckState::Passed(1));
    assert!(matches!(&c.outcome, CheckState::Failed(why) if why.starts_with("outcome check")), "{c:?}");
    assert!(matches!(c.template, CheckState::Inapplicable(_)), "{c:?}");
    // Path check: a=F, yet b's control-dependent point ran.
    let recs = vec![begin(1), pt(A, GT_FALSE), pt(B, LT_TRUE), out(false), end(1), run_end()];
    let rec = reconstruct(&plan(), BOUNDARY, &recs, &r).unwrap();
    assert!(rec.contradicted["copy-0"].starts_with("path check"));
    let c = &rec.checks["copy-0"];
    assert!(matches!(&c.path, CheckState::Failed(why) if why.starts_with("path check")), "{c:?}");
    assert!(matches!(c.outcome, CheckState::Unavailable(_)), "the outcome is not checked on a broken path: {c:?}");
    // A contradicted copy loses even its good evaluations.
    let mut recs = vec![begin(1)];
    recs.extend(eval_records(false, true));
    recs.extend([pt(A, GT_TRUE), pt(B, LT_TRUE), out(false), end(1), run_end()]);
    let rec = reconstruct(&plan(), BOUNDARY, &recs, &r).unwrap();
    assert!(rec.evaluations.is_empty());
}

#[test]
fn incomplete_on_reentry_return_and_outside_tests() {
    let r = results("run-1", &[(1, "P", "pass")]);
    let recs = vec![
        pt(A, GT_TRUE), // outside any window
        begin(1),
        pt(A, GT_TRUE),
        pt(A, GT_FALSE), // the same point again before the outcome: re-entry
        out(false),
        pt(A, GT_TRUE),
        Record::point(RET, EL1, SP + 16, &[]), // the frame returns (caller SP is higher)
        end(1),
        run_end(),
    ];
    let rec = reconstruct(&plan(), BOUNDARY, &recs, &r).unwrap();
    assert_eq!(rec.outside_tests, 1);
    let mut why: Vec<_> = rec.incomplete.iter().map(|(_, w)| w.clone()).collect();
    why.sort();
    assert_eq!(why, vec![Incomplete::Return, Incomplete::Reentry]);
    assert_eq!(rec.evaluations.len(), 1, "only the re-entered evaluation (a=F) completes");
    assert!(rec.contradicted.is_empty());
}

#[test]
fn d2_missing_on_path_observation_at_the_outcome_contradicts() {
    // a = T observed, then the outcome: b is on the path but was never
    // observed. At the outcome that is a wrong mapping (052.3), not an
    // incomplete evaluation, and the copy loses all its credit.
    let r = results("run-1", &[(1, "P", "pass")]);
    let mut recs = vec![begin(1)];
    recs.extend(eval_records(false, true)); // a good evaluation first
    recs.extend([pt(A, GT_TRUE), out(true), end(1), run_end()]);
    let rec = reconstruct(&plan(), BOUNDARY, &recs, &r).unwrap();
    assert!(rec.contradicted["copy-0"].contains("condition 1 is on the evaluated path but was not observed"), "{:?}", rec.contradicted);
    assert!(rec.evaluations.is_empty());
}

#[test]
fn recursion_keeps_caller_and_callee_apart() {
    // H25: the same copy evaluated in a caller frame (SP) and, before its
    // outcome, in a callee frame (SP - 64). The callee's return (at the
    // caller's SP) must not kill the caller's evaluation.
    let callee = SP - 64;
    let r = results("run-1", &[(1, "P", "pass")]);
    let recs = vec![
        begin(1),
        pt(A, GT_TRUE),                           // caller: a = T
        Record::point(A, GT_FALSE, callee, &[0]), // callee: a = F
        Record::point(OUT, EL1, callee, &[0]),    // callee outcome F
        Record::point(RET, EL1, SP, &[]),         // callee returns to caller SP
        pt(B, LT_TRUE),                           // caller: b = T
        out(true),                                // caller outcome T
        end(1),
        run_end(),
    ];
    let rec = reconstruct(&plan(), BOUNDARY, &recs, &r).unwrap();
    assert!(rec.incomplete.is_empty(), "{:?}", rec.incomplete);
    assert_eq!(rec.evaluations.len(), 2);
    let ps = pairs(Form::UniqueCause, &parse("a && b").unwrap(), &rec.evaluations).unwrap();
    assert!(ps[0].is_some(), "caller (T,T)→T and callee (F,–)→F prove a");
}

/// Review of 1d9a091: a condition point counts only when its lead ran just
/// before it. Here `a > 0` is `cmp w0, #0` at A - 4 and `b.gt` at A.
#[test]
fn a_point_without_its_lead_contradicts_the_mapping() {
    use butterfly_omcdc::reconstruct::{Compare, Lead};
    let lead = A - 4;
    let mut p = Plan::default();
    p.decisions.insert("copy-0".into(), parse("a").unwrap());
    p.add(A, Role::Condition { copy: "copy-0".into(), cond: 0, value: ValueFn::Flags(Cc::Gt), reg: 0, control_dependent: true });
    p.add(OUT, Role::Outcome { copy: "copy-0".into(), value: ValueFn::Zero { when_zero: false, bits: 32 }, reg: 0, sp_delta: 0 });
    p.leads.insert(A, Lead { addrs: vec![lead], compare: Some(Compare { add: false, imm: 0, bits: 32 }) });
    assert!(p.file_text().contains(&format!("{lead:x}\n")), "the lead is traced");
    // The compare's record carries the compared register; `cmp 5, #0`
    // leaves C alone set, and `cmp 0, #0` leaves Z and C.
    let cmp = |x: u64| Record::point(lead, EL1, SP, &[x]);
    let (five, zero) = (0b0010 << 28 | EL1, 0b0110 << 28 | EL1);
    let res = results("run-1", &[(1, "t1", "pass"), (2, "t2", "pass")]);
    let run = |first: Vec<Record>, second: Vec<Record>| {
        let mut v = vec![begin(1)];
        v.extend(first);
        v.extend([end(1), begin(2)]);
        v.extend(second);
        v.extend([end(2), run_end()]);
        reconstruct(&p, BOUNDARY, &v, &res).unwrap()
    };
    // Compare, then branch, with the compare's flags: two evaluations.
    let ok = run(vec![cmp(5), pt(A, five), out(true)], vec![cmp(0), pt(A, zero), out(false)]);
    assert!(ok.contradicted.is_empty(), "{:?}", ok.contradicted);
    assert_eq!(ok.evaluations.len(), 2);
    let c = &ok.checks["copy-0"];
    assert_eq!((&c.entry, &c.operands, &c.outcome), (&CheckState::Passed(2), &CheckState::Passed(2), &CheckState::Passed(2)), "{c:?}");
    // The branch alone (entered past the compare): the copy earns nothing,
    // in this test or the other.
    let skipped = run(vec![cmp(5), pt(A, five), out(true)], vec![pt(A, zero), out(false)]);
    assert!(skipped.contradicted["copy-0"].contains("entry check"), "{:?}", skipped.contradicted);
    assert!(matches!(&skipped.checks["copy-0"].entry, CheckState::Failed(why) if why.contains("control entered past them")), "{:?}", skipped.checks);
    assert!(skipped.evaluations.is_empty());
    // The compare ran earlier, and something else traced ran in between.
    let stale = run(vec![cmp(5), out(true), pt(A, five), out(true)], vec![]);
    assert!(stale.contradicted["copy-0"].contains("control entered past them"), "{:?}", stale.contradicted);
    // The compare ran in another exception context.
    let other = Record { irq: 1, ..cmp(5) };
    assert!(run(vec![other, pt(A, five), out(true)], vec![]).contradicted.contains_key("copy-0"));
    // The compare ran, of 5, but the flags at the branch are those of 0.
    let wrong = run(vec![cmp(5), pt(A, zero), out(false)], vec![]);
    assert!(wrong.contradicted["copy-0"].contains("the compare at"), "{:?}", wrong.contradicted);
    // The lead ran in order (entry held); the compare's flags are not the
    // branch's (the operand check failed).
    let c = &wrong.checks["copy-0"];
    assert_eq!(c.entry, CheckState::Passed(1));
    assert!(matches!(&c.operands, CheckState::Failed(why) if why.contains("the compare at")), "{c:?}");
    // A lead must belong to a condition point.
    let mut bad = p.clone();
    bad.leads.insert(OUT, Lead { addrs: vec![lead], compare: None });
    assert!(reconstruct(&bad, BOUNDARY, &[run_end()], &res).unwrap_err().0.contains("no condition point"));
    // A compare is of 32 or 64 bits.
    let mut bad = p.clone();
    bad.leads.insert(A, Lead { addrs: vec![lead], compare: Some(Compare { add: false, imm: 0, bits: 16 }) });
    assert!(reconstruct(&bad, BOUNDARY, &[run_end()], &res).unwrap_err().0.contains("neither 32 nor 64"));
}

#[test]
fn indirect_call_checks_are_bound_and_apply_outside_test_windows() {
    use butterfly_omcdc::reconstruct::IndirectCalls;
    const CALL: u64 = A - 4;
    let mut p = plan();
    p.capture.insert(CALL, 9);
    p.indirect_calls = Some(IndirectCalls { sites: [(CALL, Some(9))].into(), targets: [A].into(), ..Default::default() });
    let r = results("run-1", &[]);
    let call = |arg: &[u64]| Record::point(CALL, EL1, SP, arg);
    let check = |p: &Plan, arg: &[u64]| reconstruct(p, BOUNDARY, &[call(arg), run_end()], &r);
    check(&p, &[A]).unwrap();
    assert!(check(&p, &[]).unwrap_err().0.contains("indirect call"));
    assert!(check(&p, &[B]).unwrap_err().0.contains("indirect call"));
    assert!(reconstruct(&p, CALL, &[], &r).unwrap_err().0.contains("boundary masks"));

    let before = p.digest();
    let mut other = Plan { indirect_calls: p.indirect_calls.clone(), ..Plan::default() };
    other.capture.insert(CALL, 9);
    other.indirect_calls.as_mut().unwrap().targets.insert(B);
    let mut changed = p.clone();
    changed.indirect_calls = other.indirect_calls.clone();
    assert_ne!(before, changed.digest(), "target membership is bound even with identical capture addresses");
    assert!(p.merge(other).unwrap_err().0.contains("disagree on indirect call"));
    assert_eq!(before, p.digest());

    p.capture.insert(CALL, 10);
    assert!(p.validate().unwrap_err().0.contains("wrong target register"));
    p.indirect_calls.as_mut().unwrap().sites.insert(CALL, None);
    assert!(check(&p, &[A]).unwrap_err().0.contains("cannot be checked"));
}

/// Returns and indirect jumps are checked like indirect calls: each against
/// the destinations the mapper's analysis gave it.
#[test]
fn returns_and_indirect_jumps_go_where_the_analysis_allows() {
    use butterfly_omcdc::reconstruct::IndirectCalls;
    const SITE: u64 = RET + 8;
    let mut p = plan();
    // The function's own return (it holds a role that reads no register)
    // and a second return elsewhere, both captured in x30.
    p.capture.insert(RET, 30);
    p.capture.insert(SITE, 30);
    p.indirect_calls = Some(IndirectCalls { transfers: [(RET, (Some(30), 0)), (SITE, (Some(30), 0))].into(), groups: vec![[A].into()], ..Default::default() });
    p.validate().unwrap();
    let r = results("run-1", &[]);
    let at = |addr: u64, to: &[u64]| Record::point(addr, EL1, SP, to);
    reconstruct(&p, BOUNDARY, &[at(RET, &[A]), run_end()], &r).unwrap();
    for bad in [&[B][..], &[]] {
        let e = reconstruct(&p, BOUNDARY, &[at(RET, bad), run_end()], &r).unwrap_err();
        assert!(e.0.contains("return or indirect jump"), "{e:?}");
    }
    // After the run's end only a checked transfer with no role may run,
    // and it is still checked.
    reconstruct(&p, BOUNDARY, &[run_end(), at(SITE, &[A])], &r).unwrap();
    assert!(reconstruct(&p, BOUNDARY, &[run_end(), at(SITE, &[B])], &r).unwrap_err().0.contains("return or indirect jump"));
    assert!(reconstruct(&p, BOUNDARY, &[run_end(), at(RET, &[A])], &r).unwrap_err().0.contains("after the run's end"));
    // An authenticated form cannot be checked; a group must exist; the
    // destinations are part of the plan's meaning.
    let digest = p.digest();
    let calls = p.indirect_calls.as_mut().unwrap();
    calls.groups[0].insert(B);
    assert_ne!(digest, p.digest());
    let calls = p.indirect_calls.as_mut().unwrap();
    calls.transfers.insert(SITE, (None, 0));
    assert!(reconstruct(&p, BOUNDARY, &[at(SITE, &[A]), run_end()], &r).unwrap_err().0.contains("cannot be checked"));
    p.indirect_calls.as_mut().unwrap().transfers.insert(SITE, (Some(30), 3));
    assert!(p.validate().unwrap_err().0.contains("no destinations"));
}

/// BF-OMCDC-044: the ingest refuses a trace over the limit, to the byte.
#[test]
fn a_trace_over_the_limit_is_refused_at_ingest() {
    use butterfly_omcdc::trace::read_within;
    let records = two_test_run("run-1");
    let bytes = seal("run-1", &records);
    let limit = bytes.len() as u64;
    assert_eq!(read_within(&bytes, limit).unwrap().records.len(), records.len());
    assert_eq!(read_within(&bytes, limit - 1), Err(TraceError::TooLarge { bytes: limit, limit: limit - 1 }));
    // One more record is the first to cross a limit set at this size.
    let mut longer = records.clone();
    longer.insert(1, pt(A, GT_TRUE));
    let more = seal("run-1", &longer);
    assert_eq!(more.len() as u64, limit + 64);
    assert_eq!(read_within(&more, limit), Err(TraceError::TooLarge { bytes: limit + 64, limit }));
    assert!(read_within(&more, limit + 64).is_ok());
}

/// BF-OMCDC-043 (review of 7eb46a8): the plan binds the test boundary.
#[test]
fn a_trace_with_another_boundary_than_the_plans_is_refused() {
    let res = results("run-1", &[(1, "P", "pass"), (2, "Q", "pass")]);
    let records = two_test_run("run-1");
    let mut p = plan();
    let unbound = p.digest();
    p.boundary = Some(BOUNDARY);
    assert_ne!(unbound, p.digest(), "the boundary is part of the plan's meaning");
    assert_eq!(reconstruct(&p, BOUNDARY, &records, &res).unwrap().evaluations.len(), 2);
    // Another function of the same image, called with the same arguments.
    let moved: Vec<Record> = records.iter().map(|r| if r.addr == BOUNDARY { Record { addr: BOUNDARY + 0x40, ..*r } } else { *r }).collect();
    let e = reconstruct(&p, BOUNDARY + 0x40, &moved, &res).unwrap_err();
    assert!(e.0.contains("the plan binds monarch_test_boundary"), "{e:?}");
    // Plans that bind different boundaries do not merge.
    let mut q = Plan { boundary: Some(BOUNDARY + 0x40), ..Plan::default() };
    q.decisions.insert("copy-1".into(), parse("a").unwrap());
    assert!(p.merge(q).unwrap_err().0.contains("different test boundaries"));
}

#[test]
fn sealed_trace_guards_must_exactly_match_the_bound_plan() {
    use butterfly_omcdc::reconstruct::{reconstruct as reconstruct_bound, Harness, ImageRegion};
    use butterfly_omcdc::trace::Segment;

    let run = "guards";
    let segment = Segment { addr: 0x5000_0000, len: 256, sha256: "cd".repeat(32) };
    let guard = (segment.addr, segment.len);
    let extra = (0x6000_0000, 4);
    let res = results(run, &[(1, "P", "pass"), (2, "Q", "pass")]);
    let rb = serde_json::to_vec(&res).unwrap();
    for has_harness in [false, true] {
        let mut p = plan();
        let image = ImageRegion { addr: BOUNDARY, len: RET - BOUNDARY + 4, sha256: "ab".repeat(32) };
        p.image = Some(image.clone());
        if has_harness {
            p.harness = Some(Harness { text: ImageRegion { addr: guard.0, len: guard.1, sha256: segment.sha256.clone() }, segments: vec![segment.clone()] });
        }
        for guards in [vec![], vec![guard], vec![extra], vec![guard, extra], vec![guard, guard], vec![(guard.0 - 4, guard.1 + 4)], vec![(guard.0, guard.1 - 4)]] {
            let mut h = header(run);
            h.plan_digest = p.digest();
            h.text_addr = image.addr;
            h.text_len = image.len;
            h.image_digests = vec![("text".into(), image.sha256.clone())];
            // Even hashing this range as data does not grant permission to execute it.
            h.segments = vec![segment.clone()];
            h.guarded = guards.clone();
            let mut writer = Writer::new(&h);
            for r in two_test_run(run) {
                writer.push(&r);
            }
            let trace = writer.finish();
            let m = Manifest { plan_digest: p.digest(), ..manifest(run, &trace, &res) }.sealed();
            let bound = bind(&trace, &rb, Some(&m)).unwrap();
            let rec = reconstruct_bound(&p, &bound, &[qualified()]);
            if (has_harness && guards == [guard]) || (!has_harness && guards.is_empty()) {
                assert_eq!(rec.unwrap().evaluations.len(), 2);
            } else {
                assert!(rec.unwrap_err().0.contains("executable guards differ"), "{has_harness} {guards:?}");
            }
        }
    }
}

#[test]
fn a_sealed_trace_must_explicitly_record_its_guard_list() {
    use sha2::{Digest, Sha256};
    let run = "guard-presence";
    let res = results(run, &[(1, "P", "pass"), (2, "Q", "pass")]);
    let rb = serde_json::to_vec(&res).unwrap();
    let original = seal(run, &two_test_run(run));
    assert!(bind(&original, &rb, Some(&manifest(run, &original, &res))).is_ok());
    let nl = original.iter().position(|&b| b == b'\n').unwrap();
    let mut header: serde_json::Value = serde_json::from_slice(&original[..nl]).unwrap();
    assert_eq!(header.as_object_mut().unwrap().remove("guarded"), Some(serde_json::json!([])));
    let mut trace = serde_json::to_vec(&header).unwrap();
    trace.extend_from_slice(&original[nl..]);
    // Seal the new header and the unchanged records as a complete input.
    let footer = trace.len() - butterfly_omcdc::trace::RECORD;
    let digest = Sha256::digest(&trace[..footer]);
    trace[footer + 32..].copy_from_slice(&digest);
    let err = bind(&trace, &rb, Some(&manifest(run, &trace, &res))).unwrap_err();
    assert!(err.0.contains("guarded"), "{err:?}");
}

/// Review of 209f424 (BF-OMCDC-043, TOR-MON-307): a boundary is decoded only
/// as Monarch makes it. An ordinal is 1 to 4294967295; the run's end
/// carries 0; both arguments must have been captured.
#[test]
fn boundaries_are_decoded_only_as_monarch_makes_them() {
    let at = |kind: u64, ordinal: u64, nregs: u8| {
        let mut r = Record::boundary(BOUNDARY, Boundary::RunEnd);
        r.regs = [kind, if nregs > 1 { ordinal } else { 0 }, 0, 0];
        r.nregs = nregs;
        r.as_boundary()
    };
    assert_eq!(at(0, 1, 2), Some(Boundary::Begin(1)));
    assert_eq!(at(1, 4294967295, 2), Some(Boundary::End(4294967295)));
    assert_eq!(at(2, 0, 2), Some(Boundary::RunEnd));
    for (kind, ordinal, nregs, what) in [
        (2, 1, 2, "a run end with a nonzero second argument"),
        (2, 0, 1, "a run end with one argument captured"),
        (0, 0, 2, "ordinal 0"),
        (1, 0, 2, "ordinal 0 at an end"),
        (0, 4294967296, 2, "an ordinal above 4294967295"),
        (0, 1 << 32 | 1, 2, "an ordinal that would wrap to 1"),
        (3, 1, 2, "an unknown kind"),
    ] {
        assert_eq!(at(kind, ordinal, nregs), None, "{what}");
    }
    // Such a record refuses reconstruction: it is not read as a boundary.
    let res = results("run-1", &[(1, "P", "pass")]);
    let mut bad = Record::boundary(BOUNDARY, Boundary::RunEnd);
    bad.regs[1] = 7;
    let e = reconstruct(&plan(), BOUNDARY, &[begin(1), end(1), bad], &res).unwrap_err();
    assert!(e.0.contains("undecodable boundary"), "{e:?}");
}

/// Checklist item 8 (TOR-MON-307, BF-OMCDC-043): a test that panics leaves
/// its window open, as Monarch's agent then makes only the begin call. Such
/// a boot gives no witness: its evaluations, complete or not, are not read.
#[test]
fn a_boot_whose_test_panicked_gives_no_witness() {
    let res = results("run-1", &[(1, "P", "panic")]);
    // Two complete evaluations inside the window, then the boot ends.
    let mut records = vec![begin(1)];
    records.extend(eval_records(true, true));
    records.extend(eval_records(false, true));
    let e = reconstruct(&plan(), BOUNDARY, &records, &res).unwrap_err();
    assert!(e.0.contains("ends inside a test window"), "{e:?}");
    // With the window closed, the same records would be read: the refusal
    // is the open window.
    records.extend([end(1), run_end()]);
    assert_eq!(reconstruct(&plan(), BOUNDARY, &records, &res).unwrap().evaluations.len(), 2);
}

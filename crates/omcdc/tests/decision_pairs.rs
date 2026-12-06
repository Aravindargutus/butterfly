//! M1/M2: the evaluation rule and the pair rules, against hand-worked
//! expectations (design §7: H66, H75, H79, H81; masking tables of
//! BF-OMCDC-054). Every expected value here is worked out from the Rust
//! semantics of the operators, not from the implementation.

use butterfly_omcdc::decision::{parse, Val, WalkError};
use butterfly_omcdc::pairs::{is_pair, pairs, EvalId, Evaluation, Form};

const T: bool = true;
const F: bool = false;
const NE: Val = Val::NotEvaluated;
fn o(v: bool) -> Val {
    Val::Observed(v)
}

fn id(test: &str, ord: u32, recs: (u64, u64)) -> EvalId {
    EvalId { run: "run-1".into(), ordinal: ord, test: test.into(), copy: "copy-0".into(), records: recs }
}

fn eval(d: &str, inputs: &[bool], test: &str, ord: u32, recs: (u64, u64)) -> Evaluation {
    let w = parse(d).unwrap().walk_inputs(inputs).unwrap();
    Evaluation { id: id(test, ord, recs), values: w.values, outcome: w.outcome, passed: true, traced: true }
}

/// A decision's text and Rust's own evaluation of the same expression.
type RustCase = (&'static str, fn(&[bool]) -> bool);

fn proven(form: Form, d: &str, evals: &[Evaluation]) -> Vec<bool> {
    pairs(form, &parse(d).unwrap(), evals).unwrap().iter().map(|p| p.is_some()).collect()
}

#[test]
fn lazy_operators_skip_what_source_skips() {
    let d = parse("a && b").unwrap();
    assert_eq!(d.walk_inputs(&[F, T]).unwrap().values, vec![o(F), NE]);
    assert_eq!(d.walk_inputs(&[T, F]).unwrap().values, vec![o(T), o(F)]);
    let d = parse("a || b").unwrap();
    assert_eq!(d.walk_inputs(&[T, F]).unwrap().values, vec![o(T), NE]);
    assert_eq!(d.walk_inputs(&[F, F]).unwrap().outcome, F);
}

#[test]
fn h81_mixed_lazy_inside_eager_is_recursive() {
    // (a && b) & c at (F,T,T), (T,T,T), (T,T,F): vectors (F,–,T)→F,
    // (T,T,T)→T, (T,T,F)→F. a and c are proven, b is not (unique-cause).
    let d = "(a && b) & c";
    let w = parse(d).unwrap().walk_inputs(&[F, T, T]).unwrap();
    assert_eq!((w.values.clone(), w.outcome), (vec![o(F), NE, o(T)], F));
    const D: &str = "(a && b) & c";
    let evals = [eval(d, &[F, T, T], "t1", 1, (0, 2)), eval(d, &[T, T, T], "t2", 2, (3, 6)), eval(d, &[T, T, F], "t3", 3, (7, 10))];
    assert_eq!(proven(Form::UniqueCause, D, &evals), vec![T, F, T]);
}

#[test]
fn h66_eager_and_gives_no_credit_where_lazy_and_does() {
    // Runs (false,false) and (true,true).
    let lazy = [eval("a && b", &[F, F], "t1", 1, (0, 1)), eval("a && b", &[T, T], "t2", 2, (2, 4))];
    let eager = [eval("a & b", &[F, F], "t1", 1, (0, 1)), eval("a & b", &[T, T], "t2", 2, (2, 4))];
    assert_eq!(lazy[0].values, vec![o(F), NE]);
    assert_eq!(eager[0].values, vec![o(F), o(F)]);
    assert_eq!(proven(Form::UniqueCause, "a && b", &lazy), vec![T, F], "lazy: (F,–)/(T,T) proves a");
    assert_eq!(proven(Form::UniqueCause, "a & b", &eager), vec![F, F], "eager: both operands changed, nothing proven");
    assert_eq!(proven(Form::Masking, "a & b", &eager), vec![F, F], "masking: b not reached when a is false");
}

#[test]
fn masking_accepts_an_earlier_masked_difference_unique_cause_refuses() {
    // (a||b)&&(c||d): for c, p = (T,–,T,–)→T and q = (F,T,F,F)→F differ in a.
    // a sits before c; both walks reach c, so a is masked. Unique-cause
    // refuses: a is evaluated in both and differs.
    let d = parse("(a || b) && (c || d)").unwrap();
    let p = d.walk_inputs(&[T, F, T, F]).unwrap();
    let q = d.walk_inputs(&[F, T, F, F]).unwrap();
    assert_eq!(p.values, vec![o(T), NE, o(T), NE]);
    assert_eq!(q.values, vec![o(F), o(T), o(F), o(F)]);
    assert!(is_pair(Form::Masking, &d, 2, &p.values, p.outcome, &q.values, q.outcome));
    assert!(!is_pair(Form::UniqueCause, &d, 2, &p.values, p.outcome, &q.values, q.outcome));
}

#[test]
fn masking_refuses_a_later_difference() {
    // (a&&b)||(c&&d): for a, p = (T,T,–,–)→T and q = (F,–,T,T)→T: same
    // outcome, never a pair. q' = (F,–,F,–)→F pairs with p under both forms.
    let d = parse("(a && b) || (c && d)").unwrap();
    let p = d.walk_inputs(&[T, T, F, F]).unwrap();
    let q = d.walk_inputs(&[F, T, T, T]).unwrap();
    let q2 = d.walk_inputs(&[F, T, F, T]).unwrap();
    assert!(!is_pair(Form::Masking, &d, 0, &p.values, p.outcome, &q.values, q.outcome));
    assert!(is_pair(Form::Masking, &d, 0, &p.values, p.outcome, &q2.values, q2.outcome));
    assert!(is_pair(Form::UniqueCause, &d, 0, &p.values, p.outcome, &q2.values, q2.outcome));
    // For c: r = (F,–,T,T)→T, s = (T,F,F,–)→F. a precedes c and differs
    // (masked); b precedes c. Masking accepts, unique-cause refuses.
    let r = d.walk_inputs(&[F, F, T, T]).unwrap();
    let s = d.walk_inputs(&[T, F, F, T]).unwrap();
    assert_eq!(s.values, vec![o(T), o(F), o(F), NE]);
    assert!(is_pair(Form::Masking, &d, 2, &r.values, r.outcome, &s.values, s.outcome));
    assert!(!is_pair(Form::UniqueCause, &d, 2, &r.values, r.outcome, &s.values, s.outcome));
    // d after c must agree or be unevaluated: t = (F,–,T,F)→F vs r: d differs.
    let t = d.walk_inputs(&[F, F, T, F]).unwrap();
    assert!(!is_pair(Form::Masking, &d, 2, &r.values, r.outcome, &t.values, t.outcome), "c equal; only d changed");
    assert!(is_pair(Form::Masking, &d, 3, &r.values, r.outcome, &t.values, t.outcome));
    // Those refusals come before the masking check (the outcomes, or the
    // condition, are equal): in (a&&b)||(c&&d) no pair has a later
    // condition evaluated in both halves. In a ^ b ^ c every condition is,
    // and none is ever masked: a's pair (F,F,F)->F, (T,T,T)->T changes b
    // and c after it, and is refused by the masking check alone (review of
    // cb634ae).
    let x = parse("a ^ b ^ c").unwrap();
    let (u, v) = (x.walk_inputs(&[F, F, F]).unwrap(), x.walk_inputs(&[T, T, T]).unwrap());
    assert_ne!(u.outcome, v.outcome);
    assert!(!is_pair(Form::Masking, &x, 0, &u.values, u.outcome, &v.values, v.outcome), "b and c changed later, unmasked");
    let w = x.walk_inputs(&[T, F, F]).unwrap();
    assert!(is_pair(Form::Masking, &x, 0, &u.values, u.outcome, &w.values, w.outcome), "the control: only a changed");
}

#[test]
fn h79_two_evaluations_in_one_test_pair_with_distinct_witnesses() {
    // One passing test calls the same copy of a && b twice: (F,T) then (T,T).
    let evals = [eval("a && b", &[F, T], "t1", 1, (10, 11)), eval("a && b", &[T, T], "t1", 1, (20, 23))];
    let ps = pairs(Form::UniqueCause, &parse("a && b").unwrap(), &evals).unwrap();
    let a = ps[0].as_ref().expect("a proven");
    assert_eq!(a.halves.0.test, a.halves.1.test);
    assert_ne!(a.halves.0.records, a.halves.1.records);
    assert!(ps[1].is_none());
    // Twice the first input: zero pairs.
    let same = [eval("a && b", &[F, T], "t1", 1, (10, 11)), eval("a && b", &[F, T], "t1", 1, (20, 21))];
    assert_eq!(proven(Form::UniqueCause, "a && b", &same), vec![F, F]);
}

#[test]
fn h75_fixed_values_never_prove_their_own_condition() {
    // Two copies of flag && ready, flag fixed false in one and true in the
    // other, both run with ready = true. Outcomes F and T, but flag is fixed
    // in both: zero credit for flag.
    let d = parse("a && b").unwrap();
    let mk = |flag: bool, copy: &str, recs| {
        let w = d.walk(|i| if i == 0 { Some((flag, true)) } else { Some((true, false)) }).unwrap();
        Evaluation {
            id: EvalId { run: "run-1".into(), ordinal: 1, test: "t1".into(), copy: copy.into(), records: recs },
            values: w.values,
            outcome: w.outcome,
            passed: true,
            traced: true,
        }
    };
    let evals = [mk(false, "copy-a", (0, 1)), mk(true, "copy-b", (2, 4))];
    assert_eq!(evals[0].values, vec![Val::Fixed(F), NE]);
    assert_eq!(evals[0].outcome, F);
    assert_eq!(evals[1].outcome, T);
    assert_eq!(proven(Form::UniqueCause, "a && b", &evals), vec![F, F]);
    assert_eq!(proven(Form::Masking, "a && b", &evals), vec![F, F]);
}

#[test]
fn credit_filter_and_one_run_rule() {
    let mut fail = eval("a && b", &[T, T], "q", 2, (5, 8));
    fail.passed = false;
    let pass = eval("a && b", &[F, T], "p", 1, (0, 1));
    assert_eq!(proven(Form::UniqueCause, "a && b", &[pass.clone(), fail.clone()]), vec![F, F], "a failing half gives no credit");
    let mut untraced = eval("a && b", &[T, T], "q", 2, (5, 8));
    untraced.traced = false;
    assert_eq!(proven(Form::UniqueCause, "a && b", &[pass.clone(), untraced]), vec![F, F], "an untraced half gives no credit");
    let mut other_run = eval("a && b", &[T, T], "q", 2, (5, 8));
    other_run.id.run = "run-2".into();
    assert!(pairs(Form::UniqueCause, &parse("a && b").unwrap(), &[pass, other_run]).is_err(), "pairs never cross runs");
}

#[test]
fn walk_reports_missing_and_rejects_bad_numbering() {
    let d = parse("a && b").unwrap();
    assert_eq!(d.walk(|i| if i == 0 { Some((true, false)) } else { None }), Err(WalkError::Missing(1)));
    // Missing b is fine when a is false: b is not on the path.
    assert!(d.walk(|i| if i == 0 { Some((false, false)) } else { None }).is_ok());
    assert!(parse("a && a").is_err());
    assert!(parse("(a && b").is_err());
}

#[test]
fn outcome_of_matches_walk_for_all_inputs_of_mixed_decisions() {
    // Exhaustive: for each decision and input, the outcome equals Rust's own
    // evaluation of the same expression.
    let cases: &[RustCase] = &[
        ("a && b || c", |v| v[0] && v[1] || v[2]),
        ("a || b && c", |v| v[0] || v[1] && v[2]),
        ("!(a && !b) | c", |v| !(v[0] && !v[1]) | v[2]),
        ("(a & b) && (c | d)", |v| (v[0] & v[1]) && (v[2] | v[3])),
        ("a | b & c && d", |v| v[0] | v[1] & v[2] && v[3]),
    ];
    for (text, rust) in cases {
        let d = parse(text).unwrap();
        for bits in 0..(1u32 << d.conditions) {
            let inputs: Vec<bool> = (0..d.conditions).map(|i| bits >> i & 1 == 1).collect();
            let w = d.walk_inputs(&inputs).unwrap();
            assert_eq!(w.outcome, rust(&inputs), "{text} at {inputs:?}");
            assert_eq!(d.outcome_of(&w.values).unwrap(), w.outcome, "{text} at {inputs:?}");
        }
    }
}

#[test]
fn reaching_equals_evaluating_for_lazy_operators() {
    // Independent check of `reaches`: with only && / || / !, short-circuit
    // evaluation evaluates exactly the conditions that can still matter, so
    // reaching node i and evaluating condition i coincide on every input.
    use butterfly_omcdc::pairs::reaches;
    for text in ["a && b", "a || b", "a && b || c", "(a || b) && (c || d)", "(a && b) || (c && d)", "!(a && !b) || c && d && e"] {
        let d = parse(text).unwrap();
        for bits in 0..(1u32 << d.conditions) {
            let inputs: Vec<bool> = (0..d.conditions).map(|i| bits >> i & 1 == 1).collect();
            let w = d.walk_inputs(&inputs).unwrap();
            for i in 0..d.conditions {
                assert_eq!(reaches(&d, &w.values, i), w.values[i] != NE, "{text} at {inputs:?}, condition {i}");
            }
        }
    }
    // With an eager operator they differ: in a & b, b is evaluated but not reached when a is false.
    let d = parse("a & b").unwrap();
    let w = d.walk_inputs(&[F, F]).unwrap();
    assert_eq!(w.values[1], o(F));
    assert!(!reaches(&d, &w.values, 1));
}

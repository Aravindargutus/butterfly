//! Independence pairs (BF-OMCDC-054), the credit filter (055) and witnesses
//! (057).
//!
//! An [`Evaluation`] is one walk of one compiled copy, identified by where it
//! happened ([`EvalId`]). Only *credited* evaluations pair. An evaluation is
//! credited when its test execution passed and traces to a requirement
//! (BF-OMCDC-055), and pairs never cross runs (BF-OMCDC-045 "one run decides").
//!
//! Two forms:
//!
//! - **Unique-cause with short-circuit don't-cares.** Outcomes differ;
//!   condition `i` is evaluated in both, with different values; every other
//!   condition is equal, or not evaluated in at least one of the two.
//! - **Masking (gate level, at the witness values).** Outcomes differ;
//!   condition `i` is evaluated in both, with different values; and every
//!   *sibling* subtree on `i`'s path to the root masks nothing in either
//!   half:
//!   - under `&&`/`&`, the sibling is true;
//!   - under `||`/`|`, it is false (non-controlling: the operator passes
//!     `i`'s side through);
//!   - under `^`, it has the same value in both halves (xor never masks, so
//!     a sibling that changed would change the outcome too);
//!   - `!` passes through.
//!
//!   A sibling a half did not evaluate (short-circuited) takes the other
//!   half's value. A sibling neither half evaluated cannot be shown to pass
//!   `i` through, and refuses the pair. Every other condition lies in some
//!   sibling, so this is the whole rule: there is no separate rule for
//!   conditions before or after `i`.
//!
//!   v1 also requires the per-condition formulation:
//!   - `i` determines the outcome in each half (flipping `i` alone flips it);
//!   - every *other* condition that changed between the halves is masked in
//!     both (flipping it alone leaves the outcome unchanged).
//!
//!   The two are not equivalent. In `a & (b | c)`, (F,T,F) and (T,F,T) pass
//!   the gate-level rule but not the per-condition one, because `c` still
//!   controls at the second half. Crediting only when both hold can lose some
//!   credit but never over-credit under either reading. The PSAC may later
//!   select one of them (P7).
//!
//!   Review history:
//!   - Draft B asked only that `i` could matter for some later assignment,
//!     which credited `b` in `a ^ (b & c)`.
//!   - Review 2's fix asked that flipping `i` alone flip the outcome, and
//!     let earlier conditions differ freely. That credited `c` in
//!     `a ^ (b ^ c)` from (F,F,F) and (T,T,T), where `b` changed too and
//!     cancelled `c` (re-review N1). It also refused valid pairs such as `a`
//!     in `a | (b && c)` from (F,F,–) and (T,T,F) (re-review P3-2).
//!
//! In both forms, condition `i` must be [`Val::Observed`] in both halves: a
//! `const-at-site` value ([`Val::Fixed`]) never proves its own condition
//! (BF-OMCDC-056, H75). Two halves must be distinct evaluations.

use crate::decision::{Decision, Expr, Val};

/// The MC/DC form (P7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Form {
    UniqueCause,
    Masking,
}

/// Where one evaluation happened: the witness of a pair half (BF-OMCDC-050,
/// 057).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EvalId {
    pub run: String,
    pub ordinal: u32,
    pub test: String,
    /// The compiled copy's identity within its image (BF-OMCDC-025).
    pub copy: String,
    /// First and last record index, in the expanded trace, of this evaluation.
    pub records: (u64, u64),
}

/// One complete evaluation, with what the credit filter needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Evaluation {
    pub id: EvalId,
    pub values: Vec<Val>,
    pub outcome: bool,
    /// The test execution passed (Monarch status `pass`).
    pub passed: bool,
    /// The test traces to at least one requirement.
    pub traced: bool,
}

impl Evaluation {
    /// BF-OMCDC-055.
    pub fn credited(&self) -> bool {
        self.passed && self.traced
    }
}

/// A pair proving condition `cond`, by its two witnesses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
    pub cond: usize,
    pub form: Form,
    pub halves: (EvalId, EvalId),
}

/// The largest decision whose reachability is computed by truth table.
pub const MAX_CONDITIONS: usize = 20;

/// Whether an evaluation with `values` reaches condition `i`'s node in the
/// source-ordered decision graph. With the earlier conditions fixed to their
/// values, the outcome must depend on `i` for some later assignment. An
/// earlier condition that was not evaluated has no value. The function then
/// cannot depend on it, so every completion is tried, and all must agree.
///
/// Returns `false` (never reached) for a decision beyond [`MAX_CONDITIONS`]
/// or values of the wrong length; [`pairs`] refuses both before asking.
pub fn reaches(d: &Decision, values: &[Val], i: usize) -> bool {
    let n = d.conditions;
    if n > MAX_CONDITIONS || values.len() != n || i >= n {
        return false;
    }
    let unknown_before: Vec<usize> = (0..i).filter(|&j| values[j].value().is_none()).collect();
    let after: Vec<usize> = (i + 1..n).collect();
    // Full inputs of the decision's own length: the walk cannot miss a value.
    let outcome = |inputs: &[bool]| d.walk_inputs(inputs).map(|w| w.outcome).unwrap_or(false);
    for ub in 0..(1u32 << unknown_before.len()) {
        let mut base = vec![false; n];
        for j in 0..i {
            base[j] = values[j].value().unwrap_or(false);
        }
        for (k, &j) in unknown_before.iter().enumerate() {
            base[j] = ub >> k & 1 == 1;
        }
        let depends = (0..(1u32 << after.len())).any(|la| {
            let mut x = base.clone();
            for (k, &j) in after.iter().enumerate() {
                x[j] = la >> k & 1 == 1;
            }
            x[i] = false;
            let f0 = outcome(&x);
            x[i] = true;
            f0 != outcome(&x)
        });
        if !depends {
            return false;
        }
    }
    true
}

/// Whether `p` and `q` form an independence pair for condition `i` of `d`.
/// Whether condition `i` determines the outcome at `values`. Flipping `i`
/// alone flips the outcome, for every completion of the conditions the
/// evaluation did not evaluate. `false` beyond [`MAX_CONDITIONS`] or for
/// values of the wrong length.
pub fn determines(d: &Decision, values: &[Val], i: usize) -> bool {
    determines_with(d, values, &[], i)
}

/// Whether condition `j` is masked at `values`: flipping `j` alone never
/// changes the outcome, for every completion of the conditions neither half
/// evaluated. Witness values as in [`determines_with`].
pub fn masked_with(d: &Decision, values: &[Val], other: &[Val], j: usize) -> bool {
    let n = d.conditions;
    if n > MAX_CONDITIONS || values.len() != n || j >= n {
        return false;
    }
    let witness = |k: usize| values[k].value().or_else(|| other.get(k).and_then(|v| v.value()));
    let unknown: Vec<usize> = (0..n).filter(|&k| k != j && witness(k).is_none()).collect();
    let outcome = |inputs: &[bool]| d.walk_inputs(inputs).map(|w| w.outcome).ok();
    (0..(1u32 << unknown.len())).all(|bits| {
        let mut x: Vec<bool> = (0..n).map(|k| witness(k).unwrap_or(false)).collect();
        for (b, &k) in unknown.iter().enumerate() {
            x[k] = bits >> b & 1 == 1;
        }
        let here = outcome(&x);
        x[j] = !x[j];
        matches!((here, outcome(&x)), (Some(a), Some(b)) if a == b)
    })
}

/// [`determines`] for one half of a pair. A condition this half did not
/// evaluate takes `other`'s value when `other` evaluated it (its witness
/// value); only conditions neither evaluated are enumerated.
pub fn determines_with(d: &Decision, values: &[Val], other: &[Val], i: usize) -> bool {
    let n = d.conditions;
    if n > MAX_CONDITIONS || values.len() != n || i >= n || values[i].value().is_none() {
        return false;
    }
    let witness = |j: usize| values[j].value().or_else(|| other.get(j).and_then(|v| v.value()));
    let unknown: Vec<usize> = (0..n).filter(|&j| j != i && witness(j).is_none()).collect();
    let outcome = |inputs: &[bool]| d.walk_inputs(inputs).map(|w| w.outcome).ok();
    (0..(1u32 << unknown.len())).all(|bits| {
        let mut x: Vec<bool> = (0..n).map(|j| witness(j).unwrap_or(false)).collect();
        for (k, &j) in unknown.iter().enumerate() {
            x[j] = bits >> k & 1 == 1;
        }
        let here = outcome(&x);
        x[i] = !x[i];
        let flipped = outcome(&x);
        matches!((here, flipped), (Some(a), Some(b)) if a != b)
    })
}

pub fn is_pair(form: Form, d: &Decision, i: usize, p: &[Val], po: bool, q: &[Val], qo: bool) -> bool {
    if po == qo || p.len() != d.conditions || q.len() != d.conditions || i >= p.len() {
        return false;
    }
    let (pi, qi) = match (p[i], q[i]) {
        (Val::Observed(a), Val::Observed(b)) => (a, b),
        _ => return false,
    };
    if pi == qi {
        return false;
    }
    match form {
        Form::UniqueCause => others_agree(i, p, q),
        Form::Masking => {
            path_masks_nothing(&d.expr, i, p, q)
                && determines_with(d, p, q, i)
                && determines_with(d, q, p, i)
                && (0..p.len()).filter(|&j| j != i).all(|j| match (p[j].value(), q[j].value()) {
                    (Some(a), Some(b)) if a != b => masked_with(d, p, q, j) && masked_with(d, q, p, j),
                    _ => true,
                })
        }
    }
}

/// The rule for every condition other than `i` (both forms).
fn others_agree(i: usize, p: &[Val], q: &[Val]) -> bool {
    (0..p.len()).filter(|&j| j != i).all(|j| match (p[j].value(), q[j].value()) {
        (Some(a), Some(b)) => a == b,
        _ => true,
    })
}

/// Every condition's first pair, under `form`, among the credited evaluations
/// of one run.
///
/// - Refuses evaluations from more than one run.
/// - Refuses an evaluation that the decision cannot produce: its values and
///   outcome must be exactly what walking the decision on its own evaluated
///   values gives (B5 of the M1–M5 review).
/// - Refuses two evaluations with one identity but different contents. Exact
///   duplicates are one evaluation (B6).
/// - Refuses the masking form beyond [`MAX_CONDITIONS`].
/// - Ignores uncredited evaluations.
///
/// The result lists, per condition, the first pair in a fixed order (by the
/// halves' identities), so the output is deterministic (BF-OMCDC-075).
pub fn pairs(form: Form, d: &Decision, evals: &[Evaluation]) -> Result<Vec<Option<Pair>>, String> {
    let conditions = d.conditions;
    if form == Form::Masking && conditions > MAX_CONDITIONS {
        return Err(format!("decision with {conditions} conditions; the masking form supports {MAX_CONDITIONS}"));
    }
    for e in evals {
        if e.values.len() != conditions {
            return Err(format!("evaluation {:?} has {} conditions, the decision {}", e.id, e.values.len(), conditions));
        }
        let fixed = |i: usize| matches!(e.values[i], Val::Fixed(_));
        let w = d.walk(|i| e.values[i].value().map(|v| (v, fixed(i)))).map_err(|err| format!("evaluation {:?} cannot come from this decision: {err}", e.id))?;
        if w.values != e.values || w.outcome != e.outcome {
            return Err(format!("evaluation {:?} cannot come from this decision: values or outcome differ from its own walk", e.id));
        }
    }
    let mut runs: Vec<&str> = evals.iter().map(|e| e.id.run.as_str()).collect();
    runs.sort();
    runs.dedup();
    if runs.len() > 1 {
        return Err(format!("evaluations from more than one run ({runs:?}); one sealed run decides (BF-OMCDC-045)"));
    }
    let mut credited: Vec<&Evaluation> = evals.iter().filter(|e| e.credited()).collect();
    credited.sort_by(|a, b| a.id.cmp(&b.id));
    for w in credited.windows(2) {
        if w[0].id == w[1].id && w[0] != w[1] {
            return Err(format!("two different evaluations share the identity {:?}", w[0].id));
        }
    }
    credited.dedup_by(|a, b| a.id == b.id);
    // Determination depends on both halves' witness values, so it is
    // decided per candidate pair (in is_pair).
    let mut out = vec![None; conditions];
    for (i, slot) in out.iter_mut().enumerate() {
        'search: for (x, p) in credited.iter().enumerate() {
            for q in credited.iter().skip(x + 1) {
                let base = p.outcome != q.outcome && matches!((p.values[i], q.values[i]), (Val::Observed(a), Val::Observed(b)) if a != b);
                if base && is_pair(form, d, i, &p.values, p.outcome, &q.values, q.outcome) {
                    *slot = Some(Pair { cond: i, form, halves: (p.id.clone(), q.id.clone()) });
                    break 'search;
                }
            }
        }
    }
    Ok(out)
}

/// The value of a subtree at evaluated values, when the values decide it.
fn value_of(e: &Expr, v: &[Val]) -> Option<bool> {
    match e {
        Expr::Cond(j) => v.get(*j).and_then(|x| x.value()),
        Expr::Not(x) => value_of(x, v).map(|b| !b),
        Expr::And(l, r) | Expr::EagerAnd(l, r) => match (value_of(l, v), value_of(r, v)) {
            (Some(false), _) | (_, Some(false)) => Some(false),
            (Some(true), Some(true)) => Some(true),
            _ => None,
        },
        Expr::Or(l, r) | Expr::EagerOr(l, r) => match (value_of(l, v), value_of(r, v)) {
            (Some(true), _) | (_, Some(true)) => Some(true),
            (Some(false), Some(false)) => Some(false),
            _ => None,
        },
        Expr::EagerXor(l, r) => Some(value_of(l, v)? ^ value_of(r, v)?),
    }
}

fn contains(e: &Expr, i: usize) -> bool {
    match e {
        Expr::Cond(j) => *j == i,
        Expr::Not(x) => contains(x, i),
        Expr::And(l, r) | Expr::Or(l, r) | Expr::EagerAnd(l, r) | Expr::EagerOr(l, r) | Expr::EagerXor(l, r) => contains(l, i) || contains(r, i),
    }
}

/// The masking rule's gate-level check: every sibling on `i`'s path passes
/// `i`'s side through, in both halves (module docs).
fn path_masks_nothing(e: &Expr, i: usize, p: &[Val], q: &[Val]) -> bool {
    match e {
        Expr::Cond(j) => *j == i,
        Expr::Not(x) => path_masks_nothing(x, i, p, q),
        Expr::And(l, r) | Expr::Or(l, r) | Expr::EagerAnd(l, r) | Expr::EagerOr(l, r) | Expr::EagerXor(l, r) => {
            let (on, sib) = if contains(l, i) { (l, r) } else { (r, l) };
            let (sp, sq) = (value_of(sib, p), value_of(sib, q));
            // A half that did not evaluate the sibling takes the other's value.
            let (sp, sq) = match (sp, sq) {
                (Some(a), Some(b)) => (a, b),
                (Some(a), None) | (None, Some(a)) => (a, a),
                (None, None) => return false,
            };
            let passes = match e {
                Expr::And(..) | Expr::EagerAnd(..) => sp && sq,
                Expr::Or(..) | Expr::EagerOr(..) => !sp && !sq,
                _ => sp == sq, // xor
            };
            passes && path_masks_nothing(on, i, p, q)
        }
    }
}

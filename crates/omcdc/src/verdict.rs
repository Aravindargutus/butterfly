//! Decision-level verdicts over compiled copies (BF-OMCDC-025, 032; H68, H85).
//!
//! One source decision may have several compiled copies, for example a match
//! guard compiled once per or-pattern alternative. The object code that
//! flies is every copy, so a condition is proven for the decision only when
//! **every** copy proves it.
//!
//! - The verdict is of one bound run against the plan it was reconstructed
//!   with ([`Reconstruction::verified_run`]). Evaluations cannot be pooled
//!   across runs or credited against another image's plan.
//! - Copies never pool their evaluations: a pair's two halves come from one
//!   copy, because only then do they test the same object code.
//! - A copy that never ran is *not traced*. A copy that ran but earned no
//!   credit (failed or untraced tests, incomplete or contradicted
//!   evaluations) is reported separately. Both keep the decision unproven.
//! - Flight credit comes only from [`flight_verdict`]: with proof that the
//!   run loaded the flight ELF's segments, over every copy of the decision
//!   in the whole ELF. [`match_copies`] (one-to-one, `ambiguous-copy` for
//!   indistinguishable candidates) is for the test-image route, which is
//!   not supported yet (BF-OMCDC-031).
//!
//! Justifications and `const-at-site` (BF-OMCDC-056) are not modelled here
//! yet.

use crate::elf::FlightElf;
use crate::map::{BuildRecord, CopyIdentity, ElfMapping, Exclusion};
use crate::pairs::{pairs, Evaluation, Form, Pair};
use crate::reconstruct::{Plan, Reconstruction};
use std::collections::BTreeMap;

/// One decision's verdict on the image a run executed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecisionVerdict {
    pub decision: String,
    pub run_id: String,
    pub plan_digest: String,
    /// The `.text` digest of the image the run executed.
    pub image: String,
    /// Per condition: proven by every copy.
    pub proven: Vec<bool>,
    /// Per copy: its pairs (one slot per condition).
    pub per_copy: BTreeMap<String, Vec<Option<Pair>>>,
    /// Copies with no observed execution at all.
    pub not_traced: Vec<String>,
    /// Copies observed executing that earned no credited evaluation.
    pub uncredited: Vec<String>,
    /// Copies whose mapping the trace contradicts: no credit.
    pub contradicted: Vec<String>,
    /// Each copy's execution status.
    pub status: BTreeMap<String, CopyStatus>,
}

/// What a copy's own condition observations show (review of 1c56452: a
/// report must say whether to exercise an untouched copy or to investigate
/// tests that already ran).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyStatus {
    /// None of its points ran.
    NotExecuted,
    /// The trace contradicts its mapping: no credit.
    Contradicted,
    /// It ran, but no evaluation is eligible (failed or untraced tests,
    /// incomplete evaluations).
    Ineligible,
    /// Eligible evaluations, but some condition has no independence pair.
    NoPair,
    /// Every condition has a pair.
    Proven,
}

/// The verdict of `decision` (a key of `plan.copies`) under `form`, from one
/// reconstruction of a bound run with `plan`.
pub fn decision_verdict(plan: &Plan, decision: &str, form: Form, rec: &Reconstruction) -> Result<DecisionVerdict, String> {
    let run_id = rec.verified_run(plan).map_err(|r| r.0)?.to_string();
    let image = plan.image.as_ref().map(|i| i.sha256.clone()).ok_or("the plan names no image")?;
    let copies = plan.copies.get(decision).ok_or_else(|| format!("decision {decision} is not in the plan"))?;
    if copies.is_empty() {
        return Err(format!("decision {decision} has no compiled copy"));
    }
    let n = plan.decisions.get(&copies[0]).ok_or_else(|| format!("copy {} has no decision", copies[0]))?.conditions;
    let mut v = DecisionVerdict {
        decision: decision.to_string(),
        run_id,
        plan_digest: plan.digest(),
        image,
        proven: vec![true; n],
        per_copy: BTreeMap::new(),
        not_traced: Vec::new(),
        uncredited: Vec::new(),
        contradicted: Vec::new(),
        status: BTreeMap::new(),
    };
    for copy in copies {
        let d = plan.decisions.get(copy).ok_or_else(|| format!("copy {copy} has no decision"))?;
        if d.conditions != n {
            return Err(format!("copy {copy} has {} conditions, the decision {n}", d.conditions));
        }
        let mine: Vec<Evaluation> = rec.evaluations.iter().filter(|e| &e.id.copy == copy).cloned().collect();
        // Execution means one of the copy's own points ran. An orphan outcome
        // record is not: an outcome block can be reached by other code (H38:
        // copy 1's false path runs into copy 2's false block).
        let observed = !mine.is_empty() || rec.incomplete.iter().any(|(c, _)| c == copy) || rec.contradicted.contains_key(copy);
        let ps = if rec.contradicted.contains_key(copy) {
            v.contradicted.push(copy.clone());
            vec![None; n]
        } else {
            pairs(form, d, &mine)?
        };
        if !observed {
            v.not_traced.push(copy.clone());
        } else if !mine.iter().any(Evaluation::credited) || rec.contradicted.contains_key(copy) {
            v.uncredited.push(copy.clone());
        }
        let status = if rec.contradicted.contains_key(copy) {
            CopyStatus::Contradicted
        } else if !observed {
            CopyStatus::NotExecuted
        } else if !mine.iter().any(Evaluation::credited) {
            CopyStatus::Ineligible
        } else if ps.iter().all(Option::is_some) {
            CopyStatus::Proven
        } else {
            CopyStatus::NoPair
        };
        v.status.insert(copy.clone(), status);
        for (i, p) in ps.iter().enumerate() {
            v.proven[i] &= p.is_some();
        }
        v.per_copy.insert(copy.clone(), ps);
    }
    Ok(v)
}

/// How one traced copy matches the flight image's copies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CopyMatch {
    /// Exactly one flight copy, claimed by no other traced copy.
    Unique(String),
    /// Two or more candidates, or a candidate another traced copy also
    /// claims: `ambiguous-copy`, no credit.
    Ambiguous(Vec<String>),
    /// No flight copy has the same code.
    Unmatched,
}

/// Match traced copies to flight copies one-to-one by identity (BF-OMCDC-025).
pub fn match_copies(traced: &[CopyIdentity], flight: &[CopyIdentity]) -> BTreeMap<String, CopyMatch> {
    let cands: BTreeMap<&str, Vec<String>> = traced.iter().map(|t| (t.copy.as_str(), flight.iter().filter(|f| f.same_code(t)).map(|f| f.copy.clone()).collect())).collect();
    let mut claims: BTreeMap<String, usize> = BTreeMap::new();
    for c in cands.values().flatten() {
        *claims.entry(c.clone()).or_default() += 1;
    }
    cands
        .into_iter()
        .map(|(t, c)| {
            let m = match c.as_slice() {
                [] => CopyMatch::Unmatched,
                [one] if claims[one] == 1 => CopyMatch::Unique(one.clone()),
                _ => CopyMatch::Ambiguous(c),
            };
            (t.to_string(), m)
        })
        .collect()
}

/// How a flight copy was matched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FlightMatch {
    /// Uniquely matched to this traced copy.
    Unique { traced: String },
    /// A candidate of these traced copies, none of them uniquely
    /// (`ambiguous-copy`): no credit.
    Ambiguous { traced: Vec<String> },
    /// No traced copy has its code: no credit.
    Unmatched,
}

/// What one flight copy receives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlightCopy {
    /// The function the copy is in.
    pub symbol: String,
    pub matched: FlightMatch,
    /// The matched traced copy's execution status (`None` without a unique
    /// match).
    pub status: Option<CopyStatus>,
    /// Its witnesses: the matched traced copy's pairs, or none.
    pub pairs: Vec<Option<Pair>>,
}

/// A decision's verdict on the flight ELF.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlightVerdict {
    pub decision: String,
    pub form: Form,
    /// The traced run.
    pub run_id: String,
    /// The flight ELF's digest.
    pub elf: String,
    /// Per condition: proven by every copy in the whole ELF, on evidence
    /// alone. All false while the copy inventory rests on any
    /// justification (P3: no silent credit).
    pub proven: Vec<bool>,
    /// Per condition: what is proven if a reviewer accepts every
    /// justification in `exclusions`. Equal to `proven` when there is none.
    /// Credit here that `proven` lacks depends on those justifications, and
    /// is reported apart (the gate is reported with and without them).
    pub proven_if_accepted: Vec<bool>,
    /// Every copy of the decision in the flight ELF.
    pub copies: BTreeMap<String, FlightCopy>,
    /// The qualified configuration the run was made in (BF-OMCDC-060).
    pub configuration: String,
    /// The build record the inventory was made under (unoptimised). The
    /// tool cannot check it against the ELF.
    pub build: BuildRecord,
    /// The justifications the copy inventory rests on: code of unknown
    /// source, stated to hold no copy. The tool checked their binding to
    /// the ELF's bytes, not their truth.
    pub exclusions: Vec<Exclusion>,
}

impl FlightVerdict {
    /// The copies in one function: a local view of its coverage. It is not
    /// a decision verdict, and holds no `proven`.
    pub fn local(&self, symbol: &str) -> BTreeMap<&String, &FlightCopy> {
        self.copies.iter().filter(|(_, c)| c.symbol == symbol).collect()
    }
}

/// The decision's MC/DC on the flight ELF, from one sealed reconstruction
/// (reviews of 1c56452 and 30cafa7):
/// - The traced verdict is computed here from the reconstruction, so no
///   verdict or witness can be substituted between the two steps.
/// - The copies are those of `mapping`, which [`crate::map::map_elf`] built
///   across the whole flight ELF. Every one is reported: unexecuted ones too.
/// - Credit needs proof that the run executed the flight ELF: the plugin
///   hashed every loadable segment in guest memory before the first guest
///   instruction ran, and those segments (sealed with the run) must equal
///   the flight ELF's file-backed `PT_LOAD` bytes at their physical
///   addresses. A run with only `.text` evidence, or one that loaded other
///   bytes (a changed `.rodata` byte), gets no flight credit. The executed
///   image's own MC/DC is still [`decision_verdict`].
/// - Different images (the test-image route of BF-OMCDC-031) are not
///   supported: the run must have loaded the flight ELF itself.
/// - `proven` is credit on evidence alone. Where the inventory rests on a
///   justification of code of unknown source, `proven` is all false and
///   the conditional result is `proven_if_accepted` (review of d5cef97).
pub fn flight_verdict(rec: &Reconstruction, mapping: &ElfMapping, flight: &FlightElf, form: Form) -> Result<FlightVerdict, String> {
    flight_verdict_under(rec, mapping, mapping.plan(), flight, form)
}

/// [`flight_verdict`], for a run traced with `plan`: the plan the
/// reconstruction is bound to, which holds `mapping`'s decision unchanged
/// (a campaign's merged plan, [`crate::campaign::CampaignMapping`]).
pub(crate) fn flight_verdict_under(rec: &Reconstruction, mapping: &ElfMapping, plan: &Plan, flight: &FlightElf, form: Form) -> Result<FlightVerdict, String> {
    let decision = mapping.decision();
    let dv = decision_verdict(plan, decision, form, rec)?;
    if mapping.elf_digest() != flight.digest() {
        return Err("the mapping is not of the flight ELF".into());
    }
    let loaded = rec.loaded_segments();
    if loaded.is_empty() {
        return Err("flight identity unverified: the run recorded only .text evidence, not the loaded segments (BF-OMCDC-030); no flight credit".into());
    }
    // With a separately loaded harness: the flight ELF's, and that
    // harness's, and nothing else.
    let mut expected = flight.segments();
    expected.extend(plan.harness.iter().flat_map(|h| h.segments.iter().cloned()));
    expected.sort();
    if loaded != expected.as_slice() {
        return Err("flight identity unverified: the segments the run loaded are not the flight ELF's (BF-OMCDC-030); no flight credit".into());
    }
    let mut copies = BTreeMap::new();
    for c in &plan.copies[decision] {
        let symbol = mapping.symbol_of(c).ok_or_else(|| format!("copy {c} has no identity"))?.to_string();
        copies.insert(c.clone(), FlightCopy { symbol, matched: FlightMatch::Unique { traced: c.clone() }, status: Some(dv.status[c]), pairs: dv.per_copy[c].clone() });
    }
    let n = dv.proven.len();
    let proven_if_accepted: Vec<bool> = (0..n).map(|i| copies.values().all(|c: &FlightCopy| c.pairs[i].is_some())).collect();
    // Conditional only on the exclusions the inventory relied on (plan
    // §4.5): one that covered nothing the inventory examined changes nothing.
    let exclusions = mapping.relied_on().to_vec();
    let proven = if exclusions.is_empty() { proven_if_accepted.clone() } else { vec![false; n] };
    Ok(FlightVerdict {
        decision: decision.to_string(),
        form,
        run_id: dv.run_id,
        elf: flight.digest().to_string(),
        proven,
        proven_if_accepted,
        copies,
        build: mapping.build().clone(),
        exclusions,
        configuration: rec.configuration().unwrap_or_default().to_string(),
    })
}

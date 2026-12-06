// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Object-code MC/DC in the evidence (`evidence.objectMcdc`,
//! docs/design/object-mcdc-cli-and-viewer.md §4.5, §5, §6, §7).
//!
//! Object-trace decisions are kept here, apart from the functions' LLVM
//! `decisions`, so the two sources are never counted together (§8). Each is
//! anchored to a function when one function holds it unambiguously.
//!
//! Nothing here is trusted as stored: [`ObjectMcdc::check`] re-derives every
//! pair against its form's rule, every condition's result from its copies'
//! witnesses and the exclusions relied on, and the deciding fraction from
//! those results. Evidence that disagrees with the derivation is refused.

use butterfly_omcdc::decision::{parse, Val};
use butterfly_omcdc::pairs::{is_pair, Form};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The deciding policy as ingested (BF-OMCDC-076).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Policy {
    /// "llvm" or "object-trace".
    pub source: String,
    /// "masking" or "unique-cause".
    pub form: String,
    /// "declared" in this version.
    pub scope: String,
    pub justifications: Vec<String>,
    pub test_image_equivalence: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold: Option<f64>,
}

/// The campaign's pinned inputs (§4.1) and the run that collected it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Campaign {
    pub invocation: String,
    pub elf_sha256: String,
    pub decisions_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclusions_sha256: Option<String>,
    pub declared_set_sha256: String,
    pub plan_sha256: String,
    pub campaign_sha256: String,
    pub manifest_sha256: String,
    pub results_sha256: String,
    pub decoder_version: String,
    pub decoder_sha256: String,
    pub opt_level: String,
    /// Where the build's optimisation level was established.
    pub opt_level_from: String,
    /// The SHA-256 of the archive index this section was derived from: the
    /// file `omcdc replay` reads in the archive folder (§7.2). Evidence
    /// written before it was recorded (8c0fbef) loads with it empty; such
    /// evidence cannot be replayed until it is ingested again.
    #[serde(default)]
    pub archive_index_sha256: String,
}

/// The configuration every trace of the campaign recorded, and the approval
/// it matched (none: no object-trace credit).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Configuration {
    pub qemu_sha256: String,
    pub plugin_sha256: String,
    pub machine: String,
    pub cpu: String,
    pub options: String,
    pub plugin_api: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval: Option<String>,
}

/// An exclusion as the campaign pinned it (§4.5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Exclusion {
    pub identity: String,
    pub addr: u64,
    pub len: u64,
    pub sha256: String,
    pub reason: String,
    pub evidence: String,
    pub author: String,
    pub reviewer: String,
    pub date: String,
}

/// One QEMU start of the campaign (§6).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Boot {
    /// `<invocation>-<ordinal>`.
    pub run_id: String,
    pub ordinal: u32,
    /// The Monarch test; none for the listing start (ordinal 0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// The test names at least one requirement.
    pub traced: bool,
    /// Whether its trace was reconstructed (only passing tests' are).
    pub reconstructed: bool,
    /// Why it gives what it gives, in words.
    pub note: String,
}

/// One value in an evaluation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Value {
    NotEvaluated,
    Observed(bool),
    Fixed(bool),
}

impl From<Val> for Value {
    fn from(v: Val) -> Value {
        match v {
            Val::NotEvaluated => Value::NotEvaluated,
            Val::Observed(b) => Value::Observed(b),
            Val::Fixed(b) => Value::Fixed(b),
        }
    }
}

impl From<Value> for Val {
    fn from(v: Value) -> Val {
        match v {
            Value::NotEvaluated => Val::NotEvaluated,
            Value::Observed(b) => Val::Observed(b),
            Value::Fixed(b) => Val::Fixed(b),
        }
    }
}

/// An evaluation's identity (BF-OMCDC-050): its start, its copy and its
/// trace records. Never an array index.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EvalRef {
    pub run_id: String,
    pub copy: String,
    pub records: (u64, u64),
}

/// One complete evaluation of a compiled copy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Evaluation {
    pub id: EvalRef,
    pub ordinal: u32,
    pub test: String,
    pub values: Vec<Value>,
    pub outcome: bool,
    pub passed: bool,
    pub traced: bool,
    /// Usable as a pair half: passed, traced, from a test start, its copy not
    /// contradicted in that start.
    pub eligible: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// One check of BF-OMCDC-052 for a copy in one start.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Check {
    /// "passed", "failed", "inapplicable" or "unavailable".
    pub state: String,
    #[serde(default)]
    pub count: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// The five checks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Checks {
    pub outcome: Check,
    pub operands: Check,
    pub path: Check,
    pub template: Check,
    pub entry: Check,
}

/// What one start did with one copy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CopyBoot {
    pub run_id: String,
    pub executed: bool,
    pub complete: u64,
    pub incomplete: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contradicted: Option<String>,
    pub checks: Checks,
}

/// A traced point of a copy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Point {
    pub addr: u64,
    /// "condition", "outcome" or "return".
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<usize>,
}

/// One copy's pair for one condition under one form (§7.1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Witness {
    pub form: String,
    pub condition: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pair: Option<(EvalRef, EvalRef)>,
}

/// One compiled copy of a decision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Copy {
    pub id: String,
    pub symbol: String,
    pub points: Vec<Point>,
    pub boots: Vec<CopyBoot>,
    pub witnesses: Vec<Witness>,
}

/// A condition's position in the source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Condition {
    pub index: usize,
    pub line: u32,
    pub cols: (u32, u32),
}

/// A condition's result under one form (§4.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Proven,
    ConditionallyWitnessed,
    Unproven,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConditionResult {
    pub form: String,
    pub condition: usize,
    pub result: Outcome,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Refusal {
    pub code: String,
    pub detail: String,
}

/// One declared decision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Decision {
    pub id: String,
    pub file: String,
    pub text: String,
    pub conditions: Vec<Condition>,
    /// The function that holds it, when one does unambiguously.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub function_id: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<Refusal>,
    /// Identities of the exclusions its inventory relied on.
    pub relied_on: Vec<String>,
    pub copies: Vec<Copy>,
    pub evaluations: Vec<Evaluation>,
    pub results: Vec<ConditionResult>,
}

/// The deciding fraction (§5): computed once, stored with its policy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Deciding {
    pub numerator: usize,
    pub denominator: usize,
    /// Conditions witnessed only on an exclusion: shown, never counted.
    pub conditionally_witnessed: usize,
    /// No fraction can be attested: why (unknown or empty denominator, the
    /// input refused).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unknown: Option<String>,
}

/// `evidence.objectMcdc`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ObjectMcdc {
    pub policy: Policy,
    pub campaign: Campaign,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub configuration: Option<Configuration>,
    pub exclusions: Vec<Exclusion>,
    pub boots: Vec<Boot>,
    pub decisions: Vec<Decision>,
    /// The whole object-trace input was refused: why (§6.1). Every decision
    /// is then unproven.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused_input: Option<String>,
    /// Files in the evidence folder the manifest does not list.
    pub ignored_files: Vec<String>,
    pub deciding: Deciding,
    pub caveats: Vec<String>,
}

/// One summary category of BF-OMCDC-071 (§9.4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub name: &'static str,
    /// None: not available in this milestone, and `note` says why.
    pub count: Option<usize>,
    pub note: String,
}

/// A saved policy is one this version can decide under.
pub fn check_policy(p: &Policy) -> Result<(), String> {
    if !matches!(p.source.as_str(), "llvm" | "object-trace") {
        return Err(format!("mcdcPolicy.source {:?}", p.source));
    }
    form_of(&p.form).map_err(|e| format!("mcdcPolicy.form: {e}"))?;
    if p.scope != "declared" || !p.justifications.is_empty() || p.test_image_equivalence {
        return Err("mcdcPolicy: only the declared scope, no justifications and no test-image equivalence are supported".into());
    }
    if p.threshold.is_some_and(|t| !(0.0..=100.0).contains(&t) || t.is_nan()) {
        return Err("mcdcPolicy.threshold is not a percentage".into());
    }
    Ok(())
}

pub fn form_name(f: Form) -> &'static str {
    match f {
        Form::UniqueCause => "unique-cause",
        Form::Masking => "masking",
    }
}

fn form_of(name: &str) -> Result<Form, String> {
    match name {
        "unique-cause" => Ok(Form::UniqueCause),
        "masking" => Ok(Form::Masking),
        other => Err(format!("unknown form {other:?}")),
    }
}

const FORMS: [Form; 2] = [Form::UniqueCause, Form::Masking];

/// One copy's record in one start agrees with itself as reconstruction
/// writes it (BF-OMCDC-052, review of 8c0fbef): any failed check makes the
/// copy contradicted there, and a contradicted copy keeps no evaluation; an
/// uncontradicted one passed its outcome and path checks exactly once per
/// complete evaluation; the template check is inapplicable in this version;
/// a copy that never ran there passed and failed nothing.
fn check_copy_boot(b: &CopyBoot) -> Result<(), String> {
    let all = [("outcome", &b.checks.outcome), ("operands", &b.checks.operands), ("path", &b.checks.path), ("template", &b.checks.template), ("entry", &b.checks.entry)];
    for (name, c) in all {
        let shape = match c.state.as_str() {
            "passed" => c.count > 0 && c.reason.is_none(),
            "failed" | "inapplicable" | "unavailable" => c.count == 0 && c.reason.as_deref().is_some_and(|r| !r.trim().is_empty()),
            _ => false,
        };
        if !shape {
            return Err(format!("its {name} check is stored as {:?} with count {} and reason {:?}, which is not a check state", c.state, c.count, c.reason));
        }
    }
    // Reconstruction passes the entry check at a condition point before it
    // runs the operand check there (review of d61be5e): an operand check
    // that ran needs an entry check that ran, at least as often when both
    // passed; with no lead (entry inapplicable) there is no compare to check.
    let (op, en) = (&b.checks.operands, &b.checks.entry);
    let ran = |c: &Check| matches!(c.state.as_str(), "passed" | "failed");
    if ran(op) && !ran(en) {
        return Err(format!("its operand check is {}, yet its entry check, which runs first, is {}", op.state, en.state));
    }
    if op.state == "passed" && en.state == "passed" && op.count > en.count {
        return Err(format!("its operand check passed {} times, more than its entry check ({})", op.count, en.count));
    }
    if en.state == "inapplicable" && op.state != "unavailable" {
        return Err(format!("its entry check is inapplicable (no lead), so its operand check cannot be {}", op.state));
    }
    // The states reconstruction can give each check (review of 5404fcd):
    // only the template and entry checks are ever inapplicable; outcome,
    // operands and path are passed, failed or unavailable.
    for (name, c) in [("outcome", &b.checks.outcome), ("operands", &b.checks.operands), ("path", &b.checks.path)] {
        if c.state == "inapplicable" {
            return Err(format!("its {name} check is stored as inapplicable, which reconstruction never gives it"));
        }
    }
    if b.checks.template.state != "inapplicable" {
        return Err("its template check is not inapplicable: conditional-compare chains are refused at mapping".into());
    }
    let failed: Vec<&str> = all.iter().filter(|(_, c)| c.state == "failed").map(|(n, _)| *n).collect();
    if failed.is_empty() != b.contradicted.is_none() {
        return Err(if failed.is_empty() {
            "it is contradicted, yet no check failed".into()
        } else {
            format!("its {} check failed, yet it is not contradicted", failed.join(" and "))
        });
    }
    if b.contradicted.is_some() && b.complete > 0 {
        return Err(format!("it is contradicted, yet keeps {} evaluation(s): a contradicted copy gives no credit in that start", b.complete));
    }
    if b.executed != (b.complete > 0 || b.incomplete > 0 || b.contradicted.is_some()) {
        return Err("its executed flag is not what its evaluations and contradiction give".into());
    }
    if !b.executed && all.iter().any(|(_, c)| matches!(c.state.as_str(), "passed" | "failed")) {
        return Err("it never ran there, yet a check passed or failed".into());
    }
    if b.contradicted.is_none() {
        for (name, c) in [("outcome", &b.checks.outcome), ("path", &b.checks.path)] {
            let ok = if b.complete == 0 { c.state == "unavailable" } else { c.state == "passed" && c.count == b.complete };
            if !ok {
                return Err(format!("its {name} check ({} {}) does not match its {} complete evaluation(s)", c.state, c.count, b.complete));
            }
        }
    }
    Ok(())
}

impl ObjectMcdc {
    /// Every condition's result, derived from the stored witnesses (§4.5):
    /// proven when every copy has a valid pair and no exclusion was relied
    /// on; conditionally witnessed when every copy has one and an exclusion
    /// was; unproven otherwise, and always for a refused, copy-less or
    /// unapproved decision.
    pub fn derive(d: &Decision, approved: bool, refused_input: bool) -> Vec<ConditionResult> {
        let mut out = Vec::new();
        for form in FORMS {
            for c in 0..d.conditions.len() {
                let all = !d.copies.is_empty() && d.copies.iter().all(|cp| cp.witnesses.iter().any(|w| w.form == form_name(form) && w.condition == c && w.pair.is_some()));
                let result = if d.refused.is_some() || !approved || refused_input || !all {
                    Outcome::Unproven
                } else if d.relied_on.is_empty() {
                    Outcome::Proven
                } else {
                    Outcome::ConditionallyWitnessed
                };
                out.push(ConditionResult { form: form_name(form).into(), condition: c, result });
            }
        }
        out
    }

    /// The deciding fraction under the stored policy (§5), from the derived
    /// results.
    pub fn deciding_of(&self) -> Deciding {
        let form = self.policy.form.as_str();
        let denominator: usize = self.decisions.iter().map(|d| d.conditions.len()).sum();
        let count = |o: Outcome| self.decisions.iter().flat_map(|d| d.results.iter()).filter(|r| r.form == form && r.result == o).count();
        let unknown = if let Some(why) = &self.refused_input {
            Some(format!("the object-trace input was refused: {why}"))
        } else if self.decisions.is_empty() {
            Some("no decision is declared".into())
        } else {
            None
        };
        Deciding { numerator: count(Outcome::Proven), denominator, conditionally_witnessed: count(Outcome::ConditionallyWitnessed), unknown }
    }

    /// The summary categories of BF-OMCDC-071 under `form`, as this
    /// milestone delivers them (object-mcdc-cli-and-viewer.md §9.4): each
    /// is a count or, where this version cannot establish it, none with the
    /// reason, never a zero standing for "not measured". The report and the
    /// viewer show this list as it is.
    pub fn categories(&self, form: &str) -> Vec<Category> {
        let n = self.decisions.len();
        let refused_input = self.refused_input.is_some();
        let code = |c: &str| self.decisions.iter().filter(|d| d.refused.as_ref().is_some_and(|r| r.code == c)).count();
        let accepted: Vec<&Decision> = if refused_input { Vec::new() } else { self.decisions.iter().filter(|d| d.refused.is_none()).collect() };
        let mut by_reason: BTreeMap<&str, usize> = BTreeMap::new();
        for d in &self.decisions {
            if let Some(r) = &d.refused {
                *by_reason.entry(r.code.as_str()).or_default() += 1;
            }
        }
        let refused_note = match &self.refused_input {
            Some(why) => format!("every declared decision: the object-trace input was refused ({why})"),
            None if by_reason.is_empty() => "none".into(),
            None => by_reason.iter().map(|(c, k)| format!("{c} {k}")).collect::<Vec<_>>().join(" · "),
        };
        // Mapped and accepted, but no copy ran in any start; or refused as
        // not traced.
        let never_ran = accepted.iter().filter(|d| !d.copies.iter().any(|c| c.boots.iter().any(|b| b.executed))).count();
        let results = |o: Outcome| self.decisions.iter().flat_map(|d| d.results.iter()).filter(|r| r.form == form && r.result == o).count();
        let cat = |name: &'static str, count: Option<usize>, note: String| Category { name, count, note };
        vec![
            cat("inventoried", Some(n), "declared in the decision file, not reconciled against the build".into()),
            cat("accepted", Some(accepted.len()), "mapped and bound to the campaign".into()),
            cat("refused", Some(if refused_input { n } else { by_reason.values().sum() }), refused_note),
            // Neither code is emitted by this version's mapper (review of
            // b6f2e7b): a count of them would be a 0 standing for "not measured".
            cat("absent", None, "not available in this milestone: mapping does not tell code absent from the flight ELF apart from code it cannot observe, and refuses both as not-branch-observable".into()),
            cat("not traced", Some(never_ran + code("not-traced")), "accepted, but no compiled copy ran in any test's start".into()),
            cat("outcome-check-dependent", None, "not available in this milestone: a compare this version cannot model is refused (slice-unknown, copy-unattributed), not marked outcome-check-dependent".into()),
            cat("conditions proven", Some(results(Outcome::Proven)), "counted in the deciding form's fraction".into()),
            cat(
                "conditions conditionally witnessed",
                Some(results(Outcome::ConditionallyWitnessed)),
                "every copy has a pair, but the inventory rests on an exclusion: shown, never counted".into(),
            ),
            cat("conditions unproven", Some(results(Outcome::Unproven)), "no valid pair in every compiled copy, or the decision or input refused".into()),
            cat("justified", Some(0), "0 by policy: the saved policy allows no justification categories (justifications = [])".into()),
            cat("not analysed", None, "not available in this milestone: there is no compiler-side inventory to compare the declared set with".into()),
            cat("not flight code", None, "not available in this milestone".into()),
        ]
    }

    /// Load-time validation (§7.3): every pair re-checked against its form's
    /// rule, every result and the fraction re-derived.
    pub fn check(&self) -> Result<(), String> {
        check_policy(&self.policy)?;
        // Each exclusion is the one its identity names: recomputed from its
        // range, digest and review fields, never trusted as stored.
        let mut exclusions: BTreeSet<&str> = BTreeSet::new();
        for x in &self.exclusions {
            let e = butterfly_omcdc::map::Exclusion {
                addr: x.addr,
                len: x.len,
                sha256: x.sha256.clone(),
                reason: x.reason.clone(),
                evidence: x.evidence.clone(),
                author: x.author.clone(),
                reviewer: x.reviewer.clone(),
                date: x.date.clone(),
            };
            if butterfly_omcdc::project::exclusion_identity(&e) != x.identity {
                return Err(format!("objectMcdc exclusion {}: its fields are not the exclusion that identity names", x.identity));
            }
            if !exclusions.insert(x.identity.as_str()) {
                return Err(format!("objectMcdc exclusion {} is listed twice", x.identity));
            }
        }
        let approved = self.configuration.as_ref().is_some_and(|c| c.approval.is_some());
        let boots: BTreeMap<&str, &Boot> = self.boots.iter().map(|b| (b.run_id.as_str(), b)).collect();
        // One record per start and per ordinal: a duplicate identity could
        // otherwise decide eligibility by record order (review of 8c0fbef).
        let ordinals: BTreeSet<u32> = self.boots.iter().map(|b| b.ordinal).collect();
        if boots.len() != self.boots.len() || ordinals.len() != self.boots.len() {
            return Err("objectMcdc.boots lists one start or ordinal twice".into());
        }
        for b in &self.boots {
            if (b.ordinal == 0) != b.test.is_none() || (b.ordinal == 0 && (b.reconstructed || b.traced || b.status.is_some())) {
                return Err(format!("objectMcdc start {}: only the listing (ordinal 0) has no test, and it is never reconstructed", b.run_id));
            }
            if b.reconstructed && b.status.as_deref() != Some("pass") {
                return Err(format!("objectMcdc start {}: reconstructed, yet its test did not pass", b.run_id));
            }
        }
        let reconstructed: BTreeSet<&str> = self.boots.iter().filter(|b| b.reconstructed).map(|b| b.run_id.as_str()).collect();
        let mut ids = BTreeSet::new();
        for d in &self.decisions {
            let at = |what: String| format!("objectMcdc decision {}: {what}", d.id);
            if !ids.insert(d.id.as_str()) {
                return Err(at("declared twice".into()));
            }
            for r in &d.relied_on {
                if !exclusions.contains(r.as_str()) {
                    return Err(at(format!("relies on exclusion {r}, which the evidence does not hold")));
                }
            }
            let tree = parse(&d.text).map_err(|e| at(format!("text: {e}")))?;
            if tree.conditions != d.conditions.len() {
                return Err(at(format!("{} conditions for a text with {}", d.conditions.len(), tree.conditions)));
            }
            if d.refused.is_some() && (!d.copies.is_empty() || !d.evaluations.is_empty()) {
                return Err(at("refused, yet holds copies or evaluations".into()));
            }
            let evals: BTreeMap<&EvalRef, &Evaluation> = d.evaluations.iter().map(|e| (&e.id, e)).collect();
            if evals.len() != d.evaluations.len() {
                return Err(at("an evaluation is listed twice".into()));
            }
            let copies: BTreeSet<&str> = d.copies.iter().map(|c| c.id.as_str()).collect();
            for e in &d.evaluations {
                if !copies.contains(e.id.copy.as_str()) {
                    return Err(at(format!("an evaluation of copy {} is not of this decision", e.id.copy)));
                }
                if e.values.len() != d.conditions.len() {
                    return Err(at(format!("an evaluation has {} values", e.values.len())));
                }
                let boot = boots.get(e.id.run_id.as_str()).ok_or_else(|| at(format!("an evaluation of start {} that the campaign does not hold", e.id.run_id)))?;
                // Attributed to its start: the start's test, ordinal and
                // facts, and a start that was reconstructed.
                if !boot.reconstructed || boot.ordinal != e.ordinal || boot.test.as_deref() != Some(e.test.as_str()) {
                    return Err(at(format!("evaluation {:?} is not attributed to its start {} (test {:?}, ordinal {})", e.id, boot.run_id, boot.test, boot.ordinal)));
                }
                if (boot.status.as_deref() == Some("pass")) != e.passed || boot.traced != e.traced {
                    return Err(at(format!("evaluation {:?} disagrees with its start on whether its test passed or traces to a requirement", e.id)));
                }
                // The tree gives these values and this outcome (BF-OMCDC-051):
                // what is evaluated is exactly the path the observed values take.
                let walked = tree.walk(|i| match e.values.get(i) {
                    Some(Value::Observed(b)) => Some((*b, false)),
                    Some(Value::Fixed(b)) => Some((*b, true)),
                    _ => None,
                });
                match walked {
                    Ok(w) if w.outcome == e.outcome && w.values.iter().zip(&e.values).all(|(a, b)| Value::from(*a) == *b) => {}
                    _ => return Err(at(format!("evaluation {:?}: its values and outcome are not a walk of the decision", e.id))),
                }
                // Eligibility follows from the start and the facts stored.
                let contradicted =
                    d.copies.iter().find(|c| c.id == e.id.copy).and_then(|c| c.boots.iter().find(|b| b.run_id == e.id.run_id)).is_some_and(|b| b.contradicted.is_some());
                let eligible = e.passed && e.traced && boot.ordinal > 0 && boot.reconstructed && boot.status.as_deref() == Some("pass") && !contradicted;
                if e.eligible != eligible {
                    return Err(at(format!(
                        "evaluation {:?} is stored as {}eligible, but its start and facts make it {}eligible",
                        e.id,
                        if e.eligible { "" } else { "not " },
                        if eligible { "" } else { "not " }
                    )));
                }
            }
            if copies.len() != d.copies.len() {
                return Err(at("a copy is listed twice".into()));
            }
            // Each copy's per-start record counts its evaluations there.
            for cp in &d.copies {
                let runs: BTreeSet<&str> = cp.boots.iter().map(|b| b.run_id.as_str()).collect();
                if runs.len() != cp.boots.len() || runs != reconstructed {
                    return Err(at(format!("copy {}: its per-start records are not one for each reconstructed start", cp.id)));
                }
                let slots: BTreeSet<(&str, usize)> = cp.witnesses.iter().map(|w| (w.form.as_str(), w.condition)).collect();
                if slots.len() != cp.witnesses.len() || cp.witnesses.len() != FORMS.len() * d.conditions.len() {
                    return Err(at(format!("copy {}: not one witness record per form and condition", cp.id)));
                }
                for b in &cp.boots {
                    let n = d.evaluations.iter().filter(|e| e.id.copy == cp.id && e.id.run_id == b.run_id).count() as u64;
                    if n != b.complete || (n > 0 && !b.executed) {
                        return Err(at(format!(
                            "copy {} in start {}: {} evaluation(s) stored, its record says {} complete{}",
                            cp.id,
                            b.run_id,
                            n,
                            b.complete,
                            if b.executed { "" } else { " and not executed" }
                        )));
                    }
                }
                for b in &cp.boots {
                    check_copy_boot(b).map_err(|why| at(format!("copy {} in start {}: {why}", cp.id, b.run_id)))?;
                }
                if let Some(e) = d.evaluations.iter().find(|e| e.id.copy == cp.id && !cp.boots.iter().any(|b| b.run_id == e.id.run_id)) {
                    return Err(at(format!("evaluation {:?} is of a start its copy has no record of", e.id)));
                }
            }
            for cp in &d.copies {
                for w in &cp.witnesses {
                    let form = form_of(&w.form).map_err(&at)?;
                    if w.condition >= d.conditions.len() {
                        return Err(at(format!("copy {}: a witness for condition {}", cp.id, w.condition)));
                    }
                    let Some((a, b)) = &w.pair else { continue };
                    let bad = |why: &str| Err(at(format!("copy {}, condition {}, {}: {why}", cp.id, w.condition, w.form)));
                    if a == b {
                        return bad("one evaluation is both halves");
                    }
                    if a.run_id != b.run_id {
                        return bad("the halves are from different starts");
                    }
                    if a.copy != cp.id || b.copy != cp.id {
                        return bad("a half is another copy's");
                    }
                    let (Some(ea), Some(eb)) = (evals.get(a), evals.get(b)) else {
                        return bad("a half names no stored evaluation");
                    };
                    if !ea.eligible || !eb.eligible {
                        return bad("a half is not eligible");
                    }
                    let va: Vec<Val> = ea.values.iter().map(|&v| v.into()).collect();
                    let vb: Vec<Val> = eb.values.iter().map(|&v| v.into()).collect();
                    if !is_pair(form, &tree, w.condition, &va, ea.outcome, &vb, eb.outcome) {
                        return bad("the halves are not a pair under this form");
                    }
                }
            }
            let derived = Self::derive(d, approved, self.refused_input.is_some());
            if derived != d.results {
                return Err(at("its stored results are not the ones its witnesses and exclusions give".into()));
            }
        }
        if self.deciding_of() != self.deciding {
            return Err("objectMcdc.deciding is not the fraction its decisions give".into());
        }
        Ok(())
    }
}

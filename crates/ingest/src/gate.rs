// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `butterfly check`: the gate over the evidence (#43).
//!
//! butterfly produces evidence and then waits for a person to look at it. A
//! number nobody is accountable for drifts, and unresolved gaps in
//! particular are a reviewer's queue -- a queue with no ceiling grows. This
//! turns the numbers the viewer shows into something CI can refuse: absolute
//! floors, and "no worse than a prior evidence file".
//!
//! Wording is deliberate, and follows the review of #35: the line metric is
//! **line coverage**, a proxy for statement coverage and never presented as
//! it; branch outcomes are what decision coverage is measured on. The flags
//! are named for what is actually measured (`--min-lines`, `--min-outcomes`),
//! not for the objectives a reader might wish they satisfied.
//!
//! Fail closed: a threshold over records the evidence does not carry is a
//! breach, not a vacuous pass. A gate that passes because instrumentation
//! was silently absent is the worst outcome a gate can have.

use butterfly_model::{Evidence, Resolutions};
use serde::Serialize;
use std::collections::HashSet;

/// The absolute floors and ceilings. All optional: only what the caller
/// asked for is checked.
#[derive(Debug, Clone, Default)]
pub struct Thresholds {
    /// Ceiling on gaps with no recorded resolution.
    pub max_unresolved_gaps: Option<usize>,
    /// Floor on line coverage, percent.
    pub min_lines: Option<f64>,
    /// Floor on branch-outcome coverage, percent.
    pub min_outcomes: Option<f64>,
    /// Floor on MC/DC conditions with an independence pair or a recorded
    /// justification, percent.
    pub min_mcdc: Option<f64>,
    /// Monarch results must be present and bound to this build (#17). The
    /// other Monarch gates require the same before they count anything.
    pub require_test_results: bool,
    /// At most this many requirements with no passing Monarch test.
    pub max_requirements_without_passing_test: Option<usize>,
    /// At most this many requirements cited by a non-passing Monarch test
    /// that no disposition explains.
    pub max_failed_requirements: Option<usize>,
}

/// One reason the gate fails.
#[derive(Debug, Clone, Serialize)]
pub struct Breach {
    /// Short machine-readable kind: `lines`, `outcomes`, `mcdc`,
    /// `unresolved-gaps`, `regression-*`, `no-records`.
    pub kind: String,
    pub message: String,
    /// The function it names, when it names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub function: Option<String>,
    /// A `trace` breach of a current sidecar whose check fails: every
    /// obligation that failed, as `{obligation, item, outcome, reason}`
    /// (Module 06, G1). Absent from every other breach, a stale sidecar's
    /// included: a stale trace has no verdict to detail.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed: Option<Vec<serde_json::Value>>,
}

fn breach(kind: &str, message: String) -> Breach {
    Breach { kind: kind.into(), message, function: None, failed: None }
}

fn pct(covered: usize, total: usize) -> f64 {
    if total == 0 {
        0.0
    } else {
        100.0 * covered as f64 / total as f64
    }
}

/// Does `covered/total` meet a percentage floor?
///
/// A floor of 100 means exactly "everything": it is compared as a count, not
/// as a float, so rounding can neither grant nor deny the last item.
fn meets(covered: usize, total: usize, min: f64) -> bool {
    if min >= 100.0 {
        covered == total
    } else {
        pct(covered, total) >= min
    }
}

/// The resolution keys, for "is this gap/condition justified" lookups.
fn keys(res: &Resolutions) -> HashSet<&str> {
    res.entries.iter().map(|e| e.key.as_str()).collect()
}

/// Gaps with no recorded resolution, per function, worst first.
fn unresolved_gaps(ev: &Evidence, res: &Resolutions) -> Vec<(String, usize)> {
    let done = keys(res);
    let mut per: Vec<(String, usize)> = ev
        .functions
        .iter()
        .filter_map(|f| {
            let n = f.objects().flat_map(|o| o.gaps.iter()).filter(|g| !done.contains(g.key.as_str())).count();
            (n > 0).then(|| (f.name.clone(), n))
        })
        .collect();
    per.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    per
}

/// MC/DC conditions satisfied (independence pair, or justified) over total.
///
/// The key format is the one the viewer writes:
/// `cond:<fn_id>:<site>:<index>`.
pub fn mcdc_counts(ev: &Evidence, res: &Resolutions) -> (usize, usize) {
    let done = keys(res);
    let mut total = 0usize;
    let mut ok = 0usize;
    for f in &ev.functions {
        for d in &f.decisions {
            let site = d.site();
            for c in &d.conditions {
                total += 1;
                if c.independence_covered || done.contains(format!("cond:{}:{site}:{}", f.id, c.index).as_str()) {
                    ok += 1;
                }
            }
        }
    }
    (ok, total)
}

/// The MC/DC fraction that decides, as every display shows it
/// (object-mcdc-cli-and-viewer.md §5): the report and the viewer's tile,
/// chip and badge. The fraction is the stored one; a verdict is given only
/// beside the threshold it was judged against, and names where that
/// threshold came from.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DecidingView {
    /// `llvm` or `object-trace`.
    pub source: String,
    /// The object-trace form; none for LLVM.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form: Option<String>,
    pub numerator: usize,
    pub denominator: usize,
    /// Object trace: conditions witnessed only on an exclusion, shown beside
    /// the fraction and never in it.
    pub conditionally_witnessed: usize,
    /// Object trace: how many decisions are declared (the scope).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub declared: Option<usize>,
    /// No fraction can be attested: why. The gate then fails at any
    /// threshold.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unknown: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threshold: Option<f64>,
    /// `butterfly.toml` (the saved policy) or the option that overrode it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threshold_from: Option<String>,
    /// Judged against `threshold`; none without one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub passed: Option<bool>,
}

/// A percentage as the deciding displays write it: one decimal, a whole
/// number written whole ("50%", "66.7%").
pub fn pct_text(covered: usize, total: usize) -> String {
    if total == 0 {
        return "—".into();
    }
    // Tenths of a percent, half rounded up, in integers: the viewer computes
    // the same, so a tie (1/16 = 6.25%) reads alike in both (review of
    // d437262). The gate judges the exact ratio, never this string.
    let (c, t) = (covered as u128, total as u128);
    let tenths = (2000 * c + t) / (2 * t);
    match tenths % 10 {
        0 => format!("{}%", tenths / 10),
        f => format!("{}.{f}%", tenths / 10),
    }
}

impl DecidingView {
    /// "1/2 (50%)", or "not attested".
    pub fn fraction(&self) -> String {
        match &self.unknown {
            Some(_) => "not attested".into(),
            None => format!("{}/{} ({})", self.numerator, self.denominator, pct_text(self.numerator, self.denominator)),
        }
    }

    /// What the fraction counts.
    pub fn scope(&self) -> String {
        match (&self.form, self.declared) {
            (Some(form), Some(n)) => format!("object-trace MC/DC ({form}): conditions of {n} declared decision{}, not reconciled against the build", if n == 1 { "" } else { "s" }),
            _ => "LLVM MC/DC: conditions proven or justified".into(),
        }
    }

    /// ", failed against 90% (butterfly.toml)"; nothing without a threshold.
    pub fn verdict(&self) -> String {
        match (self.threshold, &self.threshold_from, self.passed) {
            (Some(t), Some(from), Some(p)) => format!(", {} against {t}% ({from})", if p { "passed" } else { "failed" }),
            _ => String::new(),
        }
    }

    /// The whole line: fraction, verdict and scope, then why there is no
    /// fraction, then what is shown beside it and never counted.
    pub fn text(&self) -> String {
        let mut s = format!("{}{} · {}", self.fraction(), self.verdict(), self.scope());
        if let Some(why) = &self.unknown {
            s.push_str(&format!("; no fraction can be attested: {why}"));
        }
        if self.conditionally_witnessed > 0 {
            s.push_str(&format!("; {} more conditionally witnessed, resting on an exclusion, not counted", self.conditionally_witnessed));
        }
        s
    }
}

/// The deciding fraction of this evidence, judged against `override_min`
/// (named by `override_from`, such as `--min-mcdc`) when given, else
/// against the saved policy's threshold.
///
/// None when the evidence saves no MC/DC policy and no threshold was given:
/// such evidence (every `/1` file) is shown exactly as before.
pub fn deciding(ev: &Evidence, res: &Resolutions, override_min: Option<f64>, override_from: &str) -> Option<DecidingView> {
    let policy = ev.mcdc_policy.as_ref();
    if policy.is_none() && override_min.is_none() {
        return None;
    }
    let (threshold, threshold_from) = match (override_min, policy.and_then(|p| p.threshold)) {
        (Some(m), _) => (Some(m), Some(override_from.to_string())),
        (None, Some(t)) => (Some(t), Some("butterfly.toml".to_string())),
        (None, None) => (None, None),
    };
    let mut v = match (policy.filter(|p| p.source == "object-trace"), &ev.object_mcdc) {
        (Some(p), None) => DecidingView {
            source: "object-trace".into(),
            form: Some(p.form.clone()),
            numerator: 0,
            denominator: 0,
            conditionally_witnessed: 0,
            declared: Some(0),
            unknown: Some("the saved policy selects object-trace, and this evidence holds no object-trace MC/DC; it never falls back to LLVM".into()),
            threshold,
            threshold_from,
            passed: None,
        },
        (Some(_), Some(o)) => DecidingView {
            source: "object-trace".into(),
            form: Some(o.policy.form.clone()),
            numerator: o.deciding.numerator,
            denominator: o.deciding.denominator,
            conditionally_witnessed: o.deciding.conditionally_witnessed,
            declared: Some(o.decisions.len()),
            unknown: o.deciding.unknown.clone(),
            threshold,
            threshold_from,
            passed: None,
        },
        (None, _) => {
            // As `evaluate` judges LLVM: records that could not be placed,
            // or none at all, leave nothing to attest.
            let (ok, total) = mcdc_counts(ev, res);
            let unplaced = ev.summary.decisions_unplaced;
            let unknown = if unplaced > 0 {
                Some(format!("{unplaced} MC/DC decision record(s) could not be placed and are unproven"))
            } else if total == 0 {
                Some("the evidence carries no MC/DC records".into())
            } else {
                None
            };
            DecidingView {
                source: "llvm".into(),
                form: None,
                numerator: ok,
                denominator: total,
                conditionally_witnessed: 0,
                declared: None,
                unknown,
                threshold,
                threshold_from,
                passed: None,
            }
        }
    };
    v.passed = v.threshold.map(|t| v.unknown.is_none() && meets(v.numerator, v.denominator, t));
    Some(v)
}

/// Check the absolute thresholds.
pub fn evaluate(ev: &Evidence, res: &Resolutions, th: &Thresholds) -> Vec<Breach> {
    let mut out = test_result_breaches(ev, th);
    let s = &ev.summary;

    if let Some(min) = th.min_lines {
        if s.lines_total == 0 {
            out.push(breach("no-records", "a line-coverage floor was required, but the evidence carries no executable lines; the gate cannot attest what does not exist".into()));
        } else if !meets(s.lines_covered, s.lines_total, min) {
            out.push(breach(
                "lines",
                format!(
                    "line coverage is {:.1}% ({}/{} lines) against a floor of {min}%. This is line coverage, a proxy for statement coverage, not proof of it.",
                    pct(s.lines_covered, s.lines_total),
                    s.lines_covered,
                    s.lines_total
                ),
            ));
        }
    }
    if let Some(min) = th.min_outcomes {
        if s.branches_total == 0 {
            out.push(breach("no-records", "a branch-outcome floor was required, but the evidence carries no branch records; the gate cannot attest what does not exist".into()));
        } else if !meets(s.branches_covered, s.branches_total, min) {
            out.push(breach(
                "outcomes",
                format!(
                    "branch outcomes are {:.1}% ({}/{}) against a floor of {min}%: {} outcome(s) were never taken",
                    pct(s.branches_covered, s.branches_total),
                    s.branches_covered,
                    s.branches_total,
                    s.branches_total - s.branches_covered
                ),
            ));
        }
    }
    // Under an object-trace policy the stored deciding fraction decides
    // (object-mcdc-cli-and-viewer.md §5); LLVM's MC/DC is informational.
    // The saved policy selects the source; with none, LLVM, as before.
    let object_policy = ev.mcdc_policy.as_ref().is_some_and(|p| p.source == "object-trace");
    if let (Some(min), true, None) = (th.min_mcdc, object_policy, &ev.object_mcdc) {
        out.push(breach(
            "no-object-evidence",
            format!("an MC/DC floor of {min}% was required under the saved object-trace policy, but this evidence holds no object-trace MC/DC (ingest with --object-mcdc); it never falls back to LLVM"),
        ));
    }
    let object = ev.object_mcdc.as_ref().filter(|_| object_policy);
    if let (Some(min), Some(o)) = (th.min_mcdc, object) {
        let d = &o.deciding;
        let scope = format!("{} declared decision(s), not reconciled against the build", o.decisions.len());
        if let Some(why) = &d.unknown {
            out.push(breach("mcdc-unknown", format!("an MC/DC floor of {min}% was required, but no object-trace fraction can be attested: {why}")));
        } else if !meets(d.numerator, d.denominator, min) {
            let conditional = if d.conditionally_witnessed > 0 {
                format!("; {} more conditionally witnessed, resting on an exclusion, not counted", d.conditionally_witnessed)
            } else {
                String::new()
            };
            out.push(breach(
                "mcdc",
                format!(
                    "object-trace MC/DC ({}) is {} ({}/{} conditions of {scope}) against a floor of {min}%{conditional}",
                    o.policy.form,
                    pct_text(d.numerator, d.denominator),
                    d.numerator,
                    d.denominator
                ),
            ));
        }
    }
    if let (Some(min), false) = (th.min_mcdc, object_policy) {
        let (ok, total) = mcdc_counts(ev, res);
        // MC/DC decisions that could not be placed are absent from `decisions`
        // and so from `mcdc_counts`' denominator. They are unproven
        // obligations, not proof of coverage: while any exists, the floor
        // cannot be attested at all, or a fully-covered remainder would let
        // `--min-mcdc 100` pass over records that were never accounted for
        // (#284). This is checked before the ratio so it holds at any floor.
        let unplaced = ev.summary.decisions_unplaced;
        if unplaced > 0 {
            out.push(breach(
                "mcdc-incomplete",
                format!(
                    "an MC/DC floor was required, but {unplaced} MC/DC decision record(s) could not be placed and are unproven (their file could not be established, #269); the floor cannot be attested while any obligation is unaccounted for — see the evidence caveats"
                ),
            ));
        }
        if total == 0 && unplaced == 0 {
            out.push(breach(
                "no-records",
                "an MC/DC floor was required, but the evidence carries no MC/DC records (built without -fcoverage-mcdc, or a toolchain that cannot emit them); the gate cannot attest what does not exist".into(),
            ));
        } else if total > 0 && !meets(ok, total, min) {
            out.push(breach(
                "mcdc",
                format!(
                    "MC/DC is {} ({ok}/{total} conditions proven or justified) against a floor of {min}%; the MC/DC tab of each failing decision says which test would close it",
                    pct_text(ok, total)
                ),
            ));
        }
    }
    if let Some(max) = th.max_unresolved_gaps {
        let per = unresolved_gaps(ev, res);
        let n: usize = per.iter().map(|(_, c)| c).sum();
        if n > max {
            let worst = per.iter().take(4).map(|(f, c)| format!("{f} ({c})")).collect::<Vec<_>>().join(", ");
            out.push(breach(
                "unresolved-gaps",
                format!("{n} unresolved gap(s) against a ceiling of {max} — worst: {worst}. Each needs a reviewer resolution (6.4.4.3) or a justification (6.4.4.2.b)."),
            ));
        }
    }
    out
}

/// Did `covered/total` fall below the prior `covered/total`?
///
/// Cross-multiplied counts, so float rounding can neither invent nor hide a
/// one-line regression. The zero-denominator case is defined explicitly and
/// fails closed: a prior that measured something against a current that
/// measures nothing is not "no regression", it is the instrumentation-loss
/// case this module exists to refuse -- both cross-products are zero there,
/// which is how the naive comparison passed it (review of #43).
fn ratio_fell(c: usize, t: usize, pc: usize, pt: usize) -> bool {
    if t == 0 {
        return pt > 0;
    }
    (c as u128) * (pt as u128) < (pc as u128) * (t as u128)
}

/// Nothing may be worse than a prior evidence file.
///
/// The comparison is against prior *evidence*, not the analysis baseline:
/// `butterfly-baseline.json` fingerprints compiler, flags and object code,
/// and deliberately carries no coverage numbers, so there is nothing in it
/// to regress against. Freeze an evidence file instead and hand it here.
/// The Monarch gates (#17). Each judges Monarch's verdicts as recorded; none
/// re-judges a test.
fn test_result_breaches(ev: &Evidence, th: &Thresholds) -> Vec<Breach> {
    let mut out = Vec::new();
    let wants = th.require_test_results || th.max_requirements_without_passing_test.is_some() || th.max_failed_requirements.is_some();
    if !wants {
        return out;
    }
    let Some(tr) = &ev.test_results else {
        out.push(breach("test-results-missing", "a Monarch gate was required, but the evidence carries no Monarch results (ingest --monarch-results)".into()));
        return out;
    };
    // Every Monarch gate is a statement about this build, so each needs the
    // results bound to it first; unbound, the verdicts are about another
    // build and are not counted (#17).
    {
        let describe = |what: &str, b: &butterfly_model::monarch::Bound| match b {
            butterfly_model::monarch::Bound::Matches => None,
            butterfly_model::monarch::Bound::Differs { butterfly, monarch } => Some(format!("{what} differs: Butterfly analysed {butterfly}, Monarch ran {monarch}")),
            butterfly_model::monarch::Bound::Unknown { reason } => Some(format!("{what} cannot be compared: {reason}")),
        };
        match &tr.binding {
            None => out.push(breach("test-results-unbound", "the Monarch results carry no binding to this build; re-ingest them".into())),
            Some(b) => {
                for why in [describe("the executable", &b.executable), describe("the source revision", &b.revision)].into_iter().flatten() {
                    out.push(breach("test-results-unbound", format!("the Monarch results are not bound to this build: {why}")));
                }
            }
        }
        if !out.is_empty() {
            return out;
        }
    }
    let m = butterfly_model::reqmatrix::compute(ev);
    if let Some(max) = th.max_requirements_without_passing_test {
        let n = m.requirements_without_passing_test.len();
        if n > max {
            out.push(breach(
                "requirements-without-passing-test",
                format!("{n} requirement(s) have no passing Monarch test, against a maximum of {max}: {}", m.requirements_without_passing_test.join(", ")),
            ));
        }
    }
    if let Some(max) = th.max_failed_requirements {
        // A failing test that a reviewer's disposition explains is still a
        // failure, but an explained one; the gate counts the unexplained. A
        // legacy disposition, without its reviewer and date, explains nothing.
        let failed: Vec<&str> = m
            .results_by_requirement
            .iter()
            .filter(|(_, v)| {
                v.tests.iter().any(|&i| tr.tests[i].status != butterfly_model::monarch::TestStatus::Pass && !tr.tests[i].disposition.as_ref().is_some_and(|d| d.check().is_ok()))
            })
            .map(|(r, _)| r.as_str())
            .collect();
        if failed.len() > max {
            out.push(breach(
                "failed-requirements",
                format!(
                    "{} requirement(s) are cited by a Monarch test that did not pass and that no disposition explains, against a maximum of {max}: {}",
                    failed.len(),
                    failed.join(", ")
                ),
            ));
        }
    }
    out
}

/// Whether the evidence's saved policy selects object-trace MC/DC: then it
/// alone decides, and LLVM MC/DC is informational.
fn object_selected(ev: &Evidence) -> bool {
    ev.mcdc_policy.as_ref().is_some_and(|p| p.source == "object-trace")
}

/// Whether LLVM MC/DC records that could not be placed keep non-regression
/// of the LLVM result from being attested.
fn llvm_incomplete(ev: &Evidence, prior: &Evidence, prior_total: usize) -> bool {
    let unplaced = ev.summary.decisions_unplaced;
    unplaced > 0 && (prior_total > 0 || unplaced > prior.summary.decisions_unplaced)
}

fn object_fell(n: &butterfly_model::object_mcdc::Deciding, b: &butterfly_model::object_mcdc::Deciding) -> bool {
    n.unknown.is_some() && b.unknown.is_none() || ratio_fell(n.numerator, n.denominator, b.numerator, b.denominator)
}

/// What differs between the two evidence files beyond what a regression
/// rule judges (object-mcdc-cli-and-viewer.md §8, BF-OMCDC-076), said
/// before any breach: a different schema, a changed declared set (decisions
/// added, or the same decisions under another declared-set digest), and a
/// fall in the MC/DC source the policy does not select. None of these
/// changes the exit status; a removed decision and a changed policy do, as
/// breaches of [`regressions`].
pub fn comparison_notes(ev: &Evidence, res: &Resolutions, prior: &Evidence, prior_res: &Resolutions) -> Vec<String> {
    let mut out = Vec::new();
    if ev.schema != prior.schema {
        out.push(format!("the evidence schema differs: {} now, {} in the prior evidence; the comparison below is of what both hold", ev.schema, prior.schema));
    }
    if let (Some(now), Some(before)) = (&ev.object_mcdc, &prior.object_mcdc) {
        let ids: std::collections::BTreeSet<&str> = before.decisions.iter().map(|d| d.id.as_str()).collect();
        let added: Vec<&str> = now.decisions.iter().map(|d| d.id.as_str()).filter(|id| !ids.contains(id)).collect();
        if !added.is_empty() {
            out.push(format!("declared object-trace decision(s) added since the prior evidence: {}", added.join(", ")));
        }
        let (a, b) = (&now.campaign.declared_set_sha256, &before.campaign.declared_set_sha256);
        if a != b {
            out.push(format!(
                "the declared object-trace set differs: digest {} now, {} in the prior evidence{}",
                if a.is_empty() { "unknown" } else { a },
                if b.is_empty() { "unknown" } else { b },
                if added.is_empty() && now.decisions.len() == before.decisions.len() { " (the same decision IDs, declared differently)" } else { "" }
            ));
        }
        if !object_selected(ev) && object_fell(&now.deciding, &before.deciding) {
            out.push(format!(
                "object-trace MC/DC fell ({}/{} now, {}/{} before); informational: the policy selects LLVM",
                now.deciding.numerator, now.deciding.denominator, before.deciding.numerator, before.deciding.denominator
            ));
        }
    }
    if object_selected(ev) {
        let (ok, total) = mcdc_counts(ev, res);
        let (pok, ptotal) = mcdc_counts(prior, prior_res);
        if ratio_fell(ok, total, pok, ptotal) {
            out.push(format!("LLVM MC/DC fell ({ok}/{total} now, {pok}/{ptotal} before); informational: the policy selects object-trace"));
        }
        if llvm_incomplete(ev, prior, ptotal) {
            out.push(format!(
                "{} LLVM MC/DC decision record(s) could not be placed (their file could not be established); informational: the policy selects object-trace",
                ev.summary.decisions_unplaced
            ));
        }
    }
    out
}

pub fn regressions(ev: &Evidence, res: &Resolutions, prior: &Evidence, prior_res: &Resolutions) -> Vec<Breach> {
    let mut out = Vec::new();
    let (s, p) = (&ev.summary, &prior.summary);

    // The MC/DC policy and the declared set (object-mcdc-cli-and-viewer.md
    // §8): a comparison across a changed policy, or after a declared
    // decision was dropped, is never an unchanged result.
    if ev.mcdc_policy != prior.mcdc_policy {
        let show = |p: &Option<butterfly_model::object_mcdc::Policy>| match p {
            None => "none".to_string(),
            Some(p) => format!("source {}, form {}, threshold {:?}", p.source, p.form, p.threshold),
        };
        out.push(breach("regression-policy", format!("the MC/DC policy changed: {} now, {} in the prior evidence", show(&ev.mcdc_policy), show(&prior.mcdc_policy))));
    }
    if let (Some(now), Some(before)) = (&ev.object_mcdc, &prior.object_mcdc) {
        let ids: std::collections::BTreeSet<&str> = now.decisions.iter().map(|d| d.id.as_str()).collect();
        let removed: Vec<&str> = before.decisions.iter().map(|d| d.id.as_str()).filter(|id| !ids.contains(id)).collect();
        if !removed.is_empty() {
            out.push(breach("regression-declared-set", format!("declared object-trace decision(s) removed since the prior evidence: {}", removed.join(", "))));
        }
        let (n, b) = (&now.deciding, &before.deciding);
        if object_selected(ev) && object_fell(n, b) {
            out.push(breach(
                "regression-mcdc-object",
                format!(
                    "object-trace MC/DC fell: {}/{} now, {}/{} in the prior evidence{}",
                    n.numerator,
                    n.denominator,
                    b.numerator,
                    b.denominator,
                    n.unknown.as_ref().map(|u| format!(" (now not attested: {u})")).unwrap_or_default()
                ),
            ));
        }
    } else if prior.object_mcdc.is_some() {
        out.push(breach("regression-declared-set", "the prior evidence held object-trace MC/DC and this evidence holds none".into()));
    }

    let worse = ratio_fell;
    if worse(s.lines_covered, s.lines_total, p.lines_covered, p.lines_total) {
        out.push(breach(
            "regression-lines",
            format!(
                "line coverage fell: {:.1}% ({}/{}) now, {:.1}% ({}/{}) in the prior evidence",
                pct(s.lines_covered, s.lines_total),
                s.lines_covered,
                s.lines_total,
                pct(p.lines_covered, p.lines_total),
                p.lines_covered,
                p.lines_total
            ),
        ));
    }
    if worse(s.branches_covered, s.branches_total, p.branches_covered, p.branches_total) {
        out.push(breach(
            "regression-outcomes",
            format!(
                "branch outcomes fell: {:.1}% ({}/{}) now, {:.1}% ({}/{}) in the prior evidence",
                pct(s.branches_covered, s.branches_total),
                s.branches_covered,
                s.branches_total,
                pct(p.branches_covered, p.branches_total),
                p.branches_covered,
                p.branches_total
            ),
        ));
    }
    let (ok, total) = mcdc_counts(ev, res);
    let (pok, ptotal) = mcdc_counts(prior, prior_res);
    let unplaced = ev.summary.decisions_unplaced;
    // LLVM completeness judges only an LLVM verdict (review of d61be5e):
    // under an object-trace policy it is a note (`comparison_notes`).
    if !object_selected(ev) && llvm_incomplete(ev, prior, ptotal) {
        out.push(breach(
            "mcdc-incomplete",
            format!(
                "{unplaced} MC/DC decision record(s) could not be placed and are unproven (their file could not be established, #269); non-regression cannot be attested while obligations are unaccounted for"
            ),
        ));
    }
    // Only the selected source's fall is a regression (§8): under an
    // object-trace policy LLVM MC/DC is informational, and
    // `comparison_notes` says when it fell.
    if !object_selected(ev) && worse(ok, total, pok, ptotal) {
        out.push(breach("regression-mcdc", format!("MC/DC fell: {ok}/{total} conditions proven or justified now, {pok}/{ptotal} in the prior evidence")));
    }
    let n: usize = unresolved_gaps(ev, res).iter().map(|(_, c)| c).sum();
    let pn: usize = unresolved_gaps(prior, prior_res).iter().map(|(_, c)| c).sum();
    if n > pn {
        out.push(breach("regression-gaps", format!("unresolved gaps rose from {pn} to {n}")));
    }

    // Per function, matched by (file, name) so same-named statics in different
    // directories do not overwrite each other (#249), falling back to unique
    // display path or unique bare name across relocated checkouts, and only
    // while the function's shape is comparable.
    fn file_of<'a>(e: &'a Evidence, f: &butterfly_model::Function) -> (&'a str, &'a str) {
        e.files.get(f.file_id).map(|fl| (fl.path.as_str(), fl.display.as_str())).unwrap_or(("", ""))
    }
    let mut prior_by_path: std::collections::HashMap<(&str, &str), Option<&butterfly_model::Function>> = std::collections::HashMap::new();
    let mut prior_by_disp: std::collections::HashMap<(&str, &str), Option<&butterfly_model::Function>> = std::collections::HashMap::new();
    let mut prior_by_name: std::collections::HashMap<&str, Option<&butterfly_model::Function>> = std::collections::HashMap::new();
    for pf in &prior.functions {
        let (path, disp) = file_of(prior, pf);
        prior_by_path.entry((path, pf.name.as_str())).and_modify(|s| *s = None).or_insert(Some(pf));
        prior_by_disp.entry((disp, pf.name.as_str())).and_modify(|s| *s = None).or_insert(Some(pf));
        prior_by_name.entry(pf.name.as_str()).and_modify(|s| *s = None).or_insert(Some(pf));
    }
    let mut cur_name_counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for f in &ev.functions {
        *cur_name_counts.entry(f.name.as_str()).or_default() += 1;
    }
    for f in &ev.functions {
        let (path, disp) = file_of(ev, f);
        let pf = prior_by_path
            .get(&(path, f.name.as_str()))
            .and_then(|o| *o)
            .or_else(|| prior_by_disp.get(&(disp, f.name.as_str())).and_then(|o| *o))
            .or_else(|| (cur_name_counts.get(f.name.as_str()) == Some(&1)).then(|| prior_by_name.get(f.name.as_str()).and_then(|o| *o)).flatten());
        let Some(pf) = pf else { continue };
        if f.lines_total == pf.lines_total && f.lines_covered < pf.lines_covered {
            out.push(Breach {
                kind: "regression-function".into(),
                message: format!("`{}` fell from {}/{} to {}/{} covered lines", f.name, pf.lines_covered, pf.lines_total, f.lines_covered, f.lines_total),
                function: Some(f.name.clone()),
                failed: None,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_floor_of_100_is_a_count_not_a_float() {
        assert!(meets(3, 3, 100.0));
        assert!(!meets(2, 3, 100.0), "one short of everything is not everything");
        assert!(meets(999_999, 1_000_000, 99.9), "fractional floors compare as percentages");
    }

    #[test]
    fn losing_every_measurement_is_a_regression_not_a_pass() {
        // prior 1/1, current 0/0: both cross-products are zero, which is
        // exactly how the naive comparison called this "no regression"
        assert!(ratio_fell(0, 0, 1, 1), "measurements vanished");
        assert!(!ratio_fell(0, 0, 0, 0), "nothing before, nothing now: no claim either way");
        assert!(!ratio_fell(5, 10, 0, 0), "measurements appearing is not a regression");
        assert!(!ratio_fell(5, 10, 5, 10), "unchanged is unchanged");
        assert!(ratio_fell(4, 10, 5, 10), "one item worse is worse");
        assert!(!ratio_fell(6, 10, 5, 10), "improvement is not a regression");
    }

    #[test]
    fn an_empty_denominator_is_zero_percent_not_a_pass() {
        // callers breach on total == 0 before ever comparing, but the
        // fallback must still be the failing direction
        assert_eq!(pct(0, 0), 0.0);
        assert!(!meets(0, 0, 50.0), "nothing measured cannot meet a fractional floor");
    }
}

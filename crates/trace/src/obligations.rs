// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Contract 2: obligations, outcomes and profiles (§6).
//!
//! Every obligation that applies to an item gets exactly one outcome. The
//! YAML-only obligations are decided here. The ones that need evidence or
//! results (`O-LLR-CODE`, `O-TC-RUN`, `O-TP-RUN`, `O-CODE-REQ`) are asked of
//! an [`Evidence`]: [`crate::code`] answers for the code, and
//! [`crate::results`] for the runs. With none given they are *not checked*,
//! with the reason, and never shown as a pass.
//!
//! A *declared* outcome is one Butterfly cannot check: a requirement
//! verified by review or analysis (`O-REQ-OTHER`), or a failed execution an
//! approved waiver covers (`O-TC-RUN`, `O-TP-RUN`, §8.3). `release` accepts
//! the first only for the obligations in `accept_declared`. The second
//! arises only where the profile sets `accept_waivers`, and is accepted
//! there: that setting is the acceptance.
//!
//! # Which items carry obligations
//!
//! Only **active** and **planned** items. A draft item is traced and shown
//! but discharges nothing and is owed nothing (D1); under `release` it is
//! `TR-S-01` instead. A retired item is excluded from everything. A record
//! whose kind or status could not be resolved already fails the check with
//! its own finding and carries none.
//!
//! Every obligation a **planned** item would carry is *not applicable* under
//! `development` ("planned: not expected yet") and a *gap* under `release`
//! (§6.3: "planned items present"). Its upward one too: a planned LLR under
//! a planned HLR is a decomposition not yet approved. The same holds from
//! the other end: an active item whose only candidates include a planned
//! one (an HLR whose only LLR is planned) is *not applicable* under
//! `development` and a *gap* under `release`. Links are still checked as
//! links: a planned record naming an undefined parent is `TR-L-01` whatever
//! the profile.
//!
//! A requirement whose only parents are `TBD-*` is *not checked* ("parent
//! to be decided"): `TR-I-08` is a warning under `development` and an
//! error under `release` (§12), and the outcome follows it.

use crate::config::Config;
use crate::model::{Class, Kind, Level, Obligation, Outcome, Profile, Setting};
use crate::records::{Category, Record, Set};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// One obligation of one item, with its outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub obligation: Obligation,
    /// The record's ID, or `analysed functions` for `O-CODE-REQ` with no
    /// evidence to list them.
    pub item: String,
    pub setting: Setting,
    pub outcome: Outcome,
    pub reason: String,
    /// Does this row fail the check under the profile?
    pub fails: bool,
}

/// The decisions that need evidence or results (§7, §8): T2 provides them.
pub trait Evidence {
    /// The outcome of an evidence-based obligation for one item, or `None`
    /// when the input that decides it was not given.
    fn outcome(&self, obligation: Obligation, item: &str) -> Option<(Outcome, String)>;
    /// The analysed functions `O-CODE-REQ` applies to (§11.1), or `None`
    /// when no evidence was given.
    fn functions(&self) -> Option<Vec<String>>;
}

/// No evidence and no results: what `trace check` has in T1.
pub struct NoEvidence;

impl Evidence for NoEvidence {
    fn outcome(&self, _: Obligation, _: &str) -> Option<(Outcome, String)> {
        None
    }
    fn functions(&self) -> Option<Vec<String>> {
        None
    }
}

/// The release setting of `obligation` at `level`, from the level table
/// (§6.3.1). `kind` is the item's kind; it matters only for the requirement
/// test obligations, whose LLR rows are off at level D.
pub fn level_setting(obligation: Obligation, kind: Option<Kind>, level: Level) -> Setting {
    use Obligation::*;
    let d = level == Level::D;
    let off_at_d = if d { Setting::Off } else { Setting::Required };
    match obligation {
        SysDown | HlrUp | ReqOther | TcTp | TpCases | TcRun | TpRun => Setting::Required,
        HlrDown | LlrUp | LlrCode | CodeReq => off_at_d,
        ReqNormal | ReqRob => {
            if kind == Some(Kind::LowLevel) {
                off_at_d
            } else {
                Setting::Required
            }
        }
    }
}

/// The setting under `profile`, after precedence (§6.3.1): the level table,
/// then the profile's built-in adjustment, then the project's explicit
/// setting, the last one given winning. Returns the reason an `off` setting
/// was reached, for the *not applicable* it produces.
pub fn setting(cfg: &Config, profile: Profile, obligation: Obligation, kind: Option<Kind>) -> (Setting, String) {
    let mut s = level_setting(obligation, kind, cfg.level);
    let mut why = format!("not required at level {}", cfg.level.name());
    if profile == Profile::Development && matches!(obligation, Obligation::ReqRob | Obligation::CodeReq) && s == Setting::Required {
        s = Setting::Warn;
    }
    if let Some(&explicit) = cfg.profile_settings(profile).obligations.get(&obligation) {
        s = explicit;
        why = "turned off by the project".to_string();
    }
    (s, why)
}

/// The kinds that must have at least one active record under `release`
/// (§6.3.1 and §6.4, `TR-S-02`): the level's, plus the kind discharging
/// any obligation the project explicitly made `required`.
pub fn required_kinds(cfg: &Config, profile: Profile) -> BTreeSet<Kind> {
    let mut kinds: BTreeSet<Kind> = match cfg.level {
        Level::D => [Kind::System, Kind::HighLevel, Kind::TestCase, Kind::TestProcedure].into(),
        _ => Kind::ALL.into(),
    };
    for (o, s) in &cfg.profile_settings(profile).obligations {
        if *s == Setting::Required {
            kinds.extend(o.discharged_by());
        }
    }
    kinds
}

fn fails(cfg: &Config, profile: Profile, obligation: Obligation, setting: Setting, outcome: Outcome) -> bool {
    if setting != Setting::Required {
        return false;
    }
    match outcome {
        Outcome::Gap => true,
        Outcome::NotChecked => profile == Profile::Release,
        Outcome::Declared => {
            let s = cfg.profile_settings(profile);
            // a run is declared only by a waiver, and only where the profile
            // accepts waivers (§8.3)
            let waived = matches!(obligation, Obligation::TcRun | Obligation::TpRun) && s.accept_waivers;
            profile == Profile::Release && !waived && !s.accept_declared.contains(&obligation)
        }
        Outcome::Satisfied | Outcome::NotApplicable => false,
    }
}

/// Who links to whom, the reverse of the declared links: computed, never
/// stored (§4.3). Only non-retired linkers of the right kind count. The
/// trace view reads the same, so what it lists beside a requirement is what
/// its obligations were decided from.
pub(crate) struct Reverse<'a> {
    /// Per requirement, the non-retired requirements one level down whose
    /// `parents` name it: an HLR under a system requirement, an LLR under an
    /// HLR.
    pub(crate) children: BTreeMap<&'a str, Vec<&'a Record>>,
    /// Per ID, the non-retired test cases whose `verifies` names it.
    pub(crate) verifiers: BTreeMap<&'a str, Vec<&'a Record>>,
    /// Per case, the non-retired procedures whose `implements` names it.
    pub(crate) implementers: BTreeMap<&'a str, Vec<&'a Record>>,
    /// Active procedures whose `executes` names the case.
    pub(crate) executions: BTreeMap<&'a str, Vec<&'a Record>>,
}

fn reverse(set: &Set) -> Reverse<'_> {
    reverse_of(&set.records)
}

/// [`Reverse`] over `records`, whose IDs are unique (a second definition is
/// not read: `TR-I-01`).
pub(crate) fn reverse_of(records: &[Record]) -> Reverse<'_> {
    let mut r = Reverse { children: BTreeMap::new(), verifiers: BTreeMap::new(), implementers: BTreeMap::new(), executions: BTreeMap::new() };
    let kinds: BTreeMap<&str, Option<Kind>> = records.iter().map(|x| (x.id.as_str(), x.kind)).collect();
    let kind_of = |id: &str| kinds.get(id).copied().flatten();
    for rec in records.iter().filter(|x| x.class != Class::Retired) {
        match rec.kind {
            Some(Kind::HighLevel) => {
                for p in rec.parents.iter().filter(|p| kind_of(&p.id) == Some(Kind::System)) {
                    r.children.entry(p.id.as_str()).or_default().push(rec);
                }
            }
            Some(Kind::LowLevel) => {
                for p in rec.parents.iter().filter(|p| kind_of(&p.id) == Some(Kind::HighLevel)) {
                    r.children.entry(p.id.as_str()).or_default().push(rec);
                }
            }
            Some(Kind::TestCase) => {
                for v in &rec.verifies {
                    r.verifiers.entry(v.id.as_str()).or_default().push(rec);
                }
            }
            Some(Kind::TestProcedure) => {
                for i in &rec.implements {
                    r.implementers.entry(i.id.as_str()).or_default().push(rec);
                }
                if rec.class == Class::Active {
                    // Only a case the procedure implements: executing one it
                    // does not is TR-L-07, and runs nothing for that case
                    // (review of 23c9bba).
                    let cases: BTreeSet<&str> =
                        rec.executes.iter().flat_map(|e| e.cases.iter().map(|c| c.id.as_str())).filter(|c| rec.implements.iter().any(|i| i.id == *c)).collect();
                    for c in cases {
                        r.executions.entry(c).or_default().push(rec);
                    }
                }
            }
            _ => {}
        }
    }
    r
}

/// Discharged by at least one active candidate (§6.2's discharge rule).
///
/// When no candidate is active but one is planned, the obligation is the
/// planned item's, not a defect of the parent: *not applicable* under
/// `development` (§6.3, "planned items present"), and a *gap* under
/// `release`. A draft discharges nothing under either.
fn discharge(profile: Profile, cands: &[&Record], none: &str, plural: &str) -> (Outcome, String) {
    let active: Vec<&str> = cands.iter().filter(|c| c.class == Class::Active).map(|c| c.id.as_str()).collect();
    if !active.is_empty() {
        return (Outcome::Satisfied, format!("by {}", active.join(", ")));
    }
    if cands.is_empty() {
        return (Outcome::Gap, none.to_string());
    }
    let listed: Vec<String> = cands.iter().map(|c| format!("{} ({})", c.id, c.status.as_deref().unwrap_or("no status"))).collect();
    if profile == Profile::Development && cands.iter().any(|c| c.class == Class::Planned) {
        return (Outcome::NotApplicable, format!("only planned or draft {plural}, not expected yet: {}", listed.join(", ")));
    }
    if cands.iter().all(|c| c.class == Class::Draft) {
        (Outcome::Gap, format!("only draft {plural}: {}", listed.join(", ")))
    } else {
        (Outcome::Gap, format!("{none}; not active: {}", listed.join(", ")))
    }
}

/// `O-HLR-UP` / `O-LLR-UP`.
///
/// With `[trace] derived_parents = "allow"`, a derived requirement that names
/// parents still needs its rationale, and is then judged against its parents
/// like any other.
fn up(cfg: &Config, set: &Set, rec: &Record, parent_kind: Kind) -> (Outcome, String) {
    if rec.derived && cfg.derived_parents && !rec.parents.is_empty() && rec.rationale.is_none() {
        return (Outcome::Gap, "derived without a rationale".into());
    }
    if rec.derived && !(cfg.derived_parents && !rec.parents.is_empty()) {
        return if !rec.parents.is_empty() {
            (Outcome::Gap, "derived, yet it declares parents".into())
        } else if rec.rationale.is_some() {
            (Outcome::Satisfied, "derived, with a rationale".into())
        } else {
            (Outcome::Gap, "derived without a rationale".into())
        };
    }
    if rec.parents.is_empty() {
        return (Outcome::Gap, format!("no parent {}, and not derived", parent_kind.short()));
    }
    let mut active = Vec::new();
    let mut other = Vec::new();
    let mut tbd = Vec::new();
    for p in &rec.parents {
        if p.id.starts_with("TBD-") {
            tbd.push(p.id.as_str());
            other.push(format!("{} (to be decided)", p.id));
            continue;
        }
        match set.get(&p.id) {
            None => other.push(format!("{} (not defined)", p.id)),
            Some(t) if t.kind != Some(parent_kind) => other.push(format!("{} (not a {} record)", p.id, parent_kind.short())),
            Some(t) if t.class == Class::Active => active.push(p.id.as_str()),
            Some(t) => other.push(format!("{} ({})", p.id, t.status.as_deref().unwrap_or("no status"))),
        }
    }
    if active.is_empty() && tbd.len() == rec.parents.len() {
        // Only parents still to be decided: TR-I-08 is a warning under
        // development and an error under release (§12), so the trace is not
        // yet decidable rather than broken -- not checked, which release fails.
        (Outcome::NotChecked, format!("parent to be decided: {}", tbd.join(", ")))
    } else if active.is_empty() {
        (Outcome::Gap, format!("no active parent {}: {}", parent_kind.short(), other.join(", ")))
    } else {
        (Outcome::Satisfied, format!("traces to {}", active.join(", ")))
    }
}

/// Every obligation of every item, with its outcome, in record order.
pub fn evaluate(cfg: &Config, profile: Profile, set: &Set, evidence: &dyn Evidence) -> Vec<Row> {
    let rev = reverse(set);
    let mut rows = Vec::new();
    let empty: Vec<&Record> = Vec::new();
    let mut push = |o: Obligation, rec: Option<&Record>, item: &str, decide: &dyn Fn() -> (Outcome, String)| {
        let kind = rec.and_then(|r| r.kind);
        let (setting, off_why) = setting(cfg, profile, o, kind);
        let (outcome, reason) = if setting == Setting::Off {
            (Outcome::NotApplicable, off_why)
        } else if rec.is_some_and(|r| r.class == Class::Planned) {
            match profile {
                Profile::Development => (Outcome::NotApplicable, "planned: not expected yet".to_string()),
                Profile::Release => (Outcome::Gap, "planned: a release baseline holds no planned item".to_string()),
            }
        } else {
            decide()
        };
        let fails = fails(cfg, profile, o, setting, outcome);
        rows.push(Row { obligation: o, item: item.to_string(), setting, outcome, reason, fails });
    };
    let from_evidence = |o: Obligation, item: &str, missing: &str| evidence.outcome(o, item).unwrap_or((Outcome::NotChecked, missing.to_string()));

    for rec in &set.records {
        if !matches!(rec.class, Class::Active | Class::Planned) {
            continue;
        }
        let Some(kind) = rec.kind else { continue };
        let id = rec.id.as_str();
        let r = Some(rec);
        match kind {
            Kind::System => {
                push(Obligation::SysDown, r, id, &|| discharge(profile, rev.children.get(id).unwrap_or(&empty), "no active HLR", "children"));
            }
            Kind::HighLevel | Kind::LowLevel => {
                if kind == Kind::HighLevel {
                    push(Obligation::HlrUp, r, id, &|| up(cfg, set, rec, Kind::System));
                    push(Obligation::HlrDown, r, id, &|| discharge(profile, rev.children.get(id).unwrap_or(&empty), "no active LLR", "children"));
                } else {
                    push(Obligation::LlrUp, r, id, &|| up(cfg, set, rec, Kind::HighLevel));
                    push(Obligation::LlrCode, r, id, &|| from_evidence(Obligation::LlrCode, id, "no evidence given"));
                }
                // Only the methods there are: an unknown one is TR-I-13, and
                // says nothing of how the requirement is verified (review of
                // 23c9bba).
                let methods: Vec<&String> = rec.verification_method.iter().filter(|m| crate::records::METHODS.contains(&m.as_str())).collect();
                let tested = methods.iter().any(|m| *m == "test");
                if methods.is_empty() {
                    let why = || (Outcome::Gap, "no known verification_method, so whether it needs test cases cannot be decided".to_string());
                    push(Obligation::ReqNormal, r, id, &why);
                    push(Obligation::ReqRob, r, id, &why);
                }
                if tested {
                    let cases = |cat: Category| -> Vec<&Record> { rev.verifiers.get(id).unwrap_or(&empty).iter().copied().filter(|c| c.category == Some(cat)).collect() };
                    push(Obligation::ReqNormal, r, id, &|| discharge(profile, &cases(Category::Normal), "no active normal-range test case", "cases"));
                    push(Obligation::ReqRob, r, id, &|| discharge(profile, &cases(Category::Robustness), "no active robustness test case", "cases"));
                }
                let others: Vec<&str> = methods.iter().map(|m| m.as_str()).filter(|m| *m != "test").collect();
                if !others.is_empty() {
                    push(Obligation::ReqOther, r, id, &|| match &rec.verified_by {
                        Some(v) => (Outcome::Declared, format!("{} by {v}", others.join(", "))),
                        None => (Outcome::Gap, format!("{} named, with no verified_by naming a document and its version", others.join(", "))),
                    });
                }
            }
            Kind::TestCase => {
                push(Obligation::TcTp, r, id, &|| discharge(profile, rev.implementers.get(id).unwrap_or(&empty), "no active procedure implements it", "procedures"));
                push(Obligation::TcRun, r, id, &|| {
                    // A case no active procedure implements is not run: it
                    // has O-TC-TP's outcome, a gap, or not applicable while
                    // it waits on a planned one in development (review of
                    // 23c9bba).
                    let implemented = discharge(profile, rev.implementers.get(id).unwrap_or(&empty), "no active procedure implements it", "procedures");
                    if implemented.0 != Outcome::Satisfied {
                        return implemented;
                    }
                    // Every active procedure implementing the case must
                    // execute it (§8.2): one that does cannot cover for one
                    // that does not.
                    let omitting: Vec<&str> = rev
                        .implementers
                        .get(id)
                        .unwrap_or(&empty)
                        .iter()
                        .filter(|p| p.class == Class::Active && !p.executes.iter().any(|e| e.cases.iter().any(|c| c.id == id)))
                        .map(|p| p.id.as_str())
                        .collect();
                    if rev.executions.get(id).is_none_or(Vec::is_empty) {
                        (Outcome::Gap, "no declared execution".to_string())
                    } else if !omitting.is_empty() {
                        (Outcome::Gap, format!("no declared execution in {}, which implements it", omitting.join(", ")))
                    } else {
                        from_evidence(Obligation::TcRun, id, "no results given")
                    }
                });
            }
            Kind::TestProcedure => {
                let cases = tp_cases(rec);
                push(Obligation::TpCases, r, id, &|| cases.clone());
                push(Obligation::TpRun, r, id, &|| {
                    if cases.0 != Outcome::Satisfied {
                        (Outcome::Gap, "its executions do not cover exactly the cases it implements (O-TP-CASES)".to_string())
                    } else {
                        from_evidence(Obligation::TpRun, id, "no results given")
                    }
                });
            }
        }
    }
    match evidence.functions() {
        None => push(Obligation::CodeReq, None, "analysed functions", &|| (Outcome::NotChecked, "no evidence given".to_string())),
        Some(fns) => {
            for f in fns {
                push(Obligation::CodeReq, None, &f, &|| from_evidence(Obligation::CodeReq, &f, "no evidence given"));
            }
        }
    }
    rows
}

/// `O-TP-CASES`: the union of `executes[].cases` equals `implements` (§8.2).
fn tp_cases(rec: &Record) -> (Outcome, String) {
    let implemented: BTreeSet<&str> = rec.implements.iter().map(|x| x.id.as_str()).collect();
    let exercised: BTreeSet<&str> = rec.executes.iter().flat_map(|e| e.cases.iter().map(|c| c.id.as_str())).collect();
    if implemented.is_empty() {
        return (Outcome::Gap, "implements no test case".into());
    }
    let unexercised: Vec<&str> = implemented.difference(&exercised).copied().collect();
    let extra: Vec<&str> = exercised.difference(&implemented).copied().collect();
    let mut why = Vec::new();
    for c in &unexercised {
        why.push(format!("{c} is implemented but no execution exercises it"));
    }
    if !extra.is_empty() {
        why.push(format!("executions exercise {}, which it does not implement", extra.join(", ")));
    }
    if why.is_empty() {
        (Outcome::Satisfied, format!("executions cover {}", implemented.into_iter().collect::<Vec<_>>().join(", ")))
    } else {
        (Outcome::Gap, why.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_table_turns_off_only_the_d_rows() {
        use Obligation::*;
        for o in Obligation::ALL {
            for k in [Kind::HighLevel, Kind::LowLevel] {
                for l in [Level::A, Level::B, Level::C] {
                    assert_eq!(level_setting(o, Some(k), l), Setting::Required, "{o} {k} {l:?}");
                }
            }
        }
        let off: Vec<Obligation> = Obligation::ALL.into_iter().filter(|o| level_setting(*o, Some(Kind::HighLevel), Level::D) == Setting::Off).collect();
        assert_eq!(off, vec![HlrDown, LlrUp, LlrCode, CodeReq]);
        assert_eq!(level_setting(ReqNormal, Some(Kind::LowLevel), Level::D), Setting::Off);
        assert_eq!(level_setting(ReqRob, Some(Kind::LowLevel), Level::D), Setting::Off);
        assert_eq!(level_setting(ReqNormal, Some(Kind::HighLevel), Level::D), Setting::Required);
    }
}

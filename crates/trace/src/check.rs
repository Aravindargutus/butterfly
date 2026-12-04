// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `butterfly trace check`: records, links, obligations and the profile's
//! verdict, as one report (§6.3).
//!
//! Exit 3 when any `TR-I`, `TR-L` or `TR-S` error is present or any
//! `required` obligation fails under the profile; otherwise 0. The summary
//! always gives the count of each outcome, so a check that passes with
//! nothing checked says so: "42 satisfied · 0 gaps · 17 not checked".

use crate::config::{CodeLink, Config, Retries};
use crate::finding::{Finding, Severity};
use crate::model::{Class, Kind, Outcome, Profile};
use crate::obligations::{self, Evidence, Row};
use crate::records::{self, Matched, Record};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub const CHECK_SCHEMA: &str = "butterfly-trace-check/1";

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub satisfied: usize,
    pub declared: usize,
    pub gap: usize,
    pub not_checked: usize,
    pub not_applicable: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub level: &'static str,
    pub profile: Profile,
    pub code_link: CodeLink,
    pub retries: Retries,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub schema: &'static str,
    pub config: String,
    pub settings: Settings,
    pub files: Vec<Matched>,
    pub records: Vec<Record>,
    pub findings: Vec<Finding>,
    pub obligations: Vec<Row>,
    pub counts: Counts,
    pub errors: usize,
    pub warnings: usize,
    pub failed_obligations: usize,
    pub exit: i32,
}

/// Run the check under `profile`, with `evidence` deciding what needs it.
pub fn run(cfg: &Config, profile: Profile, evidence: &dyn Evidence) -> Report {
    run_observed(cfg, profile, evidence, &mut |_| {})
}

/// [`run`], with the globs' walks observed (see [`crate::glob::Moment`]).
#[doc(hidden)]
pub fn run_observed(cfg: &Config, profile: Profile, evidence: &dyn Evidence, observe: &mut dyn FnMut(crate::glob::Moment<'_>)) -> Report {
    let set = records::load_observed(cfg, profile, observe);
    let mut findings = set.findings.clone();
    if profile == Profile::Release {
        for r in set.records.iter().filter(|r| r.class == Class::Draft) {
            findings.push(
                Finding::error("TR-S-01", format!("{} is a draft ({}); a release baseline holds no draft records", r.id, r.status.as_deref().unwrap_or("")))
                    .on(&r.id)
                    .at(&r.file, r.line),
            );
        }
        // The record itself, not only its obligations: an obligation the
        // level turns off is not applicable whatever the item's status, so
        // a planned LLR at level D would otherwise leave no trace in a
        // release check at all.
        for r in set.records.iter().filter(|r| r.class == Class::Planned) {
            findings.push(
                Finding::error("TR-S-03", format!("{} is planned ({}); a release baseline holds no planned records", r.id, r.status.as_deref().unwrap_or("")))
                    .on(&r.id)
                    .at(&r.file, r.line),
            );
        }
        for k in obligations::required_kinds(cfg, profile) {
            if !set.records.iter().any(|r| r.kind == Some(k) && r.class == Class::Active) {
                findings.push(Finding::error("TR-S-02", format!("required kind {} has no active records at level {}", k.name(), cfg.level.name())));
            }
        }
    }
    let rows = obligations::evaluate(cfg, profile, &set, evidence);
    let mut counts = Counts::default();
    for r in &rows {
        match r.outcome {
            Outcome::Satisfied => counts.satisfied += 1,
            Outcome::Declared => counts.declared += 1,
            Outcome::Gap => counts.gap += 1,
            Outcome::NotChecked => counts.not_checked += 1,
            Outcome::NotApplicable => counts.not_applicable += 1,
        }
    }
    let errors = findings.iter().filter(|f| f.severity == Severity::Error).count();
    let warnings = findings.len() - errors;
    let failed = rows.iter().filter(|r| r.fails).count();
    let exit = if errors > 0 || failed > 0 { 3 } else { 0 };
    Report {
        schema: CHECK_SCHEMA,
        config: cfg.path.display().to_string(),
        settings: Settings { level: cfg.level.name(), profile, code_link: cfg.code_link, retries: cfg.retries },
        files: set.matched.clone(),
        records: set.records.clone(),
        findings,
        obligations: rows,
        counts,
        errors,
        warnings,
        failed_obligations: failed,
        exit,
    }
}

/// The report for a terminal: findings, then the obligations that are not
/// satisfied, then the counts.
pub fn render(r: &Report) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "trace check · level {} · profile {} · {}", r.settings.level, r.settings.profile.name(), r.config);
    let mut by_kind: BTreeMap<&str, usize> = BTreeMap::new();
    for rec in &r.records {
        *by_kind.entry(rec.kind.map_or("unresolved", Kind::short)).or_default() += 1;
    }
    let kinds: Vec<String> = by_kind.iter().map(|(k, n)| format!("{n} {k}")).collect();
    let files: usize = r.files.iter().map(|m| m.files.len()).sum();
    let _ = writeln!(s, "{} records from {files} matched files: {}", r.records.len(), if kinds.is_empty() { "none".into() } else { kinds.join(", ") });
    if !r.findings.is_empty() {
        let _ = writeln!(s, "\nfindings:");
        for f in &r.findings {
            let sev = match f.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
            };
            let at = match (&f.file, f.line) {
                (Some(file), Some(l)) => format!(" ({file}:{l})"),
                (Some(file), None) => format!(" ({file})"),
                _ => String::new(),
            };
            let _ = writeln!(s, "  {sev:<7} {}{at}: {}", f.code, f.message);
        }
    }
    let open: Vec<&Row> = r.obligations.iter().filter(|o| !matches!(o.outcome, Outcome::Satisfied | Outcome::NotApplicable)).collect();
    if !open.is_empty() {
        let _ = writeln!(s, "\nobligations not satisfied:");
        for o in open {
            let mark = if o.fails { "FAIL" } else { "    " };
            let _ = writeln!(s, "  {mark} {:<12} {:<20} {:<12} {}", o.obligation.id(), o.item, o.outcome.name(), o.reason);
        }
    }
    let c = &r.counts;
    let mut nc_reasons: BTreeMap<&str, usize> = BTreeMap::new();
    for o in r.obligations.iter().filter(|o| o.outcome == Outcome::NotChecked) {
        *nc_reasons.entry(o.reason.as_str()).or_default() += 1;
    }
    let nc_why = if nc_reasons.is_empty() { String::new() } else { format!(" ({})", nc_reasons.keys().copied().collect::<Vec<_>>().join("; ")) };
    let _ = writeln!(s, "\n{} satisfied · {} declared · {} gaps · {} not checked{nc_why} · {} not applicable", c.satisfied, c.declared, c.gap, c.not_checked, c.not_applicable);
    let _ = writeln!(
        s,
        "{} errors · {} warnings · {} failed obligations → {}",
        r.errors,
        r.warnings,
        r.failed_obligations,
        if r.exit == 0 { "pass (exit 0)" } else { "FAIL (exit 3)" }
    );
    s
}

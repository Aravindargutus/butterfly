// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `butterfly trace check`: records, links, obligations and the profile's
//! verdict, as one report (§6.3).
//!
//! Exit 3 when any error finding is present or any `required` obligation
//! fails under the profile; otherwise 0. The summary always gives the count
//! of each outcome, so a check that passes with nothing checked says so:
//! "42 satisfied · 0 gaps · 17 not checked".

use crate::config::{CodeLink, Config, Retries};
use crate::finding::{Finding, Severity};
use crate::model::{Class, Kind, Outcome, Profile};
use crate::obligations::{self, Evidence, Row};
use crate::records::{self, Matched, Record, Waiver};
use crate::results::{self, Execution, History, Run};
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

impl Counts {
    /// How many of `rows` have each outcome.
    pub fn of<'a>(rows: impl IntoIterator<Item = &'a Row>) -> Counts {
        let mut counts = Counts::default();
        for r in rows {
            match r.outcome {
                Outcome::Satisfied => counts.satisfied += 1,
                Outcome::Declared => counts.declared += 1,
                Outcome::Gap => counts.gap += 1,
                Outcome::NotChecked => counts.not_checked += 1,
                Outcome::NotApplicable => counts.not_applicable += 1,
            }
        }
        counts
    }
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
    /// The links between requirements and code (§7.1), when evidence was
    /// given: claims and tags, each with its resolution.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<crate::code::Edge>,
    /// The test runs read (§8.4): each with the build it is bound to, or
    /// why it is bound to none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<Run>,
    /// Every `executes` entry of an active procedure, with what its test
    /// came to in those runs (§8.3).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub executions: Vec<Execution>,
    /// The waiver register (§8.3).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub waivers: Vec<Waiver>,
    pub obligations: Vec<Row>,
    pub counts: Counts,
    pub errors: usize,
    pub warnings: usize,
    pub failed_obligations: usize,
    pub exit: i32,
    /// The analysed functions `O-CODE-REQ` was decided for, each with the
    /// evidence's id for it, when evidence was given: what lets the trace
    /// view find the function an obligation is about. Never serialized, so
    /// the JSON report and what a sidecar records are unchanged by it.
    #[serde(skip)]
    pub functions: Vec<crate::code::FunctionItem>,
}

/// Run the check under `profile`, with `evidence` deciding what needs it.
pub fn run(cfg: &Config, profile: Profile, evidence: &dyn Evidence) -> Report {
    run_observed(cfg, profile, evidence, &mut |_| {})
}

/// [`run`], with the globs' walks observed (see [`crate::glob::Moment`]).
#[doc(hidden)]
pub fn run_observed(cfg: &Config, profile: Profile, evidence: &dyn Evidence, observe: &mut dyn FnMut(crate::glob::Moment<'_>)) -> Report {
    let set = records::load_observed(cfg, profile, observe);
    report(cfg, profile, set, evidence, Vec::new(), Vec::new(), results::Decided::default())
}

/// The code and the runs, each answering for its own obligations.
struct Both<'a> {
    code: Option<&'a crate::code::Code>,
    results: &'a results::Decided,
}

impl Evidence for Both<'_> {
    fn outcome(&self, o: crate::model::Obligation, item: &str) -> Option<(Outcome, String)> {
        match o {
            crate::model::Obligation::TcRun | crate::model::Obligation::TpRun => self.results.outcome(o, item),
            _ => self.code.and_then(|c| c.outcome(o, item)),
        }
    }
    fn functions(&self) -> Option<Vec<String>> {
        self.code.and_then(Evidence::functions)
    }
}

/// Run the check against a Butterfly evidence file.
/// - The code obligations (`O-LLR-CODE`, `O-CODE-REQ`) are decided from its
///   functions and the source it embeds (§7).
/// - The run obligations (`O-TC-RUN`, `O-TP-RUN`) are decided from the
///   results bound to its build (§8): the Monarch results it holds, and the
///   inputs `[trace.results]` names.
///
/// Without evidence the code obligations are *not checked*, and so is every
/// run: a result is credited only to the build it is bound to.
///
/// `Err` only when the configured source root cannot be found.
pub fn run_on(cfg: &Config, profile: Profile, evidence: Option<&butterfly_model::Evidence>) -> Result<Report, String> {
    let set = records::load(cfg, profile);
    let code = match evidence {
        Some(ev) => Some(crate::code::analyse(cfg, &set, ev)?),
        None => None,
    };
    let mut decided = results::decide(cfg, profile, &set, evidence);
    let (mut findings, edges) = code.as_ref().map_or_else(Default::default, |c| (c.findings.clone(), c.edges.clone()));
    findings.append(&mut decided.findings);
    let functions = code.as_ref().map(|c| c.items.clone()).unwrap_or_default();
    let mut rep = report(cfg, profile, set, &Both { code: code.as_ref(), results: &decided }, findings, edges, decided.clone());
    rep.functions = functions;
    Ok(rep)
}

/// The report for `set`, with `evidence` deciding what needs evidence,
/// `extra` the findings that deciding raised, and `decided` the runs and
/// executions it was decided from.
fn report(cfg: &Config, profile: Profile, set: records::Set, evidence: &dyn Evidence, extra: Vec<Finding>, edges: Vec<crate::code::Edge>, decided: results::Decided) -> Report {
    let mut findings = set.findings.clone();
    findings.extend(extra);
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
    let counts = Counts::of(&rows);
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
        edges,
        runs: decided.runs,
        executions: decided.executions,
        waivers: set.waivers.iter().filter(|w| !set.duplicate_waivers.contains(&w.id)).cloned().collect(),
        obligations: rows,
        counts,
        errors,
        warnings,
        failed_obligations: failed,
        exit,
        functions: Vec::new(),
    }
}

/// Text from a record, a results file or a manifest, as a terminal is shown
/// it: a control character is written out, never sent. A failure message is
/// whatever a test printed, escape sequences included, and a line break in
/// one would pass for a line of this report.
fn shown(text: &str) -> std::borrow::Cow<'_, str> {
    if text.chars().any(char::is_control) {
        text.chars().map(|c| if c.is_control() { c.escape_default().to_string() } else { c.to_string() }).collect::<String>().into()
    } else {
        text.into()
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
            let _ = writeln!(s, "  {sev:<7} {}{}: {}", f.code, shown(&at), shown(&f.message));
        }
    }
    if !r.runs.is_empty() {
        let _ = writeln!(s, "\nresults:");
        for run in &r.runs {
            let attempts = match run.attempts {
                History::All => "every attempt reported",
                History::FinalOnly => "final attempts only",
                History::NoneAllowed => "no retries allowed",
            };
            let _ = writeln!(s, "  {:<7} {} · run {} · {} tests · {attempts} · {}", run.adapter, shown(&run.input), shown(&run.id), run.tests, shown(&crate::export::bound(run)));
        }
    }
    let open: Vec<&Row> = r.obligations.iter().filter(|o| !matches!(o.outcome, Outcome::Satisfied | Outcome::NotApplicable)).collect();
    if !open.is_empty() {
        let _ = writeln!(s, "\nobligations not satisfied:");
        for o in open {
            let mark = if o.fails { "FAIL" } else { "    " };
            let _ = writeln!(s, "  {mark} {:<12} {:<20} {:<12} {}", o.obligation.id(), shown(&o.item), o.outcome.name(), shown(&o.reason));
        }
    }
    let c = &r.counts;
    let mut nc_reasons: BTreeMap<&str, usize> = BTreeMap::new();
    for o in r.obligations.iter().filter(|o| o.outcome == Outcome::NotChecked) {
        *nc_reasons.entry(o.reason.as_str()).or_default() += 1;
    }
    let nc_why = if nc_reasons.is_empty() { String::new() } else { format!(" ({})", shown(&nc_reasons.keys().copied().collect::<Vec<_>>().join("; "))) };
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

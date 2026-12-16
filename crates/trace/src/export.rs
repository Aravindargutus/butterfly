// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `trace export`: the trace data (DO-178C §11.21) of a current sidecar, as
//! CSV, JSON or a self-contained HTML page.
//!
//! The data is a list of [`Link`]s, each association once with both of its
//! ends, so either direction can be read from it:
//! - `decomposes`: an HLR or LLR to its parent;
//! - `verifies`: a test case to the requirement it verifies, and a test's
//!   `verifies` tag to the requirement it cites;
//! - `realises`: a procedure to a test case it implements;
//! - `executes`: a procedure to a test it runs, with the cases it
//!   exercises, and what that test came to in the run bound to the analysed
//!   build (§8.3): `pass`, or what it is instead, with why;
//! - `implements`: a requirement to the code that implements it, from a
//!   claim or a tag.
//!
//! Retired records are tombstones and link nothing. A link that does not
//! resolve is kept, with why: an export shows the gaps, not only the links
//! that hold. A failed execution stays listed as failed whatever explains
//! or waives it; the waiver is named beside it.
//!
//! Only a current sidecar is exported (§9.3): the caller passes the report
//! [`crate::sidecar::currency`] ran afresh, never the one a file claims.

use crate::check::Report;
use crate::code::{Resolution, Role, Source};
use crate::model::{Class, Kind, Outcome};
use crate::records::{Record, Ref};
use crate::results::{Credit, Ended, Execution, History, Run};
use crate::sidecar::{Binding, Sidecar};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub const EXPORT_SCHEMA: &str = "butterfly-trace-export/1";

/// One association, with both ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Link {
    pub role: &'static str,
    pub from: String,
    pub from_kind: String,
    pub to: String,
    pub to_kind: String,
    /// `yaml`, `claim`, or `tag <pattern>`.
    pub source: String,
    /// `resolved`, or what it is instead, with why. For an execution: what
    /// its test came to (`pass`, `fail: ...`, `not checked: ...`), or
    /// `declared` when it is not an active procedure's.
    pub resolution: String,
    /// Anything else a reader needs: the cases an execution exercises, the
    /// run it was decided from, the waiver that covers it, the line a tag
    /// is on.
    pub detail: String,
}

/// What an execution came to, for a reader: its outcome, and why unless it
/// simply passed. A test that passed in a run that credits nothing (a stale
/// result, a version not recorded) is not a pass here: as for a code link,
/// only what credits reads as such.
fn came_to(x: &Execution) -> String {
    match (&x.no_credit, x.ended) {
        (Some(why), _) => format!("no credit: {why}"),
        (None, Ended::Pass) => "pass".to_string(),
        (None, _) => format!("{}: {}", x.ended.name(), x.reason),
    }
}

/// Whether a run is the analysed build's, for a reader, and whether what
/// it holds can be taken at its word.
pub(crate) fn bound(run: &Run) -> String {
    let bound = match (&run.unbound, run.unbound_tests) {
        (Some(why), _) => format!("NOT BOUND: {why}"),
        (None, 0) => "bound to the analysed build".to_string(),
        (None, n) => format!("bound to the analysed build, except {n} of its {} tests", run.tests),
    };
    match &run.contradiction {
        Some(why) => format!("{bound} · CONTRADICTS ITSELF, so no test case of it that states no outcome is a pass: {why}"),
        None => bound,
    }
}

fn kind_name(k: Option<Kind>) -> String {
    k.map_or("unresolved".to_string(), |k| k.short().to_string())
}

/// The links of a report, in record order and then code.
pub fn links(r: &Report) -> Vec<Link> {
    let by_id: BTreeMap<&str, &Record> = r.records.iter().map(|x| (x.id.as_str(), x)).collect();
    // `TBD-` stands for a parent still to be decided, and for nothing else,
    // as the check reads it
    let resolve = |x: &Ref, allowed: &[Kind], tbd_ok: bool| -> (String, String) {
        if tbd_ok && x.id.starts_with("TBD-") {
            return (String::new(), "unresolved: to be decided".into());
        }
        match by_id.get(x.id.as_str()) {
            None => (String::new(), "unresolved: not defined".into()),
            Some(t) if !t.kind.is_some_and(|k| allowed.contains(&k)) => {
                (kind_name(t.kind), format!("unresolved: not a {}", allowed.iter().map(|k| k.short()).collect::<Vec<_>>().join(" or ")))
            }
            Some(t) if t.class == Class::Retired => (kind_name(t.kind), format!("unresolved: retired ({})", t.status.as_deref().unwrap_or(""))),
            Some(t) => (kind_name(t.kind), "resolved".into()),
        }
    };
    let mut out = Vec::new();
    for rec in r.records.iter().filter(|x| x.class != Class::Retired) {
        let from_kind = kind_name(rec.kind);
        let mut push = |role: &'static str, refs: &[Ref], allowed: &[Kind], detail: String| {
            for x in refs {
                let (to_kind, resolution) = resolve(x, allowed, role == "decomposes");
                let source = if rec.implicit.is_some() { "implicit procedure" } else { "yaml" };
                out.push(Link { role, from: rec.id.clone(), from_kind: from_kind.clone(), to: x.id.clone(), to_kind, source: source.into(), resolution, detail: detail.clone() });
            }
        };
        match rec.kind {
            Some(Kind::HighLevel) => push("decomposes", &rec.parents, &[Kind::System], String::new()),
            Some(Kind::LowLevel) => push("decomposes", &rec.parents, &[Kind::HighLevel], String::new()),
            Some(Kind::TestCase) => push("verifies", &rec.verifies, &[Kind::HighLevel, Kind::LowLevel], String::new()),
            Some(Kind::TestProcedure) => {
                push("realises", &rec.implements, &[Kind::TestCase], String::new());
                for e in &rec.executes {
                    let test = format!("{}:{}", e.adapter.as_deref().unwrap_or("?"), e.test.as_deref().unwrap_or("?"));
                    let cases: Vec<&str> = e.cases.iter().map(|c| c.id.as_str()).collect();
                    // what the test came to, where the procedure is active
                    // and so owed a run
                    let ran = r.executions.iter().find(|x| {
                        x.procedure == rec.id
                            && Some(&x.adapter) == e.adapter.as_ref()
                            && Some(&x.test) == e.test.as_ref()
                            && x.cases.iter().map(String::as_str).eq(cases.iter().copied())
                    });
                    let mut detail = format!("cases: {}", cases.join(", "));
                    if let Some(x) = ran {
                        if let Some(run) = &x.run {
                            let _ = write!(detail, "; run {run}");
                        }
                        for (case, waiver) in &x.waived {
                            let _ = write!(detail, "; {case} waived by {waiver}");
                        }
                        for c in &x.currency {
                            let _ = write!(detail, "; {c}");
                        }
                    }
                    out.push(Link {
                        role: "executes",
                        from: rec.id.clone(),
                        from_kind: from_kind.clone(),
                        to: test,
                        to_kind: "test".into(),
                        source: if rec.implicit.is_some() { "implicit procedure".into() } else { "yaml".into() },
                        // an entry that names no test can be given no result
                        resolution: match ran {
                            Some(x) => came_to(x),
                            None if e.adapter.is_none() || e.test.is_none() => "unresolved: names no test".to_string(),
                            None => "declared".to_string(),
                        },
                        detail,
                    });
                }
            }
            _ => {}
        }
    }
    for e in &r.edges {
        let (source, detail) = match &e.source {
            Source::Yaml { claim, .. } => (format!("claim {claim}"), String::new()),
            Source::Tag { pattern, file, line, column } => (format!("tag {pattern}"), format!("{file}:{line}:{column}")),
        };
        // a resolved link that credits nothing says so: the requirement it
        // names is undefined or retired, the link is disputed, or
        // code_link = both is not met
        let (place, resolution) = match &e.resolution {
            Resolution::Resolved { place } => (crate::code::place_name(place), e.no_credit.as_ref().map_or_else(|| "resolved".to_string(), |w| format!("no credit: {w}"))),
            Resolution::Ambiguous { candidates } => (String::new(), format!("ambiguous: {}", candidates.iter().map(crate::code::place_name).collect::<Vec<_>>().join(", "))),
            Resolution::Unresolved { reason } => (String::new(), format!("unresolved: {reason}")),
            Resolution::OutOfScope { reason } => (String::new(), format!("out of scope: {reason}")),
        };
        let req_kind = by_id.get(e.requirement.as_str()).map_or("undefined".to_string(), |t| kind_name(t.kind));
        out.push(match e.role {
            Role::Implements => Link { role: "implements", from: e.requirement.clone(), from_kind: req_kind, to: place, to_kind: "code".into(), source, resolution, detail },
            Role::Verifies => Link { role: "verifies", from: place, from_kind: "code".into(), to: e.requirement.clone(), to_kind: req_kind, source, resolution, detail },
        });
    }
    out
}

/// A CSV field: quoted when it must be (RFC 4180), and never read as a
/// formula -- a cell beginning `=`, `+`, `-`, `@` or a control character
/// gets a leading `'`, as spreadsheet guidance advises, since a record's ID
/// or a tag's text is the project's data, not a formula.
fn csv_field(s: &str) -> String {
    let s = if s.starts_with(['=', '+', '-', '@']) || s.starts_with(char::is_control) { format!("'{s}") } else { s.to_string() };
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

pub fn csv(r: &Report) -> String {
    let mut s = String::from("role,from,from_kind,to,to_kind,source,resolution,detail\r\n");
    for l in links(r) {
        let row = [l.role, &l.from, &l.from_kind, &l.to, &l.to_kind, &l.source, &l.resolution, &l.detail];
        s.push_str(&row.iter().map(|f| csv_field(f)).collect::<Vec<_>>().join(","));
        s.push_str("\r\n");
    }
    s
}

/// What an export is current against, as checked now: the inputs actually
/// read (paths included), and both tools -- the one that recorded the
/// sidecar, which the file merely states, and the one that checked it.
pub struct Checked<'a> {
    pub binding: &'a Binding,
    pub recorded_by: &'a str,
    pub checked_by: &'a str,
}

/// The export as JSON: the binding it is current against, the verdict, the
/// links, the obligations and the findings.
pub fn json(side: &Sidecar, checked: &Checked, r: &Report) -> serde_json::Value {
    serde_json::json!({
        "schema": EXPORT_SCHEMA,
        "recordedBy": checked.recorded_by,
        "checkedBy": checked.checked_by,
        "profile": side.profile,
        "binding": checked.binding,
        "verdict": { "exit": r.exit, "errors": r.errors, "warnings": r.warnings, "failedObligations": r.failed_obligations, "counts": r.counts },
        "links": links(r),
        "runs": r.runs,
        "executions": r.executions,
        "waivers": r.waivers,
        "obligations": r.obligations,
        "findings": r.findings,
    })
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

fn badge(o: Outcome, fails: bool) -> String {
    let (class, text) = match o {
        Outcome::Satisfied => ("ok", "satisfied"),
        Outcome::Declared => ("decl", "declared"),
        Outcome::Gap => ("gap", "gap"),
        Outcome::NotChecked => ("nc", "not checked"),
        Outcome::NotApplicable => ("na", "not applicable"),
    };
    format!("<span class=\"b {class}{}\">{text}</span>", if fails { " fail" } else { "" })
}

/// A self-contained page: no script, no request, nothing but the data.
pub fn html(side: &Sidecar, checked: &Checked, r: &Report) -> String {
    let all = links(r);
    let mut s = String::new();
    let _ = write!(
        s,
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>Trace data</title><style>\
         body{{font:14px/1.45 system-ui,sans-serif;margin:24px;color:#1d1d1f}}h1{{font-size:20px}}h2{{font-size:16px;margin-top:28px}}\
         table{{border-collapse:collapse;width:100%;margin:8px 0}}th,td{{border:1px solid #d0d0d7;padding:4px 6px;text-align:left;vertical-align:top}}\
         th{{background:#f3f3f6}}code{{font:12px ui-monospace,monospace}}.b{{padding:1px 6px;border-radius:9px;font-size:12px}}\
         .ok{{background:#dcf5e3}}.decl{{background:#e4ecfb}}.gap{{background:#fbe1e1}}.nc{{background:#fdf0d5}}.na{{background:#ececf0}}.fail{{outline:2px solid #c62828}}\
         .muted{{color:#666}}</style></head><body>\n"
    );
    let verdict = if r.exit == 0 { "passes" } else { "fails" };
    let _ = writeln!(
        s,
        "<h1>Trace data</h1><p>Level {} · profile {} · <strong>{verdict}</strong> ({} errors, {} warnings, {} failed obligations) · checked current by {} · recorded by {}</p>",
        esc(r.settings.level),
        esc(side.profile.name()),
        r.errors,
        r.warnings,
        r.failed_obligations,
        esc(checked.checked_by),
        esc(checked.recorded_by)
    );
    let c = &r.counts;
    let _ = writeln!(s, "<p>{} satisfied · {} declared · {} gaps · {} not checked · {} not applicable</p>", c.satisfied, c.declared, c.gap, c.not_checked, c.not_applicable);

    // what it is current against
    // the inputs read now, by the paths they were read from
    let b = checked.binding;
    let _ = writeln!(s, "<h2>Current against</h2><table><tr><th>Input</th><th>Identity</th></tr>");
    let _ = writeln!(
        s,
        "<tr><td>Evidence</td><td><code>{}</code><br>SHA-256 <code>{}</code><br>objects <code>{}</code><br>revision <code>{}</code>{}</td></tr>",
        esc(&b.evidence.path),
        esc(&b.evidence.sha256),
        esc(&b.evidence.objects.join(", ")),
        esc(b.evidence.revision.as_deref().unwrap_or("none recorded")),
        b.evidence.variant.as_deref().map_or(String::new(), |v| format!("<br>variant <code>{}</code>", esc(v)))
    );
    let _ = writeln!(s, "<tr><td>Configuration</td><td><code>{}</code><br>SHA-256 <code>{}</code></td></tr>", esc(&b.config.path), esc(&b.config.sha256));
    for g in &b.inputs {
        let files: Vec<String> = g.files.iter().map(|f| format!("<code>{}</code> <span class=\"muted\">{}</span>", esc(&f.path), esc(&f.sha256))).collect();
        let _ = writeln!(s, "<tr><td>[trace.files] {} <code>{}</code></td><td>{}</td></tr>", esc(&g.group), esc(&g.glob), files.join("<br>"));
    }
    if !b.results.is_empty() {
        let files: Vec<String> = b.results.iter().map(|f| format!("<code>{}</code> <span class=\"muted\">{}</span>", esc(&f.path), esc(&f.sha256))).collect();
        let _ = writeln!(s, "<tr><td>Results, run manifests and procedure scripts</td><td>{}</td></tr>", files.join("<br>"));
    }
    s.push_str("</table>\n");

    // each item with its links in both directions and its obligations
    let row_of = |id: &str| -> String {
        let up: Vec<String> = all.iter().filter(|l| l.from == id).map(|l| format!("{} <code>{}</code>{}", l.role, esc(&l.to), unresolved(l))).collect();
        let down: Vec<String> = all.iter().filter(|l| l.to == id).map(|l| format!("<code>{}</code> {}{}", esc(&l.from), l.role, unresolved(l))).collect();
        let obs: Vec<String> = r
            .obligations
            .iter()
            .filter(|o| o.item == id)
            .map(|o| format!("{} {}<br><span class=\"muted\">{}</span>", o.obligation, badge(o.outcome, o.fails), esc(&o.reason)))
            .collect();
        format!("<td>{}</td><td>{}</td><td>{}</td>", up.join("<br>"), down.join("<br>"), obs.join("<br>"))
    };
    for (title, kinds) in [
        ("Implementation: system, high-level and low-level requirements, and code", &[Kind::System, Kind::HighLevel, Kind::LowLevel][..]),
        ("Verification: test cases and procedures", &[Kind::TestCase, Kind::TestProcedure][..]),
    ] {
        let _ = writeln!(s, "<h2>{title}</h2><table><tr><th>Item</th><th>Links from it</th><th>Links to it</th><th>Obligations</th></tr>");
        for rec in r.records.iter().filter(|x| x.class != Class::Retired && x.kind.is_some_and(|k| kinds.contains(&k))) {
            let _ = writeln!(
                s,
                "<tr><td><code>{}</code><br><span class=\"muted\">{} · {}</span></td>{}</tr>",
                esc(&rec.id),
                kind_name(rec.kind),
                esc(rec.status.as_deref().unwrap_or("")),
                row_of(&rec.id)
            );
        }
        s.push_str("</table>\n");
    }

    // the runs, and what each declared execution came to in them
    if !r.runs.is_empty() || !r.executions.is_empty() {
        let _ = writeln!(s, "<h2>Results: the runs read, and what each declared execution came to</h2>");
        if r.runs.is_empty() {
            let _ = writeln!(s, "<p>No run was read. Each execution below says why it has no result.</p>");
        } else {
            let _ = writeln!(s, "<table><tr><th>Adapter</th><th>Run</th><th>Input</th><th>Bound to the analysed build?</th><th>Attempts reported</th><th>Tests</th></tr>");
            for run in &r.runs {
                let attempts = match run.attempts {
                    History::All => "every attempt",
                    History::FinalOnly => "the final attempt only",
                    History::NoneAllowed => "one: no retries allowed",
                };
                let bound = match (&run.unbound, run.unbound_tests) {
                    (Some(why), _) => format!("<span class=\"b nc\">not bound</span> {}", esc(why)),
                    (None, 0) => "<span class=\"b ok\">bound</span>".to_string(),
                    (None, n) => format!("<span class=\"b ok\">bound</span> <span class=\"b nc\">except {n} of its {} tests</span>", run.tests),
                };
                // what it holds is not taken at its word where it contradicts itself
                let bound = match &run.contradiction {
                    Some(why) => format!("{bound}<br><span class=\"b gap\">contradicts itself</span> no test case of it that states no outcome is a pass: {}", esc(why)),
                    None => bound,
                };
                let manifest =
                    run.manifest.as_ref().map_or(String::new(), |m| format!("<br>manifest <code>{}</code> <span class=\"muted\">{}</span>", esc(&m.path), esc(&m.sha256)));
                let _ = writeln!(
                    s,
                    "<tr><td>{}</td><td><code>{}</code></td><td><code>{}</code> <span class=\"muted\">{}</span>{manifest}</td><td>{bound}</td><td>{attempts}</td><td>{}</td></tr>",
                    esc(run.adapter),
                    esc(&run.id),
                    esc(&run.input),
                    esc(&run.sha256),
                    run.tests
                );
            }
            s.push_str("</table>\n");
        }
        if !r.executions.is_empty() {
            let _ = writeln!(s, "<table><tr><th>Procedure</th><th>Test</th><th>Cases</th><th>Outcome</th><th>Why</th><th>Attempts</th></tr>");
            for x in &r.executions {
                // the mark is for what it credits, not for what the test said
                let (class, outcome) = match (x.credit, x.ended) {
                    (Credit::Credited, _) => ("ok", x.ended.name().to_string()),
                    (Credit::Waived, _) => ("gap", x.ended.name().to_string()),
                    (Credit::NotChecked, Ended::Pass | Ended::PassAfterRetry) => ("nc", format!("{}, not credited", x.ended.name())),
                    (Credit::Gap, Ended::Pass | Ended::PassAfterRetry) => ("gap", format!("{}, not credited", x.ended.name())),
                    (Credit::NotChecked, _) => ("nc", x.ended.name().to_string()),
                    (Credit::Gap, _) => ("gap", x.ended.name().to_string()),
                };
                let mut why = vec![esc(&x.reason)];
                if let Some(d) = &x.disposition {
                    why.push(format!(
                        "explained by {} on {}{}: {}",
                        esc(&d.reviewer),
                        esc(&d.date),
                        d.problem_report.as_deref().map_or(String::new(), |p| format!(", problem report {}", esc(p))),
                        esc(&d.explanation)
                    ));
                }
                for (case, waiver) in &x.waived {
                    why.push(format!("<span class=\"b decl\">waived</span> for <code>{}</code> by <code>{}</code>", esc(case), esc(waiver)));
                }
                for c in &x.currency {
                    why.push(esc(c));
                }
                let attempts: Vec<String> = x.attempts.iter().map(|a| format!("{}: {}", a.index, verdict_name(a.verdict))).collect();
                let _ = writeln!(
                    s,
                    "<tr><td><code>{}</code></td><td><code>{}:{}</code>{}</td><td>{}</td><td><span class=\"b {class}\">{}</span></td><td>{}</td><td>{}</td></tr>",
                    esc(&x.procedure),
                    esc(&x.adapter),
                    esc(&x.test),
                    x.run.as_deref().map_or(String::new(), |run| format!("<br><span class=\"muted\">run {}</span>", esc(run))),
                    x.cases.iter().map(|c| format!("<code>{}</code>", esc(c))).collect::<Vec<_>>().join(", "),
                    esc(&outcome),
                    why.join("<br>"),
                    attempts.join(", ")
                );
            }
            s.push_str("</table>\n");
        }
    }

    let code: Vec<_> = r.obligations.iter().filter(|o| o.obligation.id() == "O-CODE-REQ").collect();
    if !code.is_empty() {
        let _ = writeln!(s, "<h2>Code: does each analysed function implement a requirement?</h2><table><tr><th>Function</th><th>Outcome</th><th>Why</th></tr>");
        for o in code {
            let _ = writeln!(s, "<tr><td><code>{}</code></td><td>{}</td><td>{}</td></tr>", esc(&o.item), badge(o.outcome, o.fails), esc(&o.reason));
        }
        s.push_str("</table>\n");
    }

    if !r.findings.is_empty() {
        let _ = writeln!(s, "<h2>Findings</h2><table><tr><th>Code</th><th>Severity</th><th>Where</th><th>What</th></tr>");
        for f in &r.findings {
            let at = match (&f.file, f.line) {
                (Some(file), Some(l)) => f.column.map_or_else(|| format!("{file}:{l}"), |c| format!("{file}:{l}:{c}")),
                (Some(file), None) => file.clone(),
                _ => String::new(),
            };
            let sev = match f.severity {
                crate::finding::Severity::Error => "error",
                crate::finding::Severity::Warning => "warning",
            };
            let _ = writeln!(s, "<tr><td>{}</td><td>{sev}</td><td><code>{}</code></td><td>{}</td></tr>", f.code, esc(&at), esc(&f.message));
        }
        s.push_str("</table>\n");
    }
    s.push_str("</body></html>\n");
    s
}

fn verdict_name(v: crate::results::Verdict) -> &'static str {
    match v {
        crate::results::Verdict::Pass => "pass",
        crate::results::Verdict::Fail => "fail",
        crate::results::Verdict::Skip => "skipped",
        crate::results::Verdict::Unread => "outcome not read",
    }
}

/// The mark a link carries when it is not simply resolved: a gap, or for an
/// execution what its test came to.
fn unresolved(l: &Link) -> String {
    let class = match l.resolution.as_str() {
        "resolved" | "declared" => return String::new(),
        "pass" => "ok",
        r if l.role == "executes" && r.starts_with("pass after a retry") => "ok",
        r if l.role == "executes" && r.starts_with("not checked") => "nc",
        r if l.role == "executes" && r.starts_with("no credit: ") && !r.contains("stale result") && !r.contains(" names ") => "nc",
        _ => "gap",
    };
    format!(" <span class=\"b {class}\">{}</span>", esc(&l.resolution))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_csv_field_is_quoted_when_it_must_be_and_never_a_formula() {
        assert_eq!(csv_field("LLR-1"), "LLR-1");
        assert_eq!(csv_field("a,b"), "\"a,b\"");
        assert_eq!(csv_field("say \"x\""), "\"say \"\"x\"\"\"");
        assert_eq!(csv_field("=HYPERLINK(1)"), "'=HYPERLINK(1)");
        assert_eq!(csv_field("-1"), "'-1");
        assert_eq!(csv_field("@x,y"), "\"'@x,y\"");
        // a control character, a line end included, is not a cell's start
        assert_eq!(csv_field("\nx"), "\"'\nx\"");
        assert_eq!(csv_field("\u{1}x"), "'\u{1}x");
        assert_eq!(csv_field("\tx"), "'\tx");
    }

    #[test]
    fn html_text_is_escaped() {
        assert_eq!(esc("<script>alert('x')</script> & \"q\""), "&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt; &amp; &quot;q&quot;");
    }
}

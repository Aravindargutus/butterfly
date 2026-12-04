// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The report's object-code MC/DC section (object-mcdc-cli-and-viewer.md
//! §9, BF-OMCDC-070, 071, 074, 076).
//!
//! It shows what the evidence holds and nothing it does not: the stored
//! deciding fraction beside the threshold it was judged against, the
//! summary categories of §9.4, and for every declared decision its copies,
//! their checks per start, the evaluations and each condition's witnesses
//! per form. The four states a reader must not confuse (a refusal, a copy
//! that never ran, a contradicted copy, an incomplete evaluation) each have
//! their own words. Saved evidence was re-derived on load
//! (`Evidence::validate`), so what is shown here is what was checked.

use butterfly_ingest::gate::DecidingView;
use butterfly_model::object_mcdc::{Check, Decision, EvalRef, ObjectMcdc, Outcome, Value};
use butterfly_model::Evidence;
use std::fmt::Write;

use crate::report::esc;

/// The label of BF-OMCDC-074: given only when the campaign's flight ELF was
/// this ingest's object, which ingest verifies before anything else is
/// read; a refused input never carries it.
pub const FLIGHT_LABEL: &str = "Source-level MC/DC measured on flight object code (emulator)";

fn value(v: &Value) -> &'static str {
    match v {
        Value::Observed(true) => "T",
        Value::Observed(false) => "F",
        Value::Fixed(true) => "T (fixed)",
        Value::Fixed(false) => "F (fixed)",
        Value::NotEvaluated => "—",
    }
}

fn eval_ref(r: &EvalRef) -> String {
    format!("{} · records {}–{}", r.run_id, r.records.0, r.records.1)
}

fn check(c: &Check) -> String {
    match (c.state.as_str(), &c.reason) {
        ("passed", _) => format!("<span class=ok>passed</span> ×{}", c.count),
        ("failed", r) => format!("<span class=bad>failed</span>: {}", esc(r.as_deref().unwrap_or(""))),
        (s, r) => format!("<span class=muted>{}</span>: {}", esc(s), esc(r.as_deref().unwrap_or(""))),
    }
}

fn outcome(o: Outcome) -> &'static str {
    match o {
        Outcome::Proven => "<span class=ok>proven</span>",
        Outcome::ConditionallyWitnessed => "<span class=warn>conditionally witnessed, not counted</span>",
        Outcome::Unproven => "<span class=bad>unproven</span>",
    }
}

/// The section's body; the caller has written its heading.
pub fn body(o: &mut String, ev: &Evidence, om: &ObjectMcdc, view: Option<&DecidingView>) {
    match &om.refused_input {
        None => {
            let _ = write!(
                o,
                "<p><b>{FLIGHT_LABEL}.</b> The flight ELF ({}) is the object this evidence was ingested from. Executed under QEMU, an emulator, not the target computer.</p>",
                esc(&om.campaign.elf_sha256)
            );
        }
        Some(why) => {
            let _ = write!(
                o,
                "<div class=\"banner bad\"><b>The object-trace input was refused</b>: {}. No decision is credited, and nothing here is a flight-object result.</div>",
                esc(why)
            );
        }
    }
    // The deciding line, from the stored fraction (§5).
    match view.filter(|v| v.source == "object-trace") {
        Some(v) => {
            let cls = match v.passed {
                Some(true) => "ok",
                Some(false) => "bad",
                None => "",
            };
            let _ = write!(o, "<p class=deciding><b>Deciding fraction:</b> <span class=\"{cls}\">{}</span></p>", esc(&v.text()));
        }
        None => {
            let d = &om.deciding;
            let frac = match &d.unknown {
                Some(why) => format!("not attested: {why}"),
                None => format!("{}/{} ({})", d.numerator, d.denominator, butterfly_ingest::gate::pct_text(d.numerator, d.denominator)),
            };
            let _ = write!(
                o,
                "<p><b>Informational:</b> {} conditions of {} declared decision(s) under {}; the saved policy selects {}, so this fraction does not decide.</p>",
                esc(&frac),
                om.decisions.len(),
                esc(&om.policy.form),
                esc(&om.policy.source)
            );
        }
    }

    // Policy and campaign.
    let p = &om.policy;
    let c = &om.campaign;
    let _ = write!(o, "<h3>Policy and campaign</h3><table>");
    let row = |o: &mut String, k: &str, v: String| {
        let _ = write!(o, "<tr><th style=\"width:28%\">{k}</th><td>{v}</td></tr>");
    };
    row(
        o,
        "policy",
        format!(
            "source {} · form {} · scope {} · justifications {} · test-image equivalence {} · threshold {}",
            esc(&p.source),
            esc(&p.form),
            esc(&p.scope),
            if p.justifications.is_empty() { "none".into() } else { esc(&p.justifications.join(", ")) },
            if p.test_image_equivalence { "allowed" } else { "not allowed" },
            p.threshold.map(|t| format!("{t}%")).unwrap_or_else(|| "none saved".into())
        ),
    );
    row(o, "campaign", format!("invocation <code>{}</code> · {} start(s)", esc(&c.invocation), om.boots.len()));
    row(o, "flight ELF", format!("<code>{}</code>", esc(&c.elf_sha256)));
    row(o, "declared set", format!("<code>{}</code> (decision file <code>{}</code>)", esc(&c.declared_set_sha256), esc(&c.decisions_sha256)));
    row(o, "optimisation level", format!("{} — {}", esc(&c.opt_level), esc(&c.opt_level_from)));
    row(o, "decoder", format!("{} (<code>{}</code>)", esc(&c.decoder_version), esc(&c.decoder_sha256)));
    row(
        o,
        "replay archive index",
        if c.archive_index_sha256.is_empty() { "not recorded: ingest again before replay".into() } else { format!("<code>{}</code>", esc(&c.archive_index_sha256)) },
    );
    match &om.configuration {
        Some(cf) => {
            row(
                o,
                "configuration",
                format!(
                    "QEMU <code>{}</code> · plugin <code>{}</code> · machine {} · cpu {} · plugin API {}",
                    esc(&cf.qemu_sha256),
                    esc(&cf.plugin_sha256),
                    esc(&cf.machine),
                    esc(&cf.cpu),
                    cf.plugin_api
                ),
            );
            row(
                o,
                "approval",
                match &cf.approval {
                    Some(a) => format!("<span class=ok>approved</span>: {}", esc(a)),
                    None => "<span class=bad>not approved</span>: the recorded configuration matches no approval entry, so no condition is credited".into(),
                },
            );
        }
        None => row(o, "configuration", "none recorded".into()),
    }
    let _ = write!(o, "</table>");

    // Summary categories per form (§9.4).
    let forms = ["unique-cause", "masking"];
    let per: Vec<_> = forms.iter().map(|f| om.categories(f)).collect();
    let _ = write!(o, "<h3>Summary categories (BF-OMCDC-071)</h3><table><tr><th>category</th>");
    for f in forms {
        let _ = write!(o, "<th>{f}{}</th>", if f == p.form { " (deciding form)" } else { "" });
    }
    let _ = write!(o, "<th>note</th></tr>");
    for (i, cat) in per[0].iter().enumerate() {
        let _ = write!(o, "<tr><td>{}</td>", esc(cat.name));
        for col in &per {
            let _ = match col[i].count {
                Some(n) => write!(o, "<td>{n}</td>"),
                None => write!(o, "<td class=muted>not available</td>"),
            };
        }
        let _ = write!(o, "<td class=muted>{}</td></tr>", esc(&cat.note));
    }
    let _ = write!(o, "</table>");

    // Starts.
    let _ =
        write!(o, "<h3>Starts</h3><table><tr><th>start</th><th>ordinal</th><th>test</th><th>status</th><th>traces to a requirement</th><th>reconstructed</th><th>note</th></tr>");
    for b in &om.boots {
        let _ = write!(
            o,
            "<tr><td><code>{}</code></td><td>{}</td><td><code>{}</code></td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            esc(&b.run_id),
            b.ordinal,
            esc(b.test.as_deref().unwrap_or("— (the listing start)")),
            esc(b.status.as_deref().unwrap_or("—")),
            if b.traced { "yes" } else { "no" },
            if b.reconstructed { "yes" } else { "no" },
            esc(&b.note)
        );
    }
    let _ = write!(o, "</table>");

    if !om.exclusions.is_empty() {
        let _ = write!(o, "<h3>Exclusions</h3><p class=muted>Code the copy inventory set aside. A decision whose inventory relied on one is at most conditionally witnessed, and never counted.</p><table><tr><th>identity</th><th>range</th><th>reason</th><th>evidence</th><th>author</th><th>reviewer</th><th>date</th></tr>");
        for x in &om.exclusions {
            let _ = write!(
                o,
                "<tr><td><code>{}</code></td><td><code>{:#x}–{:#x}</code> ({} B)</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                esc(&x.identity),
                x.addr,
                x.addr.saturating_add(x.len),
                x.len,
                esc(&x.reason),
                esc(&x.evidence),
                esc(&x.author),
                esc(&x.reviewer),
                esc(&x.date)
            );
        }
        let _ = write!(o, "</table>");
    }

    let _ = write!(o, "<h3>Declared decisions ({})</h3>", om.decisions.len());
    for d in &om.decisions {
        decision(o, ev, om, d);
    }

    if !om.ignored_files.is_empty() {
        let _ = write!(o, "<p class=warn>Files in the evidence folder the manifest does not list, neither read nor archived: {}</p>", esc(&om.ignored_files.join(", ")));
    }
    if !om.caveats.is_empty() {
        let _ = write!(o, "<ul>");
        for c in &om.caveats {
            let _ = write!(o, "<li>{}</li>", esc(c));
        }
        let _ = write!(o, "</ul>");
    }
}

fn decision(o: &mut String, ev: &Evidence, om: &ObjectMcdc, d: &Decision) {
    let line = d.conditions.first().map(|c| format!(":{}", c.line)).unwrap_or_default();
    let _ = write!(o, "<h3 id=\"omcdc-{}\">{} — <code>{}{}</code> <code>{}</code></h3>", esc(&d.id), esc(&d.id), esc(&d.file), line, esc(&d.text));
    let anchor = match (d.function_id.and_then(|i| ev.functions.get(i)), &d.anchor) {
        (Some(f), _) => format!("in function <code>{}</code>", esc(&f.name)),
        (None, Some(why)) => format!("not anchored to a function: {}", esc(why)),
        (None, None) => "not anchored to a function".into(),
    };
    let state = match (&d.refused, &om.refused_input) {
        (Some(r), _) => format!("<span class=bad>refused at mapping ({})</span>: {}", esc(&r.code), esc(&r.detail)),
        (None, Some(_)) => "<span class=bad>unproven: the object-trace input was refused</span>".into(),
        (None, None) if d.copies.is_empty() => "<span class=bad>no compiled copy</span>".into(),
        (None, None) => format!("{} compiled cop{}", d.copies.len(), if d.copies.len() == 1 { "y" } else { "ies" }),
    };
    let _ = write!(o, "<p>{state} · {anchor}</p>");
    if !d.relied_on.is_empty() {
        let _ = write!(
            o,
            "<p class=warn>Its copy inventory relied on exclusion(s) <code>{}</code>: each witnessed condition is conditionally witnessed and is not counted.</p>",
            esc(&d.relied_on.join(", "))
        );
    }

    // Conditions, per form: the result and each copy's pair.
    let _ = write!(o, "<table><tr><th>condition</th><th>where</th><th>unique-cause</th><th>masking</th></tr>");
    for c in &d.conditions {
        let _ = write!(o, "<tr><td>C{}</td><td><code>{}:{}–{}</code></td>", c.index + 1, c.line, c.cols.0, c.cols.1);
        for form in ["unique-cause", "masking"] {
            let res = d.results.iter().find(|r| r.form == form && r.condition == c.index).map(|r| r.result).unwrap_or(Outcome::Unproven);
            let _ = write!(o, "<td>{}{}", outcome(res), if form == om.policy.form { " <span class=muted>(deciding form)</span>" } else { "" });
            for cp in &d.copies {
                let pair = cp.witnesses.iter().find(|w| w.form == form && w.condition == c.index).and_then(|w| w.pair.as_ref());
                let _ = match pair {
                    Some((a, b)) => write!(o, "<br><span class=muted>{}:</span> {} &amp; {}", esc(&cp.id), esc(&eval_ref(a)), esc(&eval_ref(b))),
                    None => write!(o, "<br><span class=muted>{}:</span> no pair", esc(&cp.id)),
                };
            }
            let _ = write!(o, "</td>");
        }
        let _ = write!(o, "</tr>");
    }
    let _ = write!(o, "</table>");

    // Copies: points and each start's record, with the five checks.
    for cp in &d.copies {
        let points =
            cp.points.iter().map(|p| format!("{:#x} {}{}", p.addr, p.role, p.condition.map(|c| format!(" C{}", c + 1)).unwrap_or_default())).collect::<Vec<_>>().join(" · ");
        let _ = write!(o, "<p><b>Copy</b> <code>{}</code> (symbol <code>{}</code>) · points: <code>{}</code></p>", esc(&cp.id), esc(&cp.symbol), esc(&points));
        let _ = write!(
            o,
            "<table><tr><th>start</th><th>ran</th><th>complete</th><th>incomplete</th><th>1 outcome</th><th>2 operands</th><th>3 path</th><th>4 template</th><th>5 entry</th></tr>"
        );
        for b in &cp.boots {
            let ran = match (&b.contradicted, b.executed) {
                (Some(why), _) => format!("<span class=bad>contradicted</span>: {}", esc(why)),
                (None, true) => "yes".into(),
                (None, false) => "<span class=muted>never executed in this start</span>".into(),
            };
            let k = &b.checks;
            let _ = write!(
                o,
                "<tr><td><code>{}</code></td><td>{ran}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                esc(&b.run_id),
                b.complete,
                if b.incomplete > 0 { format!("<span class=warn>{} incomplete</span>", b.incomplete) } else { "0".into() },
                check(&k.outcome),
                check(&k.operands),
                check(&k.path),
                check(&k.template),
                check(&k.entry)
            );
        }
        let _ = write!(o, "</table>");
    }

    // Evaluations.
    if !d.evaluations.is_empty() {
        let _ = write!(o, "<table><tr><th>evaluation</th><th>copy</th>");
        for c in &d.conditions {
            let _ = write!(o, "<th>C{}</th>", c.index + 1);
        }
        let _ = write!(o, "<th>outcome</th><th>test</th><th>ordinal</th><th>eligible</th></tr>");
        for e in &d.evaluations {
            let _ = write!(o, "<tr><td><code>{}</code></td><td><code>{}</code></td>", esc(&eval_ref(&e.id)), esc(&e.id.copy));
            for v in &e.values {
                let _ = write!(o, "<td>{}</td>", value(v));
            }
            let _ = write!(
                o,
                "<td>{}</td><td><code>{}</code></td><td>{}</td><td>{}</td></tr>",
                if e.outcome { "T" } else { "F" },
                esc(&e.test),
                e.ordinal,
                if e.eligible { "<span class=ok>yes</span>".to_string() } else { format!("<span class=bad>no</span>: {}", esc(e.reason.as_deref().unwrap_or(""))) }
            );
        }
        let _ = write!(o, "</table>");
    }
}

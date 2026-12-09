// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Small trace projects written to a scratch directory, and the records
//! they are made of.
#![allow(dead_code)]

use butterfly_trace::check::{self, Report};
use butterfly_trace::config::{self, Config};
use butterfly_trace::finding::Severity;
use butterfly_trace::model::{Obligation, Outcome, Profile};
use butterfly_trace::obligations::{Evidence, NoEvidence, Row};
use std::path::{Path, PathBuf};

pub fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A project directory holding `files`, with `toml` as its butterfly.toml.
pub fn project(toml: &str, files: &[(&str, &str)]) -> PathBuf {
    let d = butterfly_testsupport::scratch_dir("trace");
    std::fs::write(d.join("butterfly.toml"), toml).unwrap();
    for (name, body) in files {
        let p = d.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }
    d
}

/// `[trace]` at `level`, reading every `*.yaml` in the directory.
pub fn toml(level: &str) -> String {
    format!("[trace]\nlevel = \"{level}\"\n\n[trace.files]\nrecords = [\"*.yaml\"]\n")
}

pub fn load(dir: &Path) -> Config {
    config::load(&dir.join("butterfly.toml")).expect("config loads").expect("trace is opted in")
}

pub fn run(dir: &Path, profile: Profile) -> Report {
    check::run(&load(dir), profile, &NoEvidence)
}

pub fn run_with(dir: &Path, profile: Profile, ev: &dyn Evidence) -> Report {
    check::run(&load(dir), profile, ev)
}

/// Stands in for bound evidence and results in which everything passed.
/// T1 has no evidence; this is what lets the §6.3.1 worked results, which
/// assume "bound evidence and results", be decided by the same engine.
pub struct AllPassed;

impl Evidence for AllPassed {
    fn outcome(&self, _: Obligation, _: &str) -> Option<(Outcome, String)> {
        Some((Outcome::Satisfied, "bound and passed (test stand-in)".into()))
    }
    fn functions(&self) -> Option<Vec<String>> {
        Some(vec!["limits.c::clamp_alt".into()])
    }
}

/// `(code, id)` of every finding, sorted.
pub fn codes(r: &Report) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = r.findings.iter().map(|f| (f.code.to_string(), f.id.clone().unwrap_or_default())).collect();
    v.sort();
    v
}

pub fn errors(r: &Report) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = r.findings.iter().filter(|f| f.severity == Severity::Error).map(|f| (f.code.to_string(), f.id.clone().unwrap_or_default())).collect();
    v.sort();
    v
}

pub fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    v.sort();
    v
}

/// The row for `obligation` on `item`; panics with the report when absent.
pub fn row<'a>(r: &'a Report, obligation: &str, item: &str) -> &'a Row {
    r.obligations.iter().find(|o| o.obligation.id() == obligation && o.item == item).unwrap_or_else(|| panic!("no {obligation} row for {item}:\n{}", check::render(r)))
}

// ---- records ----

pub fn sys(id: &str) -> String {
    format!("  - id: {id}\n    type: system\n    status: approved\n    text: The system shall do {id}.\n")
}

pub fn hlr(id: &str, parent: &str, status: &str) -> String {
    format!("  - id: {id}\n    type: high-level\n    status: {status}\n    parents: [{parent}]\n    verification_method: [test]\n    text: The software shall do {id}.\n")
}

pub fn llr(id: &str, parent: &str, status: &str) -> String {
    format!("  - id: {id}\n    type: low-level\n    status: {status}\n    parents: [{parent}]\n    verification_method: [test]\n    text: The function shall do {id}.\n")
}

pub fn tc(id: &str, verifies: &str, category: &str, status: &str) -> String {
    let rob = if category == "robustness" { "    robustness: invalid-input\n" } else { "" };
    format!(
        "  - id: {id}\n    status: {status}\n    verifies: [{verifies}]\n    category: {category}\n{rob}    purpose: p\n    inputs: i\n    conditions: none\n    expected: e\n    pass_criteria: c\n"
    )
}

/// A procedure implementing `cases`, one execution per case.
pub fn tp(id: &str, cases: &[&str]) -> String {
    let mut s = format!(
        "  - id: {id}\n    status: approved\n    implements: [{}]\n    environment: host\n    steps: run it\n    evaluation: verdict per test\n    executes:\n",
        cases.join(", ")
    );
    for c in cases {
        s.push_str(&format!("      - test: {{ adapter: generic, id: t::{} }}\n        cases: [{c}]\n", c.to_lowercase()));
    }
    s
}

/// A waiver of `adapter:test` as it failed in `run`, for `cases` (§8.3).
pub fn waiver(id: &str, run: &str, adapter: &str, test: &str, cases: &[&str]) -> String {
    format!(
        "- id: {id}\n  execution: {{ run: {run}, adapter: {adapter}, test: {test} }}\n  cases: [{}]\n  problem_report: PR-7\n  approved_by: the QA lead\n  date: 2026-12-01\n",
        cases.join(", ")
    )
}

pub fn reqs(items: &[String]) -> String {
    format!("requirements:\n{}", items.concat())
}

pub fn cases(items: &[String]) -> String {
    format!("test_cases:\n{}", items.concat())
}

pub fn procs(items: &[String]) -> String {
    format!("test_procedures:\n{}", items.concat())
}

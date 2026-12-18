// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Contract 1: records and links (§5).
//!
//! Every file `[trace.files]` matches is read, each record's kind is
//! resolved from its container, `type` and `derived` flag, its fields are
//! checked against its kind, and its links are checked against the records
//! they name. Nothing is skipped in silence: each thing that cannot be read
//! as a record is a finding.
//!
//! A test case and a procedure each carry a **version** (§8.1): the SHA-256
//! of what the record says, written one way whatever its layout. A run
//! records the versions it ran, and a result counts only for the version
//! that stands today.
//!
//! Two things that are not records in a file are read here too:
//! - the **implicit procedure** of `[trace.procedures.implicit]` (§8.5),
//!   which becomes an active procedure whose version is its script's digest;
//! - the **waiver register** (§8.3), the files of `[trace.files] waivers`.
//!
//! Codes this module adds to the draft-3 catalogue, for cases the catalogue
//! does not name:
//! - `TR-I-12` a file, document, container or entry that is not shaped as a
//!   record set (not YAML, not a mapping, a container that is not a list);
//! - `TR-I-13` a field whose value is not one the field allows
//!   (`category: smoke`, `verification_method: [inspection]`).

use crate::config::{Config, FileGroup};
use crate::finding::{Finding, Severity};
use crate::model::{Class, Kind, Profile};
use crate::yaml::{self, Node, Value};
use butterfly_model::limits::{self, Limits};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The family a container holds (§5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    Requirement,
    TestCase,
    TestProcedure,
}

/// An ID named by a link field, and where.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ref {
    pub id: String,
    pub line: usize,
}

/// One entry of a procedure's `executes` (§8.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Execute {
    pub adapter: Option<String>,
    pub test: Option<String>,
    pub cases: Vec<Ref>,
    pub line: usize,
}

/// The document and version that verify a requirement by a method other
/// than test (`verified_by`, §5.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DocRef {
    pub doc: String,
    pub version: String,
}

impl std::fmt::Display for DocRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} rev {}", self.doc, self.version)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Normal,
    Robustness,
}

/// One record, its kind resolved.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub id: String,
    /// `None` when the kind could not be resolved (`TR-I-11`, or no `type`).
    pub kind: Option<Kind>,
    pub derived: bool,
    pub status: Option<String>,
    pub class: Class,
    pub file: String,
    pub line: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rationale: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub verification_method: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verified_by: Option<DocRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<Category>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parents: Vec<Ref>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub verifies: Vec<Ref>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub implements: Vec<Ref>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub executes: Vec<Execute>,
    /// `traceability.code`: claims T1 keeps and does not resolve (§7).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub code_claims: Vec<String>,
    /// `traceability.tests`: likewise.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub test_claims: Vec<String>,
    /// A test case's or a procedure's version (§8.1): the SHA-256 of what
    /// the record says. For an implicit procedure, of its script's digest
    /// and what it declares.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The script an implicit procedure is (§8.5). Absent on a record read
    /// from a file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub implicit: Option<ImplicitScript>,
}

/// The script an implicit procedure is (§8.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImplicitScript {
    /// Relative to the configuration.
    pub script: String,
    /// Its SHA-256, when it could be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// Local corroboration only. Neither location nor link topology is a
    /// new field in the procedure digest or in saved trace data.
    #[serde(skip)]
    pub(crate) location: crate::script::Location,
}

/// An approved waiver of a failed execution (§8.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Waiver {
    pub id: String,
    /// The execution it waives: the run, the adapter and the test.
    pub run: String,
    pub adapter: String,
    pub test: String,
    /// The cases it waives that execution for.
    pub cases: Vec<Ref>,
    pub problem_report: String,
    pub approved_by: String,
    pub date: String,
    pub file: String,
    pub line: usize,
}

/// What one glob of `[trace.files]` matched.
#[derive(Debug, Clone, Serialize)]
pub struct Matched {
    pub group: String,
    pub glob: String,
    pub required: bool,
    pub files: Vec<String>,
}

/// Every record read, with the findings reading and validating them gave.
#[derive(Debug, Clone, Default)]
pub struct Set {
    pub records: Vec<Record>,
    pub matched: Vec<Matched>,
    pub findings: Vec<Finding>,
    /// The waiver register (§8.3).
    pub waivers: Vec<Waiver>,
    // Retain readable entries for link diagnostics, but grant no
    // authority to any occurrence of a duplicated identifier.
    pub(crate) duplicate_waivers: BTreeSet<String>,
    index: HashMap<String, usize>,
}

impl Set {
    pub fn get(&self, id: &str) -> Option<&Record> {
        self.index.get(id).map(|&i| &self.records[i])
    }
}

/// The waiver register (§8.3): its globs are expanded and checked like the
/// others (`TR-I-09`), and its files hold waivers, not records.
pub const WAIVERS: &str = "waivers";

/// Read and validate every record the configuration names.
pub fn load(cfg: &Config, profile: Profile) -> Set {
    load_observed(cfg, profile, &mut |_| {})
}

/// [`load`], with the globs' walks observed (see [`crate::glob::Moment`]).
#[doc(hidden)]
pub fn load_observed(cfg: &Config, profile: Profile, observe: &mut dyn FnMut(crate::glob::Moment<'_>)) -> Set {
    let mut set = Set::default();
    let limits = Limits::from_env();
    // One file reached two ways (`reqs/*.yaml` and `reqs/r.yaml`, or another
    // letter case on a case-insensitive disk) is read once: identified by the
    // object read, and taken as named whole if any glob names it so.
    let mut files: BTreeMap<(u64, u64), crate::glob::Found> = BTreeMap::new();
    let mut waiver_origins = BTreeMap::new();
    let mut waiver_files: BTreeSet<(u64, u64)> = BTreeSet::new();
    for FileGroup { name, globs, required } in &cfg.files {
        for g in globs {
            let found = match crate::glob::expand_observed(&cfg.root, g, &limits, observe) {
                Ok(f) => f,
                // A walk that could not finish has not shown what the glob
                // matches: an error, required glob or not, and nothing it
                // did find is read as if it were the whole of it.
                Err(e) => {
                    set.findings.push(Finding::error("TR-I-09", format!("[trace.files] {name}: {e}")));
                    set.matched.push(Matched { group: name.clone(), glob: g.clone(), required: *required, files: Vec::new() });
                    continue;
                }
            };
            if found.is_empty() && *required {
                set.findings.push(Finding::error(
                    "TR-I-09",
                    format!("[trace.files] {name}: glob {g:?} matched no file, so the records it was meant to bring in are absent rather than complete"),
                ));
            }
            set.matched.push(Matched { group: name.clone(), glob: g.clone(), required: *required, files: found.iter().map(|f| f.path.clone()).collect() });
            if name == WAIVERS {
                for f in found {
                    if waiver_files.insert(f.id) {
                        read_waivers(&f.path, f.text, &mut set, &mut waiver_origins);
                    }
                }
                continue;
            }
            for f in found {
                match files.get(&f.id) {
                    Some(seen) if !(seen.discovered && !f.discovered) => {}
                    _ => {
                        files.insert(f.id, f);
                    }
                }
            }
        }
    }
    let mut files: Vec<crate::glob::Found> = files.into_values().collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    for f in files {
        read_file(cfg, &f.path, f.text, &mut set);
    }
    implicit_procedure(cfg, &limits, &mut set);
    validate_links(profile, &mut set);
    set
}

fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// The YAML parser has removed layout and decoded escapes and block
/// chomping. Preserve every character left in data, including nested
/// strings. Order mapping keys, and keep list order as written.
fn canonical(n: Option<&Node>, out: &mut String) {
    let quoted = |s: &str| serde_json::to_string(s).unwrap_or_default();
    match n.map(|n| &n.value) {
        None | Some(Value::Null) => out.push_str("null"),
        Some(Value::Text(t)) => out.push_str(&quoted(t)),
        Some(Value::List(items)) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                canonical(Some(item), out);
            }
            out.push(']');
        }
        Some(Value::Map(m)) => {
            let mut keys: Vec<&(String, Node)> = m.iter().collect();
            keys.sort_by(|a, b| a.0.cmp(&b.0));
            out.push('{');
            for (i, (k, v)) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&quoted(k));
                out.push(':');
                canonical(Some(v), out);
            }
            out.push('}');
        }
    }
}

/// The version of a test case or a procedure (§8.1): the SHA-256 of its ID,
/// the fields §5.2 defines for its kind, and its links. Its status, any
/// other field, comments and layout are not part of it: approving a case
/// does not change what it tests.
fn version(kind: Kind, id: &str, item: &Node, links: &[Ref], executes: &[Execute]) -> Option<String> {
    let (fields, link): (&[&str], &str) = match kind {
        Kind::TestCase => (&["purpose", "inputs", "conditions", "expected", "pass_criteria", "category", "robustness"], "verifies"),
        Kind::TestProcedure => (&["steps", "environment", "evaluation"], "implements"),
        _ => return None,
    };
    let mut s = format!("{}\n{}\n", kind.name(), quoted(id));
    for f in fields {
        s.push_str(f);
        s.push('=');
        canonical(item.get(f), &mut s);
        s.push('\n');
    }
    s.push_str(&linked(link, links, (kind == Kind::TestProcedure).then_some(executes)));
    Some(sha(s.as_bytes()))
}

fn quoted(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

/// A record's links, written one way: the IDs of a link in order, each
/// once, and a procedure's executions in order, each with its adapter, its
/// test and its cases.
fn linked(link: &str, links: &[Ref], executes: Option<&[Execute]>) -> String {
    let listed = |ids: &mut Vec<&str>| {
        ids.sort_unstable();
        ids.dedup();
        format!("[{}]", ids.iter().map(|i| quoted(i)).collect::<Vec<_>>().join(","))
    };
    let mut s = format!("{link}={}\n", listed(&mut links.iter().map(|r| r.id.as_str()).collect()));
    if let Some(executes) = executes {
        let mut entries: Vec<String> = executes
            .iter()
            .map(|e| {
                format!(
                    "[{},{},{}]",
                    quoted(e.adapter.as_deref().unwrap_or("")),
                    quoted(e.test.as_deref().unwrap_or("")),
                    listed(&mut e.cases.iter().map(|c| c.id.as_str()).collect())
                )
            })
            .collect();
        entries.sort_unstable();
        s.push_str(&format!("executes=[{}]\n", entries.join(",")));
    }
    s
}

/// The implicit procedure (§8.5), as the active procedure it declares
/// itself to be.
///
/// Its version is the SHA-256 of its script's digest and of what it
/// declares: the cases it implements and the tests it executes. A record's
/// version covers its links, and this procedure's links are its
/// declaration: a result of `suite::t1` when the procedure said that test
/// exercises one case is not a result of the procedure that now says it
/// exercises two.
fn implicit_procedure(cfg: &Config, limits: &Limits, set: &mut Set) {
    let Some(imp) = &cfg.implicit else { return };
    let file = cfg.path.file_name().map_or_else(|| "butterfly.toml".to_string(), |n| n.to_string_lossy().into_owned());
    let id = imp.id.as_str();
    let what = "[trace.procedures.implicit]";
    let mut f = |code: &'static str, msg: String| set.findings.push(Finding::error(code, msg).on(id).in_file(&file));
    if !id.starts_with(cfg.ids.prefix(Kind::TestProcedure)) {
        f("TR-I-02", format!("{what} {id}: the ID of a test procedure starts with {:?} ([trace.ids])", cfg.ids.prefix(Kind::TestProcedure)));
    }
    if imp.implements.is_empty() {
        f("TR-I-03", format!("{what} {id}: `implements` is required: the test cases this procedure was developed from"));
    }
    if imp.implements.iter().any(|id| id.trim().is_empty()) {
        f("TR-I-03", format!("{what} {id}: blank case ID in implements"));
    }
    if imp.executes.is_empty() {
        f("TR-I-03", format!("{what} {id}: `executes` is required: the tests it runs, each with the cases it exercises"));
    }
    for e in &imp.executes {
        if e.test.trim().is_empty() {
            f("TR-I-03", format!("{what} {id}: each `executes` entry names its test as `test = {{ adapter, id }}`"));
        }
        if e.cases.iter().any(|id| id.trim().is_empty()) {
            f("TR-I-03", format!("{what} {id}: blank case ID in executes[].cases for {}", e.test));
        }
        if e.cases.is_empty() {
            f("TR-I-03", format!("{what} {id}: each `executes` entry lists the cases it exercises in `cases`"));
        }
        if !crate::results::ADAPTERS.contains(&e.adapter.as_str()) {
            f("TR-I-13", format!("{what} {id}: adapter {:?} is not one of {}", e.adapter, crate::results::ADAPTERS.join(", ")));
        }
    }
    let at = cfg.root.join(&imp.script);
    let script = match limits::read_bounded(&at, limits::Kind::Auxiliary, limits) {
        Ok(bytes) => Some(sha(&bytes)),
        Err(e) => {
            f("TR-I-12", format!("{what} {id}: its script {} cannot be read, so the procedure has no version: {e}", imp.script));
            None
        }
    };
    let location = crate::script::Location::inspect(&cfg.root, &imp.script);
    if let Some(&first) = set.index.get(id) {
        let r = &set.records[first];
        let (at, line) = (r.file.clone(), r.line);
        f("TR-I-01", format!("{id} is defined twice: first at {at}:{line}; {what} is not read"));
        return;
    }
    let refs = |ids: &[String]| ids.iter().map(|i| Ref { id: i.clone(), line: 1 }).collect::<Vec<_>>();
    let implements = refs(&imp.implements);
    let executes: Vec<Execute> = imp
        .executes
        .iter()
        .map(|e| Execute { adapter: Some(e.adapter.clone()), test: (!e.test.trim().is_empty()).then(|| e.test.clone()), cases: refs(&e.cases), line: 1 })
        .collect();
    let version =
        script.as_ref().map(|digest| sha(format!("implicit test procedure\n{}\nscript={digest}\n{}", quoted(id), linked("implements", &implements, Some(&executes))).as_bytes()));
    set.index.insert(id.to_string(), set.records.len());
    set.records.push(Record {
        id: id.to_string(),
        kind: Some(Kind::TestProcedure),
        derived: false,
        status: Some("implicit".to_string()),
        class: Class::Active,
        file,
        line: 1,
        text: None,
        rationale: None,
        verification_method: Vec::new(),
        verified_by: None,
        category: None,
        parents: Vec::new(),
        verifies: Vec::new(),
        implements,
        executes,
        code_claims: Vec::new(),
        test_claims: Vec::new(),
        version,
        implicit: Some(ImplicitScript { script: imp.script.clone(), sha256: script, location }),
    });
}

/// A waiver register (§8.3): a list of waivers, or a mapping whose
/// `waivers` key holds one. A waiver that lacks a field is not read, and
/// neither is a key a register does not have: both say so.
fn read_waivers(rel: &str, text: Result<String, String>, set: &mut Set, origins: &mut BTreeMap<String, (String, usize)>) {
    let docs = match text.and_then(|t| yaml::parse(&t, rel)) {
        Ok(d) => d,
        Err(e) => return set.findings.push(Finding::error("TR-I-12", e).in_file(rel)),
    };
    for doc in docs {
        let items = match &doc.value {
            Value::List(items) => items.as_slice(),
            Value::Map(keys) => {
                // a misspelt `waivers` would otherwise drop its waivers in silence
                for (key, value) in keys.iter().filter(|(key, _)| key != WAIVERS) {
                    set.findings.push(Finding::error("TR-I-10", format!("unknown key `{key}` in a waiver register, which holds `{WAIVERS}`")).at(rel, value.line));
                }
                match doc.get(WAIVERS).map(|w| &w.value) {
                    Some(Value::List(items)) => items.as_slice(),
                    _ => {
                        set.findings.push(
                            Finding::error("TR-I-12", format!("{rel}: a waiver register is a list of waivers, or a mapping whose `waivers` key holds one")).at(rel, doc.line),
                        );
                        continue;
                    }
                }
            }
            _ => {
                set.findings.push(Finding::error("TR-I-12", format!("{rel}: a waiver register is a list of waivers, not {}", doc.kind())).at(rel, doc.line));
                continue;
            }
        };
        for (n, item) in items.iter().enumerate() {
            let Some(id) = item.get("id").and_then(Node::untrimmed).map(str::to_string) else {
                set.findings.push(Finding::error("TR-I-03", format!("waiver {} has no `id`", n + 1)).at(rel, item.line));
                continue;
            };
            // A malformed second record must still invalidate the first.
            if let Some((file, line)) = origins.get(&id) {
                set.duplicate_waivers.insert(id.clone());
                set.findings.push(Finding::error("TR-I-01", format!("waiver {id} is defined twice: first at {file}:{line}; no occurrence applies")).on(&id).at(rel, item.line));
            } else {
                origins.insert(id.clone(), (rel.to_owned(), item.line));
            }
            let execution = item.get("execution");
            let identity = |name: &str| execution.and_then(|e| e.get(name)).and_then(Node::untrimmed).map(str::to_string);
            let field = |name: &str| item.get(name).and_then(Node::text).map(str::to_string);
            let mut missing: Vec<&str> = Vec::new();
            let mut take = |value: Option<String>, name: &'static str| {
                if value.is_none() {
                    missing.push(name);
                }
                value.unwrap_or_default()
            };
            let run = take(identity("run"), "execution.run");
            let adapter = take(identity("adapter"), "execution.adapter");
            let test = take(identity("test"), "execution.test");
            let problem_report = take(field("problem_report"), "problem_report");
            let approved_by = take(field("approved_by"), "approved_by");
            let date = take(field("date"), "date");
            // each case once, as first written
            let mut cases = refs(item.get("cases")).unwrap_or_default();
            let mut seen = BTreeSet::new();
            cases.retain(|c| seen.insert(c.id.clone()));
            if cases.is_empty() {
                missing.push("cases");
            }
            if !missing.is_empty() {
                set.findings.push(Finding::error("TR-I-03", format!("waiver {id} is not read: it lacks {}", missing.join(", "))).on(&id).at(rel, item.line));
                continue;
            }
            set.waivers.push(Waiver { id, run, adapter, test, cases, problem_report, approved_by, date, file: rel.to_string(), line: item.line });
        }
    }
}

fn read_file(cfg: &Config, rel: &str, text: Result<String, String>, set: &mut Set) {
    let text = match text {
        Ok(t) => t,
        Err(e) => return set.findings.push(Finding::error("TR-I-12", e).in_file(rel)),
    };
    let docs = match yaml::parse(&text, rel) {
        Ok(d) => d,
        Err(e) => return set.findings.push(Finding::error("TR-I-12", e).in_file(rel)),
    };
    if docs.is_empty() {
        return set.findings.push(Finding::error("TR-I-12", format!("{rel} holds no records: it is empty")).in_file(rel));
    }
    for doc in docs {
        let Value::Map(entries) = &doc.value else {
            set.findings.push(Finding::error("TR-I-12", format!("{rel}:{}: a document must be a mapping of containers, not {}", doc.line, doc.kind())).at(rel, doc.line));
            continue;
        };
        for (key, value) in entries {
            let family = if *key == cfg.containers.requirements {
                Family::Requirement
            } else if *key == cfg.containers.test_cases {
                Family::TestCase
            } else if *key == cfg.containers.test_procedures {
                Family::TestProcedure
            } else {
                set.findings.push(
                    Finding::error(
                        "TR-I-10",
                        format!(
                            "unknown container key `{key}`; the containers are `{}`, `{}` and `{}` ([trace.containers])",
                            cfg.containers.requirements, cfg.containers.test_cases, cfg.containers.test_procedures
                        ),
                    )
                    .at(rel, value.line),
                );
                continue;
            };
            let items = match &value.value {
                Value::List(items) => items.as_slice(),
                Value::Null => &[],
                _ => {
                    set.findings.push(Finding::error("TR-I-12", format!("container `{key}` must be a list of records, not {}", value.kind())).at(rel, value.line));
                    continue;
                }
            };
            for (n, item) in items.iter().enumerate() {
                if let Some(r) = read_record(cfg, family, rel, n + 1, item, &mut set.findings) {
                    if let Some(&first) = set.index.get(&r.id) {
                        let f = &set.records[first];
                        set.findings
                            .push(Finding::error("TR-I-01", format!("{} is defined twice: first at {}:{}; this one is not read", r.id, f.file, f.line)).on(&r.id).at(rel, r.line));
                        continue;
                    }
                    set.index.insert(r.id.clone(), set.records.len());
                    set.records.push(r);
                }
            }
        }
    }
}

/// A scalar or a list of scalars, as one list. `None` when the field is
/// something else; empty when it is absent or null.
fn refs(node: Option<&Node>) -> Result<Vec<Ref>, usize> {
    let Some(n) = node else { return Ok(Vec::new()) };
    match &n.value {
        Value::Null => Ok(Vec::new()),
        Value::Text(s) if s.trim().is_empty() => Ok(Vec::new()),
        Value::Text(s) => Ok(vec![Ref { id: s.clone(), line: n.line }]),
        Value::List(items) => items.iter().map(|i| i.untrimmed().map(|t| Ref { id: t.to_string(), line: i.line }).ok_or(i.line)).collect(),
        Value::Map(_) => Err(n.line),
    }
}

fn read_record(cfg: &Config, family: Family, rel: &str, n: usize, item: &Node, out: &mut Vec<Finding>) -> Option<Record> {
    if !matches!(item.value, Value::Map(_)) {
        out.push(Finding::error("TR-I-12", format!("entry {n} is {}, not a record", item.kind())).at(rel, item.line));
        return None;
    }
    let Some(id) = item.get("id").and_then(Node::untrimmed).map(str::to_string) else {
        out.push(Finding::error("TR-I-03", format!("entry {n} has no `id`, so nothing can link to it or report against it")).at(rel, item.line));
        return None;
    };
    let line = item.get("id").map(|i| i.line).unwrap_or(item.line);
    // TR-I-07 is the one advisory record finding; every other is an error.
    let mut f = |code: &'static str, msg: String, l: usize| {
        let finding = if code == "TR-I-07" { Finding::warning(code, msg) } else { Finding::error(code, msg) };
        out.push(finding.on(&id).at(rel, l))
    };

    // ---- kind (§5.1) ----
    let type_node = item.get("type");
    let ty = type_node.and_then(Node::text);
    let derived_flag = match item.get("derived").map(|d| &d.value) {
        None | Some(Value::Null) => None,
        Some(Value::Text(t)) if t == "true" => Some(true),
        Some(Value::Text(t)) if t == "false" => Some(false),
        Some(_) => {
            f("TR-I-13", format!("{id}: `derived` must be true or false"), item.get("derived").map_or(line, |d| d.line));
            None
        }
    };
    let tl = type_node.map_or(line, |t| t.line);
    let (kind, derived) = match family {
        Family::Requirement => match ty {
            None => {
                f("TR-I-03", format!("{id}: `type` is required for a requirement (system, high-level, low-level or derived)"), line);
                (None, false)
            }
            Some("system") => {
                if derived_flag == Some(true) {
                    f("TR-I-11", format!("{id}: a system requirement cannot be derived; `derived` applies to high-level and low-level requirements"), tl);
                }
                (Some(Kind::System), false)
            }
            Some("high-level") => (Some(Kind::HighLevel), derived_flag == Some(true)),
            Some("low-level") => (Some(Kind::LowLevel), derived_flag == Some(true)),
            Some("derived") => {
                if derived_flag == Some(false) {
                    f("TR-I-11", format!("{id}: `type: derived` contradicts `derived: false`"), tl);
                }
                let k = if id.starts_with(&cfg.ids.high_level) { Kind::HighLevel } else { Kind::LowLevel };
                (Some(k), true)
            }
            Some(t @ ("test-case" | "test-procedure")) => {
                f("TR-I-11", format!("{id}: `type: {t}` contradicts its container `{}`", cfg.containers.requirements), tl);
                (None, false)
            }
            Some(t) => {
                f("TR-I-11", format!("{id}: unknown `type: {t}`; a requirement is system, high-level, low-level or derived"), tl);
                (None, false)
            }
        },
        Family::TestCase | Family::TestProcedure => {
            let (want, k, container) = if family == Family::TestCase {
                ("test-case", Kind::TestCase, &cfg.containers.test_cases)
            } else {
                ("test-procedure", Kind::TestProcedure, &cfg.containers.test_procedures)
            };
            if derived_flag.is_some() {
                f("TR-I-11", format!("{id}: `derived` applies to high-level and low-level requirements, not a {want}"), line);
            }
            match ty {
                // Given, but not a value: not the same as left out (review
                // of 23c9bba).
                None if type_node.is_some_and(|t| !matches!(t.value, Value::Null)) => {
                    f("TR-I-13", format!("{id}: `type`, where given, is {want}"), tl);
                    (None, false)
                }
                None => (Some(k), false),
                Some(t) if t == want => (Some(k), false),
                Some(t) => {
                    f("TR-I-11", format!("{id}: `type: {t}` contradicts its container `{container}`, which holds {want} records"), tl);
                    (None, false)
                }
            }
        }
    };
    if let Some(k) = kind {
        let prefix = cfg.ids.prefix(k);
        if !id.starts_with(prefix) {
            f("TR-I-02", format!("{id}: the ID of a {k} record starts with {prefix:?} ([trace.ids])"), line);
        }
    }

    // ---- status (§6.1) ----
    let status = item.get("status").and_then(Node::text).map(str::to_string);
    let class = match &status {
        None => {
            f("TR-I-03", format!("{id}: `status` is required"), line);
            Class::Unknown
        }
        Some(s) => {
            let c = cfg.class_of(s);
            if c == Class::Unknown {
                let known: Vec<&str> = cfg.status.keys().map(String::as_str).collect();
                f("TR-I-04", format!("{id}: unknown status {s:?}; the statuses are {} ([trace.status])", known.join(", ")), item.get("status").map_or(line, |s| s.line));
            }
            c
        }
    };

    // ---- links, read on every record so a retired one keeps its shape ----
    let trace = item.get("traceability");
    if let Some(t) = trace.filter(|t| !matches!(t.value, Value::Map(_) | Value::Null)) {
        // Its `parent`, `code` and `tests` would be lost in silence (review
        // of 23c9bba).
        f("TR-I-12", format!("{id}: `traceability` must be a mapping of parent, code and tests"), t.line);
    }
    let legacy_parent = trace.and_then(|t| t.get("parent"));
    let own_parents = item.get("parents");
    let link = |name: &str, node: Option<&Node>, f: &mut dyn FnMut(&'static str, String, usize)| match refs(node) {
        Ok(v) => v,
        Err(l) => {
            f("TR-I-12", format!("{id}: `{name}` must be a value or a list of values"), l);
            Vec::new()
        }
    };
    let mut parents = link("parents", own_parents, &mut f);
    if legacy_parent.is_some() {
        let legacy = link("traceability.parent", legacy_parent, &mut f);
        if own_parents.is_some() {
            f("TR-L-05", format!("{id}: both `parents` and `traceability.parent` are given; keep one, so there is only one place to edit"), legacy_parent.map_or(line, |n| n.line));
        } else {
            parents = legacy;
        }
    }
    let verifies = link("verifies", item.get("verifies"), &mut f);
    let implements = link("implements", item.get("implements"), &mut f);
    // Retain the existing treatment of free-form claims and method names.
    // IDs and links instead use the same exact strings for hashing and lookup.
    let as_text = |v: Vec<Ref>| v.into_iter().map(|r| r.id.trim().to_owned()).collect::<Vec<_>>();
    let code_claims = as_text(link("traceability.code", trace.and_then(|t| t.get("code")), &mut f));
    let test_claims = as_text(link("traceability.tests", trace.and_then(|t| t.get("tests")), &mut f));
    let mut executes = Vec::new();
    if let Some(ex) = item.get("executes") {
        match &ex.value {
            Value::List(entries) => {
                for e in entries {
                    let test = e.get("test");
                    let cases = match refs(e.get("cases")) {
                        Ok(v) => v,
                        Err(l) => {
                            f("TR-I-12", format!("{id}: `executes[].cases` must be a list of test case IDs"), l);
                            Vec::new()
                        }
                    };
                    executes.push(Execute {
                        adapter: test.and_then(|t| t.get("adapter")).and_then(Node::untrimmed).map(str::to_string),
                        test: test.and_then(|t| t.get("id")).and_then(Node::untrimmed).map(str::to_string),
                        cases,
                        line: e.line,
                    });
                }
            }
            Value::Null => {}
            _ => f("TR-I-12", format!("{id}: `executes` must be a list of executions"), ex.line),
        }
    }

    let text = item.get("text").and_then(Node::text).map(str::to_string);
    let rationale = item.get("rationale").and_then(Node::text).map(str::to_string);
    let verified_by = match item.get("verified_by") {
        None => None,
        Some(n) if !n.is_filled() => None,
        Some(n) => match verified_by_of(n) {
            Ok(v) => Some(v),
            Err(why) => {
                f("TR-I-13", format!("{id}: `verified_by` {why}"), n.line);
                None
            }
        },
    };
    let verification_method = as_text(link("verification_method", item.get("verification_method"), &mut f));
    let category = match item.get("category").and_then(Node::text) {
        Some("normal") => Some(Category::Normal),
        Some("robustness") => Some(Category::Robustness),
        _ => None,
    };

    let version = kind.and_then(|k| version(k, &id, item, if k == Kind::TestCase { &verifies } else { &implements }, &executes));
    let record = Record {
        id: id.clone(),
        kind,
        derived,
        status,
        class,
        file: rel.to_string(),
        line,
        text,
        rationale,
        verification_method,
        verified_by,
        category,
        parents,
        verifies,
        implements,
        executes,
        code_claims,
        test_claims,
        version,
        implicit: None,
    };

    // A tombstone needs only its id, type and status (§5.2).
    if class != Class::Retired {
        if let Some(k) = kind {
            check_fields(&record, k, item, &mut f);
        }
    }
    Some(record)
}

/// How `verified_by` is written, for every message that refuses one.
const VERIFIED_BY: &str = "write it on one line as `DOC rev VERSION` (for example `SVR-12 rev C`), or as `{ doc: SVR-12, version: C }`";

/// `verified_by`: the document and version that verify a requirement by a
/// method other than test (§5.2), in one of exactly two spellings:
/// - one line, `DOC rev VERSION`: the document and the version are each one
///   word, and `rev` (in any case) stands between them;
/// - a mapping `{ doc, version }`, each a non-blank value on one line.
///
/// Anything else names no checkable document and version and gives no
/// credit: free text, a document with no version, a value spread over more
/// than one line (a `|` or `>` block, or a continued line). "One line" is
/// how the value was written, not what YAML folds it into: `>-` over
/// `SVR-12` and `rev C` reads as `SVR-12 rev C`, and is still refused.
fn verified_by_of(n: &Node) -> Result<DocRef, String> {
    static ONE_LINE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = ONE_LINE.get_or_init(|| regex::Regex::new(r"^(\S+)[ \t]+(?i:rev)[ \t]+(\S+)$").expect("a valid regex"));
    match &n.value {
        Value::Text(s) => {
            let caps = re.captures(s.trim()).filter(|_| n.one_line).ok_or_else(|| format!("{s:?} does not name a document and its version: {VERIFIED_BY}"))?;
            Ok(DocRef { doc: caps[1].to_string(), version: caps[2].to_string() })
        }
        Value::Map(_) => {
            let field = |k: &str| -> Result<String, String> {
                match n.get(k) {
                    // Written on one line, a quoted value may still decode to a
                    // break (`"SVR-12\nmore"`), which a document or version
                    // cannot hold (review of 23c9bba).
                    Some(v) if v.text().is_some() && v.one_line => match v.text().unwrap_or_default() {
                        t if t.contains(['\n', '\r']) => Err(format!("`{k}` holds a line break: {VERIFIED_BY}")),
                        t => Ok(t.to_string()),
                    },
                    Some(v) if v.text().is_some() => Err(format!("`{k}` is spread over more than one line: {VERIFIED_BY}")),
                    _ => Err(format!("names no `{k}`: {VERIFIED_BY}")),
                }
            };
            Ok(DocRef { doc: field("doc")?, version: field("version")? })
        }
        _ => Err(format!("is {}: {VERIFIED_BY}", n.kind())),
    }
}

pub(crate) const METHODS: [&str; 3] = ["test", "analysis", "review"];

fn check_fields(r: &Record, k: Kind, item: &Node, f: &mut dyn FnMut(&'static str, String, usize)) {
    let id = &r.id;
    let line = r.line;
    let missing = |field: &str| !item.get(field).is_some_and(Node::is_filled);
    let legacy_parent = item.get("traceability").and_then(|t| t.get("parent"));
    let at = |field: &str| item.get(field).or(if field == "parents" { legacy_parent } else { None }).map_or(line, |n| n.line);
    // `parents` is present when written either way (§5.1 rule 6)
    let has = |field: &str| item.get(field).is_some() || (field == "parents" && legacy_parent.is_some());

    if k.is_requirement() {
        if r.text.is_none() {
            f("TR-I-03", format!("{id}: `text` is required"), at("text"));
        }
        if let Some(t) = &r.text {
            let n = shall_sentences(t);
            if n > 1 {
                f("TR-I-07", format!("{id}: {n} sentences each state a \"shall\"; one requirement per record keeps each one traceable on its own"), at("text"));
            }
        }
    }
    match k {
        Kind::System => {
            for field in ["parents", "verifies", "implements", "executes"] {
                if has(field) {
                    f("TR-L-02", format!("{id}: a system requirement does not take `{field}`"), at(field));
                }
            }
        }
        Kind::HighLevel | Kind::LowLevel => {
            if r.verification_method.is_empty() {
                f("TR-I-03", format!("{id}: `verification_method` is required (a list of test, analysis, review)"), at("verification_method"));
            }
            for m in &r.verification_method {
                if !METHODS.contains(&m.as_str()) {
                    f("TR-I-13", format!("{id}: verification method {m:?} is not one of test, analysis, review"), at("verification_method"));
                }
            }
            // given but not a document and version: that is TR-I-13 already
            let given = item.get("verified_by").is_some_and(Node::is_filled);
            if r.verification_method.iter().any(|m| m != "test" && METHODS.contains(&m.as_str())) && r.verified_by.is_none() && !given {
                f("TR-I-03", format!("{id}: `verified_by` is required when a method other than test is named: the document and version that verify it"), at("verified_by"));
            }
            if r.derived && r.rationale.is_none() {
                // the reason for its existence: 5.1.2.h of a high-level
                // requirement, 5.2.2.b of a low-level one
                let clause = if k == Kind::HighLevel { "5.1.2.h" } else { "5.2.2.b" };
                f("TR-I-05", format!("{id}: a derived requirement needs a `rationale`, the reason it exists (DO-178C {clause})"), line);
            }
            if r.derived && !r.parents.is_empty() {
                f("TR-I-05", format!("{id}: a derived requirement has no parents; drop them, or drop `derived`"), r.parents[0].line);
            }
            for field in ["verifies", "implements", "executes"] {
                if has(field) {
                    f("TR-L-02", format!("{id}: a {k} requirement does not take `{field}`"), at(field));
                }
            }
        }
        Kind::TestCase => {
            for field in ["purpose", "inputs", "conditions", "expected", "pass_criteria", "category"] {
                if missing(field) {
                    f("TR-I-03", format!("{id}: `{field}` is required for a test case"), at(field));
                }
            }
            if !missing("category") && r.category.is_none() {
                f("TR-I-13", format!("{id}: `category` is normal or robustness"), at("category"));
            }
            if r.category == Some(Category::Robustness) && missing("robustness") {
                f("TR-I-03", format!("{id}: a robustness case names its kind in `robustness` (DO-178C 6.4.2.2)"), at("robustness"));
            }
            for field in ["parents", "implements", "executes"] {
                if has(field) {
                    f("TR-L-02", format!("{id}: a test case does not take `{field}`"), at(field));
                }
            }
        }
        Kind::TestProcedure => {
            for field in ["steps", "environment", "evaluation", "executes"] {
                if missing(field) {
                    f("TR-I-03", format!("{id}: `{field}` is required for a test procedure"), at(field));
                }
            }
            if r.implements.is_empty() {
                f("TR-I-03", format!("{id}: `implements` is required: the test cases this procedure was developed from"), at("implements"));
            }
            for e in &r.executes {
                if e.adapter.is_none() || e.test.is_none() {
                    f("TR-I-03", format!("{id}: each `executes` entry names its test as `test: {{ adapter, id }}`"), e.line);
                }
                // a misspelt adapter would never be given a result, and stay
                // not checked for ever
                if let Some(a) = e.adapter.as_deref().filter(|a| !crate::results::ADAPTERS.contains(a)) {
                    f("TR-I-13", format!("{id}: adapter {a:?} is not one of {}", crate::results::ADAPTERS.join(", ")), e.line);
                }
                if e.cases.is_empty() {
                    f("TR-I-03", format!("{id}: each `executes` entry lists the cases it exercises in `cases`"), e.line);
                }
            }
            for field in ["parents", "verifies"] {
                if has(field) {
                    f("TR-L-02", format!("{id}: a test procedure does not take `{field}`"), at(field));
                }
            }
        }
    }
}

/// How many sentences of `text` state a "shall".
///
/// Sentences, not occurrences: "shall be returned unchanged ..., and shall be
/// returned as the nearer bound ..." is one requirement with two clauses,
/// and §5.4 expects the shipped LLR file, which says exactly that, to raise
/// no `TR-I-07`.
pub fn shall_sentences(text: &str) -> usize {
    let mut n = 0;
    let mut current = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        current.push(c);
        // A sentence ends at `.`, `!`, `?` or `;` followed by whitespace and
        // then a capital, a digit or the end: "e.g. it shall" does not.
        let next = chars[i + 1..].iter().find(|n| !n.is_whitespace());
        let spaced = chars.get(i + 1).is_none_or(|n| n.is_whitespace());
        let end = matches!(c, '.' | '!' | '?' | ';') && spaced && (c == ';' || next.is_none_or(|n| n.is_uppercase() || n.is_ascii_digit()));
        if end {
            n += has_shall(&current) as usize;
            current.clear();
        }
    }
    n + has_shall(&current) as usize
}

fn has_shall(s: &str) -> bool {
    s.split(|c: char| !c.is_alphanumeric()).any(|w| w.eq_ignore_ascii_case("shall"))
}

/// The links between records (§5.3), once every file is read.
fn validate_links(profile: Profile, set: &mut Set) {
    let mut out = Vec::new();
    let tbd_severity = if profile == Profile::Release { Severity::Error } else { Severity::Warning };
    for r in &set.records {
        if r.class == Class::Retired {
            continue;
        }
        let Some(k) = r.kind else { continue };
        let check = |field: &str, refs: &[Ref], allowed: &[Kind], tbd_ok: bool, out: &mut Vec<Finding>| {
            for x in refs {
                if tbd_ok && x.id.starts_with("TBD-") {
                    out.push(Finding {
                        severity: tbd_severity,
                        ..Finding::error("TR-I-08", format!("{}: parent {} is still to be decided", r.id, x.id)).on(&r.id).at(&r.file, x.line)
                    });
                    continue;
                }
                let Some(t) = set.get(&x.id) else {
                    out.push(Finding::error("TR-L-01", format!("{}: `{field}` names {}, which is not defined", r.id, x.id)).on(&r.id).at(&r.file, x.line));
                    continue;
                };
                match t.kind {
                    Some(tk) if allowed.contains(&tk) => {}
                    other => {
                        let is = other.map_or("a record whose kind could not be resolved".to_string(), |k| format!("a {k} record"));
                        let want: Vec<&str> = allowed.iter().map(|k| k.name()).collect();
                        out.push(Finding::error("TR-L-02", format!("{}: `{field}` names {}, {is}; it must name {}", r.id, x.id, want.join(" or "))).on(&r.id).at(&r.file, x.line));
                        continue;
                    }
                }
                if t.class == Class::Retired {
                    out.push(
                        Finding::error("TR-L-04", format!("{}: `{field}` names {}, which is retired ({})", r.id, x.id, t.status.as_deref().unwrap_or("")))
                            .on(&r.id)
                            .at(&r.file, x.line),
                    );
                }
            }
        };
        match k {
            Kind::System => {}
            Kind::HighLevel => check("parents", &r.parents, &[Kind::System], true, &mut out),
            Kind::LowLevel => check("parents", &r.parents, &[Kind::HighLevel], true, &mut out),
            Kind::TestCase => {
                check("verifies", &r.verifies, &[Kind::HighLevel, Kind::LowLevel], false, &mut out);
                if r.verifies.is_empty() {
                    out.push(Finding::error("TR-L-06", format!("{}: a test case that verifies nothing", r.id)).on(&r.id).at(&r.file, r.line));
                }
            }
            Kind::TestProcedure => {
                check("implements", &r.implements, &[Kind::TestCase], false, &mut out);
                let implemented: BTreeSet<&str> = r.implements.iter().map(|x| x.id.as_str()).collect();
                for e in &r.executes {
                    check("executes.cases", &e.cases, &[Kind::TestCase], false, &mut out);
                    for c in &e.cases {
                        // an undefined case is already TR-L-01; say it once
                        if !implemented.contains(c.id.as_str()) && set.get(&c.id).is_some() {
                            out.push(
                                Finding::error("TR-L-07", format!("{}: an execution exercises {}, which this procedure does not implement", r.id, c.id))
                                    .on(&r.id)
                                    .at(&r.file, c.line),
                            );
                        }
                    }
                }
            }
        }
    }
    out.extend(cycles(set));
    // `parents: [X, X]` is one defect, reported once
    let mut once = BTreeSet::new();
    out.retain(|f| once.insert((f.code, f.id.clone(), f.line, f.message.clone())));
    set.findings.extend(out);
}

/// `TR-L-03`: a record that is its own ancestor through `parents`, whatever
/// the kinds. Each cycle is reported once, on its smallest ID.
fn cycles(set: &Set) -> Vec<Finding> {
    let graph: BTreeMap<&str, Vec<&str>> = set
        .records
        .iter()
        .filter(|r| r.class != Class::Retired)
        .map(|r| (r.id.as_str(), r.parents.iter().map(|p| p.id.as_str()).filter(|p| set.get(p).is_some()).collect()))
        .collect();
    let mut reported: BTreeSet<Vec<&str>> = BTreeSet::new();
    let mut out = Vec::new();
    for &start in graph.keys() {
        // iterative DFS from `start`, looking for a path back to it
        let mut stack: Vec<(&str, Vec<&str>)> = vec![(start, vec![start])];
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        while let Some((node, path)) = stack.pop() {
            for &next in graph.get(node).map(Vec::as_slice).unwrap_or(&[]) {
                if next == start {
                    let mut key = path.clone();
                    key.sort();
                    if reported.insert(key) {
                        let r = set.get(start).expect("in the graph");
                        let mut shown = path.clone();
                        shown.push(start);
                        out.push(Finding::error("TR-L-03", format!("parents form a cycle: {}", shown.join(" → "))).on(start).at(&r.file, r.line));
                    }
                } else if seen.insert(next) {
                    let mut p = path.clone();
                    p.push(next);
                    stack.push((next, p));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shall_is_counted_per_sentence() {
        assert_eq!(shall_sentences("X shall a, and shall b."), 1);
        assert_eq!(shall_sentences("X shall a. Y shall b."), 2);
        assert_eq!(shall_sentences("X shall a; Y shall b"), 2);
        assert_eq!(shall_sentences("Marshall the data."), 0);
        assert_eq!(shall_sentences("Version 1.2 shall hold."), 1);
        assert_eq!(shall_sentences("The function shall x, e.g. it shall y."), 1);
        assert_eq!(shall_sentences("It shall x. 2 shall y."), 2);
    }
}

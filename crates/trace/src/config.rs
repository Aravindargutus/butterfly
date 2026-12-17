// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The `[trace]` section of `butterfly.toml`.
//!
//! Read on its own, by this crate only. The rest of Butterfly reads the same
//! file through `butterfly_ingest::config`, which ignores sections it does
//! not know, so adding `[trace]` changes nothing for any existing command.
//!
//! Unlike that reader, this one refuses a key it does not know: a misspelt
//! `obligatons` table would otherwise leave every obligation at its default
//! and look like a decision.
//!
//! ```toml
//! [trace]
//! level = "C"                 # required: A, B, C or D
//! default_profile = "development"  # for `trace check`; --profile overrides
//! code_link = "either"        # either | both
//! retries = "all"             # all | last
//! derived_parents = "refuse"  # refuse | allow
//!
//! [trace.files]               # name = globs; every glob is required to match
//! requirements = ["reqs/*.yaml"]
//! cases = { globs = ["tests/cases/**/*.yaml"], required = false }
//!
//! [trace.containers]          # the YAML key holding each record family
//! requirements = "requirements"
//! test_cases = "test_cases"
//! test_procedures = "test_procedures"
//!
//! [trace.ids]                 # the ID prefix of each kind
//! system = "SYS-"
//!
//! [trace.status]              # a class named here replaces its default list
//! active = ["approved", "baselined"]
//!
//! [trace.status.high-level]   # for that kind only; others fall back above
//! active = ["specified"]
//!
//! [trace.profile.release]
//! obligations = { "O-HLR-DOWN" = "required" }
//! accept_declared = ["O-REQ-OTHER"]
//! accept_waivers = false
//!
//! [trace.results]             # test results (§8.4); Monarch's come in the evidence
//! junit = [{ report = "out/junit.xml", manifest = "out/run.json" }]
//! generic = ["out/results.jsonl"]
//!
//! [trace.procedures.implicit] # a procedure that is a script (§8.5)
//! id = "TP-VERIFY"
//! script = "tools/verify.sh"
//! implements = ["TC-1"]
//! executes = [{ test = { adapter = "junit", id = "suite::t1" }, cases = ["TC-1"] }]
//! ```

use crate::model::{Class, Kind, Level, Obligation, Profile, Setting};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// How a requirement's code link is established (§7.3; used from T2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CodeLink {
    Either,
    Both,
}

/// Which attempts of a retried execution count (§8.3; used from T2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Retries {
    All,
    Last,
}

/// A JUnit report, and the run manifest that says which build it ran
/// (§8.4). Without the manifest the report is bound to no build.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct JunitInput {
    pub report: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manifest: Option<String>,
}

/// `[trace.results]`: the result inputs, each a path relative to the
/// configuration's directory.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct ResultInputs {
    pub junit: Vec<JunitInput>,
    /// `butterfly-results/1` files.
    pub generic: Vec<String>,
}

/// One execution of an implicit procedure.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ImplicitExecute {
    pub adapter: String,
    pub test: String,
    pub cases: Vec<String>,
}

/// `[trace.procedures.implicit]` (§8.5): a procedure that is a script and
/// not a record. Its version is the script's SHA-256; the cases it
/// implements and the tests it executes are declared here, as a record
/// would declare them.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Implicit {
    pub id: String,
    /// Relative to the configuration's directory.
    pub script: String,
    pub implements: Vec<String>,
    pub executes: Vec<ImplicitExecute>,
}

/// One named entry of `[trace.files]`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FileGroup {
    pub name: String,
    pub globs: Vec<String>,
    pub required: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Containers {
    pub requirements: String,
    pub test_cases: String,
    pub test_procedures: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Ids {
    pub system: String,
    pub high_level: String,
    pub low_level: String,
    pub test_case: String,
    pub test_procedure: String,
}

impl Ids {
    pub fn prefix(&self, kind: Kind) -> &str {
        match kind {
            Kind::System => &self.system,
            Kind::HighLevel => &self.high_level,
            Kind::LowLevel => &self.low_level,
            Kind::TestCase => &self.test_case,
            Kind::TestProcedure => &self.test_procedure,
        }
    }
}

/// A profile's project settings (§6.3), on top of the level table.
#[derive(Debug, Clone, Default)]
pub struct ProfileSettings {
    /// Explicit settings, which win over the level table and the profile's
    /// built-in adjustment.
    pub obligations: BTreeMap<Obligation, Setting>,
    /// Obligations whose *declared* outcome this profile accepts. Read only
    /// under `release`; `development` accepts every declared outcome.
    pub accept_declared: Vec<Obligation>,
    pub accept_waivers: bool,
}

/// The effective trace configuration: the file as written, with every
/// default filled in.
#[derive(Debug, Clone)]
pub struct Config {
    /// The `butterfly.toml` it came from.
    pub path: PathBuf,
    /// The directory globs are resolved against: the file's own.
    pub root: PathBuf,
    pub level: Level,
    pub profile: Profile,
    pub code_link: CodeLink,
    pub retries: Retries,
    /// `[trace] derived_parents = "allow"`: a derived requirement may name
    /// parents, and is judged up against them like any other. Default
    /// `"refuse"`: TR-I-05, as DO-178C's derived requirements are often
    /// read as having none.
    pub derived_parents: bool,
    pub files: Vec<FileGroup>,
    pub containers: Containers,
    pub ids: Ids,
    /// Every status the project uses, and its class.
    pub status: BTreeMap<String, Class>,
    /// `[trace.status.<kind>]`: a status listed there takes that class for
    /// records of that kind only; every other falls back to `status`.
    pub status_by_kind: BTreeMap<Kind, BTreeMap<String, Class>>,
    pub development: ProfileSettings,
    pub release: ProfileSettings,
    /// What claim paths are relative to (§7.2): `[trace] source_root`,
    /// resolved against `root`. Default: `root` itself.
    pub source_root: PathBuf,
    /// `source_root` as written, for the configuration's digest: where the
    /// project sits on this machine is not part of what it says.
    pub source_root_written: Option<String>,
    /// Source paths, relative to `source_root`, that are not airborne code
    /// -- a test harness -- and so owe no requirement (`O-CODE-REQ`).
    pub exclude: Vec<String>,
    /// Role-labelled tag patterns (§7.3).
    pub tags: Tags,
    /// The result inputs (§8.4).
    pub results: ResultInputs,
    /// The implicit procedure, when the project has one (§8.5).
    pub implicit: Option<Implicit>,
}

/// `[trace.tags]`: which source comments implement a requirement and which
/// verify one. Kept apart from `[requirements].patterns`, whose readers
/// treat every tag as implementing (§3).
#[derive(Debug, Clone, serde::Serialize)]
pub struct Tags {
    pub implements: Vec<String>,
    pub verifies: Vec<String>,
    /// Comment lines scanned above a function for its header tags, as
    /// ingest scans them.
    pub lookback: usize,
}

impl Config {
    pub fn profile_settings(&self, p: Profile) -> &ProfileSettings {
        match p {
            Profile::Development => &self.development,
            Profile::Release => &self.release,
        }
    }

    pub fn class_of(&self, status: &str) -> Class {
        self.status.get(status).copied().unwrap_or(Class::Unknown)
    }

    /// The class of `status` on a record of `kind`: its kind's table first
    /// (`[trace.status.<kind>]`), then `[trace.status]`.
    pub fn class_for(&self, kind: Option<Kind>, status: &str) -> Class {
        kind.and_then(|k| self.status_by_kind.get(&k)).and_then(|m| m.get(status)).copied().unwrap_or_else(|| self.class_of(status))
    }

    /// The statuses a record of `kind` may take, sorted.
    pub fn statuses_for(&self, kind: Option<Kind>) -> Vec<&str> {
        let mut v: BTreeSet<&str> = self.status.keys().map(String::as_str).collect();
        if let Some(m) = kind.and_then(|k| self.status_by_kind.get(&k)) {
            v.extend(m.keys().map(String::as_str));
        }
        v.into_iter().collect()
    }

    /// The effective configuration -- every setting, defaults filled in --
    /// as one canonical JSON value (§9.2): what a sidecar's configuration
    /// digest is taken over. Locations on this machine are not in it; what
    /// the project wrote is.
    pub fn effective(&self) -> serde_json::Value {
        let profile = |p: &ProfileSettings| {
            serde_json::json!({
                "obligations": p.obligations.iter().map(|(o, s)| (o.id().to_string(), serde_json::to_value(s).unwrap_or_default())).collect::<BTreeMap<_, _>>(),
                "acceptDeclared": p.accept_declared.iter().map(|o| o.id()).collect::<Vec<_>>(),
                "acceptWaivers": p.accept_waivers,
            })
        };
        let mut v = serde_json::json!({
            "level": self.level.name(),
            "defaultProfile": self.profile.name(),
            "codeLink": self.code_link,
            "retries": self.retries,
            "files": self.files,
            "containers": self.containers,
            "ids": self.ids,
            "status": self.status.iter().map(|(k, c)| (k.clone(), c.name())).collect::<BTreeMap<_, _>>(),
            "profiles": { "development": profile(&self.development), "release": profile(&self.release) },
            "sourceRoot": self.source_root_written,
            "exclude": self.exclude,
            "tags": self.tags,
            "results": self.results,
            "implicit": self.implicit,
        });
        // only when set, so a configuration written before the key existed
        // keeps its digest, and its sidecars stay current
        if self.derived_parents {
            v["derivedParents"] = serde_json::json!("allow");
        }
        // only when set, so a configuration written before the tables
        // existed keeps its digest, and its sidecars stay current
        if !self.status_by_kind.is_empty() {
            let by: BTreeMap<&str, BTreeMap<&String, &str>> = self.status_by_kind.iter().map(|(k, m)| (k.name(), m.iter().map(|(s, c)| (s, c.name())).collect())).collect();
            v["statusByKind"] = serde_json::json!(by);
        }
        v
    }

    /// The SHA-256 of [`Config::effective`], in hex.
    pub fn digest(&self) -> String {
        use sha2::{Digest, Sha256};
        format!("{:x}", Sha256::digest(serde_json::to_vec(&self.effective()).unwrap_or_default()))
    }
}

// ---- the file as written ----

#[derive(Deserialize)]
struct File {
    trace: Option<toml::Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    level: Option<String>,
    default_profile: Option<String>,
    code_link: Option<String>,
    retries: Option<String>,
    derived_parents: Option<String>,
    #[serde(default)]
    files: BTreeMap<String, toml::Value>,
    #[serde(default)]
    containers: RawContainers,
    #[serde(default)]
    ids: RawIds,
    #[serde(default)]
    status: RawStatus,
    #[serde(default)]
    profile: BTreeMap<String, toml::Value>,
    source_root: Option<String>,
    #[serde(default)]
    exclude: Vec<String>,
    #[serde(default)]
    tags: RawTags,
    #[serde(default)]
    results: RawResults,
    #[serde(default)]
    procedures: RawProcedures,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawResults {
    #[serde(default)]
    junit: Vec<RawJunit>,
    #[serde(default)]
    generic: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawJunit {
    report: String,
    manifest: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawProcedures {
    implicit: Option<RawImplicit>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawImplicit {
    id: String,
    script: String,
    #[serde(default)]
    implements: Vec<String>,
    #[serde(default)]
    executes: Vec<RawExecute>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawExecute {
    test: RawTest,
    #[serde(default)]
    cases: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTest {
    adapter: String,
    id: String,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawTags {
    implements: Option<Vec<String>>,
    verifies: Option<Vec<String>>,
    lookback: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGroupTable {
    globs: Vec<String>,
    #[serde(default = "yes")]
    required: bool,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawContainers {
    requirements: Option<String>,
    test_cases: Option<String>,
    test_procedures: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawIds {
    system: Option<String>,
    high_level: Option<String>,
    low_level: Option<String>,
    test_case: Option<String>,
    test_procedure: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawStatus {
    active: Option<Vec<String>>,
    planned: Option<Vec<String>>,
    draft: Option<Vec<String>>,
    retired: Option<Vec<String>>,
    system: Option<RawKindStatus>,
    #[serde(rename = "high-level")]
    high_level: Option<RawKindStatus>,
    #[serde(rename = "low-level")]
    low_level: Option<RawKindStatus>,
    #[serde(rename = "test-case")]
    test_case: Option<RawKindStatus>,
    #[serde(rename = "test-procedure")]
    test_procedure: Option<RawKindStatus>,
    /// Refused with a hint: a derived requirement is high- or low-level.
    derived: Option<toml::Value>,
}

/// `[trace.status.<kind>]`: only the statuses it lists; no defaults.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawKindStatus {
    active: Option<Vec<String>>,
    planned: Option<Vec<String>>,
    draft: Option<Vec<String>>,
    retired: Option<Vec<String>>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawProfile {
    #[serde(default)]
    obligations: BTreeMap<String, String>,
    accept_declared: Option<Vec<String>>,
    #[serde(default)]
    accept_waivers: bool,
}

/// The values under `[trace]` that are read as tables, with where they are,
/// as far as they are written: each must be a table, not an array.
fn tables_where_written(trace: &toml::Value) -> Vec<(String, &toml::Value)> {
    let mut out = Vec::new();
    for key in ["containers", "ids", "status", "tags", "results", "procedures", "files", "profile"] {
        if let Some(v) = trace.get(key) {
            out.push((format!("trace.{key}"), v));
        }
    }
    if let Some(st) = trace.get("status").and_then(toml::Value::as_table) {
        for k in ["system", "high-level", "low-level", "test-case", "test-procedure", "derived"] {
            if let Some(v) = st.get(k) {
                out.push((format!("trace.status.{k}"), v));
            }
        }
    }
    if let Some(pr) = trace.get("profile").and_then(toml::Value::as_table) {
        for (k, v) in pr {
            out.push((format!("trace.profile.{k}"), v));
        }
    }
    if let Some(v) = trace.get("procedures").and_then(|p| p.get("implicit")) {
        out.push(("trace.procedures.implicit".to_string(), v));
    }
    out
}

/// Is trace opted in by this `butterfly.toml`? Only a `[trace]` section
/// does it (§9.1); nothing is ever discovered.
pub fn opted_in(text: &str) -> bool {
    toml::from_str::<File>(text).map(|f| f.trace.is_some()).unwrap_or(false)
}

/// Read the `[trace]` section of the `butterfly.toml` at `path`.
///
/// `Ok(None)` when the file has no `[trace]` section: trace is not opted
/// in, and the caller says so rather than guessing a configuration.
pub fn load(path: &Path) -> Result<Option<Config>, String> {
    let limits = butterfly_model::limits::Limits::from_env();
    let text = butterfly_model::limits::read_bounded_string(path, butterfly_model::limits::Kind::Auxiliary, &limits)?;
    parse(&text, path)
}

/// The `[trace]` configuration at `path`, read from its canonical location
/// -- so a result recorded through one spelling of the path compares equal
/// to one recomputed through another -- or why there is none to use.
pub fn load_canonical(path: &Path) -> Result<Config, String> {
    let canonical = path.canonicalize().map_err(|e| format!("{}: {e}", path.display()))?;
    load(&canonical)?.ok_or_else(|| format!("{}: no [trace] section. Trace is opt-in: add [trace] with a level and [trace.files] to use it", path.display()))
}

/// Parse `text`, the contents of the `butterfly.toml` at `path`.
pub fn parse(text: &str, path: &Path) -> Result<Option<Config>, String> {
    let shown = path.display();
    let file: File = toml::from_str(text).map_err(|e| format!("parsing {shown}: {}", butterfly_ingest::config::toml_error(text, &e)))?;
    let Some(trace) = file.trace else { return Ok(None) };
    // A table read into a struct would also take an array, by position:
    // `status = [["proposed"]]` would make `proposed` active with no class
    // named (review of aa24a4b). Each must be written as a table.
    for (path, v) in tables_where_written(&trace) {
        if !v.is_table() {
            return Err(format!("{shown}: [{path}] must be a table (keys and values), not {}", v.type_str()));
        }
    }
    let raw: Raw = trace.try_into().map_err(|e: toml::de::Error| format!("{shown}: [trace]: {}", e.message()))?;

    let level = match raw.level.as_deref() {
        None => return Err(format!("{shown}: [trace] level is required (A, B, C or D). There is no default: the level decides which obligations apply.")),
        Some(l) => Level::parse(l).ok_or_else(|| format!("{shown}: [trace] level {l:?} is not one of A, B, C or D"))?,
    };
    let profile = match raw.default_profile.as_deref() {
        None => Profile::Development,
        Some(p) => Profile::parse(p).ok_or_else(|| format!("{shown}: [trace] default_profile {p:?} is not a profile; the profiles are development and release"))?,
    };
    let code_link = match raw.code_link.as_deref() {
        None | Some("either") => CodeLink::Either,
        Some("both") => CodeLink::Both,
        Some(o) => return Err(format!("{shown}: [trace] code_link {o:?} is not one of either, both")),
    };
    let retries = match raw.retries.as_deref() {
        None | Some("all") => Retries::All,
        Some("last") => Retries::Last,
        Some(o) => return Err(format!("{shown}: [trace] retries {o:?} is not one of all, last")),
    };
    let derived_parents = match raw.derived_parents.as_deref() {
        None | Some("refuse") => false,
        Some("allow") => true,
        Some(o) => return Err(format!("{shown}: [trace] derived_parents {o:?} is not one of refuse, allow")),
    };

    let mut files = Vec::new();
    for (name, g) in raw.files {
        let shape = || format!("{shown}: [trace.files] {name} must be a list of globs, or {{ globs = [...], required = false }}");
        let (globs, required) = match g {
            toml::Value::Array(_) => (g.try_into::<Vec<String>>().map_err(|_| shape())?, true),
            toml::Value::Table(_) => {
                let t: RawGroupTable = g.try_into().map_err(|e: toml::de::Error| format!("{shown}: [trace.files] {name}: {}", e.message()))?;
                (t.globs, t.required)
            }
            _ => return Err(shape()),
        };
        if globs.is_empty() {
            return Err(format!("{shown}: [trace.files] {name} names no glob"));
        }
        for g in &globs {
            crate::glob::check(g).map_err(|e| format!("{shown}: [trace.files] {name}: {e}"))?;
        }
        files.push(FileGroup { name, globs, required });
    }
    if files.is_empty() {
        return Err(format!("{shown}: [trace.files] names no files, so there would be nothing to trace"));
    }

    let c = raw.containers;
    let containers = Containers {
        requirements: c.requirements.unwrap_or_else(|| "requirements".into()),
        test_cases: c.test_cases.unwrap_or_else(|| "test_cases".into()),
        test_procedures: c.test_procedures.unwrap_or_else(|| "test_procedures".into()),
    };
    let keys = [&containers.requirements, &containers.test_cases, &containers.test_procedures];
    if keys.iter().any(|k| k.trim().is_empty()) || keys[0] == keys[1] || keys[0] == keys[2] || keys[1] == keys[2] {
        return Err(format!(
            "{shown}: [trace.containers] keys must be distinct and not empty: requirements = {:?}, test_cases = {:?}, test_procedures = {:?}",
            keys[0], keys[1], keys[2]
        ));
    }

    let i = raw.ids;
    let ids = Ids {
        system: i.system.unwrap_or_else(|| "SYS-".into()),
        high_level: i.high_level.unwrap_or_else(|| "HLR-".into()),
        low_level: i.low_level.unwrap_or_else(|| "LLR-".into()),
        test_case: i.test_case.unwrap_or_else(|| "TC-".into()),
        test_procedure: i.test_procedure.unwrap_or_else(|| "TP-".into()),
    };
    let prefixes: Vec<&str> = Kind::ALL.iter().map(|k| ids.prefix(*k)).collect();
    for (a, pa) in prefixes.iter().enumerate() {
        if pa.is_empty() {
            return Err(format!("{shown}: [trace.ids] {} prefix is empty", Kind::ALL[a].short()));
        }
        for pb in prefixes.iter().skip(a + 1) {
            if pa.starts_with(pb) || pb.starts_with(pa) {
                return Err(format!("{shown}: [trace.ids] prefixes {pa:?} and {pb:?} overlap, so an ID could name either kind"));
            }
        }
    }

    let s = raw.status;
    let twice = |table: &str, n: &str, prev: Class, class: Class| {
        if prev == class {
            format!("{shown}: [{table}] {n:?} is listed twice as {}", class.name())
        } else {
            format!("{shown}: [{table}] {n:?} is listed as both {} and {}", prev.name(), class.name())
        }
    };
    // every status table, by its name, with its four lists
    let kinds = [("system", &s.system), ("high-level", &s.high_level), ("low-level", &s.low_level), ("test-case", &s.test_case), ("test-procedure", &s.test_procedure)];
    let tables: Vec<(String, [&Option<Vec<String>>; 4])> = std::iter::once(("trace.status".to_string(), [&s.active, &s.planned, &s.draft, &s.retired]))
        .chain(kinds.iter().filter_map(|(k, t)| t.as_ref().map(|t| (format!("trace.status.{k}"), [&t.active, &t.planned, &t.draft, &t.retired]))))
        .collect();
    for (table, lists) in &tables {
        for n in lists.iter().copied().flatten().flatten() {
            // a record's status is read trimmed: a name with spaces around
            // it, or none at all, would never match, and leave the status in
            // another class (review of aa24a4b)
            if n.trim().is_empty() || n.trim() != n {
                return Err(format!("{shown}: [{table}] status {n:?} is blank or has spaces around it; a record's status is read trimmed"));
            }
            // the implicit procedure's status, always active: a table that
            // classed it otherwise would contradict it (review of aa24a4b)
            if n == "implicit" && raw.procedures.implicit.is_some() {
                return Err(format!("{shown}: [{table}] lists \"implicit\": that is the status of the implicit procedure ([trace.procedures.implicit]), which is always active"));
            }
        }
    }
    if s.derived.is_some() {
        return Err(format!(
            "{shown}: [trace.status.derived] is not a kind: a derived requirement is high-level or low-level, so its statuses are set in [trace.status.high-level] or [trace.status.low-level]"
        ));
    }
    let mut status_by_kind: BTreeMap<Kind, BTreeMap<String, Class>> = BTreeMap::new();
    for (kind, table) in
        [(Kind::System, s.system), (Kind::HighLevel, s.high_level), (Kind::LowLevel, s.low_level), (Kind::TestCase, s.test_case), (Kind::TestProcedure, s.test_procedure)]
    {
        let Some(t) = table else { continue };
        let mut m = BTreeMap::new();
        for (class, names) in [(Class::Active, t.active), (Class::Planned, t.planned), (Class::Draft, t.draft), (Class::Retired, t.retired)] {
            for n in names.unwrap_or_default() {
                if let Some(prev) = m.insert(n.clone(), class) {
                    return Err(twice(&format!("trace.status.{}", kind.name()), &n, prev, class));
                }
            }
        }
        status_by_kind.insert(kind, m);
    }
    let lists = [
        (Class::Active, s.active.unwrap_or_else(|| strings(&["approved", "accepted", "implemented", "verified"]))),
        (Class::Planned, s.planned.unwrap_or_else(|| strings(&["planned"]))),
        (Class::Draft, s.draft.unwrap_or_else(|| strings(&["proposed", "in-work"]))),
        (Class::Retired, s.retired.unwrap_or_else(|| strings(&["deleted", "rejected", "obsolete"]))),
    ];
    let mut status = BTreeMap::new();
    for (class, names) in lists {
        for n in names {
            if let Some(prev) = status.insert(n.clone(), class) {
                return Err(twice("trace.status", &n, prev, class));
            }
        }
    }

    let mut development = ProfileSettings { accept_declared: Obligation::ALL.to_vec(), ..Default::default() };
    let mut release = ProfileSettings { accept_declared: vec![Obligation::ReqOther], ..Default::default() };
    for (name, value) in raw.profile {
        let p = Profile::parse(&name).ok_or_else(|| format!("{shown}: [trace.profile.{name}] is not a profile; the profiles are development and release"))?;
        let rp: RawProfile = value.try_into().map_err(|e: toml::de::Error| format!("{shown}: [trace.profile.{name}]: {}", e.message()))?;
        let target = match p {
            Profile::Development => &mut development,
            Profile::Release => &mut release,
        };
        for (o, v) in rp.obligations {
            let ob = Obligation::parse(&o).ok_or_else(|| format!("{shown}: [trace.profile.{name}.obligations] {o:?} is not an obligation"))?;
            let set = Setting::parse(&v).ok_or_else(|| format!("{shown}: [trace.profile.{name}.obligations] {o} = {v:?}: use required, warn or off"))?;
            target.obligations.insert(ob, set);
        }
        if let (Profile::Development, Some(_)) = (p, &rp.accept_declared) {
            // A declared outcome never fails under development: the list
            // would change nothing, so it is refused rather than ignored
            // (review of 23c9bba).
            return Err(format!("{shown}: [trace.profile.development] accept_declared: a declared outcome never fails under development, so this has no effect; it belongs under [trace.profile.release]"));
        }
        if let Some(list) = rp.accept_declared {
            target.accept_declared = list
                .iter()
                .map(|o| Obligation::parse(o).ok_or_else(|| format!("{shown}: [trace.profile.{name}] accept_declared: {o:?} is not an obligation")))
                .collect::<Result<_, _>>()?;
        }
        target.accept_waivers = rp.accept_waivers;
    }

    let root = path.parent().map(Path::to_path_buf).filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| PathBuf::from("."));

    let source_root = match raw.source_root.as_deref() {
        None => root.clone(),
        Some(s) if s.trim().is_empty() => return Err(format!("{shown}: [trace] source_root is empty; leave it out to use this file's directory")),
        Some(s) if Path::new(s).is_absolute() => return Err(format!("{shown}: [trace] source_root {s:?} is absolute; write it relative to this file's directory")),
        Some(s) => root.join(s),
    };
    for g in &raw.exclude {
        crate::glob::check_match(g).map_err(|e| format!("{shown}: [trace] exclude: {e}"))?;
    }
    let t = raw.tags;
    let tags = Tags {
        implements: t.implements.unwrap_or_else(|| vec![r"@satisfies\s+([A-Za-z0-9_.:/-]+)".into()]),
        verifies: t.verifies.unwrap_or_else(|| vec![r"@verifies\s+([A-Za-z0-9_.:/-]+)".into()]),
        lookback: t.lookback.unwrap_or(30),
    };
    for (role, list) in [("implements", &tags.implements), ("verifies", &tags.verifies)] {
        for p in list {
            regex::Regex::new(p).map_err(|e| format!("{shown}: [trace.tags] {role}: pattern {p:?}: {e}"))?;
        }
    }
    // Result inputs and the implicit procedure's script are the project's
    // own files, named relative to this one; one named twice would be read
    // as two runs.
    let relative = |what: &str, s: &str| -> Result<(), String> {
        if s.trim().is_empty() {
            Err(format!("{shown}: {what} is empty"))
        } else if Path::new(s).is_absolute() {
            Err(format!("{shown}: {what} {s:?} is absolute; write it relative to this file's directory"))
        } else {
            Ok(())
        }
    };
    let mut results = ResultInputs::default();
    let mut named: Vec<&str> = Vec::new();
    for j in &raw.results.junit {
        relative("[trace.results] junit report", &j.report)?;
        if let Some(m) = &j.manifest {
            relative("[trace.results] junit manifest", m)?;
            named.push(m);
        }
        named.push(&j.report);
        results.junit.push(JunitInput { report: j.report.clone(), manifest: j.manifest.clone() });
    }
    for g in &raw.results.generic {
        relative("[trace.results] generic", g)?;
        named.push(g);
        results.generic.push(g.clone());
    }
    for (i, n) in named.iter().enumerate() {
        if named[..i].contains(n) {
            return Err(format!("{shown}: [trace.results] names {n:?} twice"));
        }
    }
    let implicit = match raw.procedures.implicit {
        None => None,
        Some(i) => {
            if i.id.trim().is_empty() {
                return Err(format!("{shown}: [trace.procedures.implicit] id is empty"));
            }
            relative("[trace.procedures.implicit] script", &i.script)?;
            Some(Implicit {
                id: i.id.trim().to_string(),
                script: i.script,
                implements: i.implements,
                executes: i.executes.into_iter().map(|e| ImplicitExecute { adapter: e.test.adapter, test: e.test.id, cases: e.cases }).collect(),
            })
        }
    };

    Ok(Some(Config {
        path: path.to_path_buf(),
        root,
        level,
        profile,
        code_link,
        retries,
        derived_parents,
        files,
        containers,
        ids,
        status,
        status_by_kind,
        development,
        release,
        source_root,
        source_root_written: raw.source_root,
        exclude: raw.exclude,
        tags,
        results,
        implicit,
    }))
}

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(t: &str) -> Result<Option<Config>, String> {
        parse(t, Path::new("dir/butterfly.toml"))
    }

    #[test]
    fn no_trace_section_is_not_opted_in() {
        assert!(p("[requirements]\nscope = \"header\"\n").unwrap().is_none());
        assert!(!opted_in("[requirements]\n"));
        assert!(opted_in("[trace]\nlevel = \"C\"\n"));
    }

    #[test]
    fn level_is_required_and_has_no_default() {
        let e = p("[trace.files]\nrequirements = [\"a.yaml\"]\n").unwrap_err();
        assert!(e.contains("level is required"), "{e}");
        assert!(p("[trace]\nlevel = \"E\"\n[trace.files]\nr = [\"a\"]\n").unwrap_err().contains("not one of A, B, C or D"));
    }

    #[test]
    fn defaults_are_filled_in() {
        let c = p("[trace]\nlevel = \"C\"\n[trace.files]\nrequirements = [\"llr.yaml\"]\n").unwrap().unwrap();
        assert_eq!(c.profile, Profile::Development);
        assert_eq!(c.code_link, CodeLink::Either);
        assert_eq!(c.retries, Retries::All);
        assert_eq!(c.files, vec![FileGroup { name: "requirements".into(), globs: vec!["llr.yaml".into()], required: true }]);
        assert_eq!(c.class_of("implemented"), Class::Active);
        assert_eq!(c.class_of("planned"), Class::Planned);
        assert_eq!(c.class_of("in-work"), Class::Draft);
        assert_eq!(c.class_of("obsolete"), Class::Retired);
        assert_eq!(c.class_of("Implemented"), Class::Unknown);
        assert_eq!(c.root, PathBuf::from("dir"));
        assert_eq!(c.release.accept_declared, vec![Obligation::ReqOther]);
        assert!(!c.release.accept_waivers);
    }

    #[test]
    fn a_misspelt_key_is_refused() {
        let e = p("[trace]\nlevel = \"C\"\nobligatons = 1\n[trace.files]\nr = [\"a\"]\n").unwrap_err();
        assert!(e.contains("obligatons"), "{e}");
        let e = p("[trace]\nlevel = \"C\"\n[trace.files]\nr = [\"a\"]\n[trace.profile.release]\nobligations = { \"O-HLR-DWON\" = \"required\" }\n").unwrap_err();
        assert!(e.contains("O-HLR-DWON"), "{e}");
        let e = p("[trace]\nlevel = \"C\"\n[trace.files]\nr = [\"a\"]\n[trace.profile.ci]\naccept_waivers = true\n").unwrap_err();
        assert!(e.contains("not a profile"), "{e}");
    }

    #[test]
    fn default_profile_and_profile_tables_coexist() {
        let c = p("[trace]\nlevel = \"D\"\ndefault_profile = \"release\"\n[trace.files]\nr = [\"a\"]\n[trace.profile.release]\nobligations = { \"O-HLR-DOWN\" = \"required\" }\n")
            .unwrap()
            .unwrap();
        assert_eq!(c.profile, Profile::Release);
        assert_eq!(c.release.obligations.get(&Obligation::HlrDown), Some(&Setting::Required));
    }

    #[test]
    fn a_status_in_two_classes_is_refused() {
        let e = p("[trace]\nlevel = \"C\"\n[trace.files]\nr = [\"a\"]\n[trace.status]\nactive = [\"planned\"]\n").unwrap_err();
        assert!(e.contains("both"), "{e}");
    }

    #[test]
    fn overlapping_prefixes_are_refused() {
        let e = p("[trace]\nlevel = \"C\"\n[trace.files]\nr = [\"a\"]\n[trace.ids]\ntest_case = \"T\"\ntest_procedure = \"TP-\"\n").unwrap_err();
        assert!(e.contains("overlap"), "{e}");
    }
}

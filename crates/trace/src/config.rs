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
//! [trace.profile.release]
//! obligations = { "O-HLR-DOWN" = "required" }
//! accept_declared = ["O-REQ-OTHER"]
//! accept_waivers = false
//! ```

use crate::model::{Class, Kind, Level, Obligation, Profile, Setting};
use serde::Deserialize;
use std::collections::BTreeMap;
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
    pub files: Vec<FileGroup>,
    pub containers: Containers,
    pub ids: Ids,
    /// Every status the project uses, and its class.
    pub status: BTreeMap<String, Class>,
    pub development: ProfileSettings,
    pub release: ProfileSettings,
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

/// Parse `text`, the contents of the `butterfly.toml` at `path`.
pub fn parse(text: &str, path: &Path) -> Result<Option<Config>, String> {
    let shown = path.display();
    let file: File = toml::from_str(text).map_err(|e| format!("parsing {shown}: {}", butterfly_ingest::config::toml_error(text, &e)))?;
    let Some(trace) = file.trace else { return Ok(None) };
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
                return Err(format!("{shown}: [trace.status] {n:?} is listed as both {} and {}", prev.name(), class.name()));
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
    Ok(Some(Config { path: path.to_path_buf(), root, level, profile, code_link, retries, files, containers, ids, status, development, release }))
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

// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The trace sidecar, `trace.json` (`butterfly-trace/1`), and the one check
//! every consumer makes before using it (§9).
//!
//! `trace build` records the check it ran, with everything that check read:
//! - the evidence file, its analysed objects and source revision, and the
//!   variant it stands for;
//! - the effective `[trace]` configuration, by digest;
//! - every `[trace.files]` glob with the files it matched, each by digest
//!   (the waiver register included);
//! - every result input `[trace.results]` names, each run manifest, and an
//!   implicit procedure's script, each by digest. Monarch's results are in
//!   the evidence, and bound with it.
//!
//! [`currency`] is the only way to use one. It compares every binding with
//! the inputs as they are now -- re-expanding the globs, so a new file that
//! matches is noticed -- and, when every binding holds, runs the check again
//! from those same inputs and compares the result with the one recorded. A
//! sidecar is a file anyone can edit: a recorded verdict is believed only
//! when the inputs it names still give it. Any difference makes the sidecar
//! *stale*, with the reasons, and a stale sidecar's numbers and verdicts are
//! not to be shown or used.
//!
//! Nothing finds a sidecar by itself: a consumer is given one by path (§9.1).

use crate::check::{self, Report};
use crate::config::Config;
use crate::model::Profile;
use butterfly_model::limits::{self, Limits};
use butterfly_model::Evidence;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

pub const SIDECAR_SCHEMA: &str = "butterfly-trace/1";

fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// A file, by digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDigest {
    pub path: String,
    /// The SHA-256 of its bytes, or `unread: <why>` when it could not be read
    /// (which the recorded check reports as a finding of its own).
    pub sha256: String,
}

/// One `[trace.files]` glob and what it matched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlobBinding {
    pub group: String,
    pub glob: String,
    pub required: bool,
    pub files: Vec<FileDigest>,
    /// Why the walk could not finish, when it could not (`TR-I-09`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceBinding {
    /// Where it was read from: for a message, never compared.
    pub path: String,
    pub sha256: String,
    /// The analysed objects (`provenance.inputs`, role `object`), by digest.
    pub objects: Vec<String>,
    /// The source revision the evidence recorded.
    pub revision: Option<String>,
    /// The variant the evidence stands for, when the consumer has variants.
    pub variant: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigBinding {
    /// Where it was read from: for a message, never compared.
    pub path: String,
    /// The digest of the effective configuration ([`Config::digest`]).
    pub sha256: String,
}

/// Everything that can change the recorded verdict (§9.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binding {
    pub evidence: EvidenceBinding,
    pub config: ConfigBinding,
    pub inputs: Vec<GlobBinding>,
    /// The result inputs, the run manifests and the implicit procedure's
    /// script ([`crate::results::inputs`]).
    #[serde(default)]
    pub results: Vec<FileDigest>,
}

/// `trace.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sidecar {
    pub schema: String,
    /// The Butterfly that built it: version and build.
    pub tool: String,
    pub profile: Profile,
    pub binding: Binding,
    /// The check as it was run, without the configuration's path (which is
    /// in the binding): compared whole with a fresh run by [`currency`].
    pub report: serde_json::Value,
}

/// A report as it is recorded and compared: the configuration's path is a
/// location on one machine, not a result, and is left out.
fn recorded(r: &Report) -> serde_json::Value {
    let mut v = serde_json::to_value(r).unwrap_or_default();
    if let Some(o) = v.as_object_mut() {
        o.remove("config");
    }
    v
}

fn evidence_binding(path: &Path, text: &str, ev: &Evidence, variant: Option<&str>) -> EvidenceBinding {
    let mut objects: Vec<String> = ev.provenance.inputs.iter().filter(|i| i.role == "object").map(|i| i.sha256.clone()).collect();
    objects.sort();
    objects.dedup();
    EvidenceBinding {
        path: path.display().to_string(),
        sha256: sha(text.as_bytes()),
        objects,
        revision: ev.provenance.source_revision.as_ref().and_then(|r| r.id.as_ref()).map(|id| id.revision.clone()),
        variant: variant.map(str::to_string),
    }
}

/// Every glob of `[trace.files]`, expanded now, with each file's digest.
fn input_bindings(cfg: &Config) -> Vec<GlobBinding> {
    let limits = Limits::from_env();
    let mut out = Vec::new();
    for g in &cfg.files {
        for glob in &g.globs {
            let (files, error) = match crate::glob::expand(&cfg.root, glob, &limits) {
                Ok(found) => {
                    (found.into_iter().map(|f| FileDigest { path: f.path, sha256: f.text.map_or_else(|e| format!("unread: {e}"), |t| sha(t.as_bytes())) }).collect(), None)
                }
                Err(e) => (Vec::new(), Some(e)),
            };
            out.push(GlobBinding { group: g.name.clone(), glob: glob.clone(), required: g.required, files, error });
        }
    }
    out
}

/// Run the check against `ev` and record it, bound to its inputs.
///
/// `evidence_text` is the evidence file's contents as read, so its digest is
/// of the bytes that were parsed. `tool` names this Butterfly.
pub fn build(cfg: &Config, profile: Profile, evidence_path: &Path, evidence_text: &str, ev: &Evidence, variant: Option<&str>, tool: &str) -> Result<(Sidecar, Report), String> {
    let report = check::run_on(cfg, profile, Some(ev))?;
    let binding = Binding {
        evidence: evidence_binding(evidence_path, evidence_text, ev, variant),
        config: ConfigBinding { path: cfg.path.display().to_string(), sha256: cfg.digest() },
        inputs: input_bindings(cfg),
        results: crate::results::inputs(cfg),
    };
    let side = Sidecar { schema: SIDECAR_SCHEMA.into(), tool: tool.into(), profile, binding, report: recorded(&report) };
    Ok((side, report))
}

/// Read a sidecar, refusing one that is not `butterfly-trace/1`.
pub fn load(path: &Path) -> Result<Sidecar, String> {
    let limits = Limits::from_env();
    let text = limits::read_bounded_string(path, limits::Kind::Auxiliary, &limits)?;
    let schema = serde_json::from_str::<serde_json::Value>(&text)
        .map_err(|e| format!("{}: not a trace sidecar: {e}", path.display()))?
        .get("schema")
        .and_then(|s| s.as_str())
        .map(str::to_string);
    if schema.as_deref() != Some(SIDECAR_SCHEMA) {
        return Err(format!("{}: not a trace sidecar: its schema is {}, not {SIDECAR_SCHEMA}", path.display(), schema.map_or("absent".into(), |s| format!("{s:?}"))));
    }
    serde_json::from_str(&text).map_err(|e| format!("{}: not a trace sidecar: {e}", path.display()))
}

/// Is a sidecar current? [`Currency::reasons`] is empty when it is.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Currency {
    pub reasons: Vec<String>,
    /// The binding as checked now: the inputs actually read, by digest and
    /// by the paths they were read from. Present only when current.
    pub binding: Option<Binding>,
    /// The check, run again from the inputs as they are now. Present only
    /// when every binding held -- and then equal to the recorded one exactly
    /// when the sidecar is current.
    #[serde(skip)]
    pub report: Option<Report>,
}

impl Currency {
    pub fn current(&self) -> bool {
        self.reasons.is_empty()
    }

    /// The report to show: the fresh one, and only when current.
    pub fn report(&self) -> Option<&Report> {
        if self.current() {
            self.report.as_ref()
        } else {
            None
        }
    }
}

fn short(digest: &str) -> &str {
    digest.get(..12).unwrap_or(digest)
}

/// A value as a reason repeats it, where the sidecar may be what gave it.
/// The sidecar is a file anyone can edit, and a stale one is shown by its
/// reasons alone, so what it says is quoted, kept to 80 characters and its
/// control characters written out: it reads as a value, never as the
/// reason's own words (a count, a verdict) on a page that promises none.
fn from_sidecar(s: &str) -> String {
    let mut t: String = s.chars().take(80).collect();
    if t.len() < s.len() {
        t.push('…');
    }
    format!("{t:?}")
}

/// Which project snapshot check [`currency_with`] runs (V1 support rule).
#[derive(Debug, Clone, Copy)]
pub enum Snapshot<'a> {
    /// Every recorded source read where it is.
    Unbounded,
    /// Only sources inside this approved folder are read; the others are
    /// not checked, and earn no credit (the viewer, #248).
    Within(&'a Path),
    /// Not checked here: the caller has already decided, and asks for the
    /// previous results to label them historical.
    Skip,
}

/// §9.3: the one check every consumer makes before using `side`, against
/// the evidence it is about to be used with (read from `evidence_path`:
/// `evidence_text` as read, `ev` as parsed), the variant that evidence
/// stands for, and the configuration and profile the consumer uses --
/// `cfg` as it is now, `profile` as chosen. Nothing the sidecar says chooses
/// any of them: its recorded digests and profile are only compared. `tool`
/// names this Butterfly.
/// The project is part of it: see [`currency_with`].
#[allow(clippy::too_many_arguments)]
pub fn currency(side: &Sidecar, cfg: &Config, profile: Profile, evidence_path: &Path, evidence_text: &str, ev: &Evidence, variant: Option<&str>, tool: &str) -> Currency {
    currency_with(side, cfg, profile, evidence_path, evidence_text, ev, variant, tool, Snapshot::Unbounded)
}

/// Is the sidecar current? Every binding is checked again, and the
/// evidence must still be a snapshot of the project: one source the
/// evidence measured that has changed since makes nothing current (V1
/// support rule, review of 1eee29a: one decision for every consumer).
#[allow(clippy::too_many_arguments)]
pub fn currency_with(
    side: &Sidecar,
    cfg: &Config,
    profile: Profile,
    evidence_path: &Path,
    evidence_text: &str,
    ev: &Evidence,
    variant: Option<&str>,
    tool: &str,
    snapshot: Snapshot,
) -> Currency {
    let mut reasons = Vec::new();
    let changed = match snapshot {
        Snapshot::Unbounded => butterfly_model::claimcheck::snapshot_within(ev, None),
        Snapshot::Within(a) => butterfly_model::claimcheck::snapshot_within(ev, Some(a)),
        Snapshot::Skip => Vec::new(),
    };
    for c in changed {
        reasons.push(format!("project changes detected: {c}; rebuild and rerun your tests to refresh the evidence"));
    }
    let then = &side.binding;
    let now = evidence_binding(evidence_path, evidence_text, ev, variant);

    if profile != side.profile {
        reasons.push(format!("the trace was built under the {} profile, and is used under {}", side.profile.name(), profile.name()));
    }

    // the evidence, and what it was evidence of
    if now.sha256 != then.evidence.sha256 {
        // the recorded digest is the sidecar's: shortened only when it is one
        let recorded = if crate::results::is_sha256(&then.evidence.sha256) { short(&then.evidence.sha256).to_string() } else { from_sidecar(&then.evidence.sha256) };
        reasons.push(format!("the evidence is not the file the trace was built from (built from {recorded}, given {})", short(&now.sha256)));
    }
    // compared whatever the digest says: each is a field of the sidecar
    // anyone can edit
    if now.objects != then.evidence.objects {
        let list = |o: &[String]| if o.is_empty() { "none".to_string() } else { o.iter().map(|x| from_sidecar(x)).collect::<Vec<_>>().join(", ") };
        reasons.push(format!("the analysed object differs (built for {}, given {})", list(&then.evidence.objects), list(&now.objects)));
    }
    if now.revision != then.evidence.revision {
        let show = |r: &Option<String>| r.as_deref().map_or("no revision".to_string(), from_sidecar);
        reasons.push(format!("the source revision differs (built for {}, given {})", show(&then.evidence.revision), show(&now.revision)));
    }
    if now.variant != then.evidence.variant {
        let show = |v: &Option<String>| v.as_deref().map_or("no variant".to_string(), |v| format!("variant {}", from_sidecar(v)));
        reasons.push(format!("the trace was built for {}, and is used with {}", show(&then.evidence.variant), show(&now.variant)));
    }

    // the configuration
    if cfg.digest() != then.config.sha256 {
        reasons.push("the [trace] configuration changed since the trace was built".into());
    }

    // the records, the waiver register: every glob expanded again
    let inputs = input_bindings(cfg);
    let key = |g: &GlobBinding| (g.group.clone(), g.glob.clone());
    for g in &then.inputs {
        let Some(n) = inputs.iter().find(|n| key(n) == key(g)) else {
            reasons.push(format!("[trace.files] {} no longer has the glob {}", from_sidecar(&g.group), from_sidecar(&g.glob)));
            continue;
        };
        if n.error != g.error {
            match &n.error {
                Some(e) => reasons.push(format!("[trace.files] {}: {e}", n.group)),
                None => reasons.push(format!("[trace.files] {}: the glob {:?} can be read now, and could not before", n.group, n.glob)),
            }
        }
        for f in &n.files {
            match g.files.iter().find(|o| o.path == f.path) {
                None => reasons.push(format!("{:?} now also matches {}", g.glob, f.path)),
                Some(o) if o.sha256 != f.sha256 => reasons.push(format!("{} changed since the trace was built", f.path)),
                Some(_) => {}
            }
        }
        for o in &g.files {
            if !n.files.iter().any(|f| f.path == o.path) {
                reasons.push(format!("{} no longer matches {:?}", from_sidecar(&o.path), n.glob));
            }
        }
    }
    for n in &inputs {
        if !then.inputs.iter().any(|g| key(g) == key(n)) {
            reasons.push(format!("[trace.files] {} has a new glob {:?}", n.group, n.glob));
        }
    }
    // the results, the run manifests and an implicit procedure's script
    let results = crate::results::inputs(cfg);
    for f in &results {
        match then.results.iter().find(|o| o.path == f.path) {
            None => reasons.push(format!("{} is read now, and was not when the trace was built", f.path)),
            Some(o) if o.sha256 != f.sha256 => reasons.push(format!("{} changed since the trace was built", f.path)),
            Some(_) => {}
        }
    }
    for o in &then.results {
        if !results.iter().any(|f| f.path == o.path) {
            reasons.push(format!("{} was read when the trace was built, and is not now", from_sidecar(&o.path)));
        }
    }
    if !reasons.is_empty() {
        return Currency { reasons, binding: None, report: None };
    }

    // every binding holds: the recorded result must be what they give
    match check::run_on(cfg, profile, Some(ev)) {
        Err(e) => reasons.push(e),
        Ok(report) => {
            if recorded(&report) != side.report {
                reasons.push(if side.tool != tool {
                    format!("the recorded result is not what this Butterfly ({tool}) computes from the same inputs; it was recorded by {}", from_sidecar(&side.tool))
                } else {
                    "the recorded result is not what its inputs give: the sidecar was edited, or an input changed while it was built".to_string()
                });
            }
            if reasons.is_empty() {
                let binding = Binding { evidence: now, config: ConfigBinding { path: cfg.path.display().to_string(), sha256: cfg.digest() }, inputs, results };
                return Currency { reasons, binding: Some(binding), report: Some(report) };
            }
        }
    }
    Currency { reasons, binding: None, report: None }
}

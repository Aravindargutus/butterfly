// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! A project's object-code MC/DC files (docs/design/object-mcdc-cli-and-viewer.md §3):
//! the `[object_mcdc]` and `[mcdc]` sections of `butterfly.toml`, the
//! decision file, the exclusions file and the approvals file.
//!
//! Every value outside what this milestone supports is refused by name,
//! never ignored: an unknown key, a whole-build scope, a justification
//! category, test-image equivalence.

use crate::campaign::Declared;
use crate::cc::{IntTy, Rel};
use crate::map::{CondSpec, DecisionSpec, Exclusion};
use crate::pairs::Form;
use crate::trace::{sha256_hex, Qualified};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::fmt;

/// A project file that cannot be used, with a stable code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectError {
    pub code: &'static str,
    pub detail: String,
}

impl fmt::Display for ProjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.detail)
    }
}

impl std::error::Error for ProjectError {}

fn err<T>(code: &'static str, detail: impl Into<String>) -> Result<T, ProjectError> {
    Err(ProjectError { code, detail: detail.into() })
}

/// `[object_mcdc]`: where the decision, approvals and exclusions files are,
/// and the build assertion. Paths are relative to `butterfly.toml`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectMcdc {
    pub decisions: String,
    pub opt_level: String,
    pub approvals: String,
    #[serde(default)]
    pub exclusions: Option<String>,
}

/// Which evidence decides `--min-mcdc` (BF-OMCDC-076).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Llvm,
    ObjectTrace,
}

/// The deciding policy, `[mcdc]` (BF-OMCDC-076). Without the section it is
/// [`Policy::default`]: LLVM, as before object-code MC/DC.
#[derive(Clone, Debug, PartialEq)]
pub struct Policy {
    pub source: Source,
    pub form: Form,
    /// Always "declared" in this milestone (§5).
    pub scope: String,
    /// Always empty in this milestone.
    pub justifications: Vec<String>,
    /// Always false in this milestone.
    pub test_image_equivalence: bool,
    /// The percentage the report and viewer judge against, if any (§5).
    pub threshold: Option<f64>,
}

impl Default for Policy {
    fn default() -> Self {
        Policy { source: Source::Llvm, form: Form::Masking, scope: "declared".into(), justifications: Vec::new(), test_image_equivalence: false, threshold: None }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPolicy {
    source: String,
    form: String,
    scope: String,
    #[serde(default)]
    justifications: Vec<String>,
    #[serde(default)]
    test_image_equivalence: bool,
    #[serde(default)]
    threshold: Option<f64>,
}

/// The two sections of `butterfly.toml` (any other section is the rest of
/// Butterfly's and is not read here).
#[derive(Clone, Debug, PartialEq)]
pub struct Sections {
    pub object_mcdc: Option<ObjectMcdc>,
    pub policy: Policy,
    /// Whether the project wrote an `[mcdc]` section (the policy is the
    /// LLVM default when it did not).
    pub policy_given: bool,
}

/// Read `[object_mcdc]` and `[mcdc]` from a `butterfly.toml`.
pub fn read_config(text: &str) -> Result<Sections, ProjectError> {
    let doc: toml::Table = text.parse().map_err(|e| ProjectError { code: "config-invalid", detail: format!("butterfly.toml: {e}") })?;
    let object_mcdc = match doc.get("object_mcdc") {
        None => None,
        Some(v) => Some(v.clone().try_into::<ObjectMcdc>().map_err(|e| ProjectError { code: "config-invalid", detail: format!("[object_mcdc]: {e}") })?),
    };
    if let Some(o) = &object_mcdc {
        if o.opt_level != "0" {
            return err("config-unsupported", format!("[object_mcdc] opt_level = {:?}: only \"0\" is supported", o.opt_level));
        }
    }
    let policy = match doc.get("mcdc") {
        None => Policy::default(),
        Some(v) => {
            let raw: RawPolicy = v.clone().try_into().map_err(|e| ProjectError { code: "config-invalid", detail: format!("[mcdc]: {e}") })?;
            let source = match raw.source.as_str() {
                "llvm" => Source::Llvm,
                "object-trace" => Source::ObjectTrace,
                other => return err("config-invalid", format!("[mcdc] source = {other:?}: \"llvm\" or \"object-trace\"")),
            };
            let form = match raw.form.as_str() {
                "masking" => Form::Masking,
                "unique-cause" => Form::UniqueCause,
                other => return err("config-invalid", format!("[mcdc] form = {other:?}: \"masking\" or \"unique-cause\"")),
            };
            match raw.scope.as_str() {
                "declared" => {}
                "build" => {
                    return err(
                        "config-unsupported",
                        "[mcdc] scope = \"build\" needs the inventory to be reconciled against the build (BF-OMCDC-008), which this version cannot do",
                    )
                }
                other => return err("config-invalid", format!("[mcdc] scope = {other:?}: \"declared\"")),
            }
            if !raw.justifications.is_empty() {
                return err("config-unsupported", format!("[mcdc] justifications = {:?}: no justification category may contribute in this version", raw.justifications));
            }
            if raw.test_image_equivalence {
                return err("config-unsupported", "[mcdc] test_image_equivalence = true: the test-image route is not supported");
            }
            if let Some(t) = raw.threshold {
                if !(0.0..=100.0).contains(&t) || t.is_nan() {
                    return err("config-invalid", format!("[mcdc] threshold = {t}: a percentage from 0 to 100"));
                }
            }
            if source == Source::ObjectTrace && object_mcdc.is_none() {
                return err("config-invalid", "[mcdc] source = \"object-trace\" needs an [object_mcdc] section");
            }
            Policy { source, form, scope: raw.scope, justifications: raw.justifications, test_image_equivalence: false, threshold: raw.threshold }
        }
    };
    Ok(Sections { object_mcdc, policy, policy_given: doc.contains_key("mcdc") })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDecisions {
    #[serde(default)]
    decision: Vec<RawDecision>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDecision {
    id: String,
    file: String,
    text: String,
    #[serde(default)]
    condition: Vec<RawCondition>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCondition {
    line: u32,
    cols: [u32; 2],
    #[serde(rename = "type")]
    ty: String,
    rel: String,
    k: toml::Value,
}

fn int_ty(name: &str) -> Option<IntTy> {
    let (signed, bits) = match name {
        "bool" => return Some(IntTy::BOOL),
        "i8" => (true, 8),
        "i16" => (true, 16),
        "i32" => (true, 32),
        "i64" => (true, 64),
        "u8" => (false, 8),
        "u16" => (false, 16),
        "u32" => (false, 32),
        "u64" => (false, 64),
        _ => return None,
    };
    Some(IntTy { bits, signed })
}

fn rel(name: &str) -> Option<Rel> {
    Some(match name {
        "<" => Rel::Lt,
        "<=" => Rel::Le,
        ">" => Rel::Gt,
        ">=" => Rel::Ge,
        "==" => Rel::Eq,
        "!=" => Rel::Ne,
        _ => return None,
    })
}

/// A constant as the mapper takes it: its bit pattern in `ty`. A TOML
/// integer, or a decimal string for a `u64` above `i64::MAX`.
fn constant(id: &str, n: usize, ty: IntTy, k: &toml::Value) -> Result<u64, ProjectError> {
    let bad = |why: String| ProjectError { code: "decision-invalid", detail: format!("decision {id}, condition {}: {why}", n + 1) };
    let value: i128 = match k {
        toml::Value::Integer(i) => i128::from(*i),
        toml::Value::String(s) => s.parse::<u64>().map(i128::from).map_err(|_| bad(format!("k = {s:?} is not a decimal unsigned integer")))?,
        other => return Err(bad(format!("k = {other}: an integer, or a decimal string for a u64 above {}", i64::MAX))),
    };
    let (lo, hi): (i128, i128) = if ty == IntTy::BOOL {
        (0, 1)
    } else if ty.signed {
        (-(1i128 << (ty.bits - 1)), (1i128 << (ty.bits - 1)) - 1)
    } else {
        (0, (1i128 << ty.bits) - 1)
    };
    if value < lo || value > hi {
        return Err(bad(format!("k = {value} is outside {lo}..={hi}")));
    }
    let mask: u128 = if ty.bits == 64 { u128::from(u64::MAX) } else { (1u128 << ty.bits) - 1 };
    Ok(((value as u128) & mask) as u64)
}

/// Read a decision file (§3.2). Refused, by name, before any mapping:
/// a duplicate id; a text whose leaves are not `a`, `b`, … in order of
/// appearance, or whose leaf count is not the condition count; a column
/// span that is empty, starts at 0 or overlaps another on its line; an
/// unknown type or relation; a constant out of range for its type.
pub fn read_decisions(text: &str) -> Result<Vec<Declared>, ProjectError> {
    let raw: RawDecisions = toml::from_str(text).map_err(|e| ProjectError { code: "decision-invalid", detail: format!("the decision file: {e}") })?;
    let mut ids = BTreeSet::new();
    let mut out = Vec::new();
    for d in raw.decision {
        if !ids.insert(d.id.clone()) {
            return err("decision-duplicate", format!("decision {} is declared twice", d.id));
        }
        let tree = crate::decision::parse(&d.text).map_err(|e| ProjectError { code: "decision-invalid", detail: format!("decision {}: text {:?}: {e}", d.id, d.text) })?;
        let mut seen = Vec::new();
        for ch in d.text.chars().filter(|c| c.is_ascii_lowercase()) {
            if !seen.contains(&ch) {
                seen.push(ch);
            }
        }
        if seen.iter().enumerate().any(|(i, &c)| c != (b'a' + i as u8) as char) {
            return err("decision-invalid", format!("decision {}: text {:?} names its leaves {:?}; they must be a, b, c, … in order of appearance", d.id, d.text, seen));
        }
        if tree.conditions != d.condition.len() {
            return err("decision-leaf-count", format!("decision {}: text {:?} has {} leaves and {} conditions", d.id, d.text, tree.conditions, d.condition.len()));
        }
        let mut conds = Vec::new();
        for (n, c) in d.condition.iter().enumerate() {
            let [from, to] = c.cols;
            // An end at u32::MAX names no column a line has, and the span
            // after it would not be representable (review of 0440d16).
            if from == 0 || to < from || to == u32::MAX {
                return err("decision-invalid", format!("decision {}, condition {}: cols [{from}, {to}] are not a 1-based inclusive byte span", d.id, n + 1));
            }
            let ty = int_ty(&c.ty).ok_or_else(|| ProjectError {
                code: "decision-invalid",
                detail: format!("decision {}, condition {}: type {:?} is not one of bool i8 i16 i32 i64 u8 u16 u32 u64", d.id, n + 1, c.ty),
            })?;
            let r = rel(&c.rel).ok_or_else(|| ProjectError {
                code: "decision-invalid",
                detail: format!("decision {}, condition {}: rel {:?} is not one of < <= > >= == !=", d.id, n + 1, c.rel),
            })?;
            if ty == IntTy::BOOL && !matches!(r, Rel::Eq | Rel::Ne) {
                return err("decision-invalid", format!("decision {}, condition {}: a bool is compared with == or != only", d.id, n + 1));
            }
            let k = constant(&d.id, n, ty, &c.k)?;
            conds.push(CondSpec { line: c.line, cols: (from, to), ty, rel: r, k });
        }
        for (i, a) in conds.iter().enumerate() {
            if let Some((j, _)) = conds.iter().enumerate().skip(i + 1).find(|(_, b)| b.line == a.line && a.cols.0 <= b.cols.1 && b.cols.0 <= a.cols.1) {
                return err("decision-overlap", format!("decision {}: conditions {} and {} overlap on line {}", d.id, i + 1, j + 1, a.line));
            }
        }
        out.push(Declared { file: d.file, spec: DecisionSpec { copy: d.id, text: d.text, conds } });
    }
    Ok(out)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawExclusions {
    #[serde(default)]
    exclusion: Vec<RawExclusion>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawExclusion {
    addr: String,
    len: u64,
    sha256: String,
    reason: String,
    evidence: String,
    author: String,
    reviewer: String,
    date: String,
}

/// An exclusion's identity: the SHA-256 of its canonical form (§4.5).
pub fn exclusion_identity(e: &Exclusion) -> String {
    let canonical = serde_json::json!({
        "addr": format!("{:#x}", e.addr), "len": e.len, "sha256": e.sha256, "reason": e.reason,
        "evidence": e.evidence, "author": e.author, "reviewer": e.reviewer, "date": e.date,
    });
    sha256_hex(canonical.to_string().as_bytes())
}

/// Read an exclusions file: `[[exclusion]]` entries with `addr` as a hex
/// string. Their binding to the ELF and their fields are checked when a
/// decision is mapped (`map::Exclusion`); here, only their form. Returns
/// each with its identity, in file order.
pub fn read_exclusions(text: &str) -> Result<Vec<(String, Exclusion)>, ProjectError> {
    let raw: RawExclusions = toml::from_str(text).map_err(|e| ProjectError { code: "exclusion-invalid", detail: format!("the exclusions file: {e}") })?;
    let mut out: Vec<(String, Exclusion)> = Vec::new();
    for x in raw.exclusion {
        let addr = u64::from_str_radix(x.addr.trim_start_matches("0x"), 16)
            .map_err(|_| ProjectError { code: "exclusion-invalid", detail: format!("addr {:?} is not a hex address", x.addr) })?;
        let e = Exclusion { addr, len: x.len, sha256: x.sha256, reason: x.reason, evidence: x.evidence, author: x.author, reviewer: x.reviewer, date: x.date };
        let id = exclusion_identity(&e);
        if out.iter().any(|(i, _)| *i == id) {
            return err("exclusion-invalid", format!("the exclusion at {addr:#x} is listed twice"));
        }
        out.push((id, e));
    }
    Ok(out)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawApprovals {
    #[serde(default)]
    qualified: Vec<RawQualified>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawQualified {
    name: String,
    qemu_version: String,
    qemu_sha256: String,
    machine: String,
    cpu: String,
    options: String,
    plugin_api: u32,
    plugin_sha256: String,
}

/// Read an approvals file: `[[qualified]]` entries, each complete and with
/// a name of its own. An empty file is no approval at all.
pub fn read_approvals(text: &str) -> Result<Vec<Qualified>, ProjectError> {
    let raw: RawApprovals = toml::from_str(text).map_err(|e| ProjectError { code: "approval-invalid", detail: format!("the approvals file: {e}") })?;
    let mut out: Vec<Qualified> = Vec::new();
    for q in raw.qualified {
        if out.iter().any(|o| o.name == q.name) {
            return err("approval-invalid", format!("the approval {:?} is listed twice", q.name));
        }
        let entry = Qualified {
            name: q.name,
            qemu_version: q.qemu_version,
            qemu_sha256: q.qemu_sha256,
            machine: q.machine,
            cpu: q.cpu,
            options: q.options,
            plugin_api: q.plugin_api,
            plugin_sha256: q.plugin_sha256,
        };
        if !entry.is_complete() {
            return err(
                "approval-invalid",
                format!("the approval {:?} is incomplete: it needs both SHA-256 digests, the machine, the CPU, the QEMU version and plugin API 6 or later", entry.name),
            );
        }
        out.push(entry);
    }
    Ok(out)
}

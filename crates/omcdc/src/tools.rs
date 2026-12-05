// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! What the `butterfly omcdc` commands share with ingest and replay
//! (docs/design/object-mcdc-cli-and-viewer.md §2, §4.1): the trace plugin's
//! source and build, the runner line, the decoder's identity, and the
//! campaign record.

use crate::campaign::{CampaignMapping, Outcome};
use crate::elf::FlightElf;
use crate::map::BuildRecord;
use crate::project::exclusion_identity;
use crate::reconstruct::Plan;
use crate::trace::sha256_hex;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The trace plugin's source, as this build of Butterfly carries it.
pub const PLUGIN_SOURCE: &str = include_str!("../plugin/butterfly_cond_trace.c");

/// The plugin's file name inside an evidence folder.
pub const PLUGIN_FILE: &str = "bct";
/// The plan's file name inside an evidence folder.
pub const PLAN_FILE: &str = "plan.txt";
/// The campaign record's file name inside an evidence folder.
pub const CAMPAIGN_FILE: &str = "campaign.json";

/// The QEMU options of the runner line besides the machine, CPU, kernel and
/// plugin: Monarch's channel is the serial port, and no user configuration
/// file is read (BF-OMCDC-060).
pub const RUNNER_OPTIONS: &str = "-no-user-config -nodefaults -display none -monitor none -serial stdio -no-reboot";

/// Build the trace plugin from [`PLUGIN_SOURCE`] as the shared object `out`,
/// with `cc`, glib from `pkg-config`, and `qemu-plugin.h` from `includes`
/// (or the usual install places when empty).
pub fn build_plugin(out: &Path, includes: &[PathBuf]) -> Result<(), String> {
    let dir = out.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    // The source is compiled from a folder of its own, created new, so no
    // file beside the output is ever written or removed (review of 4566559).
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let work = std::env::temp_dir().join(format!("butterfly-plugin-{}-{nanos}", std::process::id()));
    std::fs::create_dir(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let src = work.join("butterfly_cond_trace.c");
    std::fs::write(&src, PLUGIN_SOURCE).map_err(|e| format!("{}: {e}", src.display()))?;
    let flags = |a: &str| -> Result<Vec<String>, String> {
        let o = Command::new("pkg-config").args([a, "glib-2.0"]).output().map_err(|e| format!("pkg-config: {e}"))?;
        if !o.status.success() {
            return Err(format!("pkg-config {a} glib-2.0 failed: {}", String::from_utf8_lossy(&o.stderr).trim()));
        }
        Ok(String::from_utf8_lossy(&o.stdout).split_whitespace().map(str::to_owned).collect())
    };
    let mut cc = Command::new("cc");
    cc.args(["-shared", "-fPIC", "-O2"]).args(flags("--cflags")?);
    let defaults = [PathBuf::from("/opt/homebrew/include"), PathBuf::from("/usr/local/include"), PathBuf::from("/usr/include/qemu")];
    for inc in if includes.is_empty() { &defaults[..] } else { includes } {
        cc.arg(format!("-I{}", inc.display()));
    }
    cc.arg(&src).arg("-o").arg(out).args(flags("--libs")?);
    if cfg!(target_os = "macos") {
        cc.args(["-undefined", "dynamic_lookup"]);
    }
    let o = cc.output().map_err(|e| format!("cc: {e}"));
    let _ = std::fs::remove_dir_all(&work);
    let o = o?;
    if !o.status.success() {
        return Err(format!("building the plugin failed:\n{}", String::from_utf8_lossy(&o.stderr)));
    }
    Ok(())
}

/// `llvm-objdump` from the active Rust toolchain's `llvm-tools`.
pub fn default_objdump() -> Option<PathBuf> {
    let out = |args: &[&str]| Command::new("rustc").args(args).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let host = out(&["-vV"])?.lines().find_map(|l| l.strip_prefix("host: ").map(str::to_owned))?;
    let p = PathBuf::from(out(&["--print", "sysroot"])?.trim()).join("lib/rustlib").join(host).join("bin").join("llvm-objdump");
    p.is_file().then_some(p)
}

/// The decoder a mapping was made with: its version line and its file's
/// SHA-256. Mapping again needs the same one (§4.4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decoder {
    pub version: String,
    pub sha256: String,
}

impl Decoder {
    pub fn of(objdump: &Path) -> Result<Decoder, String> {
        let bytes = std::fs::read(objdump).map_err(|e| format!("{}: {e}", objdump.display()))?;
        let o = Command::new(objdump).arg("--version").output().map_err(|e| format!("{}: {e}", objdump.display()))?;
        let text = String::from_utf8_lossy(&o.stdout);
        let version = text.lines().map(str::trim).find(|l| l.contains("LLVM version")).ok_or_else(|| format!("{} --version names no LLVM version", objdump.display()))?.to_string();
        Ok(Decoder { version, sha256: sha256_hex(&bytes) })
    }
}

/// The `--target-runner` value for a campaign: every path through Monarch's
/// placeholders, so a path with a space is never split (§2).
pub fn runner_line(plan: &Plan, elf: &FlightElf, machine: &str, cpu: &str) -> Result<String, String> {
    let region = plan.image.as_ref().ok_or("the plan names no image")?;
    let boundary = plan.boundary.ok_or("the plan names no test boundary")?;
    let mut plugin = format!(
        "{{evidence}}/{PLUGIN_FILE},plan={{evidence}}/{PLAN_FILE},boundary={boundary:x},text={:x}:{},out={{evidence}}/{{invocation}}-{{ordinal}}.trace,run={{invocation}}-{{ordinal}}",
        region.addr, region.len
    );
    for s in elf.segments() {
        plugin.push_str(&format!(",seg={:x}:{}", s.addr, s.len));
    }
    Ok(format!("qemu-system-aarch64 -M {machine} -cpu {cpu} {RUNNER_OPTIONS} -kernel {{image}} -plugin {plugin}"))
}

/// One declared decision in a campaign record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclaredRecord {
    pub id: String,
    pub conditions: usize,
    /// The decision's own plan's digest, when it mapped.
    pub plan_sha256: Option<String>,
    /// The identities of the exclusions its inventory relied on (§4.5).
    pub relied_on: Vec<String>,
    /// Why it was refused, when it was.
    pub refused: Option<Refusal>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Refusal {
    pub code: String,
    pub detail: String,
}

/// `campaign.json` (§4.1): the pinned inputs of a campaign and what mapping
/// made of them. Ingest maps again and requires an equal record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CampaignRecord {
    pub schema: String,
    pub elf_sha256: String,
    pub decisions_sha256: String,
    /// The exclusions file's digest and its exclusions' identities, if any.
    pub exclusions_sha256: Option<String>,
    pub exclusions: Vec<String>,
    pub opt_level: String,
    pub decoder: Decoder,
    pub declared: Vec<DeclaredRecord>,
    /// The digest of `declared`, the declared set (§5).
    pub declared_set_sha256: String,
    pub plan_sha256: String,
}

pub const CAMPAIGN_SCHEMA: &str = "butterfly-omcdc-campaign/1";

impl CampaignRecord {
    /// The record of `campaign`, mapped from `elf` under `build` with
    /// `decoder`, from the decision file's bytes and the exclusions file's
    /// bytes (if any).
    pub fn of(campaign: &CampaignMapping, elf: &FlightElf, decisions: &[u8], exclusions: Option<&[u8]>, build: &BuildRecord, decoder: &Decoder) -> Result<CampaignRecord, String> {
        let excluded_ids = match exclusions {
            None => Vec::new(),
            Some(bytes) => {
                let text = std::str::from_utf8(bytes).map_err(|_| "the exclusions file is not UTF-8".to_string())?;
                crate::project::read_exclusions(text).map_err(|e| e.to_string())?.into_iter().map(|(id, _)| id).collect()
            }
        };
        let declared: Vec<DeclaredRecord> = campaign
            .decisions()
            .map(|(id, conditions, outcome)| match outcome {
                Outcome::Mapped(m) => DeclaredRecord {
                    id: id.to_string(),
                    conditions,
                    plan_sha256: Some(m.plan().digest()),
                    relied_on: m.relied_on().iter().map(exclusion_identity).collect(),
                    refused: None,
                },
                Outcome::Refused(r) => DeclaredRecord {
                    id: id.to_string(),
                    conditions,
                    plan_sha256: None,
                    relied_on: Vec::new(),
                    refused: Some(Refusal { code: r.code.to_string(), detail: r.detail.clone() }),
                },
            })
            .collect();
        let declared_set_sha256 = sha256_hex(serde_json::to_string(&declared).map_err(|e| e.to_string())?.as_bytes());
        Ok(CampaignRecord {
            schema: CAMPAIGN_SCHEMA.into(),
            elf_sha256: elf.digest().to_string(),
            decisions_sha256: sha256_hex(decisions),
            exclusions_sha256: exclusions.map(sha256_hex),
            exclusions: excluded_ids,
            opt_level: build.opt_level.clone(),
            decoder: decoder.clone(),
            declared,
            declared_set_sha256,
            plan_sha256: campaign.plan().digest(),
        })
    }

    /// The record's bytes: pretty JSON, one trailing line feed.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut v = serde_json::to_vec_pretty(self).expect("a campaign record serializes");
        v.push(b'\n');
        v
    }

    pub fn read(bytes: &[u8]) -> Result<CampaignRecord, String> {
        let r: CampaignRecord = serde_json::from_slice(bytes).map_err(|e| format!("campaign.json: {e}"))?;
        if r.schema != CAMPAIGN_SCHEMA {
            return Err(format!("campaign.json: schema {:?}, not {CAMPAIGN_SCHEMA}", r.schema));
        }
        Ok(r)
    }
}

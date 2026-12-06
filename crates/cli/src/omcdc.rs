// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `butterfly omcdc`: build the trace plugin, plan a campaign, and show the
//! configuration a run recorded (docs/design/object-mcdc-cli-and-viewer.md §2).

use anyhow::{anyhow, bail, Context, Result};
use butterfly_omcdc::campaign::{CampaignMapping, Outcome};
use butterfly_omcdc::elf::FlightElf;
use butterfly_omcdc::map::BuildRecord;
use butterfly_omcdc::monarch::{Evidence, MANIFEST};
use butterfly_omcdc::project::{read_config, read_decisions, read_exclusions};
use butterfly_omcdc::tools::{self, CampaignRecord, Decoder, CAMPAIGN_FILE, PLAN_FILE, PLUGIN_FILE};
use butterfly_omcdc::trace::{loaded_code_sha256, max_trace_bytes, read_within};
use clap::Subcommand;
use std::path::{Path, PathBuf};

#[derive(Subcommand)]
pub enum OmcdcCmd {
    /// Build the QEMU trace plugin once, to a path you keep: an approval
    /// names its digest, which a rebuild changes.
    Plugin {
        /// Where to write the plugin.
        #[arg(long)]
        out: PathBuf,
        /// Directory holding qemu-plugin.h (repeatable; default: the usual install places).
        #[arg(long = "qemu-include")]
        include: Vec<PathBuf>,
    },
    /// Map the declared decisions of a flight ELF and prepare a campaign
    /// folder for `monarch --evidence`.
    Plan {
        /// The flight ELF Monarch will run.
        #[arg(long)]
        image: PathBuf,
        /// The project configuration (butterfly.toml) with [object_mcdc].
        #[arg(long)]
        config: PathBuf,
        /// The plugin built by `butterfly omcdc plugin`.
        #[arg(long)]
        plugin: PathBuf,
        /// The evidence folder to create (empty or absent).
        #[arg(long)]
        out: PathBuf,
        /// Where to write the --target-runner value (outside the evidence folder).
        #[arg(long = "runner-file")]
        runner_file: PathBuf,
        /// llvm-objdump (default: the Rust toolchain's llvm-tools).
        #[arg(long)]
        objdump: Option<PathBuf>,
        /// QEMU machine.
        #[arg(long, default_value = "virt")]
        machine: String,
        /// QEMU CPU.
        #[arg(long, default_value = "cortex-a57")]
        cpu: String,
    },
    /// Re-derive an evidence file's object-code MC/DC from its archive alone,
    /// and require the very bytes, witnesses and fraction it holds.
    Replay {
        /// The evidence file (its archive is `<evidence>.archive` beside it).
        evidence: PathBuf,
        /// The archive, when it is elsewhere.
        #[arg(long)]
        archive: Option<PathBuf>,
        /// llvm-objdump: the one the campaign was mapped with (default: the
        /// Rust toolchain's llvm-tools).
        #[arg(long)]
        objdump: Option<PathBuf>,
    },
    /// Print the configuration a campaign's traces recorded, as an approval
    /// entry to review. It approves nothing: a reviewer adds it to the
    /// approvals file.
    Configuration {
        /// The campaign's evidence folder, after the Monarch run.
        dir: PathBuf,
        /// The QEMU binary the run used: its digest must be the recorded one.
        #[arg(long)]
        qemu: PathBuf,
        /// The name to give the entry.
        #[arg(long)]
        name: String,
    },
}

pub fn run(cmd: OmcdcCmd) -> Result<()> {
    match cmd {
        OmcdcCmd::Plugin { out, include } => {
            tools::build_plugin(&out, &include).map_err(|e| anyhow!(e))?;
            let digest = loaded_code_sha256(&out).map_err(|e| anyhow!("{}: {e}", out.display()))?;
            println!("plugin: wrote {} (loaded-code SHA-256 {digest})", out.display());
            Ok(())
        }
        OmcdcCmd::Plan { image, config, plugin, out, runner_file, objdump, machine, cpu } => plan(&image, &config, &plugin, &out, &runner_file, objdump, &machine, &cpu),
        OmcdcCmd::Configuration { dir, qemu, name } => configuration(&dir, &qemu, &name),
        OmcdcCmd::Replay { evidence, archive, objdump } => replay(&evidence, archive, objdump),
    }
}

/// A path relative to the configuration file's folder.
fn beside(config: &Path, rel: &str) -> PathBuf {
    config.parent().unwrap_or(Path::new(".")).join(rel)
}

#[allow(clippy::too_many_arguments)]
fn plan(image: &Path, config: &Path, plugin: &Path, out: &Path, runner_file: &Path, objdump: Option<PathBuf>, machine: &str, cpu: &str) -> Result<()> {
    // QEMU splits -plugin arguments at commas, and {image} and {evidence}
    // are expanded inside them.
    for (what, p) in [("--out", out), ("--image", image)] {
        if p.to_string_lossy().contains(',') {
            bail!("omcdc plan: the {what} path {} contains a comma, which QEMU's -plugin option would split; use a path without one", p.display());
        }
    }
    if out.exists() && std::fs::read_dir(out).with_context(|| out.display().to_string())?.next().is_some() {
        bail!("omcdc plan: {} is not empty: Monarch seals every file in the evidence folder, so it must start empty", out.display());
    }
    let sections = read_config(&std::fs::read_to_string(config).with_context(|| config.display().to_string())?)?;
    let om = sections.object_mcdc.ok_or_else(|| anyhow!("omcdc plan: {} has no [object_mcdc] section", config.display()))?;
    let decisions_path = beside(config, &om.decisions);
    let decisions_bytes = std::fs::read(&decisions_path).with_context(|| decisions_path.display().to_string())?;
    let declared = read_decisions(std::str::from_utf8(&decisions_bytes).context("the decision file is not UTF-8")?)?;
    let exclusions_bytes = match &om.exclusions {
        None => None,
        Some(p) => {
            let p = beside(config, p);
            Some(std::fs::read(&p).with_context(|| p.display().to_string())?)
        }
    };
    let excluded: Vec<_> = match &exclusions_bytes {
        None => Vec::new(),
        Some(b) => read_exclusions(std::str::from_utf8(b).context("the exclusions file is not UTF-8")?)?.into_iter().map(|(_, e)| e).collect(),
    };
    // The runner file is an output: never one of the inputs, never inside
    // the evidence folder Monarch will seal (review of 4566559).
    let runner_at = runner_file
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()
        .with_context(|| format!("the folder of {}", runner_file.display()))?
        .join(runner_file.file_name().ok_or_else(|| anyhow!("--runner-file names no file"))?);
    let mut inputs = vec![image.to_path_buf(), config.to_path_buf(), plugin.to_path_buf(), decisions_path.clone(), beside(config, &om.approvals)];
    if let Some(e) = &om.exclusions {
        inputs.push(beside(config, e));
    }
    // By file identity as well as by resolved path (review of 8c0fbef): a
    // hard link to an input is the input under another name.
    use std::os::unix::fs::MetadataExt;
    let existing = std::fs::symlink_metadata(&runner_at).ok();
    if let Some(m) = &existing {
        if !m.file_type().is_file() {
            bail!("omcdc plan: --runner-file {} is a link or not a regular file: the runner line is written only to a file of its own", runner_file.display());
        }
    }
    for i in &inputs {
        let same_path = i.canonicalize().is_ok_and(|c| c == runner_at);
        let same_file = existing.as_ref().is_some_and(|r| std::fs::metadata(i).is_ok_and(|m| m.dev() == r.dev() && m.ino() == r.ino()));
        if same_path || same_file {
            bail!("omcdc plan: --runner-file {} is one of the plan's inputs ({})", runner_file.display(), i.display());
        }
    }
    let out_at = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()
        .with_context(|| format!("the folder of {}", out.display()))?
        .join(out.file_name().ok_or_else(|| anyhow!("--out names no folder"))?);
    // Judged on the folder's own name: `link/` would have the system follow
    // the link before saying what it is (review of 0440d16).
    if std::fs::symlink_metadata(&out_at).is_ok_and(|m| m.file_type().is_symlink()) {
        bail!("omcdc plan: --out {} is a link: the evidence folder is a folder of its own", out.display());
    }
    if runner_at.starts_with(&out_at) {
        bail!("omcdc plan: --runner-file {} is inside the evidence folder, which Monarch seals: put it beside the folder", runner_file.display());
    }
    let objdump = objdump.or_else(tools::default_objdump).ok_or_else(|| anyhow!("omcdc plan: no llvm-objdump (install the llvm-tools component, or pass --objdump)"))?;
    let decoder = Decoder::of(&objdump).map_err(|e| anyhow!(e))?;
    let bytes = std::fs::read(image).with_context(|| image.display().to_string())?;
    let elf = FlightElf::parse(&bytes).map_err(|e| anyhow!("{}: {e}", image.display()))?;
    let build = BuildRecord { opt_level: om.opt_level.clone() };
    let campaign = CampaignMapping::map(&elf, &objdump, &build, &declared, &excluded).map_err(|r| anyhow!("omcdc plan: {} ({})", r.detail, r.code))?;
    let mut mapped = 0;
    for (id, n, outcome) in campaign.decisions() {
        match outcome {
            Outcome::Mapped(m) => {
                mapped += 1;
                let rests = if m.relied_on().is_empty() { String::new() } else { format!("; rests on {} exclusion(s)", m.relied_on().len()) };
                println!("plan: {id}: mapped, {n} conditions, {} compiled copies{rests}", m.plan().copies[id].len());
            }
            Outcome::Refused(r) => println!("plan: {id}: refused ({}), {n} conditions kept in the declared set: {}", r.code, r.detail),
        }
    }
    if mapped == 0 {
        bail!("omcdc plan: no declared decision mapped, so there is nothing to trace");
    }
    let record = CampaignRecord::of(&campaign, &elf, &decisions_bytes, exclusions_bytes.as_deref(), &build, &decoder).map_err(|e| anyhow!(e))?;
    let runner = tools::runner_line(campaign.plan(), &elf, machine, cpu).map_err(|e| anyhow!(e))?;
    std::fs::create_dir_all(out).with_context(|| out.display().to_string())?;
    std::fs::copy(plugin, out.join(PLUGIN_FILE)).with_context(|| format!("copying {}", plugin.display()))?;
    std::fs::write(out.join(PLAN_FILE), campaign.plan().file_text())?;
    std::fs::write(out.join(CAMPAIGN_FILE), record.to_bytes())?;
    // Published by rename, never by truncating what is at the name: an
    // existing file's other names keep their bytes.
    butterfly_ingest::fsauth::write_atomic(&runner_at, format!("{runner}\n").as_bytes()).with_context(|| runner_file.display().to_string())?;
    println!("plan: wrote {PLUGIN_FILE}, {PLAN_FILE} and {CAMPAIGN_FILE} in {}; declared set {}", out.display(), record.declared_set_sha256);
    println!("plan: the --target-runner value is in {}:", runner_file.display());
    println!("{runner}");
    Ok(())
}

fn configuration(dir: &Path, qemu: &Path, name: &str) -> Result<()> {
    let manifest = std::fs::read(dir.join(MANIFEST)).with_context(|| format!("{}: no {MANIFEST}: run Monarch with --evidence first", dir.display()))?;
    let evidence = Evidence::read(&manifest).map_err(|e| anyhow!(e.0))?;
    let limit = max_trace_bytes().map_err(|e| anyhow!(e.to_string()))?;
    let mut seen: Option<(String, String, String, String, String, u32)> = None;
    for f in evidence.files.iter().filter(|f| f.name.ends_with(".trace")) {
        let bytes = butterfly_ingest::object_mcdc::read_nofollow(&dir.join(&f.name))?;
        // Only the traces the manifest sealed, as it sealed them.
        if bytes.len() as u64 != f.bytes || butterfly_omcdc::trace::sha256_hex(&bytes) != f.sha256 {
            bail!("omcdc configuration: {} is not the trace the Monarch manifest sealed", f.name);
        }
        let h = read_within(&bytes, limit).map_err(|e| anyhow!("{}: {e}", f.name))?.header;
        let this = (h.qemu_sha256, h.plugin_sha256, h.machine, h.cpu, h.options, h.plugin_api);
        match &seen {
            None => seen = Some(this),
            Some(s) if *s != this => bail!("omcdc configuration: {} recorded another configuration than the other traces", f.name),
            Some(_) => {}
        }
    }
    let (qemu_sha256, plugin_sha256, machine, cpu, options, plugin_api) = seen.ok_or_else(|| anyhow!("omcdc configuration: the manifest lists no trace"))?;
    let measured = loaded_code_sha256(qemu).map_err(|e| anyhow!("{}: {e}", qemu.display()))?;
    if measured != qemu_sha256 {
        bail!("omcdc configuration: {} is not the QEMU the run measured ({measured}, the traces recorded {qemu_sha256})", qemu.display());
    }
    let out = std::process::Command::new(qemu).arg("--version").output().with_context(|| qemu.display().to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    let version = text
        .lines()
        .find_map(|l| l.strip_prefix("QEMU emulator version "))
        .map(|v| v.split_whitespace().next().unwrap_or(v).to_string())
        .ok_or_else(|| anyhow!("{} --version names no version", qemu.display()))?;
    println!("# The configuration this campaign recorded, as an approval entry. It approves");
    println!("# nothing by itself: review it, then add it to the approvals file.");
    println!("[[qualified]]");
    println!("name = {name:?}");
    println!("qemu_version = {version:?}");
    println!("qemu_sha256 = {qemu_sha256:?}");
    println!("machine = {machine:?}");
    println!("cpu = {cpu:?}");
    println!("options = {options:?}");
    println!("plugin_api = {plugin_api}");
    println!("plugin_sha256 = {plugin_sha256:?}");
    Ok(())
}

fn replay(evidence: &Path, archive: Option<PathBuf>, objdump: Option<PathBuf>) -> Result<()> {
    let text = std::fs::read_to_string(evidence).with_context(|| evidence.display().to_string())?;
    let ev: butterfly_model::Evidence = serde_json::from_str(&text).with_context(|| format!("{} is not a butterfly evidence file", evidence.display()))?;
    ev.validate().map_err(|e| anyhow!("{}: inconsistent evidence — {e}", evidence.display()))?;
    let stored = ev.object_mcdc.as_ref().ok_or_else(|| anyhow!("{} holds no object-code MC/DC", evidence.display()))?;
    if stored.campaign.archive_index_sha256.is_empty() {
        bail!("omcdc replay: {} names no archive index (it was written before the index was recorded): ingest the campaign again to replay it", evidence.display());
    }
    let archive = archive.unwrap_or_else(|| evidence.with_extension("archive"));
    let inputs = butterfly_ingest::object_mcdc::read_archive(&archive, &stored.campaign.archive_index_sha256).with_context(|| format!("the archive {}", archive.display()))?;
    let objdump = objdump.or_else(tools::default_objdump).ok_or_else(|| anyhow!("omcdc replay: no llvm-objdump (pass --objdump)"))?;
    let again = butterfly_ingest::object_mcdc::collect(&inputs, &objdump)?;
    let (a, b) = (serde_json::to_value(stored)?, serde_json::to_value(&again)?);
    if a != b {
        let keys: Vec<String> = a.as_object().into_iter().flat_map(|o| o.keys()).filter(|k| a.get(k.as_str()) != b.get(k.as_str())).cloned().collect();
        bail!("omcdc replay: the archive does not give the object-code MC/DC this evidence holds (differs in: {})", keys.join(", "));
    }
    let d = &again.deciding;
    println!(
        "replay: object-trace part reproduced from {}: {} decision(s), {} witness pair(s)",
        archive.display(),
        again.decisions.len(),
        again.decisions.iter().flat_map(|x| x.copies.iter()).flat_map(|c| c.witnesses.iter()).filter(|w| w.pair.is_some()).count()
    );
    match (stored.policy.source.as_str(), &d.unknown) {
        ("object-trace", None) => println!("replay: deciding fraction reproduced: {}/{} ({}, declared set)", d.numerator, d.denominator, stored.policy.form),
        ("object-trace", Some(why)) => println!("replay: no fraction is attested, as stored: {why}"),
        _ => println!("replay: the deciding (LLVM) fraction was not replayed: its inputs are not archived"),
    }
    Ok(())
}

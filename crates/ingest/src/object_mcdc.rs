// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `ingest --object-mcdc`: a Monarch campaign's object-code MC/DC into the
//! evidence (docs/design/object-mcdc-cli-and-viewer.md §4.4-§7).
//!
//! [`collect`] works on bytes, never paths, so `butterfly omcdc replay`
//! re-derives the same section from the archive alone (§7.3).

use butterfly_model::object_mcdc as m;
use butterfly_omcdc::campaign::{CampaignMapping, Outcome};
use butterfly_omcdc::elf::FlightElf;
use butterfly_omcdc::map::BuildRecord;
use butterfly_omcdc::monarch::{bind_listing_trace, bind_monarch, Evidence as Manifest, MANIFEST};
use butterfly_omcdc::pairs::{EvalId, Form};
use butterfly_omcdc::project::{exclusion_identity, read_approvals, read_config, read_decisions, read_exclusions, Source};
use butterfly_omcdc::reconstruct::{reconstruct, CheckState, Role};
use butterfly_omcdc::tools::{CampaignRecord, Decoder, CAMPAIGN_FILE, PLAN_FILE};
use butterfly_omcdc::trace::{sha256_hex, Bound, Qualified};
use std::collections::BTreeMap;
use std::path::Path;

/// Everything a campaign's object-code MC/DC is derived from, as bytes.
pub struct Inputs {
    /// The evidence folder's manifest and the replay inputs it seals, by
    /// name ([`replay_names`]): never the plugin or another sealed file.
    pub folder: BTreeMap<String, Vec<u8>>,
    /// The names of files in the folder the manifest does not list: reported,
    /// never read or archived.
    pub extra_names: Vec<String>,
    pub results: Vec<u8>,
    /// `butterfly.toml`'s `[object_mcdc]` and `[mcdc]` sections, as TOML.
    pub sections: String,
    pub decisions: Vec<u8>,
    pub exclusions: Option<Vec<u8>>,
    pub approvals: Vec<u8>,
    /// The flight ELF: the object of this ingest whose digest the campaign
    /// pins (none: no object of this ingest is the campaign's ELF).
    pub image: Option<Vec<u8>>,
    /// The rustc invocations `butterfly-rustc-record` recorded for the build
    /// (`--rustc-args`), each record file's bytes; `None` when none was given.
    /// The build's optimisation level is established from these alone
    /// (BF-OMCDC-083; review of 73e328e).
    pub rustc_args: Option<Vec<Vec<u8>>>,
    /// The functions to anchor decisions to: (id, name, mangled).
    pub functions: Vec<(usize, String, String)>,
}

/// The policy as the evidence saves it.
/// The policy evidence saves (BF-OMCDC-076): the project's `[mcdc]`
/// whenever it wrote one, or whenever object-code MC/DC is in the evidence,
/// whose default `[mcdc]` is then the policy. Ingest saves it by this rule
/// and `check --config` compares by it, so the two cannot drift apart
/// (review of 0440d16: `check` left out the second case and breached a
/// project with no `[mcdc]` every time).
pub fn saved_policy(sections: &butterfly_omcdc::project::Sections, has_object_mcdc: bool) -> Option<m::Policy> {
    (sections.policy_given || has_object_mcdc).then(|| policy_of(&sections.policy))
}

pub fn policy_of(p: &butterfly_omcdc::project::Policy) -> m::Policy {
    m::Policy {
        source: match p.source {
            Source::Llvm => "llvm".into(),
            Source::ObjectTrace => "object-trace".into(),
        },
        form: m::form_name(p.form).into(),
        scope: p.scope.clone(),
        justifications: p.justifications.clone(),
        test_image_equivalence: p.test_image_equivalence,
        threshold: p.threshold,
    }
}

/// The `[object_mcdc]` and `[mcdc]` sections of a `butterfly.toml`, as
/// TOML of their own (what the archive keeps).
pub fn sections_of(config_text: &str) -> anyhow::Result<String> {
    let doc: toml::Table = config_text.parse()?;
    let mut keep = toml::Table::new();
    for k in ["object_mcdc", "mcdc"] {
        if let Some(v) = doc.get(k) {
            keep.insert(k.into(), v.clone());
        }
    }
    Ok(toml::to_string(&keep)?)
}

/// rustc's long options that take a value (`--name value` or
/// `--name=value`), from `rustc --help -v`.
const RUSTC_LONG_WITH_VALUE: [&str; 25] = [
    "cfg",
    "check-cfg",
    "crate-type",
    "crate-name",
    "edition",
    "emit",
    "print",
    "out-dir",
    "explain",
    "target",
    "allow",
    "warn",
    "force-warn",
    "deny",
    "forbid",
    "cap-lints",
    "codegen",
    "extern",
    "sysroot",
    "error-format",
    "json",
    "color",
    "diagnostic-width",
    "remap-path-prefix",
    "remap-path-scope",
];
/// rustc's long options that take none.
const RUSTC_LONG_FLAGS: [&str; 4] = ["help", "test", "version", "verbose"];
/// rustc's short options that take a value: the rest of the argument, or the
/// next argument when nothing follows (getopts).
const RUSTC_SHORT_WITH_VALUE: &str = "CLloAWDF";
/// rustc's short options that take none; several may share one argument
/// (`-gO` is `-g -O`).
const RUSTC_SHORT_FLAGS: &str = "gOhVv";
/// What one codegen option's value must be for rustc 1.97 to accept it, on
/// the host and on the campaign's target (aarch64-unknown-none-softfloat),
/// from probing the installed compiler (reviews of b9468c2 and 73e328e). `None`: the key
/// is not one this version interprets: rustc does not have it, it has been
/// removed, its valid values depend on the target or the toolchain build,
/// or it was not established here; a record holding it is refused.
fn codegen_rule(name: &str) -> Option<fn(Option<&str>) -> bool> {
    fn boolean(v: Option<&str>) -> bool {
        matches!(v, None | Some("y" | "yes" | "on" | "true" | "n" | "no" | "off" | "false"))
    }
    fn flag(v: Option<&str>) -> bool {
        v.is_none()
    }
    fn string(v: Option<&str>) -> bool {
        v.is_some()
    }
    Some(match name {
        "debug-assertions"
        | "overflow-checks"
        | "embed-bitcode"
        | "prefer-dynamic"
        | "rpath"
        | "jump-tables"
        | "force-unwind-tables"
        | "no-redzone"
        | "default-linker-libraries"
        | "link-dead-code"
        | "save-temps" => boolean,
        "no-vectorize-loops" | "no-vectorize-slp" | "no-prepopulate-passes" => flag,
        "link-arg" | "link-args" | "target-cpu" | "target-feature" | "metadata" | "extra-filename" | "incremental" | "linker" => string,
        "opt-level" => |v| matches!(v, Some("0" | "1" | "2" | "3" | "s" | "z")),
        "debuginfo" => |v| matches!(v, Some("0" | "1" | "2" | "none" | "line-directives-only" | "line-tables-only" | "limited" | "full")),
        "panic" => |v| matches!(v, Some("abort" | "unwind")),
        "strip" => |v| matches!(v, Some("none" | "debuginfo" | "symbols")),
        "force-frame-pointers" => |v| boolean(v) || v == Some("always"),
        "codegen-units" => |v| v.and_then(|n| n.parse::<usize>().ok()).is_some_and(|n| n > 0),
        // On the campaign's target (aarch64-unknown-none-softfloat) enabling
        // coverage needs the toolchain's profiler runtime: only off is
        // accepted everywhere.
        "instrument-coverage" => |v| matches!(v, Some("n" | "no" | "off" | "false")),
        "symbol-mangling-version" => |v| v == Some("v0"),
        "dwarf-version" => |v| v.and_then(|n| n.parse::<u32>().ok()).is_some_and(|n| (2..=5).contains(&n)),
        // packed and unpacked are unstable on the campaign's target.
        "split-debuginfo" => |v| v == Some("off"),
        "relocation-model" => |v| matches!(v, Some("pic" | "static" | "pie" | "dynamic-no-pic" | "ropi" | "rwpi" | "ropi-rwpi" | "default")),
        "relro-level" => |v| matches!(v, Some("full" | "partial" | "off" | "none")),
        "control-flow-guard" => |v| boolean(v) || matches!(v, Some("checks" | "nochecks")),
        // Optimising options: refused below with their own reason.
        "passes" | "llvm-args" | "lto" | "profile-use" | "linker-plugin-lto" => |_| true,
        _ => return None,
    })
}
/// Codegen options that change how the code is optimised other than through
/// opt-level: with one, the build's code cannot be shown to be O0 code.
const OPTIMISING_CODEGEN: [&str; 5] = ["passes", "llvm-args", "lto", "profile-use", "linker-plugin-lto"];

/// The optimisation level one complete rustc argument vector gives, read as
/// rustc reads it, or refused (reviews of d61be5e, 5404fcd, b9468c2 and
/// 73e328e). Only what this function can interpret exactly is accepted:
///
/// - rustc's own option table ([`RUSTC_LONG_WITH_VALUE`], [`RUSTC_LONG_FLAGS`],
///   [`RUSTC_SHORT_WITH_VALUE`], [`RUSTC_SHORT_FLAGS`]), with getopts' rules:
///   a value-taking option consumes the next argument when its value is not
///   attached (`--remap-path-prefix -Copt-level=0` gives no level), and short
///   flags cluster (`-OO`, `-gO`);
/// - a codegen option (`-C`, `--codegen`) is `name[=value]`, its name's `_`
///   read as `-`; the last `opt-level` and every `-O` (level 3, as rustc
///   documents it) give the level in order.
///
/// - one positional argument, the crate root; with no level set, rustc's
///   default, 0.
///
/// The vector is the one rustc read, after it expanded its response files
/// once: an argument starting with `@` in it is a literal value.
///
/// Refused, because what they mean cannot be established from the record:
/// an option rustc's table
/// does not list, an unstable `-Z` option, a second positional argument or
/// `--`, a value-taking option with no value, an invalid level, a codegen key
/// this version does not interpret or a value rustc refuses for it
/// ([`codegen_rule`]), and a codegen option that optimises other than through
/// opt-level ([`OPTIMISING_CODEGEN`]).
pub fn rustc_level(flags: &[&str]) -> Result<String, String> {
    rustc_args(flags).map(|a| a.level)
}

/// What one rustc argument vector says, as [`rustc_level`] reads it: the
/// level, and what the invocation compiles and where it writes.
#[derive(Debug, PartialEq, Default)]
pub struct RustcArgs {
    pub level: String,
    /// The crate root (the one positional argument).
    pub input: Option<String>,
    pub crate_name: Option<String>,
    /// Every `--crate-type` value, comma lists split.
    pub crate_types: Vec<String>,
    /// Every `--emit` kind (without `=path`), comma lists split; empty when
    /// none is given (rustc then emits `link`).
    pub emits: Vec<String>,
    pub link_output: Option<String>,
    pub query: bool,
    pub target: Option<String>,
    pub linker: Option<String>,
    pub out_dir: Option<String>,
    /// `-o`.
    pub output: Option<String>,
    pub extra_filename: Option<String>,
}

/// Note `-C extra-filename=…` (the suffix of the files it writes), the
/// linker, and the codegen options that make the run a query: rustc prints
/// its CPUs or features for `target-cpu=help` and `target-feature=help`
/// and compiles nothing (review of 0440d16).
fn extra(codegen_option: &str, found: &mut RustcArgs) {
    if let Some((n, v)) = codegen_option.split_once('=') {
        match n.replace('_', "-").as_str() {
            "extra-filename" => found.extra_filename = Some(v.to_string()),
            "linker" => found.linker = Some(v.to_string()),
            "target-cpu" | "target-feature" if v == "help" => found.query = true,
            _ => {}
        }
    }
}

/// [`rustc_level`], with what the invocation compiles and writes.
pub fn rustc_args(flags: &[&str]) -> Result<RustcArgs, String> {
    let mut found = RustcArgs::default();
    let valid = |l: &str| matches!(l, "0" | "1" | "2" | "3" | "s" | "z");
    let cannot = |why: String| Err(format!("{why}: the optimisation level cannot be established"));
    let mut last: Option<String> = None;
    let codegen = |o: &str, last: &mut Option<String>| -> Result<(), String> {
        let (name, value) = match o.split_once('=') {
            Some((n, v)) => (n.replace('_', "-"), Some(v)),
            None => (o.replace('_', "-"), None),
        };
        if name == "opt-level" {
            match value {
                Some(l) if valid(l) => *last = Some(l.to_string()),
                Some(l) => return Err(format!("`-C {o}` gives the optimisation level {l:?}, which is not one rustc accepts")),
                None => return Err(format!("`-C {o}` sets opt-level with no level")),
            }
        } else if OPTIMISING_CODEGEN.contains(&name.as_str()) {
            return Err(format!("`-C {o}` optimises other than through opt-level: the optimisation level cannot be established"));
        } else {
            match codegen_rule(&name) {
                None => return Err(format!("`-C {o}` is not a codegen option this version interprets: the optimisation level cannot be established")),
                Some(ok) if !ok(value) => {
                    return Err(format!("`-C {o}` is not a value rustc accepts for {name}: these are not a build's flags, so the optimisation level cannot be established"))
                }
                Some(_) => {}
            }
        }
        Ok(())
    };
    let mut inputs = 0;
    let mut i = 0;
    while i < flags.len() {
        let t = flags[i];
        // The value of a value-taking option: attached, or the next argument.
        let mut take = |attached: Option<&str>, what: &str| -> Result<String, String> {
            match attached {
                Some(v) => Ok(v.to_string()),
                None => {
                    i += 1;
                    flags.get(i).map(|v| v.to_string()).ok_or_else(|| format!("`{what}` ends the flags with no value"))
                }
            }
        };
        if t == "--" || t == "-" {
            return cannot(format!("`{t}` is not an argument this version interprets"));
        } else if !t.starts_with('-') {
            inputs += 1;
            if inputs > 1 {
                return cannot(format!("`{t}` is a second input: rustc takes one"));
            }
            found.input = Some(t.to_string());
        } else if let Some(long) = t.strip_prefix("--") {
            let (name, attached) = match long.split_once('=') {
                Some((n, v)) => (n, Some(v)),
                None => (long, None),
            };
            if RUSTC_LONG_WITH_VALUE.contains(&name) {
                let v = take(attached, t)?;
                match name {
                    "codegen" => {
                        codegen(&v, &mut last)?;
                        extra(&v, &mut found);
                    }
                    "crate-name" => {
                        if found.crate_name.replace(v).is_some() {
                            return cannot("duplicate --crate-name".into());
                        }
                    }
                    "crate-type" => found.crate_types.extend(v.split(',').map(str::to_string)),
                    "emit" => {
                        for emit in v.split(',') {
                            let (kind, path) = emit.split_once('=').map_or((emit, None), |(k, p)| (k, Some(p)));
                            if kind == "link" {
                                if found.emits.iter().any(|e| e == "link") {
                                    return cannot("multiple link output directives".into());
                                }
                                found.link_output = path.map(str::to_owned);
                            }
                            found.emits.push(kind.to_owned());
                        }
                    }
                    "print" | "explain" => found.query = true,
                    "target" => {
                        if found.target.replace(v).is_some() {
                            return cannot("duplicate --target".into());
                        }
                    }
                    "out-dir" => {
                        if found.out_dir.replace(v).is_some() {
                            return cannot("duplicate --out-dir".into());
                        }
                    }
                    "allow" | "warn" | "force-warn" | "deny" | "forbid" => found.query |= v == "help",
                    "cap-lints" if !matches!(v.as_str(), "allow" | "warn" | "deny" | "forbid") => return cannot(format!("invalid --cap-lints {v}")),
                    _ => {}
                }
            } else if RUSTC_LONG_FLAGS.contains(&name) && attached.is_none() {
                found.query |= matches!(name, "help" | "version");
            } else {
                return cannot(format!("`{t}` is not an option this version interprets"));
            }
        } else {
            // A cluster of short options.
            let body = &t[1..];
            for (k, c) in body.char_indices() {
                if RUSTC_SHORT_FLAGS.contains(c) {
                    found.query |= matches!(c, 'h' | 'V');
                    if c == 'O' {
                        last = Some("3".into());
                    }
                } else if RUSTC_SHORT_WITH_VALUE.contains(c) {
                    let rest = &body[k + c.len_utf8()..];
                    let v = take((!rest.is_empty()).then_some(rest), t)?;
                    if c == 'C' {
                        codegen(&v, &mut last)?;
                        extra(&v, &mut found);
                    } else if c == 'o' {
                        if found.output.replace(v).is_some() {
                            return cannot("duplicate -o".into());
                        }
                    } else if "AWDF".contains(c) {
                        found.query |= v == "help";
                    }
                    break;
                } else if c == 'Z' {
                    return cannot(format!("`{t}` is an unstable option this version does not interpret"));
                } else {
                    return cannot(format!("`{t}` holds `-{c}`, which is not an option this version interprets"));
                }
            }
        }
        i += 1;
    }
    found.level = last.unwrap_or_else(|| "0".into());
    Ok(found)
}

/// The rustc release the argument reader was established against: its
/// option table, codegen keys and accepted values were probed on it.
pub const VALIDATED_RUSTC: &str = "1.97.";

/// One record file of `butterfly-rustc-record` (schema 4). Every field is
/// required of a complete record; a `refused` record holds only the reason.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct RustcRecord {
    schema: String,
    refused: Option<String>,
    compiler: Option<RustcCompiler>,
    argv: Option<Vec<String>>,
    outputs: Option<Vec<RustcOutput>>,
    linker_command: Option<bool>,
    linker_argv: Option<Vec<String>>,
    linker_program: Option<std::path::PathBuf>,
    /// The libraries rustc's linker command read: a list, `null` when there
    /// was no linker command, or `{"unreadable": …}`.
    linked: Option<serde_json::Value>,
}

#[derive(serde::Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct RustcDriver {
    path: String,
    sha256: String,
    kind: String,
}

#[derive(serde::Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct RustcCompiler {
    driver: RustcDriver,
    path: String,
    sysroot: String,
    sha256: String,
    release: String,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RustcOutput {
    emit: String,
    path: String,
    sha256: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RustcLinked {
    path: String,
    sha256: Option<String>,
}

/// One complete record and what its arguments say.
struct Invocation<'a> {
    compiler: &'a RustcCompiler,
    args: RustcArgs,
    outputs: &'a [RustcOutput],
}

fn invocation(r: &RustcRecord) -> Result<Invocation<'_>, String> {
    let incomplete = |what: &str| format!("a --rustc-args record has no {what}: it is not a complete record of an invocation");
    let compiler = r.compiler.as_ref().ok_or_else(|| incomplete("compiler"))?;
    let argv = r.argv.as_deref().ok_or_else(|| incomplete("argv"))?;
    let outputs = r.outputs.as_deref().ok_or_else(|| incomplete("outputs"))?;
    // `linked` is null for an invocation with no linker command (a
    // library); the image's own is required below.
    r.linker_command.ok_or_else(|| incomplete("linkerCommand"))?;
    if !matches!(compiler.driver.kind.as_str(), "rustc" | "rustup-proxy")
        || (compiler.driver.kind == "rustc" && compiler.driver.sha256 != compiler.sha256)
        || (compiler.driver.kind == "rustup-proxy" && Path::new(&compiler.driver.path).file_name().and_then(|n| n.to_str()) != Some("rustc"))
    {
        return Err(format!("a recorded invocation's driver ({}) is not the toolchain's rustc or a rustup proxy", compiler.driver.path));
    }
    let sysroot = Path::new(&compiler.sysroot);
    if !sysroot.is_absolute()
        || sysroot.parent().is_none()
        || sysroot.components().any(|c| c == std::path::Component::ParentDir)
        || Path::new(&compiler.path) != sysroot.join("bin/rustc")
    {
        return Err("the recorded compiler path and sysroot do not identify a toolchain".into());
    }
    let args = rustc_args(&argv.iter().map(String::as_str).collect::<Vec<_>>())?;
    Ok(Invocation { compiler, args, outputs })
}

/// Whether `inv` is a compilation that can have written `out` as a `link`
/// artifact of a crate of one of `types` (review of 795bdd6): a crate root,
/// a crate name, an explicit crate type, `link` among its emits, and the
/// artifact at the name rustc gives it in its output folder (or `-o`).
fn writes(inv: &Invocation, out: &RustcOutput, types: &[&str], file: impl Fn(&str, &str) -> String) -> Result<(), String> {
    let a = &inv.args;
    let crate_name = a.crate_name.as_deref().ok_or("it names no crate")?;
    if a.input.as_deref().is_none_or(|i| i == "-" || !i.ends_with(".rs")) {
        return Err("it compiles no crate root".into());
    }
    if !a.crate_types.iter().any(|t| types.contains(&t.as_str())) {
        return Err(format!("its crate types ({}) do not include {}", a.crate_types.join(", "), types.join(" or ")));
    }
    if !(a.emits.is_empty() || a.emits.iter().any(|e| e == "link")) || out.emit != "link" {
        return Err("it does not emit a link artifact".into());
    }
    if a.query {
        return Err("a compiler query cannot establish a link artifact".into());
    }
    if a.output.is_some() && a.emits.len() > 1 && a.link_output.is_none() {
        return Err("combined emits with -o do not establish an exact link path".into());
    }
    let expected = match (a.link_output.as_ref().or(a.output.as_ref()), &a.out_dir) {
        (Some(o), _) => std::path::PathBuf::from(o),
        (None, Some(d)) => Path::new(d).join(file(crate_name, a.extra_filename.as_deref().unwrap_or(""))),
        (None, None) => return Err("it names no output folder".into()),
    };
    if Path::new(&out.path) != expected {
        return Err(format!("its artifact {} is not the file it writes ({})", out.path, expected.display()));
    }
    Ok(())
}

/// Rust archive and shared-library inputs in an ELF linker invocation.
pub fn rust_link_input(path: &str) -> bool {
    let name = Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or("");
    name.ends_with(".rlib") || name.ends_with(".so") || name.contains(".so.") || name.ends_with(".dylib") || name.ends_with(".dll")
}

/// The capture records OS arguments directly. A GNU-flavour LLD command must
/// identify one output and a real object input. Opaque response files cannot
/// establish the library inventory. The recorder also checks LLD's list of
/// dependencies after the link for inputs resolved indirectly.
pub fn linker_inputs(argv: &[String]) -> Result<(&str, Vec<&str>), String> {
    if !argv.starts_with(&["-flavor".into(), "gnu".into()])
        || argv.iter().any(|a| a.starts_with('@') || a.contains(['\n', '\r']))
        || !argv.iter().any(|a| !a.starts_with('-') && a.ends_with(".o"))
    {
        return Err("no readable GNU LLD linker command with object inputs".into());
    }
    let mut outputs = argv.iter().enumerate().filter(|(_, s)| s.as_str() == "-o");
    let output = outputs.next().and_then(|(i, _)| argv.get(i + 1)).filter(|s| !s.is_empty() && !s.starts_with('-')).ok_or("no readable linker command output")?;
    if rust_link_input(output) {
        return Err("unsupported library extension for the linker output".into());
    }
    if outputs.next().is_some() {
        return Err("ambiguous linker command output".into());
    }
    Ok((output, argv.iter().filter(|s| !s.starts_with('-') && rust_link_input(s)).map(String::as_str).collect()))
}

/// The optimisation level of the Rust code linked into the flight ELF, from
/// the recorded rustc invocations (§4.4, BF-OMCDC-083; reviews of 73e328e,
/// be7eb22 and 795bdd6), and a description of where it was established.
///
/// - Records must all be of schema 4; a refused record refuses all (it may be
///   the one that wrote a library). Cargo's own probes may stay in the folder.
/// - The image's invocation is the one rustc reported writing a `link`
///   artifact with the ELF's digest. It must be a complete record of a
///   compilation able to write it ([`writes`]: a `bin` crate), with its
///   linker command read.
/// - Every Rust library that linker command read is either the toolchain's
///   own (under the compiler's sysroot) or the `link` artifact, by digest, of
///   a recorded compilation able to write it (an `lib`/`rlib` crate), so a
///   byte-identical copy linked from elsewhere is still bound and a changed
///   one is not; a dynamic or unreadable library refuses.
/// - All of them use the image's compiler (the toolchain's rustc, run
///   directly or by a rustup proxy, of the release the reader was established
///   against, [`VALIDATED_RUSTC`]) and give one level ([`rustc_args`]).
///
/// Objects passed to the linker directly (`-C link-arg`) and native
/// libraries are not crates and are not covered.
pub fn recorded_level(records: &[Vec<u8>], elf_sha256: &str) -> Result<(String, String), String> {
    let parsed: Vec<RustcRecord> = records
        .iter()
        .map(|b| serde_json::from_slice::<RustcRecord>(b).map_err(|e| format!("a --rustc-args record is not one butterfly-rustc-record writes: {e}")))
        .collect::<Result<_, _>>()?;
    let mut by_link: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, r) in parsed.iter().enumerate() {
        if r.schema != "butterfly-rustc-args/4" {
            return Err(format!("a --rustc-args record has schema {:?}, not butterfly-rustc-args/4: record the build again", r.schema));
        }
        if let Some(why) = &r.refused {
            return Err(format!("a recorded rustc invocation could not be recorded exactly: {why}"));
        }
        for o in r.outputs.as_deref().unwrap_or_default() {
            if o.emit == "link" {
                if let Some(d) = &o.sha256 {
                    by_link.entry(d.as_str()).or_default().push(i);
                }
            }
        }
    }
    // The one invocation that wrote `digest` as a link artifact, able to.
    let producer = |digest: &str, what: &str, types: &[&str], file: &dyn Fn(&str, &str) -> String| -> Result<(usize, Invocation<'_>), String> {
        let found = by_link.get(digest).map(Vec::as_slice).unwrap_or_default();
        let [i] = found else {
            return Err(if found.is_empty() {
                format!("rustc reported no recorded invocation writing {what} ({digest}): build with butterfly-rustc-record as RUSTC_WRAPPER from a clean target folder")
            } else {
                format!("several recorded rustc invocations wrote {what} ({digest})")
            });
        };
        let inv = invocation(&parsed[*i]).map_err(|e| format!("the invocation that wrote {what}: {e}"))?;
        let out = inv.outputs.iter().find(|o| o.emit == "link" && o.sha256.as_deref() == Some(digest)).expect("indexed by it");
        writes(&inv, out, types, file).map_err(|e| format!("the invocation recorded as writing {what} cannot have: {e}"))?;
        Ok((*i, inv))
    };
    let exe = |name: &str, extra: &str| format!("{name}{extra}{}", std::env::consts::EXE_SUFFIX);
    let (image_index, image) = producer(elf_sha256, "the flight ELF", &["bin"], &exe)?;
    let compiler = image.compiler;
    if !compiler.release.starts_with(VALIDATED_RUSTC) {
        return Err(format!(
            "the build used rustc {}, and the argument reader is established for rustc {}x: the optimisation level cannot be established",
            compiler.release, VALIDATED_RUSTC
        ));
    }
    let linked: Vec<RustcLinked> = match parsed[image_index].linked.as_ref().filter(|_| parsed[image_index].linker_command == Some(true)) {
        Some(v @ serde_json::Value::Array(_)) => serde_json::from_value(v.clone()).map_err(|e| format!("the image's recorded linked libraries: {e}"))?,
        _ => return Err("the image's invocation recorded no linker command it could read: the libraries it linked cannot be established".into()),
    };
    let argv = parsed[image_index].linker_argv.as_deref().ok_or("no linker command arguments were recorded")?;
    // The toolchain's own rust-lld, as the compiler is its own rustc: an
    // absolute path under its sysroot, named rust-lld, with no `..`
    // (review of 0440d16: any absolute program was taken for it).
    match parsed[image_index].linker_program.as_deref() {
        None => return Err("no resolved linker program was recorded".into()),
        Some(p)
            if !p.is_absolute()
                || p.components().any(|c| c == std::path::Component::ParentDir)
                || p.file_name().and_then(|n| n.to_str()) != Some("rust-lld")
                || !p.starts_with(Path::new(&compiler.sysroot)) =>
        {
            return Err(format!("the recorded linker {} is not the toolchain's rust-lld: it is outside the qualified GNU LLD configuration", p.display()));
        }
        Some(_) => {}
    }
    let (link_output, paths) = linker_inputs(argv)?;
    if !image.outputs.iter().any(|o| o.emit == "link" && o.sha256.as_deref() == Some(elf_sha256) && Path::new(&o.path) == Path::new(link_output))
        || !paths.into_iter().eq(linked.iter().map(|l| l.path.as_str()))
    {
        return Err("the linker command disagrees with the recorded output or linked libraries".into());
    }
    let sysroot_lib = Path::new(&compiler.sysroot).join("lib/rustlib/aarch64-unknown-none-softfloat/lib");
    let mut levels: BTreeMap<String, Vec<String>> = BTreeMap::new();
    levels.entry(image.args.level.clone()).or_default().push("the flight ELF".into());
    let rlib = |name: &str, extra: &str| format!("lib{name}{extra}.rlib");
    for l in &linked {
        let path = Path::new(&l.path);
        let name = path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        // This target ships only these three precompiled Rust crates. A
        // workspace archive elsewhere under the sysroot needs a producer.
        let precompiled = ["libcore-", "liballoc-", "libcompiler_builtins-"]
            .iter()
            .any(|prefix| name.strip_prefix(prefix).and_then(|s| s.strip_suffix(".rlib")).is_some_and(|hash| hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit())));
        if path.parent() == Some(sysroot_lib.as_path()) && precompiled && l.sha256.as_ref().is_some_and(|h| !by_link.contains_key(h.as_str())) {
            continue;
        }
        if rust_link_input(&name) && !name.ends_with(".rlib") {
            return Err(format!("the flight ELF links the dynamic library {}: its code is not covered", l.path));
        }
        if !name.ends_with(".rlib") {
            continue; // a native archive: not a Rust crate
        }
        let d = l.sha256.as_deref().ok_or_else(|| format!("the linked library {} could not be read when the image was linked", l.path))?;
        let (_, inv) = producer(d, &format!("the library {name}"), &["lib", "rlib"], &rlib)?;
        if inv.compiler.sha256 != compiler.sha256 || inv.compiler.release != compiler.release || inv.compiler.sysroot != compiler.sysroot || inv.compiler.path != compiler.path {
            return Err(format!("the library {name} was compiled by another rustc ({}, {}) than the flight ELF", inv.compiler.release, inv.compiler.sha256));
        }
        levels.entry(inv.args.level).or_default().push(format!("library {name}"));
    }
    match levels.len() {
        1 => {
            let (l, crates) = levels.into_iter().next().unwrap();
            Ok((l, format!("the recorded rustc {} arguments of the {} crate(s) linked into the flight ELF", compiler.release, crates.len())))
        }
        _ => Err(format!(
            "the crates linked into the flight ELF were built at different optimisation levels: {}",
            levels.iter().map(|(l, c)| format!("{l} ({})", c.join(", "))).collect::<Vec<_>>().join("; ")
        )),
    }
}

fn check_state(c: &CheckState) -> m::Check {
    match c {
        CheckState::Passed(n) => m::Check { state: "passed".into(), count: *n, reason: None },
        CheckState::Failed(w) => m::Check { state: "failed".into(), count: 0, reason: Some(w.clone()) },
        CheckState::Inapplicable(w) => m::Check { state: "inapplicable".into(), count: 0, reason: Some(w.clone()) },
        CheckState::Unavailable(w) => m::Check { state: "unavailable".into(), count: 0, reason: Some(w.clone()) },
    }
}

fn eval_ref(e: &EvalId) -> m::EvalRef {
    m::EvalRef { run_id: e.run.clone(), copy: e.copy.clone(), records: e.records }
}

/// Derive `evidence.objectMcdc` from `inputs`, with `objdump` as the decoder.
/// A failure of the whole input is not an error: it is recorded
/// (`refusedInput`), every declared decision stays in the denominator, and
/// no fraction is attested. Only unusable project files are errors.
pub fn collect(inputs: &Inputs, objdump: &Path) -> anyhow::Result<m::ObjectMcdc> {
    let sections = read_config(&inputs.sections)?;
    let om = sections.object_mcdc.clone().ok_or_else(|| anyhow::anyhow!("--object-mcdc needs an [object_mcdc] section in butterfly.toml"))?;
    let policy = policy_of(&sections.policy);
    let declared = read_decisions(std::str::from_utf8(&inputs.decisions).map_err(|_| anyhow::anyhow!("the decision file is not UTF-8"))?)?;
    let exclusions: Vec<(String, butterfly_omcdc::map::Exclusion)> = match &inputs.exclusions {
        None => Vec::new(),
        Some(b) => read_exclusions(std::str::from_utf8(b).map_err(|_| anyhow::anyhow!("the exclusions file is not UTF-8"))?)?,
    };
    let qualified: Vec<Qualified> = read_approvals(std::str::from_utf8(&inputs.approvals).map_err(|_| anyhow::anyhow!("the approvals file is not UTF-8"))?)?;
    let exclusion_records: Vec<m::Exclusion> = exclusions
        .iter()
        .map(|(id, e)| m::Exclusion {
            identity: id.clone(),
            addr: e.addr,
            len: e.len,
            sha256: e.sha256.clone(),
            reason: e.reason.clone(),
            evidence: e.evidence.clone(),
            author: e.author.clone(),
            reviewer: e.reviewer.clone(),
            date: e.date.clone(),
        })
        .collect();
    // The declared set, as the supplied decision file has it: what the
    // denominator counts whatever happens below.
    let unmapped = |why: Option<(&str, String)>| -> Vec<m::Decision> {
        let mut v: Vec<m::Decision> = declared
            .iter()
            .map(|d| m::Decision {
                id: d.spec.copy.clone(),
                file: d.file.clone(),
                text: d.spec.text.clone(),
                conditions: d.spec.conds.iter().enumerate().map(|(i, c)| m::Condition { index: i, line: c.line, cols: c.cols }).collect(),
                function_id: None,
                anchor: None,
                refused: why.as_ref().map(|(code, detail)| m::Refusal { code: code.to_string(), detail: detail.clone() }),
                relied_on: Vec::new(),
                copies: Vec::new(),
                evaluations: Vec::new(),
                results: Vec::new(),
            })
            .collect();
        v.sort_by(|a, b| a.id.cmp(&b.id));
        v
    };
    let mut campaign_info = m::Campaign {
        invocation: String::new(),
        elf_sha256: String::new(),
        decisions_sha256: sha256_hex(&inputs.decisions),
        exclusions_sha256: inputs.exclusions.as_deref().map(sha256_hex),
        declared_set_sha256: String::new(),
        plan_sha256: String::new(),
        campaign_sha256: String::new(),
        manifest_sha256: String::new(),
        results_sha256: sha256_hex(&inputs.results),
        decoder_version: String::new(),
        decoder_sha256: String::new(),
        opt_level: om.opt_level.clone(),
        opt_level_from: String::new(),
        archive_index_sha256: archive_index_sha256(inputs)?,
    };
    let mut out = m::ObjectMcdc {
        policy,
        campaign: campaign_info.clone(),
        configuration: None,
        exclusions: exclusion_records,
        boots: Vec::new(),
        decisions: Vec::new(),
        refused_input: None,
        ignored_files: Vec::new(),
        deciding: m::Deciding { numerator: 0, denominator: 0, conditionally_witnessed: 0, unknown: None },
        caveats: vec!["Object-code MC/DC is measured from a QEMU trace: an emulator, not the target computer.".into()],
    };
    let refuse = |mut out: m::ObjectMcdc, why: String| -> m::ObjectMcdc {
        out.decisions = unmapped(None);
        for d in &mut out.decisions {
            d.results = m::ObjectMcdc::derive(d, false, true);
        }
        out.refused_input = Some(why);
        out.deciding = out.deciding_of();
        out
    };

    // --- the whole input (§4.4, §6.1) -------------------------------------
    let Some(manifest_bytes) = inputs.folder.get(MANIFEST) else {
        return Ok(refuse(out, format!("the evidence folder has no {MANIFEST}: no Monarch run sealed it")));
    };
    campaign_info.manifest_sha256 = sha256_hex(manifest_bytes);
    let manifest = match Manifest::read(manifest_bytes) {
        Ok(x) => x,
        Err(e) => return Ok(refuse(out, e.0)),
    };
    campaign_info.invocation = manifest.invocation.clone();
    out.campaign = campaign_info.clone();
    let listed: BTreeMap<&str, &str> = manifest.files.iter().map(|f| (f.name.as_str(), f.sha256.as_str())).collect();
    out.ignored_files = inputs.extra_names.clone();
    for name in [CAMPAIGN_FILE, PLAN_FILE] {
        match (listed.get(name), inputs.folder.get(name)) {
            (Some(d), Some(b)) if *d == sha256_hex(b) => {}
            (None, _) => return Ok(refuse(out, format!("the Monarch manifest does not seal {name}"))),
            _ => return Ok(refuse(out, format!("{name} is not the file the Monarch manifest seals"))),
        }
    }
    let record_bytes = &inputs.folder[CAMPAIGN_FILE];
    campaign_info.campaign_sha256 = sha256_hex(record_bytes);
    let record = match CampaignRecord::read(record_bytes) {
        Ok(r) => r,
        Err(e) => return Ok(refuse(out, e)),
    };
    campaign_info.elf_sha256 = record.elf_sha256.clone();
    campaign_info.declared_set_sha256 = record.declared_set_sha256.clone();
    campaign_info.plan_sha256 = record.plan_sha256.clone();
    campaign_info.decoder_version = record.decoder.version.clone();
    campaign_info.decoder_sha256 = record.decoder.sha256.clone();
    out.campaign = campaign_info.clone();
    if record.decisions_sha256 != sha256_hex(&inputs.decisions) {
        return Ok(refuse(out, "the decision file is not the one the campaign was planned with".into()));
    }
    if record.exclusions_sha256 != inputs.exclusions.as_deref().map(sha256_hex) {
        return Ok(refuse(out, "the exclusions file is not the one the campaign was planned with".into()));
    }
    if record.opt_level != om.opt_level {
        return Ok(refuse(out, format!("butterfly.toml asserts opt_level {:?}, the campaign was planned with {:?}", om.opt_level, record.opt_level)));
    }
    let Some(image) = &inputs.image else {
        return Ok(refuse(out, format!("no object of this ingest is the campaign's flight ELF ({})", record.elf_sha256)));
    };
    let elf = match FlightElf::parse(image) {
        Ok(e) => e,
        Err(e) => return Ok(refuse(out, format!("the flight ELF: {e}"))),
    };
    if elf.digest() != record.elf_sha256 {
        return Ok(refuse(out, "the flight ELF is not the campaign's".into()));
    }
    // The build's optimisation level, from the recorded rustc invocations
    // bound to this ELF; build-info.txt cannot record them without loss
    // (review of 73e328e).
    let Some(rustc_args) = &inputs.rustc_args else {
        return Ok(refuse(
            out,
            "the build's optimisation level is not established: no record of its rustc arguments was given (build with butterfly-rustc-record as RUSTC_WRAPPER and pass --rustc-args); build-info.txt cannot record them without loss".into(),
        ));
    };
    match recorded_level(rustc_args, elf.digest()) {
        Err(why) => return Ok(refuse(out, why)),
        Ok((level, _)) if level != om.opt_level => {
            return Ok(refuse(out, format!("the build was made at opt-level {level} (its recorded rustc arguments); butterfly.toml asserts {:?}", om.opt_level)))
        }
        Ok((_, from)) => {
            campaign_info.opt_level_from = from;
            out.campaign = campaign_info.clone();
        }
    }
    let decoder = match Decoder::of(objdump) {
        Ok(d) => d,
        Err(e) => return Ok(refuse(out, e)),
    };
    if decoder != record.decoder {
        return Ok(refuse(
            out,
            format!(
                "llvm-objdump is not the one the campaign was mapped with ({} {}, the campaign's {} {})",
                decoder.version, decoder.sha256, record.decoder.version, record.decoder.sha256
            ),
        ));
    }
    // Map again, and require the very record and plan the run was sealed with.
    let build = BuildRecord { opt_level: om.opt_level.clone() };
    let excluded: Vec<_> = exclusions.iter().map(|(_, e)| e.clone()).collect();
    let campaign = match CampaignMapping::map(&elf, objdump, &build, &declared, &excluded) {
        Ok(c) => c,
        Err(r) => return Ok(refuse(out, format!("{} ({})", r.detail, r.code))),
    };
    let fresh = match CampaignRecord::of(&campaign, &elf, &inputs.decisions, inputs.exclusions.as_deref(), &build, &decoder) {
        Ok(r) => r,
        Err(e) => return Ok(refuse(out, e)),
    };
    if fresh != record {
        return Ok(refuse(out, "campaign.json is not what mapping the campaign's inputs again gives: the declared set, a mapping or a plan differs".into()));
    }
    if inputs.folder[PLAN_FILE] != campaign.plan().file_text().as_bytes() {
        return Ok(refuse(out, "plan.txt is not the campaign's merged plan".into()));
    }
    let plan = campaign.plan();

    // --- the starts (§6.1-§6.3) -------------------------------------------
    let trace_of = |o: u32| -> Result<(String, &Vec<u8>), String> {
        let name = format!("{}.trace", manifest.start(o));
        match (listed.contains_key(name.as_str()), inputs.folder.get(&name)) {
            (true, Some(b)) => Ok((name, b)),
            _ => Err(format!("the expected trace {name} is missing")),
        }
    };
    let (listing_name, listing_bytes) = match trace_of(0) {
        Ok(x) => x,
        Err(e) => return Ok(refuse(out, e)),
    };
    let listing = match bind_listing_trace(manifest_bytes, &inputs.results, &listing_name, listing_bytes, PLAN_FILE, plan) {
        Ok(t) => t,
        Err(e) => return Ok(refuse(out, format!("the listing start: {}", e.0))),
    };
    let h = &listing.header;
    let config_of = |h: &butterfly_omcdc::trace::Header| (h.qemu_sha256.clone(), h.plugin_sha256.clone(), h.machine.clone(), h.cpu.clone(), h.options.clone(), h.plugin_api);
    let configuration = config_of(h);
    let approval = h.qualified_as(&qualified).ok().map(|q| q.name.clone());
    out.configuration = Some(m::Configuration {
        qemu_sha256: h.qemu_sha256.clone(),
        plugin_sha256: h.plugin_sha256.clone(),
        machine: h.machine.clone(),
        cpu: h.cpu.clone(),
        options: h.options.clone(),
        plugin_api: h.plugin_api,
        approval: approval.clone(),
    });
    if approval.is_none() {
        out.caveats.push(format!(
            "The campaign's QEMU configuration is not in the approvals file, so it earns no object-trace credit: {}",
            h.qualified_as(&qualified).err().unwrap_or_default()
        ));
    }
    out.boots.push(m::Boot {
        run_id: manifest.start(0),
        ordinal: 0,
        test: None,
        status: None,
        traced: false,
        reconstructed: false,
        note: "the listing start: checked, gives no evaluations".into(),
    });
    let mut recs = Vec::new();
    for t in &manifest.tests {
        let o = t.ordinal as u32;
        let (name, bytes) = match trace_of(o) {
            Ok(x) => x,
            Err(e) => return Ok(refuse(out, e)),
        };
        let bound: Bound = match bind_monarch(manifest_bytes, &inputs.results, o, &name, bytes, PLAN_FILE, plan) {
            Ok(b) => b,
            Err(e) => return Ok(refuse(out, format!("start {o}: {}", e.0))),
        };
        if config_of(&bound.trace().header) != configuration {
            return Ok(refuse(out, format!("start {o} recorded another QEMU configuration than the listing")));
        }
        let r = &bound.results().records[0];
        let traced = r.requirements.iter().any(|q| !q.trim().is_empty());
        let (reconstructed, note) = if r.status != "pass" {
            (false, format!("test {} {}: not reconstructed, no credit", r.test, r.status))
        } else if approval.is_none() {
            (false, "the configuration is not approved: not reconstructed, no credit".to_string())
        } else {
            match reconstruct(plan, &bound, &qualified) {
                Ok(rec) => {
                    recs.push((o, rec));
                    (true, if traced { "reconstructed".to_string() } else { "reconstructed; the test traces to no requirement, so its evaluations give no credit".to_string() })
                }
                Err(e) => return Ok(refuse(out, format!("start {o}, whose test passed, cannot be reconstructed: {}", e.0))),
            }
        };
        out.boots.push(m::Boot { run_id: manifest.start(o), ordinal: o, test: Some(r.test.clone()), status: Some(r.status.clone()), traced, reconstructed, note });
    }

    // --- decisions (§4.5, §6.4, §7.1) --------------------------------------
    for (id, _, outcome) in campaign.decisions() {
        let d = declared.iter().find(|d| d.spec.copy == id).expect("the campaign's decisions are the declared ones");
        let mut dec = m::Decision {
            id: id.to_string(),
            file: d.file.clone(),
            text: d.spec.text.clone(),
            conditions: d.spec.conds.iter().enumerate().map(|(i, c)| m::Condition { index: i, line: c.line, cols: c.cols }).collect(),
            function_id: None,
            anchor: None,
            refused: None,
            relied_on: Vec::new(),
            copies: Vec::new(),
            evaluations: Vec::new(),
            results: Vec::new(),
        };
        let mapping = match outcome {
            Outcome::Refused(r) => {
                dec.refused = Some(m::Refusal { code: r.code.to_string(), detail: r.detail.clone() });
                dec.results = m::ObjectMcdc::derive(&dec, approval.is_some(), false);
                out.decisions.push(dec);
                continue;
            }
            Outcome::Mapped(mp) => mp,
        };
        dec.relied_on = mapping.relied_on().iter().map(exclusion_identity).collect();
        let copy_ids = plan.copies[id].clone();
        // Anchor: the one function every copy is in.
        let symbols: std::collections::BTreeSet<&str> = copy_ids.iter().filter_map(|c| mapping.symbol_of(c)).collect();
        let matches: Vec<usize> = inputs.functions.iter().filter(|(_, n, mg)| symbols.iter().any(|s| s == mg || s == n)).map(|(i, _, _)| *i).collect();
        match (symbols.len(), matches.as_slice()) {
            (1, [one]) => dec.function_id = Some(*one),
            (_, []) => dec.anchor = Some("no analysed function holds it (no source coverage of its file)".into()),
            _ => dec.anchor = Some(format!("its copies are in {} functions: not anchored to one", symbols.len().max(matches.len()))),
        }
        let mut witnesses: BTreeMap<(String, &'static str, usize), (m::EvalRef, m::EvalRef)> = BTreeMap::new();
        let mut copy_boots: BTreeMap<String, Vec<m::CopyBoot>> = BTreeMap::new();
        for (o, rec) in &recs {
            let run_id = manifest.start(*o);
            for form in [Form::UniqueCause, Form::Masking] {
                // A verdict the trace cannot give (the flight image's loaded
                // segments unverified, say) is a failure of the input: it is
                // recorded, not an error that loses the whole ingest (review
                // of 0440d16).
                let v = match campaign.verdict(rec, &elf, id, form) {
                    Ok(v) => v,
                    Err(e) => return Ok(refuse(out, format!("decision {id}, start {o}: {e}"))),
                };
                for (copy, c) in &v.copies {
                    for (cond, pair) in c.pairs.iter().enumerate() {
                        if let Some(p) = pair {
                            witnesses.entry((copy.clone(), m::form_name(form), cond)).or_insert_with(|| (eval_ref(&p.halves.0), eval_ref(&p.halves.1)));
                        }
                    }
                }
            }
            for copy in &copy_ids {
                let mine: Vec<_> = rec.evaluations.iter().filter(|e| &e.id.copy == copy).collect();
                let incomplete = rec.incomplete.iter().filter(|(c, _)| c == copy).count() as u64;
                let contradicted = rec.contradicted.get(copy).cloned();
                let checks = &rec.checks[copy];
                copy_boots.entry(copy.clone()).or_default().push(m::CopyBoot {
                    run_id: run_id.clone(),
                    executed: !mine.is_empty() || incomplete > 0 || contradicted.is_some(),
                    complete: mine.len() as u64,
                    incomplete,
                    contradicted: contradicted.clone(),
                    checks: m::Checks {
                        outcome: check_state(&checks.outcome),
                        operands: check_state(&checks.operands),
                        path: check_state(&checks.path),
                        template: check_state(&checks.template),
                        entry: check_state(&checks.entry),
                    },
                });
                for e in mine {
                    let eligible = e.passed && e.traced && contradicted.is_none();
                    let reason = if eligible {
                        None
                    } else if contradicted.is_some() {
                        Some("its copy is contradicted in this start".into())
                    } else if !e.traced {
                        Some("its test traces to no requirement".into())
                    } else {
                        Some("its test did not pass".into())
                    };
                    dec.evaluations.push(m::Evaluation {
                        id: eval_ref(&e.id),
                        ordinal: e.id.ordinal,
                        test: e.id.test.clone(),
                        values: e.values.iter().map(|&v| v.into()).collect(),
                        outcome: e.outcome,
                        passed: e.passed,
                        traced: e.traced,
                        eligible,
                        reason,
                    });
                }
            }
        }
        for copy in &copy_ids {
            let mut points: Vec<m::Point> = Vec::new();
            for (addr, roles) in &plan.roles {
                for r in roles {
                    let p = match r {
                        Role::Condition { copy: c, cond, .. } if c == copy => Some(m::Point { addr: *addr, role: "condition".into(), condition: Some(*cond) }),
                        Role::Outcome { copy: c, .. } if c == copy => Some(m::Point { addr: *addr, role: "outcome".into(), condition: None }),
                        Role::Return { copies, .. } if copies.contains(copy) => Some(m::Point { addr: *addr, role: "return".into(), condition: None }),
                        _ => None,
                    };
                    points.extend(p);
                }
            }
            let mut ws = Vec::new();
            for form in [Form::UniqueCause, Form::Masking] {
                for cond in 0..dec.conditions.len() {
                    ws.push(m::Witness { form: m::form_name(form).into(), condition: cond, pair: witnesses.get(&(copy.clone(), m::form_name(form), cond)).cloned() });
                }
            }
            dec.copies.push(m::Copy {
                id: copy.clone(),
                symbol: mapping.symbol_of(copy).unwrap_or("?").to_string(),
                points,
                boots: copy_boots.remove(copy).unwrap_or_default(),
                witnesses: ws,
            });
        }
        dec.evaluations.sort_by(|a, b| a.id.cmp(&b.id));
        dec.results = m::ObjectMcdc::derive(&dec, approval.is_some(), false);
        out.decisions.push(dec);
    }
    out.decisions.sort_by(|a, b| a.id.cmp(&b.id));
    out.campaign = campaign_info;
    out.deciding = out.deciding_of();
    Ok(out)
}

/// LLVM and object-trace records of one decision that disagree (§8,
/// BF-OMCDC-070). Identity comes first (reviews of 8c0fbef, d61be5e, 5404fcd
/// and be8cc98). The file: exactly one file of the evidence whose resolved
/// identity is the declared file, component for component. `identity` maps
/// an evidence file's recorded path to where ingest found it, relative to
/// the canonical source root: the real path of the descriptor it read,
/// however the export spelled the name. A file ingest placed outside the
/// root, or with other hard links, has none, and nothing is asserted for it. The decision: exactly
/// one LLVM decision in that file with the same condition count, every
/// condition's whole span the declared one (its start, and its branch
/// region's end, one column past its last byte), and the decision's end at
/// the last condition's. Any other case (no match, several, a span that
/// differs, or an LLVM condition whose end the export did not give) asserts
/// nothing. A matched pair whose proven conditions differ under the policy's
/// form is a caveat; neither source is counted for the other.
pub fn disagreements(ev: &butterfly_model::Evidence, section: &m::ObjectMcdc, identity: &std::collections::HashMap<String, std::path::PathBuf>) -> Vec<String> {
    let mut out = Vec::new();
    let components =
        |p: &Path| -> Vec<String> { p.components().filter(|c| !matches!(c, std::path::Component::CurDir)).map(|c| c.as_os_str().to_string_lossy().into_owned()).collect() };
    for d in &section.decisions {
        let Some(last) = d.conditions.last() else { continue };
        let declared = components(Path::new(&d.file));
        let files: Vec<usize> = ev.files.iter().enumerate().filter(|(_, f)| identity.get(&f.path).is_some_and(|r| components(r) == declared)).map(|(i, _)| i).collect();
        let [file_id] = files.as_slice() else { continue };
        let same = |l: &butterfly_model::Decision| {
            l.conditions.len() == d.conditions.len()
                && l.conditions.iter().zip(&d.conditions).all(|(a, b)| a.line == b.line && a.col == b.cols.0 && a.end == Some((b.line, b.cols.1 + 1)))
                && l.line == d.conditions[0].line
                && l.col == d.conditions[0].cols.0
                && l.line_end == last.line
                && l.col_end == last.cols.1 + 1
        };
        let matched: Vec<&butterfly_model::Decision> = ev.functions.iter().filter(|f| f.file_id == *file_id).flat_map(|f| f.decisions.iter()).filter(|l| same(l)).collect();
        let [l] = matched.as_slice() else { continue };
        let object: Vec<bool> =
            (0..d.conditions.len()).map(|c| d.results.iter().any(|r| r.form == section.policy.form && r.condition == c && r.result == m::Outcome::Proven)).collect();
        let llvm: Vec<bool> = l.conditions.iter().map(|c| c.independence_covered).collect();
        if llvm != object {
            let list = |v: &[bool]| v.iter().enumerate().filter(|(_, p)| **p).map(|(i, _)| (i + 1).to_string()).collect::<Vec<_>>().join(", ");
            let differ: Vec<String> = (0..llvm.len()).filter(|&i| llvm[i] != object[i]).map(|i| (i + 1).to_string()).collect();
            out.push(format!(
                "mcdc-disagreement: decision {} at {}:{}: LLVM proves condition(s) [{}], object-trace ({}) proves [{}]; they differ on condition(s) [{}]",
                d.id,
                d.file,
                d.conditions[0].line,
                list(&llvm),
                section.policy.form,
                list(&object),
                differ.join(", ")
            ));
        }
    }
    out
}

/// Read a file, refusing a link at its name.
pub fn read_nofollow(path: &Path) -> anyhow::Result<Vec<u8>> {
    use std::io::Read;
    let mut f = crate::fsauth::open_nofollow(path).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
    anyhow::ensure!(f.metadata()?.is_file(), "{} is not a regular file", path.display());
    let mut b = Vec::new();
    f.read_to_end(&mut b)?;
    Ok(b)
}

/// The record files in a `butterfly-rustc-record` folder (`*.json`), each
/// read refusing a link, in name order.
pub fn read_rustc_args(dir: &Path) -> anyhow::Result<Vec<Vec<u8>>> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| anyhow::anyhow!("--rustc-args {}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
        .filter(|n| n.ends_with(".json") && !n.starts_with('.'))
        .collect();
    names.sort();
    names.iter().map(|n| read_nofollow(&dir.join(n))).collect()
}

/// A campaign folder as read: the files to use by name, and the names of
/// the others.
pub type Folder = (BTreeMap<String, Vec<u8>>, Vec<String>);

/// The files of a campaign folder that replay uses, by role (§7.2,
/// BF-OMCDC-075): the campaign record, the merged plan, and the trace of
/// the listing and of each test the manifest names. Nothing else the
/// manifest seals (the plugin, a note) is read or archived.
pub fn replay_names(manifest: &Manifest) -> std::collections::BTreeSet<String> {
    let mut names: std::collections::BTreeSet<String> = [CAMPAIGN_FILE.to_string(), PLAN_FILE.to_string(), format!("{}.trace", manifest.start(0))].into();
    for t in &manifest.tests {
        if let Ok(o) = u32::try_from(t.ordinal) {
            names.insert(format!("{}.trace", manifest.start(o)));
        }
    }
    names
}

/// Read a campaign's evidence folder: the manifest and the replay inputs it
/// seals ([`replay_names`]), each refusing a link; of the files the manifest
/// does not list, the names only. Sealed files with no replay role are
/// neither read nor reported.
pub fn read_folder(dir: &Path) -> anyhow::Result<Folder> {
    let mut folder = BTreeMap::new();
    let mut extra = Vec::new();
    let manifest = read_nofollow(&dir.join(MANIFEST)).ok();
    let parsed = manifest.as_deref().and_then(|m| Manifest::read(m).ok());
    let listed: Vec<String> = parsed.as_ref().map(|m| m.files.iter().map(|f| f.name.clone()).collect()).unwrap_or_default();
    let wanted = parsed.as_ref().map(replay_names).unwrap_or_default();
    if let Some(m) = manifest {
        folder.insert(MANIFEST.to_string(), m);
    }
    for entry in std::fs::read_dir(dir).map_err(|e| anyhow::anyhow!("{}: {e}", dir.display()))? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if name == MANIFEST {
            continue;
        }
        if !listed.contains(&name) {
            extra.push(name);
        } else if wanted.contains(&name) {
            folder.insert(name.clone(), read_nofollow(&dir.join(&name))?);
        }
    }
    extra.sort();
    Ok((folder, extra))
}

/// The archive's index bytes and its members, each by digest.
type ArchiveParts<'a> = (Vec<u8>, Vec<(String, std::borrow::Cow<'a, [u8]>)>);

/// The archive's parts for `inputs` (§7.2): the index (each role's member
/// digests) as the bytes saved, and each member's digest and bytes. Pure: the
/// same inputs give the same index, so [`collect`] records its digest and
/// replay finds this ingest's index by it.
fn archive_parts(inputs: &Inputs) -> anyhow::Result<ArchiveParts<'_>> {
    use std::borrow::Cow;
    let mut index: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut members: Vec<(String, Cow<[u8]>)> = Vec::new();
    fn add<'a>(index: &mut BTreeMap<String, Vec<String>>, role: &str, bytes: Cow<'a, [u8]>) -> (String, Cow<'a, [u8]>) {
        let d = sha256_hex(&bytes);
        index.entry(role.into()).or_default().push(d.clone());
        (d, bytes)
    }
    let mut put = |role: &str, bytes| add(&mut index, role, bytes);
    // Only the manifest and replay-role files, whatever the folder map holds.
    let wanted = inputs.folder.get(MANIFEST).and_then(|m| Manifest::read(m).ok()).map(|m| replay_names(&m)).unwrap_or_default();
    for (name, bytes) in &inputs.folder {
        if name == MANIFEST || wanted.contains(name) {
            members.push(put(&format!("folder:{name}"), Cow::Borrowed(bytes)));
        }
    }
    members.push(put("results", Cow::Borrowed(&inputs.results)));
    members.push(put("sections", Cow::Borrowed(inputs.sections.as_bytes())));
    members.push(put("decisions", Cow::Borrowed(&inputs.decisions)));
    if let Some(x) = &inputs.exclusions {
        members.push(put("exclusions", Cow::Borrowed(x)));
    }
    members.push(put("approvals", Cow::Borrowed(&inputs.approvals)));
    if let Some(i) = &inputs.image {
        members.push(put("image", Cow::Borrowed(i)));
    }
    if let Some(rs) = &inputs.rustc_args {
        for r in rs {
            members.push(put("rustc-args", Cow::Borrowed(r)));
        }
    }
    let meta = serde_json::json!({
        "functions": inputs.functions.iter().map(|(i, n, mg)| serde_json::json!([i, n, mg])).collect::<Vec<_>>(),
        "extraNames": inputs.extra_names,
    });
    members.push(put("meta", Cow::Owned(serde_json::to_vec(&meta)?)));
    // The role is present, even empty, when a record was given.
    if inputs.rustc_args.is_some() {
        index.entry("rustc-args".into()).or_default();
    }
    Ok((serde_json::to_vec_pretty(&index)?, members))
}

/// The digest of the archive index `inputs` give: what the evidence records
/// as `objectMcdc.campaign.archiveIndexSha256`.
pub fn archive_index_sha256(inputs: &Inputs) -> anyhow::Result<String> {
    Ok(sha256_hex(&archive_parts(inputs)?.0))
}

/// Open the archive folder at `dir`, creating it if absent, held by one
/// descriptor whose final component is not a link (BF-OMCDC-080).
fn archive_dir(dir: &Path, create: bool) -> anyhow::Result<crate::fsauth::HeldDir> {
    if create {
        match dir.symlink_metadata() {
            Ok(m) => {
                anyhow::ensure!(m.is_dir() && !m.file_type().is_symlink(), "{} is not a folder of its own: the archive is not written through a link or over a file", dir.display())
            }
            Err(_) => {
                if let Some(p) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
                    std::fs::create_dir_all(p)?;
                }
                match std::fs::create_dir(dir) {
                    Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(anyhow::anyhow!("{}: {e}", dir.display())),
                    _ => {}
                }
            }
        }
    }
    crate::fsauth::HeldDir::open(dir).map_err(|e| anyhow::anyhow!("{}: {e} (the archive is a folder, never reached through a link)", dir.display()))
}

/// Write the archive (§7.2, BF-OMCDC-075/080) and return its index digest.
/// The archive is a content-addressed store: each member and the index
/// itself is a file named by its SHA-256. It is written into a new folder or
/// added to an existing archive (a repeat ingest at the same output), only
/// through one held descriptor for the folder. A member already present is
/// checked against its name and replaced if it differs; each new file is
/// published by an atomic rename, the index last. Nothing is removed, so the
/// index an earlier evidence file names stays readable, and an interrupted
/// write leaves no index that names a missing member.
pub fn write_archive(dir: &Path, inputs: &Inputs) -> anyhow::Result<String> {
    let held = archive_dir(dir, true)?;
    let (index, members) = archive_parts(inputs)?;
    let mut done = std::collections::BTreeSet::new();
    for (d, bytes) in &members {
        if !done.insert(d.clone()) {
            continue;
        }
        let name = std::ffi::OsStr::new(d.as_str());
        let present = matches!(held.entry(name)?, crate::fsauth::Entry::Other) && held.read(name).is_ok_and(|b| sha256_hex(&b) == *d);
        if !present {
            held.publish(name, bytes).map_err(|e| anyhow::anyhow!("{}: {e}", dir.join(d).display()))?;
        }
    }
    let id = sha256_hex(&index);
    held.publish(std::ffi::OsStr::new(&id), &index).map_err(|e| anyhow::anyhow!("{}: {e}", dir.join(&id).display()))?;
    Ok(id)
}

/// Read back the archive whose index is `index_sha256` into [`Inputs`],
/// through one held descriptor for `dir`, checking the index and every member
/// against its name.
pub fn read_archive(dir: &Path, index_sha256: &str) -> anyhow::Result<Inputs> {
    let held = archive_dir(dir, false)?;
    let get = |d: &str| -> anyhow::Result<Vec<u8>> {
        // A name is a SHA-256 and nothing else: never a path.
        anyhow::ensure!(d.len() == 64 && d.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()), "the archive names {d:?}, which is not a SHA-256");
        let b = held.read(std::ffi::OsStr::new(d)).map_err(|e| anyhow::anyhow!("{}: {e}", dir.join(d).display()))?;
        anyhow::ensure!(sha256_hex(&b) == d, "the archive's file {d} is not the file its name says");
        Ok(b)
    };
    let index: BTreeMap<String, Vec<String>> = serde_json::from_slice(&get(index_sha256).map_err(|e| anyhow::anyhow!("the index this evidence names: {e}"))?)?;
    let one = |role: &str| -> anyhow::Result<Option<Vec<u8>>> {
        match index.get(role).map(|v| v.as_slice()) {
            None => Ok(None),
            Some([d]) => Ok(Some(get(d)?)),
            Some(_) => anyhow::bail!("the archive lists several {role} files"),
        }
    };
    let mut folder = BTreeMap::new();
    for (role, ds) in &index {
        if let Some(name) = role.strip_prefix("folder:") {
            anyhow::ensure!(ds.len() == 1, "the archive lists {name} twice");
            folder.insert(name.to_string(), get(&ds[0])?);
        }
    }
    let need = |role: &str| -> anyhow::Result<Vec<u8>> { one(role)?.ok_or_else(|| anyhow::anyhow!("the archive has no {role}")) };
    let meta: serde_json::Value = serde_json::from_slice(&need("meta")?)?;
    let rustc_args = match index.get("rustc-args") {
        None => None,
        Some(ds) => Some(ds.iter().map(|d| get(d)).collect::<anyhow::Result<Vec<_>>>()?),
    };
    let functions = meta
        .get("functions")
        .and_then(|f| f.as_array())
        .map(|a| a.iter().filter_map(|x| Some((x.get(0)?.as_u64()? as usize, x.get(1)?.as_str()?.to_string(), x.get(2)?.as_str()?.to_string()))).collect())
        .unwrap_or_default();
    let extra_names = meta.get("extraNames").and_then(|e| e.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default();
    Ok(Inputs {
        folder,
        extra_names,
        results: need("results")?,
        sections: String::from_utf8(need("sections")?)?,
        decisions: need("decisions")?,
        exclusions: one("exclusions")?,
        approvals: need("approvals")?,
        image: one("image")?,
        rustc_args,
        functions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project with `[object_mcdc]` and no `[mcdc]`: the default policy is
    /// saved, and compared, wherever object-code MC/DC is in the evidence;
    /// with neither, none (review of 0440d16).
    #[test]
    fn the_saved_policy_is_the_default_one_where_object_mcdc_needs_it() {
        let s = read_config("[object_mcdc]\ndecisions = \"d.toml\"\nopt_level = \"0\"\napprovals = \"a.toml\"\n").unwrap();
        assert!(!s.policy_given);
        assert_eq!(saved_policy(&s, true), Some(policy_of(&s.policy)));
        assert_eq!(saved_policy(&s, false), None);
        let given = read_config(
            "[object_mcdc]\ndecisions = \"d.toml\"\nopt_level = \"0\"\napprovals = \"a.toml\"\n\n[mcdc]\nsource = \"object-trace\"\nform = \"unique-cause\"\nscope = \"declared\"\nthreshold = 90\n",
        )
        .unwrap();
        assert!(given.policy_given);
        assert_eq!(saved_policy(&given, false).map(|p| p.form), Some("unique-cause".to_string()), "written: saved whatever the evidence holds");
    }
    use std::collections::BTreeMap;

    fn inputs(tag: &[u8]) -> Inputs {
        Inputs {
            folder: BTreeMap::new(),
            extra_names: vec![],
            results: tag.to_vec(),
            sections: "[object_mcdc]\n".into(),
            decisions: b"decisions".to_vec(),
            exclusions: None,
            approvals: tag.to_vec(),
            image: None,
            rustc_args: Some(vec![tag.to_vec()]),
            functions: vec![],
        }
    }

    /// A repeat ingest at the same output adds to the archive and keeps what
    /// an earlier evidence file names; unrelated files stay (review of
    /// 8c0fbef, A2.1, A9.4, A9.5).
    #[test]
    fn an_archive_is_added_to_and_earlier_indexes_stay_readable() {
        let dir = butterfly_testsupport::scratch_dir("omcdc-archive-repeat").join("ev.archive");
        let first = write_archive(&dir, &inputs(b"first")).unwrap();
        std::fs::write(dir.join("README"), b"the operator's note").unwrap();
        let second = write_archive(&dir, &inputs(b"second")).unwrap();
        assert_ne!(first, second);
        assert_eq!(first, archive_index_sha256(&inputs(b"first")).unwrap(), "the digest collect records");
        // The same ingest again: the same index, nothing duplicated.
        assert_eq!(write_archive(&dir, &inputs(b"second")).unwrap(), second);
        assert_eq!(read_archive(&dir, &first).unwrap().results, b"first");
        assert_eq!(read_archive(&dir, &second).unwrap().results, b"second");
        assert_eq!(std::fs::read(dir.join("README")).unwrap(), b"the operator's note");
        // A member replaced by other bytes is refused on read, and repaired by
        // the next write of an archive that holds it.
        let results = sha256_hex(b"first");
        std::fs::write(dir.join(&results), b"tampered").unwrap();
        assert!(format!("{:#}", read_archive(&dir, &first).err().unwrap()).contains("not the file its name says"));
        write_archive(&dir, &inputs(b"first")).unwrap();
        assert_eq!(read_archive(&dir, &first).unwrap().results, b"first");
    }

    /// An interrupted publication: members written, the index not. The earlier
    /// index still reads; the new one is absent, so nothing accepts it; a
    /// retry completes it.
    #[test]
    fn an_interrupted_write_leaves_the_earlier_archive_usable() {
        let dir = butterfly_testsupport::scratch_dir("omcdc-archive-interrupted").join("ev.archive");
        let first = write_archive(&dir, &inputs(b"first")).unwrap();
        let held = archive_dir(&dir, false).unwrap();
        let next = inputs(b"next");
        let (index, members) = archive_parts(&next).unwrap();
        for (d, b) in members.iter().take(2) {
            held.publish(std::ffi::OsStr::new(d), b).unwrap();
        }
        let id = sha256_hex(&index);
        assert!(read_archive(&dir, &id).is_err(), "no index: the new pair cannot be read");
        assert_eq!(read_archive(&dir, &first).unwrap().results, b"first");
        assert_eq!(write_archive(&dir, &next).unwrap(), id);
        assert_eq!(read_archive(&dir, &id).unwrap().results, b"next");
        // No temporary file is left behind.
        assert!(std::fs::read_dir(&dir).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().contains(".tmp-")));
    }

    /// Links are refused: the archive folder itself, and a member.
    #[test]
    fn links_are_never_followed() {
        let base = butterfly_testsupport::scratch_dir("omcdc-archive-links");
        let real = base.join("real");
        let first = write_archive(&real, &inputs(b"first")).unwrap();
        std::os::unix::fs::symlink(&real, base.join("link.archive")).unwrap();
        assert!(write_archive(&base.join("link.archive"), &inputs(b"x")).is_err());
        assert!(read_archive(&base.join("link.archive"), &first).is_err());
        // A member that is a link to a file with the right bytes is refused.
        let results = sha256_hex(b"first");
        std::fs::rename(real.join(&results), base.join("outside")).unwrap();
        std::os::unix::fs::symlink(base.join("outside"), real.join(&results)).unwrap();
        assert!(read_archive(&real, &first).is_err());
        // Writing again replaces the link with the member, leaving its target.
        write_archive(&real, &inputs(b"first")).unwrap();
        assert!(!std::fs::symlink_metadata(real.join(&results)).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read(base.join("outside")).unwrap(), b"first");
        assert_eq!(read_archive(&real, &first).unwrap().results, b"first");
    }

    /// The level rustc builds at for these flags after a crate root.
    fn level(flags: &str) -> Result<String, String> {
        let argv: Vec<&str> = std::iter::once("src/main.rs").chain(flags.split(' ').filter(|t| !t.is_empty())).collect();
        rustc_level(&argv)
    }

    #[test]
    fn a_complete_rustc_argument_vector_is_read_as_rustc_reads_it() {
        // Each against the installed-rustc control (reviews of 8c0fbef,
        // d61be5e, 5404fcd, be8cc98 and b9468c2): the level rustc builds at.
        for (flags, want) in [
            ("", "0"),
            ("-g", "0"),
            ("-Copt-level=0", "0"),
            ("-Copt-level=0 -Copt-level=3", "3"),
            ("-Copt-level=0 --codegen opt-level=3", "3"),
            ("-Copt-level=0 --codegen=opt-level=3", "3"),
            ("-C opt-level=3 -C opt-level=0", "0"),
            ("-Copt-level=0 -O", "3"),
            ("-O -Copt-level=0", "0"),
            ("-Copt-level=0 -Copt_level=3", "3"),
            ("-Copt-level=0 --codegen=opt_level=3", "3"),
            ("-Copt-level=0 -OO", "3"),
            ("-Copt-level=0 -gO", "3"),
            ("-Copt-level=0 -gCopt-level=3", "3"),
            ("-Copt-level=0 -Og", "3"),
            ("-Copt-level=3 --remap-path-prefix -Copt-level=0", "3"),
            ("-Copt-level=3 -D -Copt-level=0", "3"),
            ("-Copt-level=3 -gD -Copt-level=0", "3"),
            ("-Copt-level=0 --cfg=x -O", "3"),
            ("-Copt-level=0 -Dwarnings --cap-lints=allow --remap-path-prefix=a=b -g", "0"),
            ("-Copt-level=0 -Ctarget-cpu=cortex-a57 -Clink-arg=-Tlink.ld", "0"),
            // A tab inside one argument, as Cargo passes it.
            ("-Copt-level=3 --remap-path-prefix=X=Y\t-Copt-level=0", "3"),
        ] {
            assert_eq!(level(flags).as_deref(), Ok(want), "{flags}");
        }
        // An empty argument a value-taking option consumes.
        assert_eq!(rustc_level(&["lib.rs", "-Copt-level=0", "-A", "", "-O"]).as_deref(), Ok("3"));
        for (flags, says) in [
            ("-Copt-level=0 -O3", "`-3`"),
            ("-Copt-level=0 --codeg opt-level=3", "not an option this version interprets"),
            ("-Copt-level=0 -Zmir-opt-level=0", "unstable"),
            ("-Copt-level=0 -C llvm-args=-O3", "optimises other than"),
            ("-Copt-level=0 -Cpasses=instcombine", "optimises other than"),
            ("-Copt-level=0 -Clto", "optimises other than"),
            ("-Copt-level=0 -- -O", "not an argument this version interprets"),
            ("-Copt-level=0 other.rs", "second input"),
            ("-Copt-level=0 --codegen", "no value"),
            ("-Copt-level=0 -C", "no value"),
            ("-Copt-level=fast", "not one rustc accepts"),
            ("-Copt-level=0 -Cnot-a-rustc-option=1", "not a codegen option this version interprets"),
        ] {
            let e = level(flags).unwrap_err();
            assert!(e.contains(says), "{flags}: {e}");
        }
        // A codegen value rustc refuses, on the host or on the campaign's
        // target (aarch64-unknown-none-softfloat), against the probes.
        for bad in [
            "--codegen=debuginfo=banana",
            "-Cdebuginfo=3",
            "-Cdebuginfo",
            "-Cdebug-assertions=1",
            "-Cno-vectorize-loops=yes",
            "-Cpanic=immediate-abort",
            "-Ccodegen-units=0",
            "-Clink-arg",
            "-Csymbol-mangling-version=legacy",
            "-Cdwarf-version=6",
            "-Cforce-frame-pointers=non-leaf",
            "-Crelro-level=x",
            "-Csplit-debuginfo=packed",
            "-Csplit-debuginfo=unpacked",
            "-Cinstrument-coverage=all",
            "-Cinstrument-coverage",
        ] {
            assert!(level(&format!("-Copt-level=0 {bad}")).unwrap_err().contains("not a value rustc accepts"), "{bad}");
        }
        for refused in ["-Ccode-model=small", "-Clinker-flavor=gcc", "-Chelp", "-Cinline-threshold=5", "-Cremark=all"] {
            assert!(level(&format!("-Copt-level=0 {refused}")).unwrap_err().contains("not a codegen option this version interprets"), "{refused}");
        }
        for good in [
            "-Cdebuginfo=2",
            "-Cdebuginfo=line-tables-only",
            "-Cdebug-assertions",
            "-Coverflow-checks=off",
            "-Cpanic=abort",
            "-Ccodegen-units=+2",
            "-Clink-arg=",
            "-Cforce-frame-pointers=always",
            "-Cinstrument-coverage=no",
            "-Cdwarf-version=04",
            "-Crelocation-model=static",
            "-Ccontrol-flow-guard=nochecks",
            "-Cno-vectorize-slp",
            "-Csplit-debuginfo=off",
        ] {
            assert_eq!(level(&format!("-Copt-level=0 {good}")).as_deref(), Ok("0"), "{good}");
        }
    }

    fn compiler(release: &str, sha: &str) -> serde_json::Value {
        serde_json::json!({
            "driver": {"path": "/home/u/.cargo/bin/rustc", "sha256": "p", "kind": "rustup-proxy"},
            "path": "/toolchain/bin/rustc", "sysroot": "/toolchain", "sha256": sha, "release": release,
        })
    }

    /// A complete schema-4 record as `butterfly-rustc-record` writes it.
    fn rec(argv: &[&str], outputs: &[(&str, &str, &str)], linked: Option<&[(&str, &str)]>) -> serde_json::Value {
        serde_json::json!({
            "schema": "butterfly-rustc-args/4",
            "compiler": compiler("1.97.1", "c"),
            "argv": argv,
            "outputs": outputs.iter().map(|(e, p, d)| serde_json::json!({"emit": e, "path": p, "sha256": d})).collect::<Vec<_>>(),
            "linkerCommand": linked.is_some(),
            "linkerProgram": linked.map(|_| "/toolchain/bin/rust-lld"),
            "linkerArgv": linked.map(|libs| {
                let mut args = vec!["-flavor","gnu","unit.o","-o",outputs.iter().find(|(e,_,_)| *e == "link").map(|(_,p,_)| *p).unwrap_or("unused")];
                args.extend(libs.iter().map(|(p,_)| *p)); args
            }),
            "linked": linked.map(|l| l.iter().map(|(p, d)| serde_json::json!({"path": p, "sha256": d})).collect::<Vec<_>>()),
        })
    }

    fn bytes(v: &serde_json::Value) -> Vec<u8> {
        serde_json::to_vec(v).unwrap()
    }

    /// The level comes from the invocations rustc reported writing the image
    /// and the libraries its linker command read, each a complete record of
    /// a compilation able to write them (reviews of 73e328e, be7eb22 and
    /// 795bdd6).
    #[test]
    fn the_level_is_bound_to_the_image_through_its_recorded_invocations() {
        let elf = "e".repeat(64);
        let lib = "l".repeat(64);
        let exe = format!("/t/deps/campaign-1{}", std::env::consts::EXE_SUFFIX);
        let image_linking = |flags: &[&str], linked: &[(&str, &str)]| {
            let mut argv =
                vec!["--crate-name", "campaign", "--edition=2021", "src/main.rs", "--crate-type", "bin", "--emit=dep-info,link", "-C", "extra-filename=-1", "--out-dir", "/t/deps"];
            argv.extend_from_slice(flags);
            rec(&argv, &[("link", &exe, &elf)], Some(linked))
        };
        let std_rlib = ("/toolchain/lib/rustlib/aarch64-unknown-none-softfloat/lib/libcore-0123456789abcdef.rlib", "s");
        let image = |flags: &[&str]| image_linking(flags, &[("/t/deps/libdep-1.rlib", &lib), std_rlib]);
        let dep = |flags: &[&str]| {
            let mut argv = vec!["--crate-name", "dep", "src/lib.rs", "--crate-type", "lib", "--emit=dep-info,metadata,link", "-C", "extra-filename=-1", "--out-dir", "/t/deps"];
            argv.extend_from_slice(flags);
            rec(&argv, &[("metadata", "/t/deps/libdep-1.rmeta", &"r".repeat(64)), ("link", "/t/deps/libdep-1.rlib", &lib)], Some(&[]))
        };
        let level = |rs: &[serde_json::Value]| recorded_level(&rs.iter().map(bytes).collect::<Vec<_>>(), &elf);
        // Both at O0; the toolchain's own core is not a recorded crate.
        let (l, from) = level(&[image(&[]), dep(&["-Copt-level=0"])]).unwrap();
        assert_eq!(l, "0");
        assert!(from.contains("2 crate(s)") && from.contains("1.97.1"), "{from}");
        // Cargo's probes in the same folder change nothing.
        let probe = rec(&["-vV"], &[], None);
        assert_eq!(level(&[image(&[]), dep(&[]), probe]).unwrap().0, "0");
        // All at O3; or mixed, refused.
        assert_eq!(level(&[image(&["-O"]), dep(&["-O"])]).unwrap().0, "3");
        assert!(level(&[image(&["-O"]), dep(&[])]).unwrap_err().contains("different optimisation levels"));
        assert!(level(&[image(&[]), dep(&["-O"])]).unwrap_err().contains("different optimisation levels"));
        // A record that cannot have written the image (review of 795bdd6):
        // a compiler probe, flags with no crate root, a metadata-only
        // compile, a library crate, an artifact at another name.
        for (argv, says) in [
            (vec!["-vV"], "names no crate"),
            (vec!["-Copt-level=0"], "names no crate"),
            (vec!["--crate-name", "campaign", "-Copt-level=0", "--crate-type", "bin", "--out-dir", "/t/deps", "-C", "extra-filename=-1"], "no crate root"),
            (
                vec!["--crate-name", "campaign", "src/main.rs", "--crate-type", "bin", "--emit=metadata", "--out-dir", "/t/deps", "-C", "extra-filename=-1"],
                "does not emit a link artifact",
            ),
            (vec!["--crate-name", "campaign", "src/main.rs", "--crate-type", "lib", "--out-dir", "/t/deps", "-C", "extra-filename=-1"], "do not include bin"),
            (vec!["--crate-name", "other", "src/main.rs", "--crate-type", "bin", "--out-dir", "/t/deps", "-C", "extra-filename=-1"], "is not the file it writes"),
        ] {
            let forged = rec(&argv, &[("link", &exe, &elf)], Some(&[]));
            let e = level(&[forged, dep(&[])]).unwrap_err();
            assert!(e.contains(says), "{argv:?}: {e}");
        }
        for query in [
            "--version",
            "--help",
            "-vV",
            "-gh",
            "--explain=E0001",
            "--print=sysroot",
            "-Whelp",
            "--force-warn=help",
            // review of 0440d16: these print a table and compile nothing
            "-Ctarget-cpu=help",
            "-Ctarget_feature=help",
            "--codegen=target-feature=help",
        ] {
            assert!(level(&[image(&[query]), dep(&[])]).unwrap_err().contains("compiler query"), "{query}");
        }
        let directed =
            rec(&["--crate-name", "campaign", "src/main.rs", "--crate-type=bin", "--emit=link=/t/directed", "--out-dir=/t"], &[("link", "/t/directed", &elf)], Some(&[]));
        assert_eq!(level(std::slice::from_ref(&directed)).unwrap().0, "0");
        let mut wrong = directed;
        wrong["outputs"][0]["path"] = "/t/campaign".into();
        assert!(level(&[wrong]).unwrap_err().contains("not the file it writes"));
        let mut empty_sysroot = image(&[]);
        empty_sysroot["compiler"]["sysroot"] = "".into();
        assert!(level(&[empty_sysroot]).unwrap_err().contains("sysroot"));
        let missing_workspace_lib = image_linking(&[], &[("/toolchain/build/libother-1.rlib", &lib)]);
        assert!(level(&[missing_workspace_lib]).unwrap_err().contains("no recorded invocation"));
        let mut missing = image(&[]);
        missing["linked"] = serde_json::json!([]);
        assert!(level(&[missing, dep(&[])]).unwrap_err().contains("disagrees"));
        let mut direct_dep = dep(&[]);
        direct_dep["compiler"]["driver"] = serde_json::json!({"kind":"rustc","path":"/toolchain/bin/rustc","sha256":"c"});
        assert_eq!(level(&[image(&[]), direct_dep]).unwrap().0, "0");
        let mut wrong_driver = image(&[]);
        wrong_driver["compiler"]["driver"]["path"] = "/home/u/.cargo/bin/clippy-driver".into();
        assert!(level(&[wrong_driver, dep(&[])]).unwrap_err().contains("driver"));
        // The library the link read, by digest wherever it was: a
        // byte-identical copy elsewhere is bound; changed bytes are not.
        assert_eq!(level(&[image_linking(&[], &[("/elsewhere/libdep-1.rlib", &lib)]), dep(&[])]).unwrap().0, "0");
        assert!(level(&[image_linking(&[], &[("/elsewhere/libdep-1.rlib", &"x".repeat(64))]), dep(&[])]).unwrap_err().contains("no recorded invocation writing the library"));
        // A library not recorded; a dynamic library; no linker command.
        assert!(level(&[image(&[])]).unwrap_err().contains("writing the library libdep-1.rlib"));
        assert!(level(&[image_linking(&[], &[("/t/deps/libdep-1.so", &lib)]), dep(&[])]).unwrap_err().contains("dynamic library"));
        // review of 0440d16: the linker is the toolchain's rust-lld, and
        // nothing else that is merely absolute
        for other in ["/usr/bin/ld", "/tmp/rust-lld", "/toolchain/../tmp/rust-lld", "/toolchain/bin/ld.lld", "rust-lld"] {
            let mut r = image(&[]);
            r["linkerProgram"] = other.into();
            assert!(level(&[r, dep(&[])]).is_err_and(|e| e.contains("rust-lld") || e.contains("no resolved linker")), "{other}");
        }
        let mut r = image(&[]);
        r["linkerCommand"] = serde_json::json!(false);
        r["linked"] = serde_json::Value::Null;
        assert!(level(&[r, dep(&[])]).unwrap_err().contains("no linker command"));
        // No invocation for the image, two for it, incomplete records.
        assert!(level(&[dep(&[])]).unwrap_err().contains("the flight ELF"));
        assert!(level(&[image(&[]), image(&["-O"]), dep(&[])]).unwrap_err().contains("several recorded rustc invocations"));
        for field in ["compiler", "argv", "linkerCommand"] {
            let mut r = image(&[]);
            r.as_object_mut().unwrap().remove(field);
            let e = level(&[r, dep(&[])]).unwrap_err();
            assert!(e.contains(&format!("no {field}")), "{field}: {e}");
        }
        let mut r = image(&[]);
        r.as_object_mut().unwrap().remove("linked");
        assert!(level(&[r, dep(&[])]).unwrap_err().contains("no linker command"));
        let mut r = image(&[]);
        r.as_object_mut().unwrap().remove("outputs");
        assert!(level(&[r, dep(&[])]).unwrap_err().contains("writing the flight ELF"));
        // A driver that is not the toolchain's rustc or a rustup proxy.
        let mut r = image(&[]);
        r["compiler"]["driver"]["kind"] = serde_json::json!("sdk-wrapper");
        assert!(level(&[r, dep(&[])]).unwrap_err().contains("is not the toolchain's rustc or a rustup proxy"));
        // Another compiler for a library, an unvalidated release, a refused
        // record, an older schema.
        let mut d = dep(&[]);
        d["compiler"] = compiler("1.97.1", "other");
        assert!(level(&[image(&[]), d]).unwrap_err().contains("another rustc"));
        let (mut i, mut d) = (image(&[]), dep(&[]));
        i["compiler"] = compiler("1.98.0", "c");
        d["compiler"] = compiler("1.98.0", "c");
        assert!(level(&[i, d]).unwrap_err().contains("established for rustc 1.97."));
        let bad = serde_json::json!({"schema": "butterfly-rustc-args/4", "refused": "an argument is not UTF-8"});
        assert!(level(&[image(&[]), dep(&[]), bad]).unwrap_err().contains("could not be recorded exactly"));
        assert!(level(&[serde_json::json!({"schema": "butterfly-rustc-args/2"})]).unwrap_err().contains("record the build again"));
        // A literal `@…` value, as rustc read it after one expansion, is a
        // value (review of 795bdd6).
        assert_eq!(level(&[image(&["--remap-path-prefix", "@source=destination"]), dep(&[])]).unwrap().0, "0");
    }
}

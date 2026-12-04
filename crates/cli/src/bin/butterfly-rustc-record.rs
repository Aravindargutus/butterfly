// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `butterfly-rustc-record`: a Cargo `RUSTC_WRAPPER` that records each rustc
//! invocation as rustc ran it (object-mcdc-cli-and-viewer.md §4.4,
//! BF-OMCDC-083; reviews of 73e328e, be7eb22 and 795bdd6).
//!
//! Cargo runs `<wrapper> <driver> <arguments…>`. The build always runs; the
//! record says what can be established about it:
//!
//! - **The compiler.** The driver Cargo launched must be the toolchain's own
//!   `rustc`, or a rustup proxy (the `rustup` binary under the name `rustc`),
//!   which runs the toolchain's own `rustc`. Any other driver could change
//!   the arguments the compiler sees: the record is then refused.
//! - **The arguments.** A response file (`@file`) is read once, now, and rustc
//!   is run on a private snapshot of it (rustc expands an argument once, so
//!   an `@…` value inside it stays literal, as it would have). The recorded
//!   vector is the one rustc expanded.
//! - **What it wrote.** rustc's own artifact notifications
//!   (`--json=artifacts`): never a file found by its name.
//! - **What its link used.** For the AArch64 GNU LLD link, the linker
//!   reads private copies of the Rust archives we hash. Its dependency file
//!   must agree with those copies. The record retains the OS argument vector.
//!
//! When rustc succeeds and `BUTTERFLY_RUSTC_RECORD` names a folder, one JSON
//! file is written there, named by its SHA-256.

#[path = "rustc_record/link.rs"]
mod link;

use butterfly_ingest::object_mcdc::rustc_args;
use butterfly_omcdc::trace::sha256_hex;
use std::ffi::OsString;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

const SCHEMA: &str = "butterfly-rustc-args/4";

fn sha256_file(p: &Path) -> Option<String> {
    Some(sha256_hex(&std::fs::read(p).ok()?))
}

/// The arguments as rustc would read them, each top-level `@path` replaced by
/// the lines of that file (read once, now); and whether any was. `Err` says
/// why that cannot be done exactly.
fn expanded(args: &[OsString]) -> Result<(Vec<String>, bool), String> {
    let mut out = Vec::new();
    let mut any = false;
    for a in args {
        let s = a.to_str().ok_or("an argument is not UTF-8")?;
        if s.starts_with("@shell:") {
            return Err(format!("`{s}` is a shell-quoted response file, which this version does not expand"));
        }
        match s.strip_prefix('@') {
            Some(path) => {
                let text = std::fs::read_to_string(path).map_err(|e| format!("the response file {path}: {e}"))?;
                out.extend(text.lines().map(str::to_string));
                any = true;
            }
            None => out.push(s.to_string()),
        }
    }
    Ok((out, any))
}

/// Where `program` is, as the operating system would find it.
fn resolve(program: &Path) -> Option<PathBuf> {
    if program.components().count() > 1 {
        return Some(program.to_path_buf());
    }
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(program)).find(|c| c.is_file())
}

/// The compiler behind `driver`: the toolchain's own rustc, its digest,
/// sysroot and release, and the driver's identity. `Err` when the driver is
/// neither that rustc nor a rustup proxy.
fn compiler(driver: &Path) -> Result<serde_json::Value, String> {
    let out = |arg: &[&str]| -> Result<String, String> {
        let o = std::process::Command::new(driver).args(arg).output().map_err(|e| format!("{}: {e}", driver.display()))?;
        if !o.status.success() {
            return Err(format!("{} {} failed", driver.display(), arg.join(" ")));
        }
        String::from_utf8(o.stdout).map_err(|_| "rustc's output is not UTF-8".to_string())
    };
    let sysroot = PathBuf::from(out(&["--print", "sysroot"])?.trim());
    let own = sysroot.join("bin").join(if cfg!(windows) { "rustc.exe" } else { "rustc" });
    let release = out(&["-vV"])?.lines().find_map(|l| l.strip_prefix("release: ").map(str::to_string)).ok_or("rustc -vV names no release")?;
    let sha256 = sha256_file(&own).ok_or_else(|| format!("{} cannot be read", own.display()))?;
    let path = resolve(driver).ok_or_else(|| format!("the driver {} cannot be found", driver.display()))?;
    let driver_sha = sha256_file(&path).ok_or_else(|| format!("the driver {} cannot be read", path.display()))?;
    let rustup = std::env::var_os("CARGO_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo"))).map(|p| p.join("bin/rustup"));
    let kind = if driver_sha == sha256 {
        "rustc"
    } else if path.file_name().and_then(|s| s.to_str()) == Some("rustc") && rustup.as_deref().and_then(sha256_file).as_deref() == Some(driver_sha.as_str()) {
        let proxy = rustup.as_ref().expect("checked above");
        let selected = std::process::Command::new(proxy).args(["which", "rustc"]).output().map_err(|e| e.to_string())?;
        if !selected.status.success() || Path::new(String::from_utf8_lossy(&selected.stdout).trim()).canonicalize().ok() != own.canonicalize().ok() {
            return Err("rustup did not select the reported compiler".into());
        }
        "rustup-proxy"
    } else {
        return Err(format!(
            "the driver Cargo launched ({}) is neither the toolchain's rustc nor a rustup proxy: what the compiler was given cannot be established",
            path.display()
        ));
    };
    Ok(serde_json::json!({
        "driver": {"path": path.display().to_string(), "sha256": driver_sha, "kind": kind},
        "path": own.display().to_string(),
        "sysroot": sysroot.display().to_string(),
        "sha256": sha256,
        "release": release,
    }))
}

fn write_response(path: &Path, argv: &[String]) -> Result<(), String> {
    let mut file = link::private_file(path).map_err(|e| e.to_string())?;
    for a in argv {
        if a.contains(['\n', '\r']) {
            return Err("an argument contains a line break".into());
        }
        writeln!(file, "{a}").map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn write_record(value: &serde_json::Value) {
    let Some(dir) = std::env::var_os("BUTTERFLY_RUSTC_RECORD") else { return };
    let bytes = serde_json::to_vec_pretty(value).expect("serialises");
    let name = sha256_hex(&bytes);
    let dir = PathBuf::from(dir);
    let written = std::fs::create_dir_all(&dir).and_then(|()| {
        // A private name, then a rename: concurrent rustc runs never see a
        // partial record.
        let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
        std::fs::write(&tmp, &bytes)?;
        std::fs::rename(&tmp, dir.join(format!("{name}.json")))
    });
    if let Err(e) = written {
        eprintln!("butterfly-rustc-record: writing the record in {}: {e}", dir.display());
        std::process::exit(1);
    }
}

fn main() {
    let argv0 = std::env::args_os().next().map(PathBuf::from).unwrap_or_default();
    if argv0.file_name().and_then(|n| n.to_str()) == Some("rust-lld") {
        let code = link::run(argv0.parent().unwrap_or(Path::new(".")), &std::env::args_os().skip(1).collect::<Vec<_>>()).unwrap_or_else(|e| {
            eprintln!("butterfly-rustc-record: {e:#}");
            1
        });
        std::process::exit(code);
    }
    std::process::exit(record_build());
}

fn record_build() -> i32 {
    let mut args = std::env::args_os().skip(1);
    let Some(driver) = args.next() else {
        eprintln!("butterfly-rustc-record: use as RUSTC_WRAPPER (Cargo runs it as `<wrapper> <rustc> <arguments>`)");
        return 2;
    };
    let driver = PathBuf::from(driver);
    let original: Vec<OsString> = args.collect();
    let recording = std::env::var_os("BUTTERFLY_RUSTC_RECORD").is_some();
    // What rustc runs with, and what is recorded. When the record cannot be
    // exact, rustc runs on the original arguments and the record is refused.
    let mut problem: Option<String> = None;
    let mut run_with: Vec<OsString> = original.clone();
    let mut argv: Vec<String> = Vec::new();
    let mut private = None;
    let mut expect_capture = false;
    if recording {
        let setup = (|| -> Result<(), String> {
            if std::env::var_os("RUSTC_WORKSPACE_WRAPPER").is_some() {
                return Err("RUSTC_WORKSPACE_WRAPPER is set: the program run as rustc is not the compiler".into());
            }
            let (v, from_files) = expanded(&original)?;
            argv = v;
            let fields = rustc_args(&argv.iter().map(String::as_str).collect::<Vec<_>>()).ok();
            let flight = fields.as_ref().filter(|a| {
                a.target.as_deref() == Some("aarch64-unknown-none-softfloat")
                    && a.crate_types.iter().any(|t| t == "bin")
                    && !a.query
                    && (a.emits.is_empty() || a.emits.iter().any(|e| e == "link"))
            });
            if from_files || flight.is_some() {
                let dir = link::scratch().map_err(|e| e.to_string())?;
                private = Some(dir);
                let dir = private.as_ref().unwrap().path();
                if dir.to_str().is_none() {
                    return Err("the private directory name is not UTF-8".into());
                }
                if from_files {
                    let response = dir.join("arguments");
                    write_response(&response, &argv)?;
                    run_with = vec![format!("@{}", response.display()).into()];
                }
                if let Some(fields) = flight {
                    let delegate = fields.linker.as_deref().unwrap_or("rust-lld");
                    if Path::new(delegate).file_name().and_then(|s| s.to_str()) != Some("rust-lld") {
                        return Err("the configured linker is outside the qualified GNU LLD configuration".into());
                    }
                    let shim = link::install(dir, delegate).map_err(|e| e.to_string())?;
                    let intercepted = format!("-Clinker={}", shim.display());
                    run_with.push(intercepted.clone().into());
                    argv.push(intercepted);
                    expect_capture = true;
                }
            }
            Ok(())
        })();
        if let Err(e) = setup {
            problem = Some(e);
            run_with.clone_from(&original);
        }
    }
    let mut child = match std::process::Command::new(&driver).args(&run_with).stderr(std::process::Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("butterfly-rustc-record: running {}: {e}", driver.display());
            return 1;
        }
    };
    // rustc's stderr, passed through byte for byte; its artifact
    // notifications kept.
    let mut artifacts: Vec<(String, String)> = Vec::new();
    {
        let mut err = std::io::BufReader::new(child.stderr.take().expect("piped"));
        let mut out = std::io::stderr().lock();
        let mut line = Vec::new();
        while err.read_until(b'\n', &mut line).unwrap_or(0) > 0 {
            let _ = out.write_all(&line);
            if line.starts_with(b"{\"$message_type\":\"artifact\"") {
                if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&line) {
                    if let (Some(a), Some(e)) = (v["artifact"].as_str(), v["emit"].as_str()) {
                        artifacts.push((a.to_string(), e.to_string()));
                    }
                }
            }
            line.clear();
        }
    }
    let status = match child.wait() {
        Ok(status) => status,
        Err(e) => {
            eprintln!("butterfly-rustc-record: waiting for {driver:?}: {e}");
            return 1;
        }
    };
    if !status.success() {
        return status.code().unwrap_or(1);
    }
    if !recording {
        return 0;
    }
    let capture = if expect_capture {
        match link::read(private.as_ref().expect("installed shim").path()) {
            Ok(c) => Some(c),
            Err(e) => {
                problem = Some(format!("no linker command could be established: {e:#}"));
                None
            }
        }
    } else {
        None
    };
    drop(private);
    let compiler = compiler(&driver);
    let record = match (problem, compiler) {
        (Some(why), _) | (None, Err(why)) => serde_json::json!({"schema": SCHEMA, "refused": why}),
        (None, Ok(compiler)) => {
            let outputs: Vec<serde_json::Value> =
                artifacts.iter().map(|(path, emit)| serde_json::json!({"emit": emit, "path": path, "sha256": sha256_file(Path::new(path))})).collect();
            if let Some(c) = &capture {
                if !outputs.iter().any(|o| o["emit"] == "link" && o["sha256"].as_str() == Some(&c.output_sha256)) {
                    write_record(&serde_json::json!({"schema":SCHEMA,"refused":"the linked output did not match a rustc artifact"}));
                    return 0;
                }
            }
            serde_json::json!({
                "schema": SCHEMA,
                "compiler": compiler,
                "argv": argv,
                "outputs": outputs,
                "linkerCommand": capture.is_some(),
                "linkerProgram": capture.as_ref().map(|c| &c.program),
                "linkerArgv": capture.as_ref().map(|c| &c.argv),
                "linked": capture.as_ref().map(|c| &c.linked),
            })
        }
    };
    write_record(&record);
    0
}

// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Capture the qualified ELF link at the linker boundary. The original linker
//! runs once. An unsupported invocation still runs and produces no attestation.

use anyhow::{anyhow, bail, ensure, Context, Result};
use butterfly_ingest::object_mcdc::{linker_inputs, rust_link_input};
use butterfly_omcdc::trace::sha256_hex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) fn private_file(path: &Path) -> std::io::Result<File> {
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

pub(super) fn scratch() -> std::io::Result<tempfile::TempDir> {
    let mut b = tempfile::Builder::new();
    b.prefix("butterfly-rustc-record-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        b.permissions(fs::Permissions::from_mode(0o700));
    }
    b.tempdir()
}

pub(super) fn install(dir: &Path, delegate: &str) -> Result<PathBuf> {
    let shim = dir.join("rust-lld");
    serde_json::to_writer(private_file(&dir.join("delegate.json"))?, delegate)?;
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(std::env::current_exe()?, &shim)?;
        Ok(shim)
    }
    #[cfg(not(unix))]
    bail!("link capture requires a Unix host")
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Capture {
    pub(super) program: PathBuf,
    pub(super) argv: Vec<String>,
    pub(super) linked: Vec<Library>,
    pub(super) output_sha256: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Library {
    path: String,
    sha256: String,
}

struct Prepared {
    argv: Vec<String>,
    forwarded: Vec<OsString>,
    output: PathBuf,
    linked: Vec<Library>,
    copies: BTreeSet<PathBuf>,
    dependencies: PathBuf,
}

impl Prepared {
    fn new(dir: &Path, args: &[OsString]) -> Result<Self> {
        let argv = args.iter().map(|a| a.to_str().map(str::to_owned).context("link argument is not UTF-8")).collect::<Result<Vec<_>>>()?;
        let (output, _) = linker_inputs(&argv).map_err(anyhow::Error::msg)?;
        let output = PathBuf::from(output);
        ensure!(!argv.iter().any(|a| a.starts_with("--dependency-file") || a == "-dependency-file"), "the build already requests a linker dependency file");
        let dependencies = dir.join("dependencies");
        // Precreate owner-only. LLD truncates this file when the link succeeds.
        private_file(&dependencies)?;
        let mut linked = Vec::new();
        let mut copies = BTreeSet::new();
        let mut forwarded = Vec::new();
        for arg in &argv {
            if arg.starts_with('-') || !rust_link_input(arg) {
                forwarded.push(OsString::from(arg));
                continue;
            }
            ensure!(arg.ends_with(".rlib"), "dynamic library {arg} is outside the qualified link");
            let bytes = fs::read(arg).with_context(|| format!("reading {arg}"))?;
            ensure!(bytes.starts_with(b"!<arch>\n"), "{arg} is not a self-contained Rust archive");
            let sub = dir.join(format!("lib-{}", linked.len()));
            fs::create_dir(&sub)?;
            let copy = sub.join(Path::new(arg).file_name().context("missing archive name")?);
            private_file(&copy)?.write_all(&bytes)?;
            linked.push(Library { path: arg.clone(), sha256: sha256_hex(&bytes) });
            copies.insert(copy.clone());
            forwarded.push(copy.into_os_string());
        }
        forwarded.push(format!("--dependency-file={}", dependencies.display()).into());
        Ok(Self { argv, forwarded, output, linked, copies, dependencies })
    }

    fn finish(self, program: PathBuf) -> Result<Capture> {
        let text = fs::read_to_string(&self.dependencies)?;
        let seen = dependencies(&text, &self.output)?;
        ensure!(seen == self.copies, "LLD read Rust or shared libraries outside the measured snapshots");
        let output_sha256 = super::sha256_file(&self.output).context("reading the linked output")?;
        Ok(Capture { program, argv: self.argv, linked: self.linked, output_sha256 })
    }
}

/// LLD emits one prerequisite per continuation line and repeats each as a
/// phony rule. Validate both halves before treating the inventory as complete.
fn dependencies(text: &str, output: &Path) -> Result<BTreeSet<PathBuf>> {
    let (rule, phony) = text.split_once("\n\n").context("incomplete LLD dependency file")?;
    let mut lines = rule.split(" \\\n");
    ensure!(lines.next().and_then(|s| s.strip_suffix(':')).map(Path::new) == Some(output), "wrong dependency target");
    let recorded: Vec<_> = lines.map(|s| s.strip_prefix(' ').filter(|s| !s.is_empty()).context("malformed dependency")).collect::<Result<_>>()?;
    ensure!(!recorded.is_empty(), "empty dependency rule");
    let repeated: Vec<_> = phony.trim_end_matches('\n').split("\n\n").map(|s| s.strip_suffix(':')).collect();
    ensure!(recorded.iter().copied().map(Some).eq(repeated), "incomplete LLD dependency inventory");
    let mut seen = BTreeSet::new();
    for dep in recorded {
        let mut path = String::new();
        let mut chars = dep.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => match chars.next() {
                    Some(' ') => path.push(' '),
                    _ => bail!("unsupported dependency escape"),
                },
                '\n' | '\r' | '$' | '#' => bail!("unsupported dependency spelling"),
                _ => path.push(c),
            }
        }
        if rust_link_input(&path) {
            seen.insert(PathBuf::from(path));
        }
    }
    Ok(seen)
}

pub(super) fn run(dir: &Path, args: &[OsString]) -> Result<i32> {
    let delegate: String = serde_json::from_slice(&fs::read(dir.join("delegate.json"))?)?;
    if let Err(e) = private_file(&dir.join("called")) {
        fs::write(dir.join("ambiguous"), e.to_string())?;
        return Ok(Command::new(delegate).args(args).status()?.code().unwrap_or(1));
    }
    let prepared = Prepared::new(dir, args);
    let forwarded = prepared.as_ref().map(|p| p.forwarded.as_slice()).unwrap_or(args);
    let program = super::resolve(Path::new(&delegate)).and_then(|p| p.canonicalize().ok());
    let status = Command::new(&delegate).args(forwarded).status()?;
    if status.success() {
        // The program that ran, resolved: the name checked before the link
        // was the one asked for, which a link can stand behind (review of
        // 0440d16).
        let capture = prepared.and_then(|p| {
            let program = program.context("the linker executable could not be resolved")?;
            anyhow::ensure!(
                program.file_name().and_then(|n| n.to_str()) == Some("rust-lld"),
                "the linker resolves to {}, not rust-lld: it is outside the qualified GNU LLD configuration",
                program.display()
            );
            p.finish(program)
        });
        let value = match capture {
            Ok(capture) => serde_json::to_value(capture)?,
            Err(e) => serde_json::json!({"refused": format!("{e:#}")}),
        };
        // A missing/incomplete receipt withholds credit in the parent. The
        // compiler still receives the status of the linker that just ran.
        if let Err(e) = private_file(&dir.join("capture.json")).map_err(anyhow::Error::from).and_then(|f| serde_json::to_writer(f, &value).map_err(anyhow::Error::from)) {
            eprintln!("butterfly-rustc-record: saving the linker capture: {e}");
        }
    }
    Ok(status.code().unwrap_or(1))
}

pub(super) fn read(dir: &Path) -> Result<Capture> {
    ensure!(!dir.join("ambiguous").exists(), "several linker invocations for one compiler invocation");
    let value: serde_json::Value = serde_json::from_slice(&fs::read(dir.join("capture.json")).context("no completed linker capture")?)?;
    if let Some(reason) = value["refused"].as_str() {
        return Err(anyhow!("{reason}"));
    }
    Ok(serde_json::from_value(value)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_replacement_cannot_change_the_bytes_the_linker_reads() {
        let dir = scratch().unwrap();
        let original = dir.path().join("libleaf.rlib");
        fs::write(&original, b"!<arch>\nfirst").unwrap();
        let out = dir.path().join("flight");
        let args = ["-flavor", "gnu", "unit.o", original.to_str().unwrap(), "-o", out.to_str().unwrap()].map(OsString::from);
        let prepared = Prepared::new(dir.path(), &args).unwrap();
        fs::write(&original, b"!<arch>\nsecond").unwrap();
        let copy = Path::new(&prepared.forwarded[3]);
        assert_eq!(fs::read(copy).unwrap(), b"!<arch>\nfirst");
        assert_eq!(prepared.linked[0].sha256, sha256_hex(b"!<arch>\nfirst"));
        fs::write(&out, b"output").unwrap();
        fs::write(&prepared.dependencies, format!("{}: \\\n {}\n\n{}:\n\n", out.display(), original.display(), original.display())).unwrap();
        assert!(prepared.finish(PathBuf::from("/tools/rust-lld")).unwrap_err().to_string().contains("outside the measured snapshots"));
    }

    #[test]
    fn an_incomplete_command_or_dependency_list_is_refused() {
        for args in [vec![], vec!["-flavor", "gnu"], vec!["-flavor", "gnu", "unit.o", "-o", "flight", "@more"]] {
            assert!(linker_inputs(&args.into_iter().map(str::to_owned).collect::<Vec<_>>()).is_err());
        }
        for text in ["", "unknown", "flight: \\\n leaf.rlib\n\nother.rlib:\n", "wrong: \\\n leaf.rlib\n\nleaf.rlib:\n"] {
            assert!(dependencies(text, Path::new("flight")).is_err());
        }
    }

    #[test]
    fn response_snapshots_preserve_all_arguments_and_are_private() {
        let dir = scratch().unwrap();
        let location = dir.path().to_owned();
        let response = location.join("arguments");
        let args = ["@literal", "", "", "-L", ""].map(str::to_owned);
        super::super::write_response(&response, &args).unwrap();
        assert_eq!(fs::read_to_string(&response).unwrap().lines().collect::<Vec<_>>(), args);
        assert!(super::super::write_response(&response, &args).is_err());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&location).unwrap().permissions().mode() & 0o777, 0o700);
            assert_eq!(fs::metadata(&response).unwrap().permissions().mode() & 0o777, 0o600);
        }
        drop(dir);
        assert!(!location.exists());
    }
}

// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Resolve virtual Rust paths against an installed compiler's actual debug
//! units. A string in a symbol, metadata member or unrelated target is not
//! evidence of a compilation unit.

use super::{read_file, rustc_commit, rustc_name};
use crate::objectcode::{self, RustCompiler, SourceUnit};
use object::read::archive::ArchiveFile;
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};

#[derive(Default)]
struct Library {
    units: Vec<(SourceUnit, BTreeSet<PathBuf>)>,
}
fn read_archive(path: &Path) -> Option<Library> {
    let bytes = read_file(path, 256 << 20).ok()??;
    let archive = ArchiveFile::parse(&*bytes).ok()?;
    let mut library = Library::default();
    for member in archive.members() {
        let member = member.ok()?;
        if !member.name().ends_with(b".o") {
            continue;
        }
        let file = object::File::parse(member.data(&*bytes).ok()?).ok()?;
        let target = objectcode::target_key(&file);
        let (sections, endian, _) = objectcode::dwarf_sections_of(&file, true).ok()?;
        let dwarf = sections.borrow(|s| gimli::EndianSlice::new(s, endian));
        let mut units = dwarf.units();
        while let Some(header) = units.next().ok()? {
            let unit = dwarf.unit(header).ok()?;
            let id = objectcode::source_unit(&dwarf, &unit, &target).ok()?;
            if id.rust.is_none() {
                continue;
            }
            let Some(program) = unit.line_program.as_ref() else { continue };
            let mut files = BTreeSet::new();
            for f in program.header().file_names() {
                let mut p = PathBuf::from(&id.dir);
                if let Some(dir) = f.directory(program.header()) {
                    p.push(dwarf.attr_string(&unit, dir).ok()?.to_string_lossy().as_ref());
                }
                p.push(dwarf.attr_string(&unit, f.path_name()).ok()?.to_string_lossy().as_ref());
                files.insert(p);
            }
            library.units.push((id, files));
        }
    }
    Some(library)
}

fn library(lib: &Path, name: &str) -> Library {
    let prefix = format!("lib{name}-");
    let Ok(entries) = lib.read_dir() else { return Library::default() };
    let mut files = entries.flatten().filter(|e| {
        let name = e.file_name();
        let n = name.to_string_lossy();
        n.starts_with(&prefix) && n.ends_with(".rlib")
    });
    let Some(f) = files.next() else { return Library::default() };
    if files.next().is_some() {
        return Library::default();
    }
    read_archive(&f.path()).unwrap_or_default()
}

struct Installed {
    root: PathBuf,
    lib: PathBuf,
    compiler: RustCompiler,
    commit: String,
    libraries: HashMap<String, Library>,
    sources: Option<BTreeSet<String>>,
}
impl Installed {
    fn read(root: &Path, lib: PathBuf) -> Option<Self> {
        let core = library(&lib, "core");
        let (id, _) = core.units.iter().find(|(u, _)| u.name.contains("/@/core."))?;
        let commit = rustc_commit(id.dir.strip_prefix("/rustc/")?)?;
        let compiler = id.rust.clone()?;
        if !compiler.producer.contains(&commit[..9]) {
            return None;
        }
        Some(Self { root: root.into(), lib, compiler, commit, sources: None, libraries: HashMap::from([("core".into(), core)]) })
    }
    fn get(&mut self, name: &str) -> &Library {
        self.libraries.entry(name.to_owned()).or_insert_with(|| library(&self.lib, name))
    }

    fn owns(&mut self, p: &Path, by: &SourceUnit) -> bool {
        if by.rust.as_ref() != Some(&self.compiler) {
            return false;
        }
        if p.starts_with("/rustc") && !rustc_name(p).is_some_and(|(c, _)| c == self.commit) {
            return false;
        }
        let Some((primary, codegen)) = by.name.rsplit_once("/@/") else { return false };
        let Some((krate, _)) = codegen.split_once('.') else { return false };
        if !crate_name(krate) {
            return false;
        }
        if Path::new(&by.dir).starts_with("/rustc") || Path::new(&by.dir).starts_with("/rust/deps") {
            return self.get(krate).units.iter().any(|(u, files)| u.name == by.name && u.dir == by.dir && u.rust == by.rust && files.contains(p));
        }
        // A project compilation unit can instantiate generic dependency
        // functions. The primary source itself never qualifies this way.
        if !p.starts_with("/rust/deps") || by.declarations.is_empty() || Path::new(primary).starts_with("/rust") || Path::new(primary).starts_with("/rustc") {
            return false;
        }
        let Ok(tail) = p.strip_prefix("/rust/deps") else { return false };
        if !tail.components().all(|x| matches!(x, Component::Normal(_))) {
            return false;
        }
        let Some((package, rel)) = tail.to_str().and_then(|n| n.split_once('/')) else { return false };
        let Some((dep, _)) = package.rsplit_once('-') else { return false };
        let dep = dep.replace('-', "_");
        if !crate_name(&dep) || !rel.starts_with("src/") {
            return false;
        }
        let compiler = self.compiler.clone();
        let matches = self.get(&dep).units.iter().any(|(u, _)| {
            if u.rust.as_ref() != Some(&compiler) || u.dir != format!("/rust/deps/{package}") {
                return false;
            }
            let Some((_, cgu)) = u.name.rsplit_once("/@/") else { return false };
            let Some((name, hash)) = cgu.split_once('.').and_then(|(name, h)| Some((name, h.split_once("-cgu.")?.0))) else { return false };
            name == dep && by.declarations.contains(&format!("{name}[{hash}]"))
        });
        if !matches {
            return false;
        }
        let vendor = self.root.join("lib/rustlib/src/rust/library/vendor").join(package);
        let Some(sums) = read_file(&vendor.join(".cargo-checksum.json"), 16 << 20).ok().flatten() else { return false };
        let Ok(sums) = serde_json::from_slice::<serde_json::Value>(&sums) else { return false };
        let Some(bytes) = read_file(&vendor.join(rel), 16 << 20).ok().flatten() else { return false };
        sums["files"][rel].as_str().is_some_and(|want| format!("{:x}", Sha256::digest(bytes)) == want)
    }
}
fn crate_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 256 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

pub(super) struct Toolchains<'a> {
    roots: &'a [PathBuf],
    installed: Option<Vec<Installed>>,
}
impl<'a> Toolchains<'a> {
    pub(super) fn new(roots: &'a [PathBuf]) -> Self {
        Self { roots, installed: None }
    }
    /// A project unit can inline the installed rust-src. Check every
    /// referring compiler against the target library and the exact file
    /// against rustup's component inventory. Never infer a toolchain from
    /// the suffix of a physical path.
    pub(super) fn installed_source(&mut self, path: &Path, units: &BTreeSet<SourceUnit>) -> bool {
        if units.is_empty() || !self.roots.iter().any(|r| path.starts_with(r.join("lib/rustlib/src/rust/library"))) {
            return false;
        }
        self.candidates().iter_mut().any(|c| {
            let Ok(rel) = path.strip_prefix(&c.root) else { return false };
            if !rel.starts_with("lib/rustlib/src/rust/library") || !units.iter().all(|u| u.rust.as_ref() == Some(&c.compiler)) {
                return false;
            }
            let Some(name) = rel.to_str() else { return false };
            let inventory = c.sources.get_or_insert_with(|| {
                read_file(&c.root.join("lib/rustlib/manifest-rust-src"), 16 << 20)
                    .ok()
                    .flatten()
                    .and_then(|b| String::from_utf8(b).ok())
                    .unwrap_or_default()
                    .lines()
                    .filter_map(|s| s.strip_prefix("file:").map(str::to_owned))
                    .collect()
            });
            inventory.contains(name)
        })
    }

    fn candidates(&mut self) -> &mut Vec<Installed> {
        self.installed.get_or_insert_with(|| {
            self.roots
                .iter()
                .flat_map(|root| root.join("lib/rustlib").read_dir().into_iter().flatten().flatten().filter_map(move |t| Installed::read(root, t.path().join("lib"))))
                .collect()
        })
    }

    pub(super) fn owner(&mut self, p: &Path, units: Option<&BTreeSet<SourceUnit>>) -> Result<(), String> {
        let Some(units) = units.filter(|u| !u.is_empty()) else { return Err("no unit that gives it is recorded".into()) };
        let virtual_root = if p.starts_with("/rustc") { Path::new("/rustc") } else { Path::new("/rust/deps") };
        if !virtual_root.symlink_metadata().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
            return Err("virtual root is present or inaccessible".into());
        }
        for by in units {
            if by.rust.is_some() && (p.starts_with("/rustc") || p.starts_with("/rust/deps")) {
                let candidates = self.candidates();
                if candidates.iter_mut().any(|c| c.owns(p, by)) {
                    continue;
                }
                if !candidates.iter().any(|c| Some(&c.compiler) == by.rust.as_ref()) {
                    return Err(format!(
                        "given by the unit {}, built in {}, which no Rust toolchain here holds for that file (no matching compiler and target debug inventory)",
                        by.name, by.dir
                    ));
                }
            }
            return Err(format!("given by the unit {}, built in {}, which no Rust toolchain here holds for that file", by.name, by.dir));
        }
        Ok(())
    }
}

/// The controlled builder independently pins the SDK and package database.
/// Check file membership and installed bytes. Neither a path prefix nor
/// an arbitrary source manifest provides this exception.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[derive(Default)]
pub(super) struct Sdk(Option<HashMap<String, String>>);

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn installed(path: &Path, cap: u64) -> Option<Vec<u8>> {
    use std::os::unix::fs::MetadataExt;
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.uid() != 0 || meta.mode() & 0o022 != 0 || path.canonicalize().ok()? != path {
        return None;
    }
    read_file(path, cap).ok()?
}

#[cfg(target_os = "macos")]
impl Sdk {
    const HEADERS: &str = "Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk/usr/include/";

    // Only the hash2 layout of the installed resource seal is recognised.
    fn inventory(text: &str) -> HashMap<String, String> {
        let mut entries = HashMap::new();
        let mut lines = text.lines().map(str::trim);
        while let Some(line) = lines.next() {
            let Some(k) = line.strip_prefix("<key>").and_then(|s| s.strip_suffix("</key>")).filter(|s| s.starts_with(Self::HEADERS)) else { continue };
            if lines.next() == Some("<dict>") && lines.next() == Some("<key>hash2</key>") && lines.next() == Some("<data>") {
                let Some(hash) = lines.next() else { break };
                if lines.next() == Some("</data>") && entries.insert(k.to_owned(), hash.to_owned()).is_some() {
                    return HashMap::new();
                }
            }
        }
        entries
    }

    pub(super) fn owns(&mut self, path: &Path, limit: u64) -> bool {
        use base64::{engine::general_purpose::STANDARD, Engine};
        const CONTENTS: &str = "/Applications/Xcode.app/Contents";
        let Some(key) = path.strip_prefix(CONTENTS).ok().and_then(Path::to_str).filter(|k| k.starts_with(Self::HEADERS) && k.ends_with(".h")) else { return false };
        let inventory = self.0.get_or_insert_with(|| {
            let seal = Path::new(CONTENTS).join("_CodeSignature/CodeResources");
            installed(&seal, 64 << 20).and_then(|b| String::from_utf8(b).ok()).map(|t| Self::inventory(&t)).unwrap_or_default()
        });
        inventory.get(key).is_some_and(|want| installed(path, limit).is_some_and(|bytes| STANDARD.encode(Sha256::digest(bytes)) == *want))
    }
}

#[cfg(target_os = "linux")]
impl Sdk {
    pub(super) fn owns(&mut self, path: &Path, limit: u64) -> bool {
        let Some(key) = path.strip_prefix("/").ok().and_then(Path::to_str).filter(|k| k.starts_with("usr/include/") && k.ends_with(".h")) else { return false };
        let arch = match std::env::consts::ARCH {
            "x86_64" => "amd64",
            "aarch64" => "arm64",
            _ => return false,
        };
        let inventory = self.0.get_or_insert_with(|| {
            let sums = format!("/var/lib/dpkg/info/libc6-dev:{arch}.md5sums");
            let Some(text) = installed(Path::new(&sums), 16 << 20).and_then(|b| String::from_utf8(b).ok()) else { return HashMap::new() };
            let mut entries = HashMap::new();
            for line in text.lines() {
                let Some((checksum, name)) = line.split_once("  ") else { return HashMap::new() };
                if entries.insert(name.to_owned(), checksum.to_owned()).is_some() {
                    return HashMap::new();
                }
            }
            entries
        });
        inventory.get(key).is_some_and(|want| {
            installed(path, limit).is_some_and(|bytes| {
                use md5::{Digest, Md5};
                format!("{:x}", Md5::digest(bytes)) == *want
            })
        })
    }
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn sdk_inventory_needs_a_unique_exact_header_and_a_complete_hash2_entry() {
    let key = format!("{}types/fault.h", Sdk::HEADERS);
    let entry = format!("<key>{key}</key>\n<dict>\n<key>hash2</key>\n<data>\nexample\n</data>\n</dict>\n");
    assert_eq!(Sdk::inventory(&entry).get(&key).unwrap(), "example");
    for bad in [entry.replace("hash2", "hash"), entry.replace("</data>", ""), entry.repeat(2), entry.replace(Sdk::HEADERS, "project/")] {
        assert!(Sdk::inventory(&bad).is_empty());
    }
}

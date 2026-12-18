// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! A build-supplied inverse map for DWARF paths. Bind it to the exact
//! objects, including separate debug files, before using any of its names.
//! A build producer unable to supply a one-to-one mapping must omit it.

use super::{artifact, contained_sources, limits, objectcode, revision, sha_hex, IngestOptions, InputArtifact};
use anyhow::{ensure, Context, Result};
use butterfly_model::revision::{SourceRevision, Vcs};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: String,
    artifacts: Vec<String>,
    files: Vec<Origin>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Origin {
    recorded: String,
    source: String,
    // An alias needs its build-time physical path. A legacy source
    // is itself an absolute physical name.
    resolved: Option<String>,
    sha256: String,
}

pub(super) struct Snapshot {
    recorded: String,
    path: PathBuf,
    spelled: PathBuf,
    bytes: Vec<u8>,
}
impl Snapshot {
    pub(super) fn spelling(&self) -> &std::ffi::OsStr {
        self.spelled.as_os_str()
    }

    pub(super) fn matches(&self, file: &revision::BuildFile<'_>) -> bool {
        file.path.as_os_str() == self.path.as_os_str() && file.bytes == Some(self.bytes.as_slice())
    }

    pub(super) fn file(&self) -> revision::BuildFile<'_> {
        revision::BuildFile { path: self.path.clone(), spelled: Some(self.spelled.clone()), bytes: Some(&self.bytes), recorded: revision::Recorded::Nothing }
    }
}

pub(super) fn load(
    path: &Path,
    opts: &IngestOptions,
    inputs: &mut Vec<InputArtifact>,
    names: &BTreeMap<String, objectcode::NameMd5>,
    lim: &limits::Limits,
) -> Result<Vec<Snapshot>> {
    let bytes = limits::read_bounded(path, limits::Kind::Auxiliary, lim).map_err(|e| anyhow::anyhow!("{e}"))?;
    let manifest: Manifest = serde_json::from_slice(&bytes).context("reading --source-origins")?;
    ensure!(manifest.schema == "butterfly-source-origins/1", "unsupported source origins schema");
    let expected = inputs.iter().filter(|i| matches!(i.role.as_str(), "object" | "dwarf")).map(|i| &i.sha256);
    ensure!(!manifest.artifacts.is_empty() && expected.eq(&manifest.artifacts), "source origins do not match the analyzed object and debug inputs");
    ensure!(!names.is_empty() && !manifest.files.is_empty(), "source origins must identify the original sources");
    let mut seen = BTreeSet::new();
    let mut originals = BTreeSet::new();
    let mut snapshots = Vec::new();
    for entry in manifest.files {
        let record = names.get(&entry.recorded).with_context(|| format!("unknown recorded name {}", entry.recorded))?;
        ensure!(record.contributors == 1, "ambiguous source origin {} has {} contributing DWARF file entries. Rebuild with distinct paths", entry.recorded, record.contributors);
        ensure!(seen.insert(entry.recorded.clone()), "duplicate recorded name in source origins");
        let spelled = PathBuf::from(&entry.source);
        ensure!(spelled.is_absolute(), "source origins require absolute original paths");
        ensure!(spelled.metadata().is_ok_and(|m| m.is_file()), "{} is not a regular source file", entry.source);
        let mut placed = contained_sources(&[&entry.source], opts.source_root.as_deref(), opts.allow_external_source, lim)?;
        let (real, content) = placed.read.remove(&entry.source).with_context(|| format!("cannot read original source {} within the allowed roots", entry.source))?;
        let expected = Path::new(entry.resolved.as_deref().unwrap_or(&entry.source));
        // Compare the open descriptor's path with the build-time spelling.
        // Resolving both now would follow a retargeted alias twice.
        ensure!(
            expected.is_absolute() && real.as_os_str() == expected.as_os_str(),
            "source origin {} resolves to {}, expected the build-time physical path {}. Record resolved for aliases",
            entry.source,
            real.display(),
            expected.display()
        );
        ensure!(originals.insert(real.clone()), "ambiguous original source {}", entry.source);
        ensure!(sha_hex(&content) == entry.sha256, "{} differs from its source origins digest", entry.source);
        use revision::Recorded::*;
        let agrees = match revision::Recorded::from(record) {
            Nothing => true,
            Conflicting => false,
            Md5(m) | Partly(m) => m == revision::md5(&content),
        };
        ensure!(agrees, "{} conflicts with the build's DWARF checksum", entry.source);
        snapshots.push(Snapshot { recorded: entry.recorded, path: real, spelled, bytes: content });
    }
    // A linked image can also contain virtual paths with no physical
    // original. Only the same proof used in normal ingest can exempt one.
    revision::check_omitted(names.iter().filter(|(name, _)| !seen.contains(*name)))?;
    inputs.push(artifact("source-origins", path, &bytes));
    Ok(snapshots)
}

/// A v1 manifest only binds DWARF inputs. Another translation unit
/// (even one with no debug information) can emit counts at the very
/// same filename. Reject these options before opening coverage sources.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Remap {
    None,
    Debug,
    Coverage,
    Unsupported(&'static str),
}
// Decode only driver forwarding syntax, never an arbitrary option value.
// A separate -Xclang already leaves its operand as the next word.
fn forwarded(mut word: &str) -> &str {
    loop {
        if let Some(inner) = word.strip_prefix("-Xclang=") {
            word = inner;
        } else if word.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("/clang:") || s.eq_ignore_ascii_case("-clang:")) {
            word = &word[7..];
        } else {
            return word;
        }
    }
}

// Nightly options do not have a stable spelling or contract. Support
// only the option used by the Rust coverage adapter. rustc also permits
// grouping switches without values (e.g. -gZ...).
fn nightly_option(arg: &str) -> Option<&str> {
    arg.strip_prefix('-')?.trim_start_matches(['g', 'O', 'v', 'V', 'h']).strip_prefix('Z')
}

impl Remap {
    // Classify one effective argument, never substrings of a macro,
    // include directory or a linker option. Keep a refusal sticky.
    fn observe(&mut self, arg: &str, next: Option<&str>) {
        if matches!(self, Self::Unsupported(_)) {
            return;
        }
        let arg = forwarded(arg);
        let name = arg.split_once('=').map_or(arg, |(name, _)| name);
        if let Some(z) = nightly_option(arg) {
            let option = if z.is_empty() { next.unwrap_or_default() } else { z };
            if option != "coverage-options=condition" {
                *self = Self::Unsupported("unsupported Rust -Z option");
            }
        } else if arg.starts_with("-ivfsoverlay") || arg.starts_with("-vfsoverlay") || name == "-remap-file" {
            // Clang can read different bytes while retaining the original
            // filename in both DWARF and the coverage export.
            *self = Self::Unsupported("Clang virtual filesystem or file redirection");
        } else if arg.starts_with('@') || name == "--config" {
            *self = Self::Unsupported("unexpanded response or compiler configuration file");
        } else if matches!(
            name,
            "-ffile-prefix-map"
                | "--remap-path-prefix"
                | "-ffile-compilation-dir"
                | "-fcoverage-prefix-map"
                | "-fcoverage-compilation-dir"
                | "-coverage-prefix-map"
                | "-coverage-compilation-dir"
        ) {
            *self = Self::Coverage;
        } else if *self == Self::None && matches!(name, "-fdebug-prefix-map" | "-fdebug-compilation-dir") {
            *self = Self::Debug;
        }
    }

    pub(super) fn declared(info: Option<&str>) -> Result<Self> {
        let info = info.unwrap_or_default();
        let mut remap = Self::None;
        for (index, line) in info.lines().enumerate() {
            let line = line.trim_start();
            let (key, value) = line
                .split_once('=')
                .filter(|(key, _)| key.trim().starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && !key.trim().contains(char::is_whitespace))
                .unwrap_or(("", line));
            // Scalar metadata may itself contain spaces, quotes or flag names.
            // Keep accepting adapters' own names for compiler argument lists.
            match key.trim() {
                "project" | "variant" | "compiler" | "compiler_instr" | "compiler_path" | "source_root" | "llvm_bin" | "compiler_instr_path" => continue,
                _ => {}
            }
            let mut words = super::build_flags::words(value).peekable();
            while let Some(word) = words.next() {
                let word = word.with_context(|| format!("build-info.txt line {}: cannot establish source remapping", index + 1))?;
                // Only -Wp, is a comma-separated list of forwarded options.
                // Retain commas in include paths and macro definitions.
                let arg = forwarded(&word);
                if let Some(list) = arg.strip_prefix("-Wp,") {
                    for option in list.split(',') {
                        remap.observe(option, None);
                    }
                } else {
                    remap.observe(arg, words.peek().and_then(|w| w.as_deref().ok()));
                }
            }
        }
        Ok(remap)
    }
}

/// Compare the exact coverage bytes used for the saved text, counts and
/// tags. Looking up the coverage filename on disk again would lose that
/// guarantee. A literal debug-only build can have coverage-only inputs.
pub(super) fn reconcile(sources: &[Snapshot], coverage: &[revision::BuildFile<'_>]) -> Result<()> {
    let mut exact = BTreeMap::new();
    let mut recorded = BTreeMap::new();
    let mut traversals = BTreeMap::new();
    let mut physical = BTreeMap::new();
    for s in sources {
        let spelling = std::path::absolute(&s.recorded)?;
        let key = objectcode::normalize(&spelling);
        ensure!(exact.insert(spelling, s).is_none(), "ambiguous recorded coverage origin {}", s.recorded);
        // Distinct retained traversals may shorten to the same key. Only
        // an export that actually uses the short key needs it to be unique.
        recorded.entry(key).and_modify(|slot| *slot = None).or_insert(Some(s));
        // A debug-only remap changes recorded, not the spelling that
        // supplied the counts. Check that spelling independently, even
        // if an unrelated unit really does own the abbreviated name.
        if retains_parent(&s.spelled) {
            traversals.entry(objectcode::normalize(&s.spelled)).and_modify(|slot| *slot = None).or_insert(Some(s));
        }
        physical.insert(&s.path, s);
    }
    for file in coverage {
        let name = file.spelled.as_deref().context("no absolute spelling for coverage source")?;
        // A retained '..' is evidence of the actual walk. Cancelling it
        // here could select an unrelated unit's origin. Keep the reverse
        // check for exporters that did discard a traversal.
        let mapped = if retains_parent(name) {
            exact.get(name).copied()
        } else {
            let key = objectcode::normalize(name);
            let owner = recorded.get(&key).map(|slot| slot.with_context(|| format!("ambiguous recorded coverage origin {}", name.display()))).transpose()?;
            if let Some(candidate) = traversals.get(&key) {
                ensure!(candidate.is_some_and(|s| s.matches(file)), "ambiguous coverage source {}: a build-time path with '..' selects another physical file", name.display());
            }
            owner
        };
        if let Some(s) = mapped.or_else(|| physical.get(&file.path).copied()) {
            ensure!(
                s.matches(file),
                "coverage source {} resolves to {} but must match the physical path and bytes of source origin {}",
                name.display(),
                file.path.display(),
                s.path.display()
            );
        }
    }
    Ok(())
}

/// A coverage-only unit need not have any matching DWARF row. Compare
/// compiler input spellings even when a map covers all the other units.
pub(super) fn check_arguments(info: Option<&str>, coverage: &[revision::BuildFile<'_>]) -> Result<()> {
    let mut names = BTreeMap::new();
    for file in coverage {
        if let Some(name) = &file.spelled {
            if !retains_parent(name) {
                names.insert(objectcode::normalize(name), &file.path);
            }
        }
    }
    for line in info.unwrap_or_default().lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        if !key.trim().starts_with("flags") {
            continue;
        }
        for arg in super::build_flags::words(value) {
            let arg = arg?;
            let path = Path::new(&arg);
            if arg.starts_with('-') || !retains_parent(path) {
                continue;
            }
            let absolute = std::path::absolute(path)?;
            if let Some(expected) = names.get(&objectcode::normalize(&absolute)) {
                ensure!(
                    absolute.canonicalize().is_ok_and(|real| real == **expected),
                    "ambiguous coverage source {}: compiler input {} cannot establish this physical file. Rebuild with direct source paths",
                    expected.display(),
                    path.display()
                );
            }
        }
    }
    Ok(())
}

fn retains_parent(path: &Path) -> bool {
    path.components().any(|c| c == std::path::Component::ParentDir)
}

/// A retained debug spelling can directly contradict a collapsed export
/// even outside a versioned checkout. Use lexical equality to find a
/// possible collision only. The physical destination decides identity.
pub(super) fn check_debug_paths(names: &BTreeMap<String, objectcode::NameMd5>, coverage: &[revision::BuildFile<'_>]) -> Result<()> {
    let mut parents = BTreeMap::<String, Vec<&Path>>::new();
    for name in names.keys() {
        let path = Path::new(name);
        if path.is_absolute() && retains_parent(path) {
            parents.entry(objectcode::normalize(path)).or_default().push(path);
        }
    }
    if parents.is_empty() {
        return Ok(());
    }
    for file in coverage {
        let name = file.spelled.as_deref().context("missing coverage source name")?;
        if retains_parent(name) {
            continue;
        }
        if let Some(paths) = parents.get(&objectcode::normalize(name)) {
            for path in paths {
                if let Ok(real) = path.canonicalize() {
                    ensure!(real == file.path, "ambiguous coverage source {}: the debug spelling {} selects a different physical file", name.display(), path.display());
                }
            }
        }
    }
    Ok(())
}

/// A coverage export can erase the only mention of an ignored link.
/// Look at directory entries, including generated directories, without
/// following links into other trees or reading any file contents. Keep
/// the VCS inventory too, even if the checkout no longer matches it.
fn collect_checkout_links(root: &Path, admin: Option<&str>, links: &mut BTreeSet<PathBuf>, mut remaining: usize) -> Result<()> {
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        let entries = std::fs::read_dir(&dir).with_context(|| format!("cannot inventory coverage directory {}", dir.display()))?;
        for entry in entries {
            remaining = remaining.checked_sub(1).context("coverage source identity cannot be verified within the checkout inventory limit")?;
            let entry = entry.with_context(|| format!("cannot enumerate coverage directory {}", dir.display()))?;
            let kind = entry.file_type().with_context(|| format!("cannot identify coverage entry {}", entry.path().display()))?;
            if kind.is_symlink() {
                links.insert(entry.path());
            } else if kind.is_dir() {
                // Only the administrative directory of the identified root
                // is exempt. A directory name alone is not evidence of one.
                if dir == root && admin.is_some_and(|name| entry.file_name() == name) {
                    continue;
                }
                dirs.push(entry.path());
            }
        }
    }
    Ok(())
}

/// A compiler may open b/link/../f through link -> ../a/sub but put b/f
/// in its coverage table. Checking that b/f agrees with HEAD then proves
/// nothing about the input. Even a matching DWARF row can be from another
/// unit. Check for alternate physical files independently of the manifest.
///
/// For every directory link, pair the parent that the exporter
/// would keep with the one the filesystem actually reaches. Each further
/// ".." ascends both paths. Index by the physical directory at which
/// a cancellation could have occurred. A prefix may reach it via an alias
/// and the suffix may immediately leave via a second alias.
pub(super) fn check_collapsed_paths(release: bool, req: &revision::Request<'_>, coverage_count: usize, rev: &SourceRevision, links: Vec<PathBuf>) -> Result<()> {
    let coverage = &req.files[..coverage_count];
    if coverage.is_empty() {
        return Ok(());
    }
    let mut budget = req.max_walk_entries;
    let mut links = BTreeSet::from_iter(links);
    let root = rev.root.as_deref().map(PathBuf::from).or_else(|| revision::detect(&req.start).map(|(_, root)| root));
    if let Some(top) = &root {
        let admin = match (rev.vcs, rev.id.is_some()) {
            (Vcs::Git, true) => Some(".git"),
            (Vcs::Svn, true) => Some(".svn"),
            _ => None,
        };
        for file in coverage {
            if let Some(name) = file.spelled.as_deref() {
                if let Some(selector) = revision::external_selector(name, top) {
                    anyhow::bail!("ambiguous coverage source {}: external selector {}. Rebuild using a direct source path", name.display(), selector.display());
                }
            }
        }
        collect_checkout_links(top, admin, &mut links, budget)?;
    }
    let mut outbound = BTreeSet::new();
    let mut alternatives: BTreeMap<PathBuf, BTreeSet<PathBuf>> = BTreeMap::new();
    let mut charge = || -> Result<()> {
        budget = budget.checked_sub(1).context("coverage source identity cannot be verified within the directory link check limit")?;
        Ok(())
    };
    for link in links {
        charge()?;
        match link.metadata() {
            Ok(md) if md.is_dir() => {}
            Ok(_) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e).with_context(|| format!("cannot verify coverage directory link {}", link.display())),
        }
        let target = link.canonicalize().with_context(|| format!("cannot resolve directory link {}", link.display()))?;
        // Children of an external directory were never inventoried. They
        // may point straight back into this checkout and be erased by "..".
        // Do not enumerate that directory or probe guessed names under it.
        if root.as_ref().is_some_and(|top| !target.starts_with(top)) {
            outbound.insert(link);
            continue;
        }
        let owner = link.parent().context("missing directory link parent")?.canonicalize()?;
        // The source root limits which files we read, not which prefixes
        // the compiler could discard. The physical walk can stay inside
        // while the lexical walk leaves the checkout and comes back. Also
        // retain pairs above it: a second link can cancel at that level.
        // Ascend on both sides until they agree, holding either at the
        // filesystem root if it gets there first. Only names are indexed.
        let mut lexical = owner.as_path();
        let mut real = target.parent().unwrap_or(&target);
        while lexical != real {
            charge()?;
            alternatives.entry(lexical.to_owned()).or_default().insert(real.to_owned());
            // Different volume roots cannot converge or ascend further.
            if lexical.parent().is_none() && real.parent().is_none() {
                break;
            }
            lexical = lexical.parent().unwrap_or(lexical);
            real = real.parent().unwrap_or(real);
        }
    }
    if let Some(link) = outbound.first() {
        ensure!(!release, "ambiguous coverage source: external directory link {} is unsupported for release. Use a direct output path in an isolated checkout", link.display());
        for file in coverage {
            charge()?;
            ensure!(
                req.proves_crossing(file, &outbound),
                "ambiguous coverage source {}: external directory link {} requires every exported source to retain the crossing and have a verified --source-origins entry. Rebuild in a checkout without outbound directory links",
                file.spelled.as_ref().unwrap_or(&file.path).display(),
                link.display()
            );
        }
    }
    if alternatives.is_empty() {
        return Ok(());
    }
    let mut prefixes = BTreeMap::<PathBuf, Option<PathBuf>>::new();
    for file in coverage {
        let name = file.spelled.as_deref().context("missing coverage source name")?;
        // A second cancelled link can only occur at or below the directory
        // already reached. Never substitute an earlier prefix a second time.
        // Start at the actual spelling, including aliases of the checkout
        // itself. Substitutions start at the physical directory reached.
        let mut pending = vec![(name.to_owned(), None)];
        let mut seen = BTreeSet::new();
        while let Some((path, anchor)) = pending.pop() {
            if !seen.insert((path.clone(), anchor)) {
                continue;
            }
            for prefix in path.ancestors().skip(1).take_while(|p| anchor.is_none_or(|base: &Path| p.starts_with(base))) {
                // Resolve only the prefix, never the remaining components.
                // A whole-path canonicalization loses this junction.
                if !prefixes.contains_key(prefix) {
                    charge()?;
                    let directory = match prefix.canonicalize() {
                        Ok(dir) => Some(dir),
                        Err(e) if matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => None,
                        Err(e) => return Err(e).with_context(|| format!("cannot establish coverage directory {}", prefix.display())),
                    };
                    prefixes.insert(prefix.to_owned(), directory);
                }
                let Some(parents) = prefixes.get(prefix).and_then(Option::as_ref).and_then(|dir| alternatives.get(dir)) else { continue };
                let suffix = path.strip_prefix(prefix)?;
                for parent in parents {
                    charge()?;
                    // The erased physical walk can leave the inventory and
                    // come back through an unseen link. Even the absence
                    // of a direct sibling outside the inventory proves nothing.
                    if let Some(top) = &root {
                        if !parent.starts_with(top) {
                            // Do not probe invented names outside the inventory.
                            // A first cancellation under a project directory
                            // can conceal a second, external selector. A walk
                            // above the root itself requires explicit input
                            // spellings, checked separately below.
                            ensure!(
                                retains_parent(name) || prefixes.get(prefix).and_then(Option::as_ref).is_none_or(|d| d == top || !d.starts_with(top)),
                                "ambiguous coverage source {}: a directory link followed by '..' can leave the checkout. Rebuild with direct source paths",
                                name.display()
                            );
                            continue;
                        }
                    }
                    let candidate = parent.join(suffix);
                    // Consecutive cancelled traversals can reach a real
                    // file even if the intermediate name does not exist.
                    if seen.contains(&(candidate.clone(), Some(parent.as_path()))) {
                        continue;
                    }
                    match candidate.metadata() {
                        Ok(md) if md.is_file() => {
                            let resolved = candidate.canonicalize()?;
                            ensure!(
                                resolved == file.path,
                                "ambiguous coverage source {}: a directory link followed by '..' could also name {}. Rebuild with unambiguous physical paths",
                                name.display(),
                                resolved.display()
                            );
                        }
                        Err(e) if !matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => {
                            return Err(e).with_context(|| format!("cannot establish coverage source identity for {}", name.display()))
                        }
                        _ => {}
                    }
                    pending.push((candidate, Some(parent.as_path())));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flag counts as a whole argument, in either spelling, wherever it
    /// stands in a value; the same text inside a path or another flag's
    /// value does not (review of v6).
    #[test]
    fn a_remap_is_declared_only_by_the_flag_itself() {
        use Remap::*;
        for (info, want) in [
            ("flags_instr=-g -O0 -fprofile-instr-generate -fcoverage-mapping", None),
            ("flags_instr=-g -ffile-prefix-map=/src=/build", Coverage),
            ("'-ffile-prefix-map'=/src=/build", Coverage),
            ("clang -g -ffile-prefix-map=/src=/build", Coverage),
            ("compiler=O'Brien compiler 1.0", None),
            ("flags_instr=--remap-path-prefix /src=/build -C instrument-coverage", Coverage),
            ("flags_instr=--remap-path-prefix=/src=/build", Coverage),
            ("flags_instr=-Xclang -fcoverage-prefix-map=/a=/b", Coverage),
            ("flags_instr='-ffile-prefix-map=/my src=/b'", Coverage),
            ("flags_instr=-g -fdebug-prefix-map=/src=/build", Debug),
            ("flags_target=-g\nflags_instr=-fdebug-prefix-map=/a=/b -ffile-prefix-map=/a=/b", Coverage),
            ("flags_instr=-fdebug-prefix-map=/a=/b\nflags_target=--remap-path-prefix=/a=/b", Coverage),
            // the text, not the flag
            ("compiler_path=/home/ci/--remap-path-prefix/bin/clang\nflags_instr=-g", None),
            ("flags_instr=-I/work/-ffile-prefix-map/include -g", None),
            ("flags_instr=-DNOTE=-ffile-prefix-map", None),
            ("source_root=/w/-fdebug-prefix-map", None),
            ("flags_instr=-fdebug-prefix-mapping=/a=/b", None),
            ("", None),
        ] {
            assert!(Remap::declared(Some(info)).unwrap() == want, "{info:?}");
        }
        assert!(Remap::declared(Option::None).unwrap() == Remap::None);
    }

    #[test]
    fn retained_parent_never_borrows_a_siblings_origin() {
        let root = std::env::current_dir().unwrap();
        let a = root.join("a/f.rs");
        let b = root.join("b/f.rs");
        let traversal = root.join("b/link/../f.rs");
        let snapshot = |recorded: &Path, path: &Path| Snapshot { recorded: recorded.to_str().unwrap().into(), path: path.into(), spelled: path.into(), bytes: b"a".to_vec() };
        let file =
            |name: &Path, path: &Path| revision::BuildFile { path: path.into(), spelled: Some(name.into()), bytes: Some(b"a".as_slice()), recorded: revision::Recorded::Nothing };
        // Same bytes at distinct paths are not proof of identity. The
        // first case has a genuine B row and coverage only from A.
        reconcile(&[snapshot(&b, &b)], &[file(&traversal, &a)]).unwrap();
        reconcile(&[snapshot(&traversal, &a)], &[file(&traversal, &a)]).unwrap();
        let both = [snapshot(&traversal, &a), snapshot(&b, &b)];
        reconcile(&both, &[file(&traversal, &a)]).unwrap();
        assert!(reconcile(&both, &[file(&b, &b)]).is_err());
        assert!(reconcile(&[snapshot(&traversal, &b)], &[file(&traversal, &a)]).is_err());
        assert!(reconcile(&[snapshot(&traversal, &a)], &[file(&b, &b)]).is_err());
    }
    #[test]
    fn u1_v5_remapped_traversal_and_direct_debug_name_are_independent() {
        let a = PathBuf::from("/source/a/f.c");
        let b = PathBuf::from("/source/b/f.c");
        let spelling = PathBuf::from("/source/b/pick/../f.c");
        let snapshot = |debug: &str, name: &Path, real: &Path| Snapshot { recorded: debug.into(), path: real.into(), spelled: name.into(), bytes: b"same".to_vec() };
        let file = |name: &Path, real: &Path| revision::BuildFile {
            path: real.into(),
            spelled: Some(name.into()),
            bytes: Some(b"same".as_slice()),
            recorded: revision::Recorded::Nothing,
        };
        let mut sources = [snapshot("/debug/b/pick/../f.c", &spelling, &a), snapshot("/source/b/f.c", &b, &b)];
        for _ in 0..2 {
            reconcile(&sources, &[file(&spelling, &a)]).unwrap();
            reconcile(&sources, &[file(&a, &a)]).unwrap();
            assert!(reconcile(&sources, &[file(&b, &b)]).unwrap_err().to_string().contains("ambiguous coverage source"));
            sources.reverse();
        }
    }

    #[cfg(unix)]
    #[test]
    fn u1_v5_checkout_inventory_is_bounded_and_does_not_follow_links() {
        let root = butterfly_testsupport::scratch_dir("link-budget");
        let sub = root.join("ignored");
        std::fs::create_dir(&sub).unwrap();
        let link = sub.join("again");
        std::os::unix::fs::symlink("..", &link).unwrap();
        let mut links = BTreeSet::new();
        assert!(collect_checkout_links(&root, None, &mut links, 1).unwrap_err().to_string().contains("checkout inventory limit"));
        collect_checkout_links(&root, None, &mut links, 2).unwrap();
        assert_eq!(links, BTreeSet::from([link]));
    }

    #[cfg(unix)]
    #[test]
    fn u1_v6_only_the_confirmed_root_metadata_is_exempt() {
        use std::{fs, os::unix::fs::symlink};
        let root = butterfly_testsupport::scratch_dir("root-metadata");
        for dir in [".git", ".svn", "nested/.git", "nested/.svn"] {
            let dir = root.join(dir);
            fs::create_dir_all(&dir).unwrap();
            symlink("..", dir.join("link")).unwrap();
        }
        for admin in [None, Some(".git"), Some(".svn")] {
            let mut links = BTreeSet::new();
            collect_checkout_links(&root, admin, &mut links, 9).unwrap();
            for dir in [".git", ".svn", "nested/.git", "nested/.svn"] {
                assert_eq!(links.contains(&root.join(dir).join("link")), admin != Some(dir));
            }
        }
    }
}

// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! What the requirements document *claims*, against what the build
//! *measured* (DO-178C 6.4.4.2, and the traceability half of A-7 objectives
//! 3 and 4).
//!
//! A requirements file carries its own traceability: which code implements a
//! requirement, which tests verify it. butterfly derives both mappings
//! independently -- requirement to code from the `@satisfies` tags in the
//! source, test to code from per-test coverage exports. So there are two
//! accounts of the same facts, made by different means:
//!
//! * the document says what somebody **intended**, and wrote down;
//! * the evidence says what the compiler and the test run **did**.
//!
//! Neither is worth much alone. A hand-maintained traceability argument
//! always looks complete, because the hand that maintains it is the hand
//! that decides when it is done. Comparing it with the measurement is what
//! makes it checkable, and that is this module.
//!
//! Nothing here rewrites the requirements file. Editing somebody's
//! requirements from a coverage tool is not this tool's business; saying
//! precisely where the two accounts differ is.
//!
//! # Matching is explicit, never fuzzy
//!
//! A claim is written `path::symbol` (`crates/kernel/src/collections.rs::FixedVec`).
//! Resolving it to a function has to be exact, because a near-miss here
//! produces a *false agreement* -- the one outcome worse than a false
//! disagreement, since it reports a requirement as traced when nothing
//! checked it. So:
//!
//! * **paths** match on whole components from the right, against the path
//!   the coverage export *recorded*, never the shortened display path. The
//!   document's path is usually the shorter (`src/limits.c` against
//!   `/work/src/limits.c`), so the shorter must be a component-wise suffix of
//!   the longer. `limits.c` matches `src/limits.c`; `mylimits.c` does not.
//!   Matching the display path, which may be a bare `limits.c`, let
//!   `other/limits.c` resolve to `src/limits.c` (#325 C1).
//! * **symbols** match exactly, or against the `file.c:name` form the
//!   evidence uses to keep two same-named statics apart -- that encoding
//!   specifically, and nothing looser. Stripping to the last colon would let
//!   the under-qualified `demo.cpp::foo` match an evidence `ns::foo`, which
//!   is a false agreement rather than a near miss.
//! * a claim's **path ends at the first `::`**, so a namespaced symbol keeps
//!   its namespace: `demo.cpp::ns::foo` is `ns::foo` in `demo.cpp`, not
//!   `foo` in a file called `demo.cpp::ns`.
//! * a claim resolving to **nothing** is reported, not ignored. A renamed or
//!   deleted symbol is the most common way a traceability argument rots.
//!
//! # A test verifies the requirement's lines, not its function
//!
//! `@satisfies` on one line claims that line; above a function it claims the
//! whole function. So "did this test verify the requirement" is answered
//! against the lines the requirement actually claims, intersected with the
//! lines the test executed -- not against whether the test entered the
//! function.
//!
//! Entering elsewhere in the function is not verification. Accepting it
//! would report an unverified requirement as verified, which is the same
//! inversion #42 had to fix in the matrix and the one this module exists to
//! prevent rather than commit (review of #57).

use crate::reqtext::Requirements;
use crate::Evidence;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// One way the document and the measurement disagree.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Disagreement {
    /// A stable kind, for a gate to select on.
    pub kind: String,
    pub requirement: String,
    /// What the document asserts, in its own words.
    pub claimed: String,
    /// What the evidence shows.
    pub measured: String,
    /// Every function a `code-ambiguous` claim matches, as `file::symbol`
    /// with the file as the evidence displays it: all of them, so the author
    /// can name the one meant (ownership contract R4).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<String>,
}

/// One claim the measurement cannot answer, and why.
///
/// The third outcome, and the reason it has to exist. A claim that was
/// checked and held, and a claim nobody could look at, are not the same
/// finding; folding the second into `agreed` made a verification gate report
/// agreement it never established, and `--json` carried nothing that could
/// tell them apart (#233).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotChecked {
    /// A stable kind, for a gate to select on.
    pub kind: String,
    pub requirement: String,
    /// What the document asserts, in its own words.
    pub claimed: String,
    /// Why the measurement could not answer it, and where possible what
    /// would let it.
    pub reason: String,
}

/// The comparison.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub disagreements: Vec<Disagreement>,
    /// Requirements whose every claim agreed with the measurement.
    ///
    /// Counted, because a reviewer needs to see that the check ran and found
    /// nothing -- an empty list of problems and a check that never looked
    /// are the same page otherwise.
    ///
    /// Every claim, and *checked*: a requirement with any claim in
    /// `not_checked` is not here, however well its other claims did (#233).
    pub agreed: Vec<String>,
    /// Requirements the document makes no claim about, so there was nothing
    /// to check. Not a fault; not agreement either.
    pub unclaimed: Vec<String>,
    /// Claims the measurement could not answer.
    ///
    /// Neither agreement nor disagreement. A requirement listed here is in
    /// neither `agreed` nor `unclaimed`: the document did speak, and this
    /// tool did not establish that the measurement agreed.
    ///
    /// `#[serde(default)]` so a report written before this field existed
    /// still loads -- as empty, which for those reports is a claim they
    /// cannot support. They predate the distinction; they do not disprove it.
    #[serde(default)]
    pub not_checked: Vec<NotChecked>,
}

/// Split `path::symbol` at the *first* `::`.
///
/// A file path has no `::` in it; a C++ or Rust symbol may have several. So
/// the first separator is the boundary and everything after it is the
/// symbol, namespaces included. Splitting at the last one instead read
/// `demo.cpp::ns::foo` as `foo` inside a file named `demo.cpp::ns`, and then
/// failed to resolve a claim that was perfectly correct (review of #57).
fn split_claim(c: &str) -> Option<(&str, &str)> {
    let i = c.find("::")?;
    let (p, s) = (c[..i].trim(), c[i + 2..].trim());
    (!p.is_empty() && !s.is_empty()).then_some((p, s))
}

/// Exact, or the evidence's own `file.c:name` encoding for a file-scoped
/// static -- that one form and no other.
///
/// The looser "everything after the last colon" let `demo.cpp::foo` match an
/// evidence function named `ns::foo`: an under-qualified claim reported as
/// agreement, which is the failure this whole module exists to catch rather
/// than commit (review of #57).
fn symbol_matches(fn_name: &str, symbol: &str) -> bool {
    if fn_name == symbol {
        return true;
    }
    // `file.c:name`: exactly one colon, and what precedes it is a file name,
    // never a namespace (those are written `::`).
    match fn_name.split_once(':') {
        Some((file, rest)) => !file.is_empty() && !file.contains(':') && !rest.starts_with(':') && rest == symbol,
        None => false,
    }
}

/// Every measured function a claim names, in the tier its path selects.
fn resolve(ev: &Evidence, tier: &Tier, symbol: &str) -> Vec<usize> {
    ev.functions.iter().filter(|f| symbol_matches(&f.name, symbol) && tier.holds(&ev.files[f.file_id].path)).map(|f| f.id).collect()
}

/// A path as components: `\\` read as `/`, `.` dropped, `..` taking one back.
fn components(p: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in p.replace('\\', "/").split('/') {
        match c {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            c => out.push(c.to_string()),
        }
    }
    out
}

/// What the evidence establishes about the root claims are read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RootFrom {
    /// The root the evidence identifies: recorded at ingest, or for evidence
    /// that records none, the only root every label fits. `None`: no file
    /// says where it was (relative paths only).
    Known(Option<Vec<String>>),
    /// Evidence that records no root, whose labels fit several: every one
    /// of them. A claim is decided only when it names the same code under
    /// each (ownership contract draft 4.1, L).
    Plausible(Vec<Vec<String>>),
}

impl RootFrom {
    /// The one decision of which root claims are read from, for claims and
    /// trace alike, taken from the saved evidence alone: nothing on this
    /// machine's file system, which may have changed since ingest, moves it
    /// (reviews of 51e3c49 and a96be5b).
    pub fn of(ev: &Evidence) -> RootFrom {
        if let Some(r) = ev.provenance.source_root.as_deref() {
            return RootFrom::Known(Some(components(r)));
        }
        // only an absolute path says where a file was
        let files: Vec<(Vec<String>, Vec<String>)> =
            ev.files.iter().filter(|f| is_absolute(&f.path)).map(|f| (components(&f.path), components(&f.display))).filter(|(_, shown)| !shown.is_empty()).collect();
        if files.is_empty() {
            return RootFrom::Known(None);
        }
        // the roots the labels may be relative to: each file's path less its
        // label, every folder above that (a label of a bare name fits them
        // all), and the working copy's
        let mut candidates: BTreeSet<Vec<String>> = BTreeSet::new();
        for (path, shown) in &files {
            if path.len() >= shown.len() && path.ends_with(shown) {
                let root = &path[..path.len() - shown.len()];
                for n in 0..=root.len() {
                    candidates.insert(root[..n].to_vec());
                }
            }
        }
        if let Some(g) = ev.provenance.source_revision.as_ref().and_then(|r| r.root.as_deref()) {
            candidates.insert(components(g));
        }
        // a root fits when every file's label is its path from the root, or
        // its name alone (a file outside the root, or a shortened label)
        let fits = |root: &Vec<String>| {
            files.iter().all(|(path, shown)| shown.len() == 1 && path.last() == shown.last() || path.strip_prefix(&root[..]).is_some_and(|rel| rel == &shown[..]))
        };
        let fitting: Vec<Vec<String>> = candidates.iter().filter(|r| fits(r)).cloned().collect();
        match fitting.len() {
            1 => RootFrom::Known(fitting.into_iter().next()),
            0 => RootFrom::Plausible(candidates.into_iter().collect()),
            _ => RootFrom::Plausible(fitting),
        }
    }

    /// Every root a claim is read from: one when it is known.
    pub fn roots(&self) -> Vec<Option<Vec<String>>> {
        match self {
            RootFrom::Known(r) => vec![r.clone()],
            RootFrom::Plausible(v) => v.iter().cloned().map(Some).collect(),
        }
    }
}

/// Is `p` an absolute path, on any platform the evidence came from?
fn is_absolute(p: &str) -> bool {
    let p = p.replace('\\', "/");
    p.starts_with('/') || p.as_bytes().get(1) == Some(&b':')
}

/// One way the project differs from the evidence taken of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SnapshotChange {
    /// The file as the evidence shows it, or the project folder.
    pub file: String,
    /// How it changed, in words: edited (which lines), moved or renamed (to
    /// where), deleted, replaced by a link (to where), or not checked.
    pub how: String,
}

impl std::fmt::Display for SnapshotChange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.file, self.how)
    }
}

/// The project as it is now against the evidence, a snapshot taken at
/// ingest (V1 support rule, review of a96be5b), as text: see
/// [`snapshot_within`].
pub fn snapshot_changes(ev: &Evidence) -> Vec<String> {
    snapshot_within(ev, None).iter().map(ToString::to_string).collect()
}

/// The project as it is now against the evidence: each source the evidence
/// recorded under the root it identifies must still be at its path with
/// the bytes measured. Evidence with any change earns no current credit.
/// For each change it says how: which lines were edited, where a moved or
/// renamed file's bytes are now, whether it was deleted, or which link now
/// stands in its place. Files outside the root never earn credit, so they
/// are not listed. Empty when the project matches, or when the evidence
/// identifies no root.
///
/// `allowed` bounds what is read, for a reader that may only open files the
/// operator approved (the viewer, #248): a recorded file outside it is
/// listed as not checked, so it earns no credit either, and the search for
/// a moved file stays inside it.
pub fn snapshot_within(ev: &Evidence, allowed: Option<&std::path::Path>) -> Vec<SnapshotChange> {
    use sha2::{Digest, Sha256};
    use std::path::{Path, PathBuf};
    let measured = |f: &&crate::SourceFile| !f.sha256.is_empty();
    // a relative name says where it is only from a saved root: without one
    // its place is unsupported, and it earns no credit -- decided before
    // any root is inferred, so an absolute file beside it cannot lend it
    // one (review of 310aa793)
    if ev.provenance.source_root.is_none() {
        if let Some(f) = ev.files.iter().filter(measured).find(|f| !is_absolute(&f.path)) {
            return vec![SnapshotChange {
                file: f.display.clone(),
                how: "not checked: its path is relative, and the evidence saves no source root to read it from; ingest again to record one".into(),
            }];
        }
    }
    let RootFrom::Known(Some(c)) = RootFrom::of(ev) else { return vec![] };
    let root = PathBuf::from(ev.provenance.source_root.clone().unwrap_or_else(|| root_path(&c)));
    // placed by the kernel, as the viewer's other reads are: a link out of
    // the approved tree is not followed
    let may_read = |p: &Path| allowed.is_none_or(|a| p.canonicalize().is_ok_and(|r| r.starts_with(a)));
    let change = |file: &str, how: String| SnapshotChange { file: file.to_string(), how };
    // a link standing at `p`, or at a folder between the root and `p`
    let link_on_the_way = |p: &Path| -> Option<String> {
        let mut at = PathBuf::new();
        for part in p.components() {
            at.push(part);
            if at.starts_with(&root) {
                if let Ok(target) = std::fs::read_link(&at) {
                    let shown = if at == root { "the project folder".to_string() } else { at.strip_prefix(&root).map(|r| r.display().to_string()).unwrap_or_default() };
                    let to = match (allowed, target.is_absolute()) {
                        // a bounded reader (the viewer) may answer remote
                        // readers: no path of this machine beyond the project
                        (Some(_), true) => target.strip_prefix(&root).map(|r| r.display().to_string()).unwrap_or_else(|_| "a place outside the project".into()),
                        _ => target.display().to_string(),
                    };
                    return Some(format!("{shown} is a link to {to}"));
                }
            }
        }
        None
    };
    // a project built through a link keeps it: only a folder that is gone,
    // or a link that leads nowhere, is reported here
    if !root.is_dir() {
        let how = match std::fs::read_link(&root) {
            Ok(t) => format!("the project folder is a link to {}, which leads to no folder", t.display()),
            Err(_) => "the project folder is not there: moved, renamed or deleted".to_string(),
        };
        let file = if allowed.is_some() { "the project folder".to_string() } else { root.display().to_string() };
        let how = if allowed.is_some() {
            how.split(", which")
                .next()
                .map(|h| if h.contains("a link to") { "the project folder is a link that leads to no folder".to_string() } else { h.to_string() })
                .unwrap_or(how)
        } else {
            how
        };
        return vec![change(&file, how)];
    }
    // every measured file under the root: an absolute name inside it, and a
    // relative one, which ingest read from it
    let files: Vec<(&crate::SourceFile, PathBuf)> = ev
        .files
        .iter()
        .filter(measured)
        .filter_map(|f| {
            if !is_absolute(&f.path) {
                Some((f, root.join(&f.path)))
            } else if components(&f.path).starts_with(&c) {
                Some((f, PathBuf::from(&f.path)))
            } else {
                None
            }
        })
        .collect();
    // the files now under the root, by digest, for a moved file: searched
    // only when one is missing, bounded, and never through a link
    let mut found: Option<BTreeMap<String, Vec<String>>> = None;
    let mut index = || -> BTreeMap<String, Vec<String>> {
        let mut by_sha: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut stack = vec![root.clone()];
        let mut seen = 0usize;
        while let Some(d) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&d) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
                let name = e.file_name().to_string_lossy().into_owned();
                if m.is_dir() {
                    if !name.starts_with('.') && !["build", "target", "node_modules"].contains(&name.as_str()) {
                        stack.push(p);
                    }
                } else if m.is_file() && m.len() <= 8 << 20 && may_read(&p) {
                    seen += 1;
                    if seen > 20_000 {
                        return by_sha;
                    }
                    if let Ok(b) = std::fs::read(&p) {
                        by_sha.entry(format!("{:x}", Sha256::digest(&b))).or_default().push(p.strip_prefix(&root).map(|r| r.display().to_string()).unwrap_or_default());
                    }
                }
            }
        }
        by_sha
    };
    let mut changed = Vec::new();
    for (f, at) in files {
        let path = at.as_path();
        if !may_read(path) && std::fs::metadata(path).is_ok() {
            changed.push(change(&f.display, "not checked: it is outside the source root this reader may open (serve --source-root)".into()));
            continue;
        }
        match std::fs::read(path) {
            Ok(bytes) if format!("{:x}", Sha256::digest(&bytes)) == f.sha256 => {}
            Ok(bytes) => {
                let now: Vec<String> = String::from_utf8_lossy(&bytes).lines().map(str::to_string).collect();
                let lines = differing_lines(&f.text, &now);
                let edited = if f.text.is_empty() {
                    "its bytes are not the ones measured".to_string()
                } else if lines.is_empty() {
                    "its bytes are not the ones measured (line endings or the last newline)".to_string()
                } else {
                    format!("edited: {} ({} lines now, {} measured)", lines, now.len(), f.text.len())
                };
                let how = match link_on_the_way(path) {
                    Some(l) => format!("{l}, and {edited}"),
                    None => edited,
                };
                changed.push(change(&f.display, how));
            }
            Err(_) => {
                let how = match link_on_the_way(path) {
                    Some(l) => format!("{l}, which leads to no file"),
                    None => {
                        let at = found.get_or_insert_with(&mut index).get(&f.sha256).cloned().unwrap_or_default();
                        match at.as_slice() {
                            [] => "deleted: not at its path, and its bytes are nowhere under the project folder".to_string(),
                            [one] => format!("moved or renamed: its bytes are now at {one}"),
                            many => format!("moved or renamed: its bytes are now at {}", many.join(", ")),
                        }
                    }
                };
                changed.push(change(&f.display, how));
            }
        }
    }
    changed
}

/// The lines of `now` that differ from `then`, as ranges: "line 3",
/// "lines 2, 5-7", at most eight ranges.
fn differing_lines(then: &[String], now: &[String]) -> String {
    let n = then.len().max(now.len());
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for i in 0..n {
        if then.get(i) != now.get(i) {
            match ranges.last_mut() {
                Some((_, e)) if *e + 1 == i + 1 => *e = i + 1,
                _ => ranges.push((i + 1, i + 1)),
            }
        }
    }
    if ranges.is_empty() {
        return String::new();
    }
    let single = ranges.len() == 1 && ranges[0].0 == ranges[0].1;
    let shown: Vec<String> = ranges.iter().take(8).map(|&(a, b)| if a == b { a.to_string() } else { format!("{a}-{b}") }).collect();
    let more = if ranges.len() > 8 { format!(" and {} more", ranges.len() - 8) } else { String::new() };
    format!("{} {}{more} differ", if single { "line" } else { "lines" }, shown.join(", "))
}

/// A root's components as the absolute path they came from.
pub fn root_path(c: &[String]) -> String {
    if c.first().is_some_and(|x| x.ends_with(':')) {
        c.join("/")
    } else {
        format!("/{}", c.join("/"))
    }
}

/// What a claim the evidence cannot place under one root says: not checked,
/// and how to record the root.
pub fn root_unavailable(roots: &[Vec<String>]) -> String {
    let shown: Vec<String> = roots.iter().rev().take(3).map(|r| root_path(r)).collect();
    let more = if roots.len() > 3 { format!(" and {} more", roots.len() - 3) } else { String::new() };
    format!(
        "the evidence does not record the source root it read, and its files fit {} roots ({}{more}) under which this claim names different code, so it is not checked: ingest again with --source-root set to the folder the analysis read",
        roots.len(),
        shown.join(", ")
    )
}

/// A claimed path as components from the source root: `None` when it is
/// absolute, or when its `..` climbs above the root (as trace §7.2 refuses
/// them). `a/../c` is `c`.
fn claimed_components(p: &str) -> Option<Vec<String>> {
    let p = p.replace('\\', "/");
    if p.starts_with('/') || p.as_bytes().get(1) == Some(&b':') {
        return None;
    }
    let mut out: Vec<String> = Vec::new();
    for c in p.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                out.pop()?;
            }
            c => out.push(c.to_string()),
        }
    }
    (!out.is_empty()).then_some(out)
}

/// The source root claims are read from: the root the analysis read and
/// displayed the files from, recorded when it was given, otherwise the one
/// the displayed paths show. Never the working copy's top directory, which
/// may lie above the project (implementation review of 96035c4), and never
/// a file's whole path, which would let the checkout's own folder names
/// stand in for the claimed path (implementation review of e7825d3).
fn source_root(ev: &Evidence) -> Option<Vec<String>> {
    RootFrom::of(ev).roots().into_iter().next().flatten()
}

/// The files a claim's path selects (ownership contract R10, as trace §7.2
/// does): those whose path from the source root *is* the claimed path; only
/// when no file is, those whose path from the root is longer and ends with
/// it, component by component and in that direction only. Chosen from the
/// analysed files and the recorded owners of functions the measurement left
/// out, before any symbol is looked at. A path that is absolute or climbs
/// above the root selects nothing.
pub struct Tier {
    want: Option<Vec<String>>,
    root: Option<Vec<String>>,
    exact: bool,
}

impl Tier {
    pub fn of(ev: &Evidence, path: &str) -> Tier {
        Tier::under(ev, path, source_root(ev))
    }

    /// The tier of `path` read from `root`.
    pub fn under(ev: &Evidence, path: &str, root: Option<Vec<String>>) -> Tier {
        let mut t = Tier { want: claimed_components(path), root, exact: true };
        let owners = ev.provenance.unmeasured_functions.iter().filter(|u| u.owners_known).flat_map(|u| u.files.iter());
        t.exact = ev.files.iter().map(|f| &f.path).chain(owners).any(|p| t.is_exact(p));
        t
    }

    /// Is the claimed path one under the source root at all?
    pub fn names_a_path(&self) -> bool {
        self.want.is_some()
    }

    /// `p` from the source root; `None` outside it, and for an absolute
    /// path when no root is known.
    fn relative(&self, p: &str) -> Option<Vec<String>> {
        let c = components(p);
        // a relative name is read under the source root (ingest opens it
        // there), so it is already the path from the root
        if !is_absolute(p) {
            return Some(c);
        }
        match &self.root {
            Some(r) => c.strip_prefix(&r[..]).map(<[String]>::to_vec),
            None => None,
        }
    }

    fn is_exact(&self, p: &str) -> bool {
        self.want.as_ref().is_some_and(|w| self.relative(p).as_ref() == Some(w))
    }

    /// Is the file at `p` in the selected tier?
    pub fn holds(&self, p: &str) -> bool {
        let Some(w) = &self.want else { return false };
        if self.exact {
            return self.is_exact(p);
        }
        self.relative(p).is_some_and(|r| r.len() > w.len() && r.ends_with(w))
    }
}

/// The function left out of the measurement that a claim of `symbol` may
/// name among the files `in_tier` holds (ownership contract R1, R13): with
/// its owners recorded, one of them; with them unknown, an analysed file of
/// the static's base name. Never a file that defines a measured `symbol`,
/// since one file cannot define the name twice.
pub fn possible_owner<'a>(ev: &'a Evidence, symbol: &str, in_tier: &dyn Fn(&str) -> bool) -> Option<&'a crate::UnmeasuredFunction> {
    let defines = |p: &str| {
        let c = components(p);
        ev.functions.iter().any(|f| symbol_matches(&f.name, symbol) && ev.files.get(f.file_id).is_some_and(|x| components(&x.path) == c))
    };
    ev.provenance.unmeasured_functions.iter().find(|u| {
        if !symbol_matches(&u.name, symbol) {
            return false;
        }
        if u.owners_known {
            return u.files.iter().any(|o| in_tier(o) && !defines(o));
        }
        let base = u.name.split_once(':').map(|(b, _)| b).filter(|b| !b.is_empty());
        base.is_some_and(|b| ev.files.iter().any(|f| in_tier(&f.path) && components(&f.path).last().map(String::as_str) == Some(b) && !defines(&f.path)))
    })
}

/// A function left out of the measurement whose owners the evidence does
/// not record, of `symbol` and of the claimed file's base name: what a
/// claim the evidence cannot place may have meant (ownership contract R11).
fn owners_unknown<'a>(ev: &'a Evidence, path: &str, symbol: &str) -> Option<&'a crate::UnmeasuredFunction> {
    let base = components(path).last().cloned();
    ev.provenance.unmeasured_functions.iter().find(|u| !u.owners_known && symbol_matches(&u.name, symbol) && u.name.split_once(':').map(|(b, _)| b.to_string()) == base)
}

/// Compare the document with the measurement.
pub fn compare(ev: &Evidence, reqs: &Requirements) -> Report {
    // requirement -> the functions the *evidence* says implement it
    let mut tagged: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
    for f in &ev.functions {
        for r in &f.requirements {
            tagged.entry(r.as_str()).or_default().insert(f.id);
        }
        for rs in f.line_requirements.values() {
            for r in rs {
                tagged.entry(r.as_str()).or_default().insert(f.id);
            }
        }
    }
    // requirement -> file -> the lines it actually claims there. A tag above
    // a function claims its whole body; a tag on a line claims that line.
    let mut scope: BTreeMap<&str, BTreeMap<usize, BTreeSet<u32>>> = BTreeMap::new();
    for f in &ev.functions {
        let file = &ev.files[f.file_id];
        // clamped to the file: a range the evidence never checked must not
        // become a four-billion-step loop here
        let last = file.lines.len().min(u32::MAX as usize) as u32;
        let body: Vec<u32> = (f.line_start.max(1)..=f.line_end.min(last)).collect();
        for r in &f.requirements {
            scope.entry(r.as_str()).or_default().entry(f.file_id).or_default().extend(body.iter().copied());
        }
        for (&line, rs) in &f.line_requirements {
            for r in rs {
                scope.entry(r.as_str()).or_default().entry(f.file_id).or_default().insert(line);
            }
        }
    }

    // Only a test run linked to the execution it was measured from says what
    // that test reached. An export that merely carries a test's name could
    // be another execution's, exchanged or foreign, and would give a wrong
    // test the credit (setup plan r6.1 §4.1; BF-SETUP-070).
    let test_by_name: BTreeMap<&str, usize> = ev.bound_tests().map(|t| (t.name.as_str(), t.id)).collect();
    let per_test = ev.bound_tests().next().is_some();
    // Monarch's verdicts answer a test claim too, but only from results
    // bound to this build (#18): another build's verdicts say nothing
    // about this one.
    let bound = ev.test_results.as_ref().filter(|r| r.is_bound());
    let unbound = ev.test_results.as_ref().filter(|r| !r.is_bound());

    /// Did `t` execute any line this requirement claims?
    fn reaches(t: &crate::TestRun, scoped: &BTreeMap<usize, BTreeSet<u32>>) -> bool {
        scoped.iter().any(|(file_id, lines)| t.lines.get(file_id).is_some_and(|ranges| ranges.iter().any(|&(a, b)| lines.range(a..=b).next().is_some())))
    }

    let mut out = Report::default();
    for req in &reqs.entries {
        let measured: &BTreeSet<usize> = tagged.get(req.id.as_str()).unwrap_or(&EMPTY);
        let before = out.disagreements.len();
        let before_unchecked = out.not_checked.len();

        // 1. code the document claims, that the evidence does not show.
        // A function a claim may name but does not establish -- beside one
        // left out of the measurement, or among several it matches -- is a
        // possible match: never credited, and never an omission of this
        // requirement inferred from this claim (ownership contract R2, R4).
        let mut claimed_fns: BTreeSet<usize> = BTreeSet::new();
        let mut possible: BTreeSet<usize> = BTreeSet::new();
        for c in &req.claim.code {
            let Some((path, symbol)) = split_claim(c) else {
                out.disagreements.push(Disagreement {
                    kind: "code-not-found".into(),
                    requirement: req.id.clone(),
                    claimed: c.clone(),
                    measured: "not written as path::symbol".into(),
                    candidates: vec![],
                });
                continue;
            };
            // read from every root the evidence allows: when they name
            // different code, the claim is not checked, and no omission is
            // inferred from it (draft 4.1, L)
            let from = RootFrom::of(ev);
            let readings: Vec<(Tier, Vec<usize>, Option<String>)> = from
                .roots()
                .into_iter()
                .map(|root| {
                    let tier = Tier::under(ev, path, root);
                    let hits = resolve(ev, &tier, symbol);
                    let owner = possible_owner(ev, symbol, &|p| tier.holds(p)).map(|u| u.name.clone());
                    (tier, hits, owner)
                })
                .collect();
            if let RootFrom::Plausible(roots) = &from {
                if readings.iter().any(|r| (&r.1, &r.2) != (&readings[0].1, &readings[0].2)) && readings[0].0.names_a_path() {
                    out.not_checked.push(NotChecked { kind: "root-unavailable".into(), requirement: req.id.clone(), claimed: c.clone(), reason: root_unavailable(roots) });
                    possible.extend(readings.iter().flat_map(|r| r.1.iter().copied()));
                    continue;
                }
            }
            let tier = readings.into_iter().next().map(|r| r.0).unwrap_or_else(|| Tier::of(ev, path));
            if !tier.names_a_path() {
                out.disagreements.push(Disagreement {
                    kind: "code-not-found".into(),
                    requirement: req.id.clone(),
                    claimed: c.clone(),
                    measured: format!("{path} is not a path under the source root: it is absolute, or its `..` climbs above the root"),
                    candidates: vec![],
                });
                continue;
            }
            let hits = resolve(ev, &tier, symbol);
            // a function the measurement left out may be the one: what was
            // counted for it is not its own, so the claim is not checked
            // (ownership contract R1)
            if let Some(u) = possible_owner(ev, symbol, &|p| tier.holds(p)) {
                out.not_checked.push(NotChecked {
                    kind: "measurement-ambiguous".into(),
                    requirement: req.id.clone(),
                    claimed: c.clone(),
                    reason: format!(
                        "the function is in the program, and what was counted for it is not known to be its own: {}. It is not shown measured, so this claim is not checked",
                        u.reason
                    ),
                });
                possible.extend(hits);
                continue;
            }
            // copies of one declaration -- a template's or a generic's
            // instances, one name at one place -- are one function, as trace
            // counts them (§7.2)
            let mut declarations: Vec<Vec<usize>> = Vec::new();
            for &h in &hits {
                let f = &ev.functions[h];
                let key = |g: &crate::Function| (g.file_id, g.line_start, g.line_end, g.col_start, g.col_end, g.name.clone());
                match declarations.iter_mut().find(|d| key(&ev.functions[d[0]]) == key(f)) {
                    Some(d) => d.push(h),
                    None => declarations.push(vec![h]),
                }
            }
            match declarations.len() {
                0 => {
                    let measured = match owners_unknown(ev, path, symbol) {
                        Some(u) => format!(
                            "no analysed function of that name in that file, and the evidence does not record which sources own {}, which the measurement left out, so whether it is that one is unknown. Prepare the builds again and collect again, so the run records its owners",
                            u.name
                        ),
                        None => "no function of that name in that file was analysed — renamed, deleted, or never built".into(),
                    };
                    out.disagreements.push(Disagreement { kind: "code-not-found".into(), requirement: req.id.clone(), claimed: c.clone(), measured, candidates: vec![] });
                }
                1 => {
                    for &h in &hits {
                        claimed_fns.insert(h);
                        if !measured.contains(&h) {
                            out.disagreements.push(Disagreement {
                                kind: "claimed-not-tagged".into(),
                                requirement: req.id.clone(),
                                claimed: c.clone(),
                                measured: format!("`{}` carries no tag for this requirement", ev.functions[h].name),
                                candidates: vec![],
                            });
                        }
                    }
                }
                n => {
                    let candidates: Vec<String> = declarations.iter().map(|d| &ev.functions[d[0]]).map(|f| format!("{}::{}", ev.files[f.file_id].display, f.name)).collect();
                    out.disagreements.push(Disagreement {
                        kind: "code-ambiguous".into(),
                        requirement: req.id.clone(),
                        claimed: c.clone(),
                        measured: format!("the claim matches {n} functions: {}. Name the one meant by its path", candidates.join(", ")),
                        candidates,
                    });
                    possible.extend(hits);
                }
            }
        }

        // 2. code the evidence shows, that the document does not claim.
        // Only when the document claims *something*: a requirement with no
        // traceability block has not made a wrong statement, it has made
        // none, and that is `unclaimed` below.
        if !req.claim.code.is_empty() {
            for f in measured.difference(&claimed_fns).filter(|f| !possible.contains(f)) {
                out.disagreements.push(Disagreement {
                    kind: "tagged-not-claimed".into(),
                    requirement: req.id.clone(),
                    claimed: "not in the document's traceability".into(),
                    measured: format!("`{}` is tagged with it in the source", ev.functions[*f].name),
                    candidates: vec![],
                });
            }
        }

        // 3. a test the document says verifies it, that never reached the code
        for t in &req.claim.tests {
            if bound.is_some_and(|m| m.unverified_file(t).is_some()) {
                // A claim whose file is not the one Monarch recorded names a
                // test that is not established, so neither Monarch nor a
                // same-named coverage run judges it; 3m reports it as not
                // checked (#18 review).
                continue;
            }
            // The test run a claim names: the claim exactly, then the Monarch
            // identity it resolves to (its file qualifier, if any, checked),
            // and only then a `file::name` split. A Monarch identity has `::`
            // of its own, so splitting it first named the wrong run, missed,
            // and left a test that reached nothing agreeing (#20 review).
            //
            // A claim Monarch knows as a test it did not execute names that
            // test, and is never split into another one that ran; and where
            // the test runs are Monarch's own (coverage from its profiles),
            // only a file qualifier Monarch validated is ever stripped
            // (#20 review).
            let from_profiles = ev.test_results.as_ref().is_some_and(|r| r.tests.iter().any(|x| x.coverage.is_some()));
            let name: &str = if test_by_name.contains_key(t.as_str()) {
                t.as_str()
            } else if let Some(mt) = bound.and_then(|m| m.find(t)) {
                mt.id.as_str()
            } else if from_profiles || bound.is_some_and(|m| m.find_not_executed(t).is_some()) {
                t.as_str()
            } else {
                split_claim(t).map(|(_, s)| s).unwrap_or(t.as_str())
            };
            let Some(&id) = test_by_name.get(name) else {
                // Monarch ran it, and the evidence has per-test coverage, but
                // none of it is this test's: its profile was missing or not
                // attributable. Its verdict is still judged in 3m; whether it
                // reached this requirement's lines was not checked, and a
                // passing verdict alone must not make the requirement agree,
                // nor may the coverage other tests have hide that (review of
                // 7515f80). That holds as much when no test's profile was
                // attributed at all, and the evidence has no test runs
                // (review of c3b6a95).
                if let Some(mt) = bound.and_then(|m| m.find(t)).filter(|_| per_test || from_profiles) {
                    let why = match mt.coverage.as_ref() {
                        Some(c) if !c.eligible => format!("its coverage profile was not attributed to it ({})", c.reason.as_deref().unwrap_or("not eligible")),
                        _ if mt.coverage_profile.is_none() && from_profiles => "Monarch recorded no coverage profile for it".to_string(),
                        _ => "this evidence has no coverage run of that test".to_string(),
                    };
                    out.not_checked.push(NotChecked {
                        kind: "test-reach-not-checked".into(),
                        requirement: req.id.clone(),
                        claimed: t.clone(),
                        reason: format!(
                            "Monarch ran `{}`, but {why}, so whether it executed any line this requirement claims was not checked; its verdict is checked as usual",
                            mt.id
                        ),
                    });
                    continue;
                }
                if bound.is_some_and(|m| m.find(t).is_some() || m.find_not_executed(t).is_some()) {
                    // Monarch ran it, or registered it and did not run it:
                    // 3m below says which.
                    continue;
                }
                if unbound.is_some_and(|m| m.find(t).is_some() || m.find_not_executed(t).is_some() || m.unverified_file(t).is_some()) {
                    out.not_checked.push(NotChecked {
                        kind: "monarch-not-bound".into(),
                        requirement: req.id.clone(),
                        claimed: t.clone(),
                        reason: "Monarch ran this test, but its results are not bound to this build, so its verdict says nothing about this build".into(),
                    });
                    continue;
                }
                // a collected run ran it, and it wrote no profile: its reach
                // was not measured, which is not a test that was not run
                // (T05.14)
                if let Some(u) = ev.provenance.unmeasured_executions.iter().find(|u| &u.test == t) {
                    out.not_checked.push(NotChecked {
                        kind: "test-reach-not-measured".into(),
                        requirement: req.id.clone(),
                        claimed: t.clone(),
                        reason: format!(
                            "run {} executed `{}` as {}, but it wrote no coverage profile, so whether it executed any line this requirement claims was not measured; its verdict is in the run's results",
                            u.run, u.test, u.execution
                        ),
                    });
                    continue;
                }
                // Coverage from Monarch's profiles is per-test data even
                // when none of it was attributed: Monarch's run lists every
                // test it ran, so a claim it does not know was not run
                // (review of c3b6a95).
                if per_test || (from_profiles && bound.is_some()) {
                    out.disagreements.push(Disagreement {
                        kind: "test-not-found".into(),
                        requirement: req.id.clone(),
                        claimed: t.clone(),
                        measured: "no test of that name was run".into(),
                        candidates: vec![],
                    });
                } else if let Some(d) = ev.provenance.diagnostic_runs.first() {
                    // a collected run whose tests are credited nothing: why
                    // is the run's reason, not a want of collecting (review of
                    // 8fe66b8, P2)
                    out.not_checked.push(NotChecked {
                        kind: "run-diagnostic".into(),
                        requirement: req.id.clone(),
                        claimed: t.clone(),
                        reason: format!("run {} is diagnostic, so no test claim is checked from it: {}", d.run, d.reasons.join("; ")),
                    });
                } else {
                    // Without per-test data every lookup misses, so this is
                    // not "the test is absent" -- it is "nobody looked".
                    // Inventing a disagreement here would be as wrong as
                    // inventing an agreement; saying nothing at all was the
                    // bug, because the requirement then fell through to
                    // `agreed` (#233).
                    out.not_checked.push(NotChecked {
                        kind: "no-per-test-data".into(),
                        requirement: req.id.clone(),
                        claimed: t.clone(),
                        reason: "this evidence carries no per-test coverage, so no test claim can be checked — collect the tests with `butterfly collect` and ingest with --run"
                            .into(),
                    });
                }
                continue;
            };
            // Against the lines the requirement claims, not the functions it
            // sits in. The scope comes from the evidence's own tags; where
            // there are none, fall back to the bodies of the functions the
            // *document* claims, so a wrong code claim cannot excuse a wrong
            // test claim by leaving the scope empty.
            let scoped = scope.get(req.id.as_str()).cloned().unwrap_or_else(|| {
                let mut m: BTreeMap<usize, BTreeSet<u32>> = BTreeMap::new();
                for f in &claimed_fns {
                    let func = &ev.functions[*f];
                    let last = ev.files[func.file_id].lines.len().min(u32::MAX as usize) as u32;
                    m.entry(func.file_id).or_default().extend(func.line_start.max(1)..=func.line_end.min(last));
                }
                m
            });
            if scoped.is_empty() {
                // Per-test data exists and the test ran, but nothing locates
                // this requirement in the code: no tag in the evidence, and
                // no code claim in the document that resolved. There are no
                // lines to ask the test about, so the claim is unchecked --
                // the same silence as the branch above, reached a different
                // way, and equally not agreement. The issue does not mention
                // this path; it is the same defect (#233).
                out.not_checked.push(NotChecked {
                    kind: "claim-has-no-scope".into(),
                    requirement: req.id.clone(),
                    claimed: t.clone(),
                    reason: format!(
                        "`{name}` ran, but nothing locates this requirement in the code — it carries no tag in the evidence and the document names no code for it, so there are no lines to ask the test about"
                    ),
                });
                continue;
            }
            if !reaches(&ev.tests[id], &scoped) {
                out.disagreements.push(Disagreement {
                    kind: "test-does-not-reach".into(),
                    requirement: req.id.clone(),
                    claimed: t.clone(),
                    measured: format!("`{name}` ran, but executed none of the lines this requirement claims"),
                    candidates: vec![],
                });
            }
        }

        // 3m. Monarch's verdicts on the tests the document claims, and the
        // tests Monarch says verify it that the document does not claim.
        if let Some(m) = bound {
            let mut claimed_ids: BTreeSet<&str> = BTreeSet::new();
            for t in &req.claim.tests {
                let Some(mt) = m.find(t) else {
                    // Registered with Monarch but not run: a disagreement,
                    // whatever per-test coverage of the same short name
                    // shows, since the claim names Monarch's test.
                    if let Some(n) = m.find_not_executed(t) {
                        out.disagreements.push(Disagreement {
                            kind: "test-not-in-run".into(),
                            requirement: req.id.clone(),
                            claimed: t.clone(),
                            measured: format!("`{n}` is registered with Monarch but was not executed in the run"),
                            candidates: vec![],
                        });
                        claimed_ids.insert(n);
                        continue;
                    }
                    // A claim not matched for its file is not checked, also
                    // when per-test coverage has a test of that name (#18
                    // review), and is not an omission of the test it may
                    // name either.
                    if let Some(reason) = m.unverified_file(t) {
                        out.not_checked.push(NotChecked { kind: "monarch-file-unverified".into(), requirement: req.id.clone(), claimed: t.clone(), reason });
                        claimed_ids.extend(t.trim().split_once("::").map(|(_, id)| id));
                    }
                    continue;
                };
                claimed_ids.insert(mt.id.as_str());
                if !mt.requirements.iter().any(|r| r == &req.id) {
                    out.disagreements.push(Disagreement {
                        kind: "test-does-not-cite".into(),
                        requirement: req.id.clone(),
                        claimed: t.clone(),
                        measured: format!(
                            "`{}` ran in Monarch, but cites {}",
                            mt.id,
                            if mt.requirements.is_empty() { "no requirement".to_string() } else { mt.requirements.join(", ") }
                        ),
                        candidates: vec![],
                    });
                } else if mt.status != crate::monarch::TestStatus::Pass {
                    out.disagreements.push(Disagreement {
                        kind: "test-did-not-pass".into(),
                        requirement: req.id.clone(),
                        claimed: t.clone(),
                        measured: format!(
                            "`{}` cites it, and Monarch's verdict is {}{}",
                            mt.id,
                            mt.status.as_str(),
                            mt.disposition
                                .as_ref()
                                .map(|d| if d.legacy {
                                    format!(" (explained, reviewer and date not kept: {})", d.explanation)
                                } else {
                                    format!(" (explained by {}, {}: {})", d.reviewer, d.date, d.explanation)
                                })
                                .unwrap_or_default()
                        ),
                        candidates: vec![],
                    });
                }
            }
            if !req.claim.tests.is_empty() {
                for mt in m.tests.iter().filter(|mt| mt.requirements.iter().any(|r| r == &req.id) && !claimed_ids.contains(mt.id.as_str())) {
                    out.disagreements.push(Disagreement {
                        kind: "cited-not-claimed".into(),
                        requirement: req.id.clone(),
                        claimed: "not in the document's traceability".into(),
                        measured: format!("Monarch test `{}` cites it", mt.id),
                        candidates: vec![],
                    });
                }
            }
        }

        // 4. said to be built, with nothing behind it. `planned` is expected
        // to have none, which is why status is carried at all.
        // Tagged only inside code the measurement left out: whether it is
        // built is not known, which is not "no code" (ownership contract R7).
        let left_out = ev.provenance.unmeasured_functions.iter().find(|u| u.requirements.contains(&req.id));
        let implemented_alone = req.status.as_deref() == Some("implemented") && measured.is_empty() && req.claim.code.is_empty();
        if let Some(u) = left_out.filter(|_| implemented_alone) {
            out.not_checked.push(NotChecked {
                kind: "measurement-ambiguous".into(),
                requirement: req.id.clone(),
                claimed: "status: implemented".into(),
                reason: format!("it is tagged only in {}, which the measurement left out ({}), so whether its code is built is not checked", u.name, u.reason),
            });
        } else if implemented_alone {
            out.disagreements.push(Disagreement {
                kind: "implemented-no-code".into(),
                requirement: req.id.clone(),
                claimed: "status: implemented".into(),
                measured: "no code is tagged with it and the document names none".into(),
                candidates: vec![],
            });
        }

        if out.disagreements.len() > before {
            continue;
        }
        // A claim nobody could look at is not agreement, so the requirement
        // is represented by its `not_checked` entries and by nothing else.
        // This is the line the issue asks for: `agreed` now means what its
        // doc comment has always said (#233).
        if out.not_checked.len() > before_unchecked {
            continue;
        }
        if req.claim.code.is_empty() && req.claim.tests.is_empty() && req.status.as_deref() != Some("implemented") {
            out.unclaimed.push(req.id.clone());
        } else {
            out.agreed.push(req.id.clone());
        }
    }

    // 5. the other direction: a tag citing an ID the document does not hold.
    // Every check above starts from the document, so a tag nobody wrote a
    // requirement for -- a typo, a retired ID -- was compared with nothing and
    // passed. Code claiming a requirement that does not exist is as much a
    // hole in the traceability as a requirement nothing implements (#325).
    // One per tagged function, as `tagged-not-claimed` is, and after the
    // document's own findings so theirs keep their order.
    for (id, fns) in &tagged {
        if reqs.get(id).is_some() {
            continue;
        }
        for f in fns {
            out.disagreements.push(Disagreement {
                kind: "tag-not-in-document".into(),
                requirement: (*id).to_string(),
                claimed: "not in the requirements document".into(),
                measured: format!("`{}` is tagged with it in the source", ev.functions[*f].name),
                candidates: vec![],
            });
        }
    }
    out
}

static EMPTY: BTreeSet<usize> = BTreeSet::new();

impl Report {
    /// No *disagreement*. Deliberately not "nothing to report": a report
    /// with unchecked claims is empty of disagreements and is still not a
    /// statement that the document and the measurement agree, which is why
    /// callers must consult `not_checked` before they say so (#233).
    pub fn is_empty(&self) -> bool {
        self.disagreements.is_empty()
    }
    /// The requirements with at least one claim that could not be checked,
    /// deduplicated, in the order they were first seen.
    pub fn not_checked_requirements(&self) -> Vec<&str> {
        let mut seen = BTreeSet::new();
        let mut ids = Vec::new();
        for n in &self.not_checked {
            if seen.insert(n.requirement.as_str()) {
                ids.push(n.requirement.as_str());
            }
        }
        ids
    }
    /// Disagreements by kind, for a one-line summary.
    pub fn by_kind(&self) -> BTreeMap<&str, usize> {
        let mut m = BTreeMap::new();
        for d in &self.disagreements {
            *m.entry(d.kind.as_str()).or_insert(0) += 1;
        }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reqtext::{Claim, Requirement, Requirements, Source, REQTEXT_SCHEMA};
    use crate::{Function, LineCov, SourceFile, SCHEMA};

    fn make_ev() -> Evidence {
        Evidence {
            schema: SCHEMA.into(),
            files: vec![SourceFile {
                id: 0,
                path: "a.c".into(),
                display: "a.c".into(),
                text: vec!["x".into()],
                lines: vec![LineCov { count: Some(1) }],
                function_ids: vec![0],
                ..Default::default()
            }],
            functions: vec![Function { id: 0, name: "f".into(), file_id: 0, line_start: 1, line_end: 1, requirements: vec!["REQ-1".into()], ..Default::default() }],
            ..Default::default()
        }
    }

    fn make_reqs(status: Option<&str>) -> Requirements {
        Requirements {
            schema: REQTEXT_SCHEMA.into(),
            generator: "test".into(),
            sources: vec![Source { path: "llr.yaml".into(), sha256: "0".repeat(64), count: 1 }],
            entries: vec![Requirement {
                id: "REQ-1".into(),
                text: "stmt".into(),
                kind: Some("low-level".into()),
                status: status.map(str::to_string),
                parent: None,
                claim: Claim::default(),
                detail: BTreeMap::new(),
                source: 0,
                line: None,
            }],
            without_text: vec![],
            skipped: BTreeMap::new(),
        }
    }

    #[test]
    fn requirement_with_no_claims_and_non_implemented_status_is_unclaimed_even_when_tagged() {
        let ev = make_ev();
        for status in [None, Some("planned")] {
            let r = compare(&ev, &make_reqs(status));
            assert!(r.disagreements.is_empty(), "{status:?}: {:?}", r.disagreements);
            assert!(r.agreed.is_empty(), "{status:?}: must not be reported as agreed without any claim: {:?}", r.agreed);
            assert_eq!(r.unclaimed, ["REQ-1"], "{status:?}: should be unclaimed");
        }
        // status: implemented IS a checked claim (disagrees via implemented-no-code when untagged)
        let r = compare(&ev, &make_reqs(Some("implemented")));
        assert!(r.disagreements.is_empty());
        assert_eq!(r.agreed, ["REQ-1"]);
        assert!(r.unclaimed.is_empty());
    }

    /// Ownership contract draft 3: synthetic rows a real C program cannot
    /// build in one executable.
    fn file(id: usize, display: &str, fns: Vec<usize>) -> SourceFile {
        SourceFile {
            id,
            path: format!("/p/{display}"),
            display: display.into(),
            text: vec!["x".into()],
            lines: vec![LineCov { count: Some(1) }],
            function_ids: fns,
            ..Default::default()
        }
    }

    fn func(id: usize, name: &str, file_id: usize, reqs: &[&str]) -> Function {
        Function { id, name: name.into(), file_id, line_start: 1, line_end: 1, requirements: reqs.iter().map(|r| r.to_string()).collect(), ..Default::default() }
    }

    fn claiming(code: &str) -> Requirements {
        let mut r = make_reqs(Some("implemented"));
        r.entries[0].claim = Claim { code: vec![code.into()], tests: vec![] };
        r
    }

    fn kinds(r: &Report) -> (Vec<&str>, Vec<&str>) {
        (r.not_checked.iter().map(|n| n.kind.as_str()).collect(), r.disagreements.iter().map(|d| d.kind.as_str()).collect())
    }

    /// O-03-syn (R1 before R4): two measured candidates and a possible
    /// withheld owner: not checked, never an ambiguity or a credit.
    #[test]
    fn two_measured_candidates_and_a_possible_withheld_owner_are_not_checked() {
        let mut ev = Evidence {
            schema: SCHEMA.into(),
            files: vec![file(0, "a/sensor.c", vec![0]), file(1, "c/sensor.c", vec![1]), file(2, "d/sensor.c", vec![2])],
            functions: vec![func(0, "left", 0, &[]), func(1, "limit", 1, &["REQ-1"]), func(2, "limit", 2, &["REQ-1"])],
            ..Default::default()
        };
        ev.provenance.unmeasured_functions = vec![crate::UnmeasuredFunction {
            name: "sensor.c:limit".into(),
            files: vec!["/p/a/sensor.c".into()],
            owners_known: true,
            requirements: vec![],
            reason: "shared".into(),
        }];
        let r = compare(&ev, &claiming("sensor.c::limit"));
        assert_eq!(kinds(&r), (vec!["measurement-ambiguous"], vec![]), "{:?}", r.disagreements);
        assert!(r.agreed.is_empty());
    }

    /// R10 (D-A): a claim names the file whose path, relative to the source
    /// root, is its path, before any longer path that ends with it.
    #[test]
    fn an_exact_path_is_taken_before_a_longer_one_that_ends_with_it() {
        let ev = Evidence {
            schema: SCHEMA.into(),
            files: vec![file(0, "sensor.c", vec![0]), file(1, "c/sensor.c", vec![1])],
            functions: vec![func(0, "limit", 0, &["REQ-1"]), func(1, "limit", 1, &[])],
            ..Default::default()
        };
        let r = compare(&ev, &claiming("sensor.c::limit"));
        assert_eq!(kinds(&r), (vec![], vec![]), "{:?}", r.disagreements);
        assert_eq!(r.agreed, ["REQ-1"]);
    }

    /// R5: an exact file without the symbol never borrows the suffix tier.
    #[test]
    fn an_exact_file_without_the_symbol_is_code_not_found() {
        let ev = Evidence {
            schema: SCHEMA.into(),
            files: vec![file(0, "sensor.c", vec![0]), file(1, "c/sensor.c", vec![1])],
            functions: vec![func(0, "base", 0, &[]), func(1, "limit", 1, &["REQ-1"])],
            ..Default::default()
        };
        let r = compare(&ev, &claiming("sensor.c::limit"));
        assert!(kinds(&r).1.contains(&"code-not-found"), "{:?}", r.disagreements);
        assert!(r.agreed.is_empty());
    }

    /// Copies of one declaration (a template's or generic's instances: one
    /// name at one place) are one function, not an ambiguity; two places
    /// are `code-ambiguous`, naming each once.
    #[test]
    fn copies_of_one_declaration_resolve_and_two_places_are_ambiguous() {
        let mut ev = Evidence {
            schema: SCHEMA.into(),
            files: vec![file(0, "src/clamp.c", vec![0, 1]), file(1, "lib/clamp.c", vec![2])],
            functions: vec![func(0, "clamp", 0, &["REQ-1"]), func(1, "clamp", 0, &["REQ-1"]), func(2, "clamp", 1, &[])],
            ..Default::default()
        };
        let r = compare(&ev, &claiming("src/clamp.c::clamp"));
        assert_eq!(kinds(&r), (vec![], vec![]), "{:?}", r.disagreements);
        assert_eq!(r.agreed, ["REQ-1"]);
        let r = compare(&ev, &claiming("clamp.c::clamp"));
        assert_eq!(kinds(&r), (vec![], vec!["code-ambiguous"]), "{:?}", r.disagreements);
        assert_eq!(r.disagreements[0].candidates, ["src/clamp.c::clamp", "lib/clamp.c::clamp"]);
        // a copy at another place is another declaration
        ev.functions[1].line_start = 2;
        ev.functions[1].line_end = 2;
        let r = compare(&ev, &claiming("src/clamp.c::clamp"));
        assert_eq!(kinds(&r), (vec![], vec!["code-ambiguous"]), "{:?}", r.disagreements);
    }
}

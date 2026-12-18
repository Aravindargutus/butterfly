// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Reading the project's source revision at ingest (#300).
//!
//! The revision id is a label; the file hashes are the proof. So this does
//! not ask git whether the working tree is clean -- `git status` can be told
//! not to look (`assume-unchanged`, `skip-worktree`) or be answered by a
//! program the repository names (`core.fsmonitor`). It takes the bytes ingest
//! already read and hashed, computes each file's git blob id from them, and
//! compares that with the entry in HEAD's tree. Git is asked only for facts
//! it cannot be talked out of: which commit HEAD is, and what that commit's
//! tree holds.
//!
//! The files judged are the files the build used: the coverage file list,
//! with the bytes ingest read, plus the files the DWARF line tables name,
//! read here for revision or line-table checksum comparison. A file
//! outside the working copy (a vendored SDK, a system header) is listed as
//! not under version control. Ingest counts changes beyond those paths
//! separately. An unexplained change prevents a clean verdict because
//! coverage and debug data can omit an input.
//!
//! Three states, never two: anything that stops the comparison -- no git, a
//! refused repository, no commits, a timeout, a corrupt object store, a file
//! that could not be read -- is `unknown` with its reason, never clean.
//!
//! The layer is shaped for two systems. [`detect`] finds the working copy by
//! looking for `.git` or `.svn` without running either; each system then
//! fills the same [`SourceRevision`]. SVN (#301) is in [`svn`]: there the
//! base checksums are of each file's normal form. Compare normalised
//! line endings by hash and keyword expansions by the local BASE bytes.

mod svn;
mod toolchain;
use toolchain::Toolchains;

use crate::helper::{self, Bounds, HelperError};
use butterfly_model::revision::*;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Component, Path, PathBuf};

/// One file the build used.
#[derive(Debug, Clone)]
pub struct BuildFile<'a> {
    /// Where it is on this machine. A relative path is a name the build gave
    /// without the directory it is relative to -- a DWARF unit with no
    /// absolute comp_dir -- so only what the build recorded of the file's
    /// content can say which file it is: it is placed where a file has the
    /// MD5 in `recorded`, at that path from [`Request::start`] or as the end
    /// of a path ingest read. Otherwise which file the build read is not
    /// known: a doubt, never a file judged on a guess, which read a modified
    /// file as clean wherever another of its name was.
    pub path: PathBuf,
    /// The bytes ingest read and hashed, when it read them (the coverage
    /// file list). `None` for a file only named -- a header from the DWARF
    /// line tables -- which is read here, if it is inside the working copy.
    pub bytes: Option<&'a [u8]>,
    /// What the build recorded of its content: for a line-table name, the
    /// MD5 the tables carry. [`Recorded::Nothing`] for a file ingest read.
    pub recorded: Recorded,
    /// The absolute path the build named it by, where `path` is where it was
    /// found instead: a coverage export's name, which ingest opened through
    /// any symlink in it. `None` where `path` is that name. Each symlink on
    /// it that the revision holds is judged too (review of 5b3d964).
    pub spelled: Option<PathBuf>,
}

/// What the build recorded of a named file's content. DWARF 5 line tables
/// can carry each file's MD5: clang writes it; GCC, rustc's DWARF 4 and an
/// assembler `.file` without one do not.
///
/// A relative name is placed only by an MD5 every unit that gives it
/// records ([`Recorded::Md5`]). The file an absolute name gives is judged
/// only by bytes with the MD5 recorded for it, where one is, and not at all
/// where two differ (review of 30e4bed): a file edited for the build and put
/// back before ingest was judged as it was put back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Recorded {
    /// No unit that gives the name records an MD5 for it.
    #[default]
    Nothing,
    /// Every unit that gives the name records this MD5.
    Md5([u8; 16]),
    /// The units that record an MD5 for the name record this one, and
    /// another gives the name without one.
    Partly([u8; 16]),
    /// Two units that give the name record different MD5s: it stands for
    /// more than one file, or for one that changed between them.
    Conflicting,
}

impl Recorded {
    /// What two names of one file record of it together.
    fn and(self, other: Recorded) -> Recorded {
        use Recorded::*;
        match (self, other) {
            (Nothing, r) | (r, Nothing) => r,
            (Md5(a), Md5(b)) if a == b => Md5(a),
            (Md5(a) | Partly(a), Md5(b) | Partly(b)) if a == b => Partly(a),
            _ => Conflicting,
        }
    }
}

impl From<&crate::objectcode::NameMd5> for Recorded {
    fn from(n: &crate::objectcode::NameMd5) -> Recorded {
        match (n.md5.first(), n.md5.len(), n.without) {
            (None, _, _) => Recorded::Nothing,
            (Some(m), 1, false) => Recorded::Md5(*m),
            (Some(m), 1, true) => Recorded::Partly(*m),
            _ => Recorded::Conflicting,
        }
    }
}

/// What to inspect, and with what.
#[derive(Debug, Clone)]
pub struct Request<'a> {
    /// Where to look for the working copy: the source root.
    pub start: PathBuf,
    pub files: Vec<BuildFile<'a>>,
    /// The git executable, as an absolute path; `None` when it was not
    /// found.
    pub git: Option<PathBuf>,
    /// `svn` and `svnversion`, likewise (#301).
    pub svn: Option<PathBuf>,
    pub svnversion: Option<PathBuf>,
    /// For every git and svn call.
    pub bounds: Bounds,
    /// The largest file this reads itself.
    pub max_file_bytes: u64,
    /// How much of the working copy outside the build is read to count its
    /// changes; past it, the count is not made.
    pub max_outside_bytes: u64,
    /// How many untracked (git) or unversioned (SVN) entries are looked
    /// through for another file an MD5 placement could name; past it, no
    /// name an MD5 placed is judged. The same for both (review of 30e4bed).
    pub max_walk_entries: usize,
    /// The images whose DWARF line tables were not read -- there are none,
    /// or they could not be read -- each with why. The files their code was
    /// compiled from are not among `files`, so the record is not clean: a
    /// doubt, unless a file is modified (review of 5b3d964).
    pub unread_lines: Vec<(String, String)>,
    /// The Rust toolchains on this machine, each by its sysroot: what says
    /// whether a `/rustc/<commit>/` name is the toolchain's own source
    /// (see the toolchain module). [`Request::new`] finds rustup's
    /// toolchains and the one a `rustc` on `PATH` sits in.
    pub rust_sysroots: Vec<PathBuf>,
    /// The build declares remapped paths without a source manifest.
    pub declared_remap: bool,
    /// Ingest may see only a subset of a build, even with no line tables.
    /// Check for potential inputs beyond the explicitly requested files.
    pub audit_checkout: bool,
    /// A loose link can be credited only if *every* observed use is
    /// covered by its own source spelling, physical path and bytes.
    origin_links: BTreeSet<PathBuf>,
    /// For each line-table name (as in `files`), the compilation units whose
    /// line tables give it: `DW_AT_name` and `DW_AT_comp_dir`. What says
    /// whose file a `/rustc/<commit>/` name is ([`Toolchains::owner`]).
    pub line_units: HashMap<PathBuf, BTreeSet<crate::objectcode::SourceUnit>>,
}

impl<'a> Request<'a> {
    /// With a manifest the request contains the opened coverage files
    /// and the verified snapshots. Check each use before merging by path.
    pub(crate) fn bind_origins(&mut self, sources: &[super::origins::Snapshot]) {
        let originals: BTreeMap<_, _> = sources.iter().map(|s| (s.spelling(), s)).collect();
        let mut unbound = BTreeSet::new();
        for file in &self.files {
            let Some(name) = file.spelled.as_deref() else { continue };
            let Some(walk) = walk_on(name, &file.path) else { continue };
            let bound = originals.get(name.as_os_str()).is_some_and(|s| s.matches(file));
            if bound {
                self.origin_links.extend(walk.through);
            } else {
                unbound.extend(walk.through);
            }
        }
        self.origin_links.retain(|link| !unbound.contains(link));
    }

    /// An out-of-tree directory is opaque to the checkout inventory. Each
    /// exported path must retain each such hop. A proof for one input must
    /// not cover an unrelated spelling, even where the two end at one file.
    pub(super) fn proves_crossing(&self, file: &BuildFile<'_>, outbound: &BTreeSet<PathBuf>) -> bool {
        let Some(name) = file.spelled.as_deref() else { return false };
        let Some(walk) = walk_on(name, &file.path) else { return false };
        if walk.lost.is_some() || walk.through.len() < outbound.len() {
            return false;
        }
        let seen: BTreeSet<_> = walk.through.into_iter().collect();
        outbound.is_subset(&seen) && outbound.is_subset(&self.origin_links)
    }

    fn unproved_link(&self, path: &Path) -> bool {
        self.audit_origins() && !self.origin_links.contains(path)
    }

    fn audit_origins(&self) -> bool {
        self.audit_checkout || !self.line_units.is_empty()
    }

    /// With git and svn resolved on `PATH` and the standard helper bounds.
    pub fn new(start: PathBuf, files: Vec<BuildFile<'a>>) -> Request<'a> {
        let mut req = Request {
            start,
            files,
            git: None,
            svn: None,
            svnversion: None,
            bounds: Bounds::standard(),
            max_file_bytes: 256 << 20,
            max_outside_bytes: 1 << 30,
            max_walk_entries: 100_000,
            unread_lines: Vec::new(),
            rust_sysroots: Vec::new(),
            line_units: HashMap::new(),
            declared_remap: false,
            audit_checkout: false,
            origin_links: BTreeSet::new(),
        };
        if let Some(path) = std::env::var_os("PATH") {
            req.resolve_tools_in(&path);
            req.rust_sysroots = rust_sysroots(&path);
        }
        req
    }

    /// Resolve git, svn and svnversion against `path_var`, a `PATH`-style
    /// list, as the OS would. `svnversion` is taken from beside the `svn`
    /// found when it is there, so the two come from one installation.
    pub fn resolve_tools_in(&mut self, path_var: &OsStr) {
        use crate::provenance::resolve_in;
        self.git = resolve_in(path_var, "git");
        self.svn = resolve_in(path_var, "svn");
        self.svnversion = self.svn.as_deref().and_then(Path::parent).and_then(|d| resolve_in(d.as_os_str(), "svnversion")).or_else(|| resolve_in(path_var, "svnversion"));
    }
}

/// The Rust toolchains on this machine, by sysroot: rustup's
/// (`$RUSTUP_HOME/toolchains/*`, by default `~/.rustup`), and the directory
/// above the `bin` of each `rustc` on `path_var` that has a `lib/rustlib`
/// (a toolchain installed without rustup). Nothing is run.
pub fn rust_sysroots(path_var: &OsStr) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let home = std::env::var_os("RUSTUP_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".rustup")));
    if let Some(Ok(rd)) = home.map(|h| std::fs::read_dir(h.join("toolchains"))) {
        let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.join("lib/rustlib").is_dir()).collect();
        v.sort();
        out.extend(v);
    }
    for dir in std::env::split_paths(path_var) {
        let rustc = dir.join("rustc");
        if let Some(root) = rustc.canonicalize().ok().and_then(|r| r.parent()?.parent().map(Path::to_path_buf)) {
            if root.join("lib/rustlib").is_dir() && !out.contains(&root) {
                out.push(root);
            }
        }
    }
    out
}

/// The working copy `start` is in, found by looking for `.git` or `.svn` in
/// it and its parents -- the nearest wins -- without running either tool.
pub fn detect(start: &Path) -> Option<(Vcs, PathBuf)> {
    let start = start.canonicalize().unwrap_or_else(|_| start.to_path_buf());
    for d in start.ancestors() {
        if d.join(".git").symlink_metadata().is_ok() {
            return Some((Vcs::Git, d.to_path_buf()));
        }
        if d.join(".svn").symlink_metadata().is_ok() {
            return Some((Vcs::Svn, d.to_path_buf()));
        }
    }
    None
}

/// No physical file, including a real file at a virtual-looking path, may
/// be dropped from a build manifest. Use original spellings independently.
pub(crate) fn check_omitted<'a>(files: impl Iterator<Item = (&'a String, &'a crate::objectcode::NameMd5)>) -> anyhow::Result<()> {
    let roots = rust_sysroots(&std::env::var_os("PATH").unwrap_or_default());
    let mut toolchains = Toolchains::new(&roots);
    for (name, record) in files {
        let path = Path::new(name);
        anyhow::ensure!(
            path.is_absolute() && path.symlink_metadata().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) && toolchains.owner(path, Some(&record.units)).is_ok(),
            "source origins omit {name}"
        );
    }
    Ok(())
}

/// Read the revision and judge the files the build used against it.
pub fn inspect(req: &Request) -> SourceRevision {
    inspect_with_links(req, &mut Vec::new()).0
}

fn system_prefix(link: &Path, top: &Path) -> bool {
    // Project aliases can be switched to an ancestor of the checkout.
    // Only fixed system aliases with the expected physical parent qualify.
    cfg!(target_os = "macos")
        && [("/tmp", "/private/tmp"), ("/var", "/private/var"), ("/etc", "/private/etc")]
            .iter()
            .any(|(name, real)| link == Path::new(name) && top.starts_with(real) && link.canonicalize().is_ok_and(|target| target == Path::new(real)))
}

/// Only an inventoried link or an independently verified host prefix
/// can be used to select source text. Ending inside the tree is insufficient.
pub(super) fn external_selector(name: &Path, top: &Path) -> Option<PathBuf> {
    resolve(name).through.into_iter().find(|p| !p.starts_with(top) && !system_prefix(p, top) && p.symlink_metadata().is_ok_and(|m| m.is_symlink()))
}

/// Reuse the same bounded VCS inventory for coverage path checks.
pub(super) fn inspect_with_links(req: &Request, links: &mut Vec<PathBuf>) -> (SourceRevision, Option<PathBuf>) {
    let found = detect(&req.start);
    // where the file system finds a name in any case, the build may have
    // spelled a file in another case than the working copy does (review of
    // 30e4bed)
    let fold = found.as_ref().is_some_and(|(_, root)| case_insensitive(root));
    let prepared = prepare(req, fold);
    let mut rev = match found {
        None => SourceRevision::unknown(Vcs::None, "the sources are not in a git or SVN working copy"),
        Some((Vcs::Svn, root)) => svn::inspect(req, &prepared, &root, links),
        Some((_, _)) => git_inspect(req, &prepared, links),
    };
    // Git and SVN judge only names under their respective roots. A
    // checkout file can also be selected by an unversioned link outside
    // that root. Check it before allowing a clean result, including when
    // the only record of the path is in a debug table.
    if req.audit_origins() && matches!(rev.state, SourceState::Clean) {
        if let Some(top) = rev.root.as_deref().map(Path::new) {
            let absolute = prepared.files.iter().map(|f| (&f.path, &f.through));
            let placed = prepared.by_md5.iter().map(|m| (&m.at, &m.through));
            let mut traversed = absolute.chain(placed).filter(|(path, _)| path.starts_with(top)).flat_map(|(_, links)| links);
            if let Some(link) = traversed.find(|p| {
                !p.starts_with(top)
                    && req.unproved_link(p)
                    && p.symlink_metadata().is_ok_and(|m| m.is_symlink())
                    // A system prefix such as /tmp -> /private/tmp only
                    // locates the checkout. It does not select a file in it.
                    && !system_prefix(p, top)
            }) {
                rev.state = SourceState::Unknown(format!("{}: an external link selected a source without a verified build-time destination", link.display()));
            }
        }
    }
    if req.declared_remap && matches!(rev.state, SourceState::Clean) {
        rev.state = SourceState::Unknown("declared source path remapping needs --source-origins".into());
    }
    rev.captured_at = CapturedAt::Ingest;
    // Check the complete inventory, before the public unversioned list's
    // display limit. Access permission and an origin map grant no ownership.
    // Only the units matched to the installed toolchain may be exempt.
    let external = rev.root.as_deref().and_then(|top| prepared.files.iter().find(|f| !f.path.starts_with(top) && !prepared.owned.contains(&f.path)).map(|f| f.path.clone()));
    (rev, external)
}

/// Whether the file system at `root`, the top of a working copy, finds a
/// name spelled in another case: `.git` or `.svn` there is the entry its
/// upper-case spelling names.
fn case_insensitive(root: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    [".git", ".svn"].into_iter().any(|m| match (root.join(m).symlink_metadata(), root.join(m.to_uppercase()).symlink_metadata()) {
        (Ok(a), Ok(b)) => (a.dev(), a.ino()) == (b.dev(), b.ino()),
        _ => false,
    })
}

/// A build file, placed: its real path, and its bytes when ingest read them
/// or they placed it.
struct Placed<'a> {
    path: PathBuf,
    bytes: Option<Cow<'a, [u8]>>,
    /// What the line tables record of the content of the file at this path,
    /// where they give it by an absolute name.
    want: Recorded,
    /// The names on the paths the build named it by that are judged with it
    /// ([`Walked::through`]).
    through: BTreeSet<PathBuf>,
}

impl Placed<'_> {
    /// Why `bytes`, the file judged at this path, are not what the build
    /// read, where the line tables say what it read.
    fn not_read(&self, bytes: &[u8]) -> Option<Unplaced> {
        match self.want {
            Recorded::Nothing => None,
            Recorded::Conflicting => Some(Unplaced::Versions),
            Recorded::Md5(want) | Recorded::Partly(want) => (md5(bytes) != want).then_some(Unplaced::Another),
        }
    }
}

/// A relative name an MD5 placed.
struct Md5Placement {
    /// The name, as the line tables give it.
    shown: String,
    /// The end of it a path must end with to be a file it could name
    /// ([`tail`]).
    tail: PathBuf,
    /// The MD5 the line tables record for it.
    want: [u8; 16],
    /// The real path it was placed at.
    at: PathBuf,
    /// The path it was placed by, before links are followed: not another
    /// name the build could have read it by.
    by: PathBuf,
    /// The names on the path from the source root it was placed by
    /// ([`Walked::through`]): judged with the file only where the placement
    /// stands, not where it is withdrawn ([`Prepared::placed_through`]).
    through: BTreeSet<PathBuf>,
    /// Whether a link is among them: the directories a `..` left are on the
    /// way too, and are no link.
    linked: bool,
}

/// An absolute name with a `..` after a name that no directory is at now
/// (review of 96981a4). What was there when the build ran -- a directory,
/// or a symlink to one elsewhere -- is not known, so neither is where the
/// `..` led, nor which file the build read. With the link in `link -> a/b`
/// removed, `<wc>/link/../util.c` was taken by its text to the top-level
/// `util.c`, which read clean in place of the edited `a/util.c` the build
/// read. Nor does the name's text say whether that file was inside the
/// working copy: with `/work/alias -> <wc>/a/b` removed, `/work/alias/../util.c`
/// reads as `/work/util.c`, outside, where the build read `<wc>/a/util.c`
/// (review of 3e06950). Every such name is a doubt.
struct Unresolved {
    /// The name, as the line tables give it.
    shown: String,
    /// The name no directory is at.
    gone: PathBuf,
    /// The names on its path that are judged with it, `gone` among them
    /// ([`Walked::through`]).
    through: BTreeSet<PathBuf>,
}

impl Unresolved {
    /// The name, as a doubt lists it.
    fn as_unplaced(&self) -> (String, Unplaced) {
        (format!("{} (no directory is at {} now)", self.shown, self.gone.display()), Unplaced::Unresolved)
    }
}

/// The build files, placed, and the relative names nothing placed.
struct Prepared<'a> {
    files: Vec<Placed<'a>>,
    /// The names nothing placed, and why: doubts, as a file that could not
    /// be read is one.
    unplaced: Vec<(String, Unplaced)>,
    /// The absolute names with a `..` after a name no directory is at now:
    /// each a doubt, wherever its text leads.
    unresolved: Vec<Unresolved>,
    /// The relative names an MD5 placed.
    by_md5: Vec<Md5Placement>,
    /// The `/rustc/<commit>/` names, as placed, that only the Rust
    /// toolchain's own units give ([`Toolchains::owner`]).
    owned: BTreeSet<PathBuf>,
    /// The paths a name other than a relative one gives: an absolute name,
    /// or a file ingest read.
    named: BTreeSet<PathBuf>,
    /// Names are matched without regard to case: the working copy is on a
    /// file system that finds a name in any case.
    fold: bool,
}

/// What the working copy's other files say of the MD5 placements, by their
/// index in [`Prepared::by_md5`].
#[derive(Debug, Default)]
struct Found {
    /// The placements another file could have made, with another record:
    /// the files each could name, the placed one first.
    ambiguous: BTreeMap<usize, Vec<String>>,
    /// The placements where every file that could be the one the build
    /// read differs from the revision, so the record is modified whichever
    /// it read: the files, as shown, the placed one first, and the real
    /// paths of the others, which are judged with it (review of 30e4bed),
    /// with the links on the way to each (review of 4d39dca).
    also: BTreeMap<usize, (Vec<String>, Vec<Other>)>,
}

/// Another file a placement could name, judged with it: its real path, and
/// the links on the way there.
type Other = (PathBuf, BTreeSet<PathBuf>);

/// `Err` when what the working copy's other files say of the MD5
/// placements could not be established: then none of them is judged.
type Ambiguity = Result<Found, String>;

/// Where a file an MD5 placed stands against the revision, to tell whether
/// another file with that MD5 could be the one the build read and give
/// another record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Standing {
    /// As the revision holds it, byte for byte.
    Same,
    /// Changed, or not in the revision.
    Changed,
    /// Not judged in this working copy -- outside it, or inside a submodule
    /// or an external, which is judged as its own -- so any other file with
    /// its MD5 could give another record.
    Elsewhere,
}

/// How the record stands between a placed file and another file with its
/// MD5 that could be the one the build read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Between {
    /// The record is the same whichever it was: both as the revision holds
    /// them.
    Alike,
    /// The record would differ with the one it was.
    Differs,
    /// Both differ from the revision: modified whichever it was, and either
    /// could be the file modified.
    BothChanged,
}

impl Standing {
    /// How the record stands between the placed file and another file with
    /// its MD5, `None` when that one could not be read. Where either is not
    /// known to be as the revision holds it or not, the record could differ.
    fn against(self, other: Option<Standing>) -> Between {
        match (self, other) {
            (Standing::Same, Some(Standing::Same)) => Between::Alike,
            (Standing::Changed, Some(Standing::Changed)) => Between::BothChanged,
            _ => Between::Differs,
        }
    }

    /// The standing of a file read by way of several names: changed where
    /// any is, and otherwise not known where any is not.
    fn and(self, other: Standing) -> Standing {
        match (self, other) {
            (Standing::Changed, _) | (_, Standing::Changed) => Standing::Changed,
            (Standing::Elsewhere, _) | (_, Standing::Elsewhere) => Standing::Elsewhere,
            _ => Standing::Same,
        }
    }
}

impl<'a> Prepared<'a> {
    /// The paths judged only because an MD5 placed a name there, where every
    /// name placed is ambiguous -- or where what the other files say could
    /// not be established, which leaves every placement unchecked (review
    /// of 30e4bed): they are not judged.
    fn withdrawn(&self, ambiguity: &Ambiguity) -> BTreeSet<PathBuf> {
        let mut every: BTreeMap<&Path, bool> = BTreeMap::new();
        for (i, p) in self.by_md5.iter().enumerate() {
            let unsure = ambiguity.as_ref().map_or(true, |found| found.ambiguous.contains_key(&i));
            *every.entry(p.at.as_path()).or_insert(true) &= unsure;
        }
        every.into_iter().filter(|(at, all)| *all && !self.named.contains(*at)).map(|(at, _)| at.to_path_buf()).collect()
    }

    /// The names on the paths of the MD5 placements that stand -- not those
    /// ambiguous, nor any where what the other files say could not be
    /// established -- judged with the files they placed. A withdrawn
    /// placement's are not, even where its file is judged by another name
    /// (review of 4d39dca).
    fn placed_through<'s>(&'s self, ambiguity: &'s Ambiguity) -> Vec<&'s BTreeSet<PathBuf>> {
        let Ok(found) = ambiguity else { return Vec::new() };
        let others = found.also.iter().filter(|(i, _)| !found.ambiguous.contains_key(i)).flat_map(|(_, (_, real))| real.iter().map(|(_, through)| through));
        self.by_md5.iter().enumerate().filter(|(i, _)| !found.ambiguous.contains_key(i)).map(|(_, p)| &p.through).chain(others).collect()
    }

    /// The files judged with the build's: the others an MD5 placement could
    /// name where every one of them differs from the revision
    /// ([`Found::also`]).
    fn also(&self, ambiguity: &Ambiguity) -> Vec<Placed<'a>> {
        let Ok(found) = ambiguity else { return Vec::new() };
        let judged: BTreeSet<&Path> = self.files.iter().map(|f| f.path.as_path()).collect();
        let others: BTreeSet<&PathBuf> = found
            .also
            .iter()
            .filter(|(i, _)| !found.ambiguous.contains_key(i))
            .flat_map(|(_, (_, real))| real.iter().map(|(p, _)| p))
            .filter(|p| !judged.contains(p.as_path()))
            .collect();
        others.into_iter().map(|path| Placed { path: path.clone(), bytes: None, want: Recorded::Nothing, through: BTreeSet::new() }).collect()
    }

    /// Whether `p` is the name placement `i` was made by, or its file: not
    /// another file it could name.
    fn placed_by(&self, i: usize, p: &Path) -> bool {
        let m = &self.by_md5[i];
        let fold = |q: &Path| if self.fold { q.to_string_lossy().to_lowercase() } else { q.to_string_lossy().into_owned() };
        // the file it was placed at is its own name only where no link was
        // on the way: past one, the file's own name is another
        fold(&m.by) == fold(p) || (!m.linked && fold(&m.at) == fold(p))
    }

    /// How a placement is shown among the files it could be: by the file
    /// it stands at, and, where a link was on the way, by the name it was
    /// placed by first, as the file's own name may be another of them.
    fn shown_as(&self, i: usize, top: &Path, at: &str) -> String {
        let m = &self.by_md5[i];
        if !m.linked {
            return at.to_string();
        }
        // from the working copy's top where it is in it, and in full where
        // it is not
        let by = m.by.strip_prefix(top).unwrap_or(&m.by);
        format!("{} (through a link, at {at})", by.display())
    }

    /// A file name as names are matched: in lower case where case is not
    /// told apart.
    fn key(&self, n: &OsStr) -> OsString {
        key(n, self.fold)
    }

    /// The MD5 placements, by the file name their names end with.
    fn by_file_name(&self) -> HashMap<OsString, Vec<usize>> {
        let mut m: HashMap<OsString, Vec<usize>> = HashMap::new();
        for (i, p) in self.by_md5.iter().enumerate() {
            if let Some(n) = p.tail.file_name() {
                m.entry(self.key(n)).or_default().push(i);
            }
        }
        m
    }

    /// The MD5 placements a file at `rel` could have made: those whose
    /// names it ends with.
    fn could_name(&self, names: &HashMap<OsString, Vec<usize>>, rel: &Path) -> Vec<usize> {
        let Some(ids) = rel.file_name().and_then(|n| names.get(&self.key(n))) else { return Vec::new() };
        ids.iter().copied().filter(|&i| ends_with(rel, &self.by_md5[i].tail, self.fold)).collect()
    }

    /// What the record says of the names: the doubts, and how the placed
    /// ones were placed. `not_read` are the files absolute names give that
    /// are not what the build read; `vcs` words the note.
    fn record(&self, ambiguity: &Ambiguity, not_read: &[(String, Unplaced)], vcs: Vcs, doubts: &mut Vec<String>, notes: &mut Vec<String>) {
        let mut unplaced = self.unplaced.clone();
        unplaced.extend(not_read.iter().cloned());
        let (placed, unchecked): (BTreeSet<&Path>, &str) = match ambiguity {
            Ok(found) => {
                for (i, paths) in &found.ambiguous {
                    unplaced.push((format!("{} ({})", self.by_md5[*i].shown, listed(paths)), Unplaced::Ambiguous));
                }
                (self.by_md5.iter().enumerate().filter(|(i, _)| !found.ambiguous.contains_key(i)).map(|(_, p)| p.at.as_path()).collect(), "")
            }
            // nothing is placed: no note says how
            Err(e) => {
                unplaced.extend(self.by_md5.iter().map(|p| (p.shown.clone(), Unplaced::Unchecked)));
                (BTreeSet::new(), e.as_str())
            }
        };
        doubts.extend(unplaced_doubts(&unplaced, unchecked));
        if !placed.is_empty() {
            notes.push(format!(
                "{} file(s) the line tables name only relative to a directory they do not record were placed where a file has the MD5 the tables record for each (DWARF 5). An MD5 identifies content, not a path: each was placed only where every other file of the working copy that ends with its name and has its MD5 is as the revision holds it if the placed one is, and not if it is not, so the state recorded is the same whichever the build read. {}; two files crafted to share one MD5 would both match.",
                placed.len(),
                if vcs == Vcs::Svn { "Files svn ignores, and files inside an external, were not looked at" } else { "Files git ignores, and files inside a submodule, were not looked at" }
            ));
        }
        let Ok(found) = ambiguity else { return };
        let both: Vec<String> =
            found.also.iter().filter(|(i, _)| !found.ambiguous.contains_key(i)).map(|(i, (shown, _))| format!("{} ({})", self.by_md5[*i].shown, listed(shown))).collect();
        match both.len() {
            0 => {}
            1 => notes.push(format!(
                "{}: the line tables name it only relative to a directory they do not record, and more than one file of the working copy that ends with it has the MD5 they record for it, none as the revision holds it: the build read a modified file whichever it read, so each is judged",
                both[0]
            )),
            n => notes.push(format!(
                "{n} files the line tables name only relative to a directory they do not record each have the MD5 the tables record in more than one file of the working copy, none as the revision holds it: the build read modified files whichever it read, so each is judged: {}",
                listed(&both)
            )),
        }
    }
}

/// A file name as names are matched: in lower case with `fold`.
fn key(n: &OsStr, fold: bool) -> OsString {
    if fold {
        n.to_string_lossy().to_lowercase().into()
    } else {
        n.to_os_string()
    }
}

/// Whether `p` ends with `tail`, without regard to case with `fold`.
fn ends_with(p: &Path, tail: &Path, fold: bool) -> bool {
    if fold {
        let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
        low(p).ends_with(low(tail))
    } else {
        p.ends_with(tail)
    }
}

/// `names`: the first five, and how many more.
fn listed<S: AsRef<str>>(names: &[S]) -> String {
    let (first, rest) = names.split_at(names.len().min(5));
    let first: Vec<&str> = first.iter().map(AsRef::as_ref).collect();
    if rest.is_empty() {
        first.join(", ")
    } else {
        format!("{}, and {} more", first.join(", "), rest.len())
    }
}

/// One doubt for the files the build used that could not be read to judge,
/// however many (review of 30e4bed): the first five, each with why.
fn unreadable_doubt(files: &[(String, String)]) -> Option<String> {
    match files {
        [] => None,
        [(path, e)] => Some(format!("{path} could not be read to compare with the revision: {e}")),
        _ => {
            let each: Vec<String> = files.iter().map(|(p, e)| format!("{p} ({e})")).collect();
            Some(format!("{} files the build used could not be read to compare with the revision: {}", files.len(), listed(&each)))
        }
    }
}

/// Why a name was not placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unplaced {
    /// Nothing is at it from the source root, and no file ingest read ends
    /// with it.
    Nowhere,
    /// Something is, but the tables record no MD5 to say whether it is the
    /// file the build read.
    NoChecksum,
    /// Nothing it could name has the MD5 the tables record.
    Mismatch,
    /// The tables do not record one MD5 for it in every unit.
    Conflicting,
    /// The file at it from the source root could not be read to compare
    /// with the MD5.
    Unreadable,
    /// Another file that ends with it could be the one the build read, with
    /// another record: it has the MD5, or could not be read to tell.
    Ambiguous,
    /// Whether another file that ends with it has the MD5 could not be
    /// established.
    Unchecked,
    /// An absolute name the line tables give is a directory.
    Directory,
    /// The file an absolute name gives has not the MD5 the line tables
    /// record for it.
    Another,
    /// The line tables record different MD5s for an absolute name.
    Versions,
    /// An absolute name has a `..` after a name no directory is at now
    /// ([`Unresolved`]).
    Unresolved,
    /// A `/rustc/<commit>/` name with a `..` that a unit other than the Rust
    /// toolchain's own precompiled ones gives ([`Toolchains::owner`]).
    RustUnit,
    /// An absolute name outside the working copy that no file is at here,
    /// and no Rust toolchain's own units give ([`outside_judged`]).
    Elsewhere,
}

/// One doubt per reason a name was not placed, however many names share it:
/// the first five named and the rest counted, as the caveat for modified
/// files does. `unchecked` is why what the other files say could not be
/// established.
fn unplaced_doubts(unplaced: &[(String, Unplaced)], unchecked: &str) -> Vec<String> {
    const ONE: &str = "the line tables name it only relative to a directory they do not record (no absolute DW_AT_comp_dir)";
    const MANY: &str = "files the line tables name only relative to a directory they do not record (no absolute DW_AT_comp_dir)";
    use Unplaced::*;
    [Nowhere, NoChecksum, Mismatch, Conflicting, Unreadable, Ambiguous, Unchecked, Directory, Another, Versions, Unresolved, RustUnit, Elsewhere]
        .into_iter()
        .filter_map(|why| {
            let names: Vec<&str> = unplaced.iter().filter(|(_, w)| *w == why).map(|(n, _)| n.as_str()).collect();
            let list = listed(&names);
            let n = names.len();
            match (n, why) {
                (0, _) => None,
                (1, Nowhere) => Some(format!("{list}: {ONE}, and no file is at that path from the source root, nor does a file ingest read end with it, so which file the build read is not known")),
                (_, Nowhere) => Some(format!("{n} {MANY} land on nothing from the source root and end no file ingest read, so which files the build read is not known: {list}")),
                (1, NoChecksum) => Some(format!("{list}: {ONE}, and record no checksum of it (a DWARF 5 MD5) to tell whether the file at that path from the source root, or a file ingest read that ends with it, is the one the build read, so which file the build read is not known")),
                (_, NoChecksum) => Some(format!("{n} {MANY} carry no checksum (a DWARF 5 MD5) to tell whether the files at their paths from the source root, or files ingest read that end with them, are the ones the build read, so which files the build read is not known: {list}")),
                (1, Mismatch) => Some(format!("{list}: {ONE}, and no file it can name -- at that path from the source root, or a file ingest read that ends with it -- has the MD5 they record for it: the build read another file, or that one has changed since")),
                (_, Mismatch) => Some(format!("{n} {MANY} name no file -- at their paths from the source root, or read by ingest -- with the MD5 the tables record for each: the build read other files, or those have changed since: {list}")),
                (1, Conflicting) => Some(format!("{list}: {ONE}, and do not record the same MD5 for it in every unit that names it, so the name may stand for more than one file and which the build read is not known")),
                (_, Conflicting) => Some(format!("{n} {MANY} do not have the same MD5 in every unit that names them, so each may stand for more than one file and which the build read is not known: {list}")),
                (1, Unreadable) => Some(format!("{list}: {ONE}, and the file at that path from the source root could not be read to compare with the MD5 they record for it, so which file the build read is not known")),
                (_, Unreadable) => Some(format!("{n} {MANY} land on files that could not be read to compare with the MD5 the tables record for each, so which files the build read is not known: {list}")),
                (1, Ambiguous) => Some(format!("{list}: {ONE}, and more than one file that ends with it could be the one the build read -- each has the MD5 they record for it, or, marked unread, could not be read to tell -- with a record that is not the same for each, so which file the build read is not known")),
                (_, Ambiguous) => Some(format!("{n} {MANY} each end more than one file that could be the one the build read -- each has the MD5 the tables record for it, or, marked unread, could not be read to tell -- with a record that is not the same for each, so which files the build read is not known: {list}")),
                (1, Unchecked) => Some(format!("{list}: {ONE}, and whether another file that ends with it has the MD5 they record for it could not be established ({unchecked}), so which file the build read is not known")),
                (_, Unchecked) => Some(format!("{n} {MANY} have the MD5 the tables record in a file each, but whether other files that end with them have it too could not be established ({unchecked}), so which files the build read is not known: {list}")),
                (1, Directory) => Some(format!("{list}: the line tables name a directory, not a file, so it is not judged")),
                (_, Directory) => Some(format!("{n} names the line tables give are directories, not files, so they are not judged: {list}")),
                (1, Another) => Some(format!("{list}: the line tables record an MD5 for it that the file there has not, so the build read another version of it, and it is not judged")),
                (_, Another) => Some(format!("{n} files the line tables name have not the MD5 the tables record for each, so the build read other versions of them, and they are not judged: {list}")),
                (1, Versions) => Some(format!("{list}: the line tables record more than one MD5 for it, so the build read more than one version of it, and it is not judged")),
                (_, Versions) => Some(format!("{n} files the line tables name have more than one MD5 recorded for each, so the build read more than one version of each, and they are not judged: {list}")),
                (1, Unresolved) => Some(format!("{list}: the line tables give it with a `..` after a name that no directory is at now, so where that `..` led -- out of a directory there, or out of the one a symlink there pointed to -- and so which file the build read is not known")),
                (_, Unresolved) => Some(format!("{n} names the line tables give have a `..` after a name that no directory is at now, so where each `..` led, and so which files the build read, is not known: {list}")),
                (1, Elsewhere) => Some(format!("{list}: the line tables name it outside the working copy, and no file is at that name on this machine (a regular file is required), so which file the build read is not known: a source of the working copy, its name remapped (-fdebug-prefix-map, --remap-path-prefix), is named so")),
                (_, Elsewhere) => Some(format!("{n} names the line tables give are outside the working copy, and no file is at them on this machine, so which files the build read is not known (a source of the working copy, its name remapped by -fdebug-prefix-map or --remap-path-prefix, is named so): {list}")),
                (1, RustUnit) => Some(format!("{list}: cannot establish Rust source ownership. A virtual name needs proof that only the Rust toolchain's own precompiled units give it or that it comes from a verified dependency instantiation. Check the matching target libraries and rust-src")),
                (_, RustUnit) => Some(format!("{n} names lack Rust source ownership evidence. Check the matching target libraries and rust-src: {list}")),
            }
        })
        .collect()
}

/// The part of a relative name that names its file whatever directory it is
/// taken against: `.` dropped, `x/..` folded, and anything above the
/// directory dropped.
fn tail(name: &Path) -> PathBuf {
    let mut out: Vec<&OsStr> = Vec::new();
    for c in name.components() {
        match c {
            Component::Normal(n) => out.push(n),
            Component::ParentDir => {
                out.pop();
            }
            _ => {}
        }
    }
    out.iter().collect()
}

pub(crate) fn md5(bytes: &[u8]) -> [u8; 16] {
    use md5::Digest;
    md5::Md5::digest(bytes).into()
}

/// Absolute, symlinks resolved, one entry per file. A file named twice keeps
/// the bytes ingest read, if either name had them.
///
/// A relative name with no bytes is one the build gave without its directory
/// (a DWARF unit with no absolute comp_dir), and is placed only where a file
/// has the MD5 the line tables record for it: at that path from the source
/// root, or a file ingest read whose path ends with it (a coverage export's
/// relative name is read from where ingest runs). Placed there, it is that
/// file, judged by the bytes the MD5 was taken of -- unless the working copy
/// holds another file the MD5 could name, which the version control system
/// in use decides ([`Ambiguity`]). Otherwise it is not judged, and the
/// record says why. An absolute name that is a directory names no file, and
/// is not judged either.
///
/// A placed file's bytes are kept until it is judged, so it is judged by the
/// bytes the MD5 was taken of: each bounded by [`Request::max_file_bytes`],
/// their total only by how many files the line tables name. What the line
/// tables record of a file an absolute name gives is kept with it, to be
/// checked by the bytes it is judged by ([`Placed::not_read`]). With `fold`,
/// names are matched without regard to case.
///
/// A name is resolved as the kernel resolves it, a `..` after a symlink
/// naming the parent of where the link points ([`real_path`]), and the names
/// on the path the build named it by that say whether it went through the
/// revision's tree are kept with it, to be judged against the revision as
/// well ([`Placed::through`]). An absolute name with a `..` after a name no
/// directory is at now is not placed ([`Unresolved`]).
fn prepare<'a>(req: &Request<'a>, fold: bool) -> Prepared<'a> {
    let start = req.start.canonicalize().unwrap_or_else(|_| req.start.clone());
    // each path's bytes, when ingest read them or they placed it, what the
    // line tables record of it, and the names on the paths it was named by
    // that are judged with it
    type Held<'a> = (Option<Cow<'a, [u8]>>, Recorded, BTreeSet<PathBuf>);
    let mut by_path: BTreeMap<PathBuf, Held<'a>> = BTreeMap::new();
    let mut read: Vec<(PathBuf, &'a [u8])> = Vec::new();
    let mut relative: Vec<&BuildFile<'a>> = Vec::new();
    let mut unplaced: Vec<(String, Unplaced)> = Vec::new();
    let mut unresolved: Vec<Unresolved> = Vec::new();
    let mut owned: BTreeSet<PathBuf> = BTreeSet::new();
    let mut unowned = BTreeSet::new();
    let mut toolchains = Toolchains::new(&req.rust_sysroots);
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    let mut sdk = toolchain::Sdk::default();
    for f in &req.files {
        if f.path.as_os_str().is_empty() {
            continue;
        }
        if !f.path.is_absolute() && f.bytes.is_none() {
            relative.push(f);
            continue;
        }
        let at = real_path(&start.join(&f.path));
        let spelled = f.spelled.clone().unwrap_or_else(|| start.join(&f.path));
        // A physical dependency is an exception only for debug-only
        // entries from a pinned installation. A measured alias vetoes it.
        if f.bytes.is_some() {
            unowned.insert(at.clone());
        } else if let Some(units) = req.line_units.get(&f.path) {
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            if sdk.owns(&at, req.max_file_bytes) {
                owned.insert(at.clone());
            }
            if toolchains.installed_source(&at, units) && read_file(&at, req.max_file_bytes).is_ok_and(|b| b.is_some()) {
                owned.insert(at.clone());
            }
        }
        let walked = walk_on(&spelled, &at);
        // a `..` after a name no directory is at now: where it led is not
        // known (review of 96981a4). A file ingest read was there to read.
        if let (None, Some(Walked { through, lost: Some(gone), .. })) = (f.bytes, &walked) {
            // the exception: a `/rustc/<commit>/` name, while nothing is at
            // /rustc, that only the Rust toolchain's own units give: no
            // build reads a file there ([`Toolchains::owner`])
            if rustc_name(&spelled).is_none() || Path::new(RUSTC).symlink_metadata().is_ok() {
                unresolved.push(Unresolved { shown: f.path.display().to_string(), gone: gone.clone(), through: through.iter().cloned().collect() });
                continue;
            }
            match toolchains.owner(&spelled, req.line_units.get(&f.path)) {
                Ok(()) => {
                    owned.insert(at.clone());
                }
                Err(by) => {
                    unplaced.push((format!("{} ({by})", f.path.display()), Unplaced::RustUnit));
                    continue;
                }
            }
        }
        // nothing at the name: the toolchain's where its own units give it;
        // a `/rustc/<commit>/` name no such unit gives is a doubt that names
        // the unit; any other is judged where it is (missing inside the
        // working copy, a doubt outside it: [`outside_judged`])
        if f.bytes.is_none() && at.symlink_metadata().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
            match toolchains.owner(&spelled, req.line_units.get(&f.path)) {
                Ok(()) => {
                    owned.insert(at.clone());
                }
                Err(by) if rustc_name(&spelled).is_some() && Path::new(RUSTC).symlink_metadata().is_err() => {
                    unplaced.push((format!("{} ({by})", f.path.display()), Unplaced::RustUnit));
                    continue;
                }
                Err(by) if spelled.starts_with("/rust/deps") && req.line_units.get(&f.path).is_some_and(|u| u.iter().any(|unit| unit.rust.is_some())) => {
                    unplaced.push((format!("{} ({by})", f.path.display()), Unplaced::RustUnit));
                    continue;
                }
                Err(_) => {
                    unowned.insert(at.clone());
                }
            }
        }
        if f.bytes.is_none() && at.is_dir() {
            unplaced.push((f.path.display().to_string(), Unplaced::Directory));
            continue;
        }
        if let Some(b) = f.bytes {
            read.push((at.clone(), b));
        }
        let e = by_path.entry(at.clone()).or_insert((None, Recorded::Nothing, BTreeSet::new()));
        if e.0.is_none() {
            e.0 = f.bytes.map(Cow::Borrowed);
        }
        if f.bytes.is_none() {
            e.1 = e.1.and(f.recorded);
        }
        e.2.extend(walked.map(|w| w.through).unwrap_or_default());
    }
    owned.retain(|name| !unowned.contains(name));
    let named: BTreeSet<PathBuf> = by_path.keys().cloned().collect();
    // the files ingest read, by their file name, and each one's MD5 once
    // taken
    let mut read_by_name: HashMap<OsString, Vec<usize>> = HashMap::new();
    for (i, (p, _)) in read.iter().enumerate() {
        if let Some(n) = p.file_name() {
            read_by_name.entry(key(n, fold)).or_default().push(i);
        }
    }
    let mut read_md5: Vec<Option<[u8; 16]>> = vec![None; read.len()];
    let mut by_md5: Vec<Md5Placement> = Vec::new();
    for f in relative {
        let shown = f.path.display().to_string();
        let at = real_path(&start.join(&f.path));
        let end = tail(&f.path);
        let ending: Vec<usize> = end
            .file_name()
            .and_then(|n| read_by_name.get(&key(n, fold)))
            .map(|ids| ids.iter().copied().filter(|&i| ends_with(&read[i].0, &end, fold)).collect())
            .unwrap_or_default();
        let why = match f.recorded {
            Recorded::Conflicting | Recorded::Partly(_) => Unplaced::Conflicting,
            Recorded::Nothing if at.symlink_metadata().is_ok() || !ending.is_empty() => Unplaced::NoChecksum,
            Recorded::Nothing => Unplaced::Nowhere,
            Recorded::Md5(want) => {
                let mut here = read_file(&at, req.max_file_bytes);
                if let Ok(Some(b)) = &mut here {
                    if md5(b) == want {
                        let e = by_path.entry(at.clone()).or_insert((None, Recorded::Nothing, BTreeSet::new()));
                        if e.0.is_none() {
                            e.0 = Some(Cow::Owned(std::mem::take(b)));
                        }
                        // placed at that path from the source root: the
                        // names on it are the ones the build went through,
                        // judged only if the placement stands
                        let through: BTreeSet<PathBuf> = walk_on(&start.join(&f.path), &at).map(|w| w.through.into_iter().collect()).unwrap_or_default();
                        let linked = through.iter().any(|t| t.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink()));
                        by_md5.push(Md5Placement { shown, tail: end, want, at, by: named_by(&start.join(&f.path)), through, linked });
                        continue;
                    }
                }
                // a file ingest read is placed already
                if let Some(&i) = ending.iter().find(|&&i| *read_md5[i].get_or_insert_with(|| md5(read[i].1)) == want) {
                    by_md5.push(Md5Placement { shown, tail: end, want, at: read[i].0.clone(), by: read[i].0.clone(), through: BTreeSet::new(), linked: false });
                    continue;
                }
                match here {
                    Err(e) => {
                        unplaced.push((format!("{shown} ({e})"), Unplaced::Unreadable));
                        continue;
                    }
                    Ok(None) if ending.is_empty() => Unplaced::Nowhere,
                    Ok(_) => Unplaced::Mismatch,
                }
            }
        };
        unplaced.push((shown, why));
    }
    Prepared { files: by_path.into_iter().map(|(path, (bytes, want, through))| Placed { path, bytes, want, through }).collect(), unplaced, unresolved, by_md5, owned, named, fold }
}

/// The placed files outside the working copy at `top`: listed as
/// unversioned where a file is at the name, or the Rust toolchain's own
/// units give it; otherwise a doubt (review of 4fd7b20). A name the line
/// tables give outside the working copy, where nothing is, could be a
/// source of the working copy with its name remapped (`-fdebug-prefix-map`,
/// `--remap-path-prefix`): an edit to it read clean, in C, C++ and Rust.
fn outside_judged(outside: &[&Placed], owned: &BTreeSet<PathBuf>, req: &Request) -> (Vec<String>, Vec<(String, Unplaced)>) {
    let mut listed = Vec::new();
    let mut doubts = Vec::new();
    let mut remaining = req.max_outside_bytes;
    for f in outside {
        let name = f.path.display().to_string();
        if owned.contains(&f.path) {
            listed.push(name);
            continue;
        }
        if !f.path.symlink_metadata().is_ok_and(|m| m.is_file()) || f.path.canonicalize().as_ref().ok() != Some(&f.path) {
            doubts.push((name, Unplaced::Elsewhere));
            continue;
        }
        // Only compare bytes. Never embed external debug sources in evidence.
        if f.want != Recorded::Nothing {
            let bytes = if let Some(b) = &f.bytes {
                Cow::Borrowed(b.as_ref())
            } else if let Ok(Some(b)) = read_file(&f.path, remaining.min(req.max_file_bytes)) {
                remaining = remaining.saturating_sub(b.len() as u64);
                Cow::Owned(b)
            } else {
                doubts.push((name, Unplaced::Unreadable));
                continue;
            };
            if let Some(reason) = f.not_read(&bytes) {
                doubts.push((name, reason));
                continue;
            }
        }
        listed.push(name);
    }
    (listed, doubts)
}

/// Where rustc names the Rust toolchain's own sources.
const RUSTC: &str = "/rustc";

fn rustc_name(p: &Path) -> Option<(String, PathBuf)> {
    let mut parts = p.components();
    if parts.next() != Some(Component::RootDir) || parts.next() != Some(Component::Normal(OsStr::new("rustc"))) {
        return None;
    }
    let commit = match parts.next() {
        Some(Component::Normal(c)) => rustc_commit(c.to_str()?)?,
        _ => return None,
    };
    let mut tail: Vec<&OsStr> = Vec::new();
    for c in parts {
        match c {
            Component::Normal(n) => tail.push(n),
            Component::ParentDir => {
                tail.pop()?;
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!tail.is_empty()).then(|| (commit, tail.iter().collect()))
}

/// `c` where it is a rustc commit: 40 lowercase hex digits.
fn rustc_commit(c: &str) -> Option<String> {
    (c.len() == 40 && c.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))).then(|| c.to_string())
}

/// What walking an absolute path as the kernel does found ([`resolve`]).
struct Walked {
    /// Where it leads. Past a name no directory is at, the rest is taken by
    /// its text, a `..` dropping the name before it.
    at: PathBuf,
    /// The names on it that are judged against the revision with the file it
    /// leads to, each where it is: every symlink met, which may lead the
    /// build elsewhere than the revision's tree does (review of 5b3d964);
    /// every directory a `..` left, which the revision may hold as a
    /// symlink; and `lost` (review of 96981a4).
    through: Vec<PathBuf>,
    /// The name no directory is at now, where a `..` came after it: what was
    /// there when the build ran is not known, so neither is where the `..`
    /// led, and `at` is only its text ([`Unresolved`]).
    lost: Option<PathBuf>,
}

/// Walk the absolute path `p` as the kernel resolves it -- each symlink
/// followed where it is met, so a `..` after one names the parent of where
/// it points ([`Walked`]). Past a name no directory is at -- nothing is
/// there, or it cannot be read, or it is a file with more of the path after
/// it, or a link the kernel would give up on -- there is nothing to follow,
/// and the rest is taken by its text (review of 5b3d964); a `..` after it is
/// not resolved (review of 96981a4).
fn resolve(p: &Path) -> Walked {
    /// `p`'s parts onto `todo`, the first to be taken last in.
    fn push_parts(todo: &mut Vec<OsString>, p: &Path) {
        let parts: Vec<OsString> = p
            .components()
            .filter_map(|c| match c {
                Component::Normal(n) => Some(n.to_os_string()),
                Component::ParentDir => Some(OsString::from("..")),
                _ => None,
            })
            .collect();
        todo.extend(parts.into_iter().rev());
    }
    let mut todo = Vec::new();
    push_parts(&mut todo, p);
    let mut cur = PathBuf::from("/");
    let mut through = Vec::new();
    let mut hops = 0u32;
    // the first name no directory is at, and whether a `..` came after it
    let mut gone: Option<PathBuf> = None;
    let mut lost: Option<PathBuf> = None;
    while let Some(c) = todo.pop() {
        if c == ".." {
            match &gone {
                // nothing there to go back out of: where the kernel went is
                // not known
                Some(g) => {
                    if lost.is_none() {
                        lost = Some(g.clone());
                        through.push(g.clone());
                    }
                }
                // `cur` holds no symlink, so its parent is the one the kernel
                // takes. The directory left is judged: in its case the one
                // the working copy's listing uses
                None if cur.parent().is_some() => through.push(cur.canonicalize().unwrap_or_else(|_| cur.clone())),
                None => {}
            }
            cur.pop();
            continue;
        }
        let next = cur.join(&c);
        if gone.is_some() {
            cur = next;
            continue;
        }
        let target = match next.symlink_metadata() {
            // as the kernel gives up on a loop, past 40 links
            Ok(m) if m.file_type().is_symlink() && hops < 40 => std::fs::read_link(&next).ok(),
            // a directory, or the file the path ends with
            Ok(m) if !m.file_type().is_symlink() && (m.is_dir() || todo.is_empty()) => {
                cur = next;
                continue;
            }
            _ => None,
        };
        // `cur` holds no symlink: canonical, it is only its case that can
        // change, to the one the working copy's listing uses
        let dir = cur.canonicalize().unwrap_or_else(|_| cur.clone());
        let here = dir.join(&c);
        match target {
            Some(t) => {
                hops += 1;
                // the link itself in the case its directory lists it, which
                // the revision's listing uses too: not the build's spelling
                // (review of 4d39dca)
                through.push(dir.join(listed_case(&dir, &c)));
                if t.is_absolute() {
                    cur = PathBuf::from("/");
                }
                push_parts(&mut todo, &t);
            }
            None => {
                cur = here.clone();
                gone = Some(here);
            }
        }
    }
    Walked { at: cur, through, lost }
}

/// The path a name names before its last component is followed: each `..`
/// after a directory taken as the kernel takes it, and every other
/// component as written, so a link the name ends with is itself, not where
/// it leads. From a `..` after a link on, the name is kept as written: the
/// file it lands on is not a name the build gave, and is judged as another.
fn named_by(name: &Path) -> PathBuf {
    let mut cur = PathBuf::new();
    let mut as_written = false;
    for c in name.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir if !as_written && !cur.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink()) => {
                cur.pop();
            }
            std::path::Component::ParentDir => {
                as_written = true;
                cur.push(c);
            }
            c => cur.push(c),
        }
    }
    cur
}

/// Whether a link leads to no file: to a directory or other non-file, or
/// to nothing, or round a loop. One that cannot be followed for want of
/// permission may lead to a file, and does not say it does not.
fn names_no_file(link: &Path) -> bool {
    match link.metadata() {
        Ok(m) => !m.is_file(),
        Err(e) => e.kind() != std::io::ErrorKind::PermissionDenied,
    }
}

/// `name` in `dir` as `dir` lists it. Where the file system finds a name in
/// any case, the build may have spelled it in another case than the entry's.
fn listed_case(dir: &Path, name: &OsStr) -> OsString {
    use std::os::unix::fs::MetadataExt;
    let (Ok(want), Ok(entries)) = (dir.join(name).symlink_metadata(), std::fs::read_dir(dir)) else { return name.to_os_string() };
    let fold = |n: &OsStr| n.to_string_lossy().to_lowercase();
    let mut found = None;
    for e in entries.flatten() {
        let n = e.file_name();
        if n == name {
            return n;
        }
        if found.is_none() && fold(&n) == fold(name) && e.path().symlink_metadata().is_ok_and(|m| (m.dev(), m.ino()) == (want.dev(), want.ino())) {
            found = Some(n);
        }
    }
    found.unwrap_or_else(|| name.to_os_string())
}

/// The walk of `spelled`, the absolute path the build named a file by, which
/// `at` is where it leads ([`resolve`]). None where `spelled` is `at`
/// already, a canonical path, which holds no symlink and no `..`.
fn walk_on(spelled: &Path, at: &Path) -> Option<Walked> {
    (spelled.is_absolute() && spelled != at).then(|| resolve(spelled))
}

/// The names inside the working copy at `top` on the paths the build named
/// its files by that are judged with them ([`Walked::through`]), once each.
fn through_in<'p>(sets: impl IntoIterator<Item = &'p BTreeSet<PathBuf>>, top: &Path) -> BTreeSet<&'p Path> {
    sets.into_iter().flatten().filter(|l| l.starts_with(top) && l.as_path() != top).map(PathBuf::as_path).collect()
}

/// One doubt for the images whose line tables were not read, however many
/// (review of 5b3d964): the files their code was compiled from are not
/// named, so whether they are as the revision holds them is not known. A
/// header only those tables name, modified, read clean.
fn unread_doubt(images: &[(String, String)]) -> Option<String> {
    match images {
        [] => None,
        [(image, why)] => Some(format!(
            "the DWARF line tables of {image} were not read ({why}), so the files its code was compiled from are not named, and whether they are as the revision holds them is not known"
        )),
        _ => {
            let each: Vec<String> = images.iter().map(|(image, why)| format!("{image} ({why})")).collect();
            Some(format!(
                "the DWARF line tables of {} images were not read, so the files their code was compiled from are not named, and whether they are as the revision holds them is not known: {}",
                images.len(),
                listed(&each)
            ))
        }
    }
}

/// `canonicalize`, or -- for a file that no longer exists -- its nearest
/// existing ancestor canonicalised with the rest appended lexically. An
/// absolute path is first walked as the kernel walks it ([`resolve`]): a
/// `..` after a symlink names the parent of where the link points, not of
/// the directory the link is in (review of 5b3d964). Past a name no
/// directory is at, it is taken by its text, which [`prepare`] does not
/// place where a `..` follows (review of 96981a4).
fn real_path(p: &Path) -> PathBuf {
    if let Ok(c) = p.canonicalize() {
        return c;
    }
    let walked;
    let p = if p.is_absolute() {
        walked = resolve(p).at;
        walked.as_path()
    } else {
        p
    };
    let mut lexical = PathBuf::new();
    for c in p.components() {
        match c {
            Component::ParentDir => {
                lexical.pop();
            }
            Component::CurDir => {}
            other => lexical.push(other),
        }
    }
    let mut rest: Vec<OsString> = Vec::new();
    let mut cur = lexical.as_path();
    loop {
        if let Ok(c) = cur.canonicalize() {
            let mut out = c;
            for r in rest.iter().rev() {
                out.push(r);
            }
            return out;
        }
        match (cur.parent(), cur.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_os_string());
                cur = parent;
            }
            _ => return lexical,
        }
    }
}

// ---- git ------------------------------------------------------------------

struct Git<'r> {
    exe: &'r Path,
    bounds: Bounds,
}

/// Why a git call gave no answer, in a sentence.
fn why(e: &HelperError, what: &str) -> String {
    match e {
        HelperError::Unresolved(_) => "git was not found on PATH".into(),
        HelperError::Spawn { tool, error } => format!("git could not be run at {}: {error}", tool.display()),
        HelperError::Failed { stderr, .. } => {
            let first: Vec<&str> = stderr.lines().map(str::trim).filter(|l| !l.is_empty()).take(2).collect();
            let text: String = first.join(" ").chars().take(300).collect();
            if stderr.contains("dubious ownership") {
                format!("git refused the repository for dubious ownership: it belongs to another user and is not listed in safe.directory ({text})")
            } else {
                format!("git {what} failed: {text}")
            }
        }
        other => format!("git {what}: {other}"),
    }
}

impl Git<'_> {
    /// `git --no-replace-objects --no-optional-locks -c core.fsmonitor=false -C <dir> <args>`,
    /// through the bounded helper policy (#246), whose cleared environment
    /// already removes `GIT_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE` and
    /// `GIT_CONFIG_*`. Every exit status and both streams come back.
    fn call(&self, dir: &Path, args: &[&str]) -> Result<(std::process::ExitStatus, Vec<u8>, Vec<u8>), HelperError> {
        // A replacement can change the tree behind the recorded commit ID.
        let mut argv: Vec<&OsStr> =
            vec!["--no-replace-objects".as_ref(), "--no-optional-locks".as_ref(), "-c".as_ref(), "core.fsmonitor=false".as_ref(), "-C".as_ref(), dir.as_os_str()];
        argv.extend(args.iter().map(OsStr::new));
        helper::run_any(self.exe, &argv, None, self.bounds)
    }

    /// Only a zero exit is an answer.
    fn ok(&self, dir: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
        let what = args.first().copied().unwrap_or("");
        match self.call(dir, args) {
            // Git can report success even when it skipped an unreadable
            // directory. Never interpret a partial inventory as complete.
            Ok((st, out, err)) if st.success() && matches!(what, "ls-files" | "ls-tree") => {
                if !err.iter().all(u8::is_ascii_whitespace) {
                    return Err(format!("git {what} could not establish a complete inventory: {}", String::from_utf8_lossy(&err).trim()));
                }
                if !out.is_empty() && (out.last() != Some(&0) || out[0] == 0 || out.windows(2).any(|w| w == [0, 0])) {
                    return Err(format!("git {what} returned an incomplete or malformed inventory"));
                }
                if what == "ls-files" && !args.contains(&"--stage") {
                    for path in out.split(|&b| b == 0).filter(|p| !p.is_empty()) {
                        let path = if args.contains(&"--others") { path.strip_suffix(b"/").unwrap_or(path) } else { path };
                        if !valid_repo_path(path) {
                            return Err("git ls-files returned a malformed path".into());
                        }
                    }
                }
                Ok(out)
            }
            Ok((st, out, _)) if st.success() => Ok(out),
            Ok((status, _, stderr)) => Err(why(&HelperError::Failed { tool: self.exe.to_path_buf(), status, stderr: String::from_utf8_lossy(&stderr).into_owned() }, what)),
            Err(e) => Err(why(&e, what)),
        }
    }
}

fn valid_repo_path(path: &[u8]) -> bool {
    path.split(|&b| b == b'/').all(|part| !matches!(part, b"" | b"." | b".."))
}

/// One line of output, without its line ending.
fn line(out: &[u8]) -> Vec<u8> {
    let mut v = out.to_vec();
    if v.last() == Some(&b'\n') {
        v.pop();
    }
    v
}

fn git_inspect(req: &Request, prepared: &Prepared, links: &mut Vec<PathBuf>) -> SourceRevision {
    let files = &prepared.files;
    let Some(exe) = req.git.as_deref() else {
        return SourceRevision::unknown(Vcs::Git, "git was not found on PATH");
    };
    let git = Git { exe, bounds: req.bounds };
    let start = req.start.canonicalize().unwrap_or_else(|_| req.start.clone());

    // The first call says whether git runs at all; the version is recorded
    // whenever it did.
    let first = git.call(&start, &["rev-parse", "--show-toplevel"]);
    let tool = match &first {
        Err(HelperError::Unresolved(_) | HelperError::Spawn { .. }) => None,
        _ => Some(crate::provenance::identify("git", exe).0),
    };
    let mut rev = SourceRevision { tool: tool.clone(), ..SourceRevision::unknown(Vcs::Git, "") };
    let top = match first {
        Ok((st, out, _)) if st.success() => PathBuf::from(OsString::from_vec(line(&out))),
        Ok((status, _, stderr)) => {
            rev.state = SourceState::Unknown(why(&HelperError::Failed { tool: exe.to_path_buf(), status, stderr: String::from_utf8_lossy(&stderr).into_owned() }, "rev-parse"));
            return rev;
        }
        Err(e) => {
            rev.state = SourceState::Unknown(why(&e, "rev-parse"));
            return rev;
        }
    };
    let top = top.canonicalize().unwrap_or(top);
    rev.root = Some(top.display().to_string());
    rev.repository = remote(&git, &top);

    let repo = match open_repo(&git, &top) {
        Ok(r) => r,
        Err((reason, head)) => {
            rev.id = head.map(|revision| RevisionId { revision, ..Default::default() });
            rev.state = SourceState::Unknown(reason);
            return rev;
        }
    };
    rev.id = Some(RevisionId { revision: repo.head.clone(), ..Default::default() });
    rev.notes.extend(repo.notes.iter().cloned());

    // a name an MD5 placed where another file could have its MD5 is not
    // judged there
    let ambiguity = git_ambiguous(&git, &top, &repo, prepared, req);
    let withdrawn = prepared.withdrawn(&ambiguity);
    let also = prepared.also(&ambiguity);
    // outside the working copy: not under version control, not judged
    let (inside, outside): (Vec<&Placed>, Vec<&Placed>) = files.iter().chain(&also).filter(|f| !withdrawn.contains(&f.path)).partition(|f| f.path.starts_with(&top));
    let (mut unversioned, elsewhere) = outside_judged(&outside, &prepared.owned, req);
    unversioned.sort();
    rev.unversioned_count = unversioned.len() as u64;
    unversioned.truncate(LIST_CAP);
    rev.unversioned = unversioned;

    // the names on the paths the build named its files by, inside the
    // working copy, that say whether it went through the revision's tree:
    // judged with them (reviews of 5b3d964 and 96981a4)
    let named = files.iter().chain(&also).filter(|f| !withdrawn.contains(&f.path)).map(|f| &f.through).chain(prepared.placed_through(&ambiguity));
    let through: Vec<&Path> = through_in(named.chain(prepared.unresolved.iter().map(|u| &u.through)), &top).into_iter().collect();
    let mut judged = Judged::default();
    judge(&git, &top, &repo, &inside, &through, "", req, 0, &mut judged, links);
    // a name with a `..` after a name no directory is at now: a doubt
    // wherever its text leads, since that cannot say where the `..` led --
    // a link outside the working copy could have led into it (reviews of
    // 96981a4 and 3e06950)
    judged.not_read.extend(prepared.unresolved.iter().map(|u| u.as_unplaced()));
    judged.not_read.extend(elsewhere);

    let mut modified = judged.modified;
    modified.sort_by(|a, b| a.path.cmp(&b.path));
    modified.dedup_by(|a, b| a.path == b.path);
    rev.modified_count = modified.len() as u64;
    modified.truncate(LIST_CAP);
    rev.modified = modified;
    rev.verified_count = judged.verified;
    rev.outside_build = judged.outside;
    rev.submodules = judged.submodules;
    prepared.record(&ambiguity, &judged.not_read, Vcs::Git, &mut judged.doubts, &mut judged.notes);
    judged.doubts.extend(unreadable_doubt(&judged.unreadable));
    judged.doubts.extend(unread_doubt(&req.unread_lines));
    if judged.doubts.is_empty() {
        judged.doubts.extend(judged.origin);
    }
    rev.notes.extend(judged.notes);
    for d in &judged.doubts {
        if !rev.notes.contains(d) {
            rev.notes.push(d.clone());
        }
    }
    rev.state = if rev.modified_count > 0 {
        SourceState::Modified
    } else if !judged.doubts.is_empty() {
        SourceState::Unknown(judged.doubts.join("; "))
    } else if rev.verified_count == 0 {
        SourceState::Unknown(if files.is_empty() {
            "the evidence names no source file to verify".into()
        } else {
            "none of the files the build used is inside the working copy".into()
        })
    } else {
        SourceState::Clean
    };
    rev
}

/// `remote.origin.url`, with any credentials in it removed.
fn remote(git: &Git, top: &Path) -> Option<String> {
    let out = git.ok(top, &["config", "--get", "remote.origin.url"]).ok()?;
    let url = String::from_utf8_lossy(&line(&out)).trim().to_string();
    (!url.is_empty()).then(|| strip_credentials(&url))
}

/// A URL without its user information, query or fragment -- where tokens
/// and passwords are put. An scp-style `user@host:path` keeps its user,
/// which is a login name, unless it carries a password too.
pub fn strip_credentials(url: &str) -> String {
    let url = url.split(['?', '#']).next().unwrap_or(url);
    if let Some(i) = url.find("://") {
        let (scheme, rest) = url.split_at(i + 3);
        let end = rest.find('/').unwrap_or(rest.len());
        let (authority, path) = rest.split_at(end);
        let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
        return format!("{scheme}{host}{path}");
    }
    match url.split_once('@') {
        Some((user, host)) if user.contains(':') => host.to_string(),
        _ => url.to_string(),
    }
}

/// A repository whose HEAD and tree have been read.
struct Repo {
    head: String,
    tree: BTreeMap<Vec<u8>, Entry>,
    /// Remarks that do not stop the comparison (a shallow clone, an
    /// `index.lock`).
    notes: Vec<String>,
}

struct Entry {
    mode: Vec<u8>,
    oid: String,
}

const GITLINK: &[u8] = b"160000";

/// HEAD's commit and tree. `Err` carries the reason and, when HEAD could be
/// read, its commit.
fn open_repo(git: &Git, top: &Path) -> Result<Repo, (String, Option<String>)> {
    // HEAD itself, not peeled: peeling reads the object, and a missing
    // commit object is a corrupt repository, not an empty one -- the tree
    // read below reports that
    let head = match git.call(top, &["rev-parse", "--verify", "--quiet", "HEAD"]) {
        Ok((st, out, _)) if st.success() => String::from_utf8_lossy(&line(&out)).trim().to_string(),
        // --quiet: a HEAD that names no commit yet exits 1 and says nothing
        Ok((st, _, err)) if st.code() == Some(1) && err.iter().all(u8::is_ascii_whitespace) => {
            return Err(("the repository has no commits yet, so there is no revision to compare with".into(), None))
        }
        Ok((status, _, stderr)) => {
            return Err((why(&HelperError::Failed { tool: git.exe.to_path_buf(), status, stderr: String::from_utf8_lossy(&stderr).into_owned() }, "rev-parse HEAD"), None))
        }
        Err(e) => return Err((why(&e, "rev-parse HEAD"), None)),
    };
    if !is_object_id(&head) {
        return Err((format!("git named HEAD as {head:?}, which is not a commit id"), None));
    }
    // The tree of the commit just recorded, by its id -- not `HEAD` again:
    // a commit landing in between would otherwise have the record name one
    // commit while the files are judged against another's tree (#306 review).
    let listing = git.ok(top, &["ls-tree", "-r", "-z", "--full-tree", &head]).map_err(|e| (format!("reading the tree of {head}: {e}"), Some(head.clone())))?;
    let mut tree = BTreeMap::new();
    for rec in listing.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        // <mode> SP <type> SP <oid> TAB <path>
        let invalid = || ("git ls-tree returned an invalid or duplicate record".to_owned(), Some(head.clone()));
        let tab = rec.iter().position(|b| *b == b'\t').ok_or_else(invalid)?;
        let meta: Vec<&[u8]> = rec[..tab].split(|b| *b == b' ').collect();
        let path = &rec[tab + 1..];
        let [mode, kind, id] = meta.as_slice() else { return Err(invalid()) };
        let oid = String::from_utf8_lossy(id).to_ascii_lowercase();
        if !matches!((*mode, *kind), (b"100644" | b"100755" | b"120000", b"blob") | (b"160000", b"commit"))
            || !valid_repo_path(path)
            || oid.len() != head.len()
            || !is_object_id(&oid)
            || tree.insert(path.to_vec(), Entry { mode: mode.to_vec(), oid }).is_some()
        {
            return Err(invalid());
        }
    }
    let mut notes = Vec::new();
    if git.ok(top, &["rev-parse", "--is-shallow-repository"]).map(|o| line(&o) == b"true").unwrap_or(false) {
        notes.push("the repository is a shallow clone: its history is truncated, but the commit id and the file comparison are exact".into());
    }
    if let Ok(p) = git.ok(top, &["rev-parse", "--git-path", "index.lock"]) {
        let p = PathBuf::from(OsString::from_vec(line(&p)));
        let p = if p.is_absolute() { p } else { top.join(p) };
        if p.exists() {
            // A note, not a doubt: the files are compared with the tree of
            // the commit recorded, by its id, which no index or lock can
            // change, and a checkout caught mid-way shows as files that do
            // not match it.
            notes.push(format!(
                "{} exists: a git operation is under way in this working copy, or one was interrupted; the files were still compared with the recorded commit's own tree",
                p.display()
            ));
        }
    }
    Ok(Repo { head, tree, notes })
}

#[derive(Default)]
struct Judged {
    modified: Vec<ChangedSource>,
    verified: u64,
    /// `None` once any repository's outside count could not be made.
    outside: Option<u64>,
    submodules: Vec<SubmoduleRevision>,
    notes: Vec<String>,
    doubts: Vec<String>,
    origin: Option<String>,
    /// The files absolute names give that are not what the build read, and
    /// why: doubts, made one per reason by [`Prepared::record`].
    not_read: Vec<(String, Unplaced)>,
    /// The files that could not be read to judge, and why: one doubt.
    unreadable: Vec<(String, String)>,
}

/// Nested submodules deeper than this are not followed.
const MAX_DEPTH: usize = 8;

/// Judge `files` (all inside `top`) against `repo`, and the names `through`
/// on the paths the build named them by ([`Walked::through`]), recursing
/// into the submodules that hold any of them. `prefix` places this
/// repository's paths under the top-level working copy.
#[allow(clippy::too_many_arguments)]
fn judge(git: &Git, top: &Path, repo: &Repo, files: &[&Placed], through: &[&Path], prefix: &str, req: &Request, depth: usize, out: &mut Judged, links: &mut Vec<PathBuf>) {
    links.extend(repo.tree.iter().filter(|(_, entry)| entry.mode == b"120000").map(|(p, _)| top.join(OsStr::from_bytes(p))));
    let gitlinks: BTreeSet<&[u8]> = repo.tree.iter().filter(|(_, e)| e.mode == GITLINK).map(|(p, _)| p.as_slice()).collect();
    let show = |rel: &[u8]| format!("{prefix}{}", String::from_utf8_lossy(rel));
    let mut here: BTreeSet<Vec<u8>> = BTreeSet::new();
    let mut in_sub: BTreeMap<&[u8], Vec<&Placed>> = BTreeMap::new();
    for f in files {
        let rel = f.path.strip_prefix(top).unwrap_or(&f.path).as_os_str().as_bytes().to_vec();
        // the longest submodule path this file is inside
        let sub = gitlinks.iter().filter(|g| rel.len() > g.len() && rel.starts_with(g) && rel[g.len()] == b'/').max_by_key(|g| g.len());
        if let Some(g) = sub {
            in_sub.entry(g).or_default().push(f);
            continue;
        }
        here.insert(rel.clone());
        out.verified += 1;
        let Some(entry) = repo.tree.get(&rel) else {
            out.modified.push(ChangedSource { path: show(&rel), change: Change::NotInRevision });
            continue;
        };
        if entry.mode != b"100644" && entry.mode != b"100755" {
            // A symlink, or a submodule, in the revision where the build read
            // a regular file (every path here is canonical): not this file,
            // even when the link's text is its bytes and the blob ids agree
            // (#314).
            out.modified.push(ChangedSource { path: show(&rel), change: Change::Content });
            continue;
        }
        let read;
        let bytes = match f.bytes.as_deref() {
            Some(b) => b,
            None => match read_file(&f.path, req.max_file_bytes) {
                Ok(Some(b)) => {
                    read = b;
                    read.as_slice()
                }
                Ok(None) => {
                    out.modified.push(ChangedSource { path: show(&rel), change: Change::Missing });
                    continue;
                }
                Err(e) => {
                    out.verified -= 1;
                    out.unreadable.push((show(&rel), e));
                    continue;
                }
            },
        };
        // not the file the build read, by what the line tables record of it
        if let Some(why) = f.not_read(bytes) {
            out.verified -= 1;
            out.not_read.push((show(&rel), why));
            continue;
        }
        match compare(bytes, &entry.oid) {
            Verdict::Same => {}
            Verdict::Collision => {
                out.verified -= 1;
                out.doubts.push(format!("{}: its SHA-1 shows the signature of a collision attack, so a matching blob id proves nothing", show(&rel)));
            }
            Verdict::LineEndings => out.modified.push(ChangedSource { path: show(&rel), change: Change::LineEndings }),
            Verdict::Differs => out.modified.push(ChangedSource { path: show(&rel), change: Change::Content }),
        }
    }

    // The names on the paths the build named its files by that say whether
    // it went through the revision's tree (reviews of 5b3d964 and 96981a4),
    // each judged by what is there now against what the revision holds
    // there:
    // - a symlink the revision holds, by its text: retargeted since the
    //   commit, it led the build to another file than the revision's build
    //   reads, even where that file is unchanged;
    // - a symlink where the revision holds a file, a submodule or a
    //   directory, a directory a `..` left where it holds a symlink or a
    //   file, or a file where it holds a symlink or a directory: not the
    //   revision's, and a `..` after it leaves another directory than the
    //   revision's would, or none;
    // - nothing, with a `..` after it, where the revision holds a symlink or
    //   a file: missing. A `..` cannot follow a file, so the build went
    //   through a directory or a symlink there, and the revision's is gone.
    // A symlink the revision does not hold is followed: the files read
    // through it are judged where it leads. A directory the revision holds,
    // or one it does not hold, says nothing, nor does nothing where the
    // revision holds nothing or a directory: the name with a `..` after it
    // is a doubt ([`Unresolved`]).
    let mut in_sub_through: BTreeMap<&[u8], Vec<&Path>> = BTreeMap::new();
    let mut dirs: Option<HashSet<&[u8]>> = None;
    for l in through {
        let rel = l.strip_prefix(top).unwrap_or(l).as_os_str().as_bytes().to_vec();
        let sub = gitlinks.iter().filter(|g| rel.len() > g.len() && rel.starts_with(g) && rel[g.len()] == b'/').max_by_key(|g| g.len());
        if let Some(g) = sub {
            in_sub_through.entry(g).or_default().push(l);
            continue;
        }
        here.insert(rel.clone());
        let held = repo.tree.get(&rel);
        // a symlink or a file, which a `..` cannot follow as it can a
        // directory or a submodule
        let leaf = held.is_some_and(|e| e.mode != GITLINK);
        let change = match l.symlink_metadata() {
            Ok(m) if m.file_type().is_symlink() => match held {
                Some(e) if e.mode == b"120000" => match std::fs::read_link(l) {
                    Ok(text) => match blob_id(text.as_os_str().as_bytes(), e.oid.len() == 64) {
                        (_, true) => {
                            out.doubts.push(format!("{}: its SHA-1 shows the signature of a collision attack, so a matching blob id proves nothing", show(&rel)));
                            continue;
                        }
                        (id, false) => (id != e.oid).then_some(Change::Content),
                    },
                    Err(e) => {
                        out.unreadable.push((show(&rel), e.to_string()));
                        continue;
                    }
                },
                // a file or a submodule, where the build went through a link
                Some(_) => Some(Change::Content),
                None if dirs.get_or_insert_with(|| tree_dirs(&repo.tree)).contains(rel.as_slice()) => Some(Change::Content),
                None => {
                    if req.unproved_link(l) {
                        out.doubts.push(format!("{}: an unversioned link selected a source without a verified build-time destination", show(&rel)));
                    }
                    continue;
                }
            },
            Ok(m) if m.is_dir() && leaf => Some(Change::Content),
            Ok(m) if m.is_file() => match held {
                Some(e) if e.mode == b"120000" => Some(Change::Content),
                None if dirs.get_or_insert_with(|| tree_dirs(&repo.tree)).contains(rel.as_slice()) => Some(Change::Content),
                _ => continue,
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && leaf => Some(Change::Missing),
            _ => continue,
        };
        out.verified += 1;
        if let Some(change) = change {
            out.modified.push(ChangedSource { path: show(&rel), change });
        }
    }

    // changes the build does not use
    // A later read failure can invalidate the count without changing
    // which verified blocker was encountered first.
    let mut first = None;
    let outside = if depth == 0 || out.outside.is_some() { count_outside(git, top, repo, &here, &gitlinks, req, &mut first) } else { Err(String::new()) };
    if let Some((file, kind)) = first {
        origin_doubt(req, &mut out.origin, &file, kind);
    }
    match outside {
        Ok(n) => out.outside = Some(out.outside.unwrap_or(0) + n),
        Err(e) if !e.is_empty() => {
            out.outside = None;
            origin_doubt(req, &mut out.origin, &format!("unreadable working copy ({e})"), Stray::Unread);
            out.notes.push(format!(
                "changes outside the build were not counted{}: {e}",
                if prefix.is_empty() { String::new() } else { format!(" in {}", prefix.trim_end_matches('/')) }
            ));
        }
        Err(_) => {}
    }

    let mut subs: BTreeSet<&[u8]> = in_sub.keys().chain(in_sub_through.keys()).copied().collect();
    // A remap can erase the only path into a submodule. Check all
    // recorded gitlinks as well, under the same depth limit.
    if req.audit_origins() {
        subs.extend(gitlinks.iter().copied());
    }
    for g in subs {
        let sub_files = in_sub.remove(g).unwrap_or_default();
        let sub_through = in_sub_through.remove(g).unwrap_or_default();
        let path = show(g);
        let recorded = repo.tree.get(g).map(|e| e.oid.clone()).unwrap_or_default();
        let sub_top = top.join(OsStr::from_bytes(g));
        let mut record = SubmoduleRevision { path: path.clone(), commit: None, recorded: recorded.clone() };
        if depth >= MAX_DEPTH {
            out.doubts.push(format!("{path}: submodules nested more than {MAX_DEPTH} deep are not followed"));
            out.submodules.push(record);
            continue;
        }
        if sub_top.join(".git").symlink_metadata().is_err() {
            out.doubts.push(format!("{path}: the submodule is not checked out, so its files cannot be compared"));
            out.submodules.push(record);
            continue;
        }
        if !sub_top.canonicalize().is_ok_and(|p| p == sub_top)
            || !git.ok(&sub_top, &["rev-parse", "--show-toplevel"]).is_ok_and(|b| Path::new(OsStr::from_bytes(&line(&b))) == sub_top)
        {
            out.doubts.push(format!("{path}: cannot establish the submodule working copy at this path"));
            out.submodules.push(record);
            continue;
        }
        match open_repo(git, &sub_top) {
            Ok(sub) => {
                record.commit = Some(sub.head.clone());
                if sub.head != recorded {
                    if sub_files.is_empty() && sub_through.is_empty() {
                        origin_doubt(req, &mut out.origin, &path, Stray::Tracked);
                    } else {
                        out.modified.push(ChangedSource { path: path.clone(), change: Change::SubmoduleCommit });
                    }
                }
                out.notes.extend(sub.notes.iter().map(|n| format!("{path}: {n}")));
                out.submodules.push(record);
                judge(git, &sub_top, &sub, &sub_files, &sub_through, &format!("{path}/"), req, depth + 1, out, links);
            }
            Err((reason, head)) => {
                record.commit = head;
                out.doubts.push(format!("{path}: {reason}"));
                out.submodules.push(record);
            }
        }
    }
}

/// Every directory the tree holds a file under, by its path from the top.
fn tree_dirs(tree: &BTreeMap<Vec<u8>, Entry>) -> HashSet<&[u8]> {
    let mut dirs = HashSet::new();
    for p in tree.keys() {
        let mut end = p.len();
        // a directory already met had its own parents added then
        while let Some(i) = p[..end].iter().rposition(|b| *b == b'/') {
            if !dirs.insert(&p[..i]) {
                break;
            }
            end = i;
        }
    }
    dirs
}

enum Verdict {
    Same,
    LineEndings,
    Differs,
    Collision,
}

/// Compare `bytes` with the blob `oid` names, in the repository's object
/// format -- which the id's length says: 40 hex digits for SHA-1, 64 for
/// SHA-256.
fn compare(bytes: &[u8], oid: &str) -> Verdict {
    let (id, collided) = blob_id(bytes, oid.len() == 64);
    if collided {
        return Verdict::Collision;
    }
    if id == oid {
        return Verdict::Same;
    }
    let lf = crlf_to_lf(bytes);
    let crlf = lf_to_crlf(&lf);
    for alt in [lf, crlf] {
        if alt != bytes {
            let (id, collided) = blob_id(&alt, oid.len() == 64);
            if !collided && id == oid {
                return Verdict::LineEndings;
            }
        }
    }
    Verdict::Differs
}

/// Git's blob id for `bytes`: the hash of `blob <len>\0` then the bytes.
/// The second value is true when SHA-1's collision detection fired.
pub fn blob_id(bytes: &[u8], sha256: bool) -> (String, bool) {
    let header = format!("blob {}\0", bytes.len());
    let hex = |d: &[u8]| d.iter().map(|b| format!("{b:02x}")).collect::<String>();
    if sha256 {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(header.as_bytes());
        h.update(bytes);
        (hex(&h.finalize()), false)
    } else {
        use sha1_checked::Digest;
        let mut h = sha1_checked::Sha1::new();
        h.update(header.as_bytes());
        h.update(bytes);
        let r = h.try_finalize();
        (hex(r.hash()), r.has_collision())
    }
}

fn crlf_to_lf(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\r' && b.get(i + 1) == Some(&b'\n') {
            i += 1;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    out
}

fn lf_to_crlf(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(b.len() + b.len() / 16);
    for &c in b {
        if c == b'\n' {
            out.push(b'\r');
        }
        out.push(c);
    }
    out
}

/// The provenance caveat for a revision that is not clean: modified and
/// unknown are always visible, and never a failure by themselves. An SVN
/// working copy's shape -- mixed revisions, switched paths, a sparse
/// checkout -- is part of the caveat, clean or not.
pub fn caveat(rev: &SourceRevision) -> Option<String> {
    let at = match (&rev.id, rev.vcs) {
        (Some(id), Vcs::Svn) => format!("SVN r{}{}", id.revision, id.path.as_deref().map(|p| format!(" of {p}")).unwrap_or_default()),
        (Some(id), _) => format!("{} {}", vcs_name(rev.vcs), id.revision),
        (None, _) => format!("the {} working copy", vcs_name(rev.vcs)),
    };
    let state = match &rev.state {
        // Clean covers the files the evidence names. A header included only
        // for its types or macros is named by neither the coverage export nor
        // the line tables, so any other difference is said, not kept in a
        // count nobody reads (#314).
        SourceState::Clean => match rev.outside_build {
            Some(0) => None,
            Some(n) => Some(format!(
                "The source revision is clean for the {} file(s) the evidence names, but {n} other file(s) in the working copy differ from {at} or are not in it. The evidence cannot show the build did not use them: a header included only for its types or macros is named by neither the coverage export nor the line tables.",
                rev.verified_count
            )),
            None => Some(format!(
                "The source revision is clean for the {} file(s) the evidence names, but whether other files in the working copy differ from {at} was not established. The evidence cannot show the build did not use them: a header included only for its types or macros is named by neither the coverage export nor the line tables.",
                rev.verified_count
            )),
        },
        SourceState::Modified => {
            let shown: Vec<&str> = rev.modified.iter().take(5).map(|c| c.path.as_str()).collect();
            let more = rev.modified_count.saturating_sub(shown.len() as u64);
            Some(format!(
                "The source revision is modified: {} file(s) the build used are not as {at} holds them ({}{}). The evidence describes the files as they were read, which no commit records.",
                rev.modified_count,
                shown.join(", "),
                if more > 0 { format!(", and {more} more") } else { String::new() }
            ))
        }
        SourceState::Unknown(why) => Some(format!("The source revision is unknown: {why}. Whether the files the build used are those of a recorded revision was not established.")),
    };
    let parts: Vec<String> = state.into_iter().chain(svn::shape(rev)).collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

fn vcs_name(v: Vcs) -> &'static str {
    match v {
        Vcs::Git => "git",
        Vcs::Svn => "SVN",
        Vcs::None => "no",
    }
}

/// A file's bytes, bounded; `Ok(None)` when it does not exist. Opened
/// non-blocking and checked to be a regular file on the descriptor, so a
/// FIFO named by the DWARF cannot stall the read.
fn read_file(path: &Path, max: u64) -> Result<Option<Vec<u8>>, String> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    match path.metadata() {
        Ok(m) if !m.is_file() => return Err("not a regular file".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
        _ => {}
    }
    let f = match std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let md = f.metadata().map_err(|e| e.to_string())?;
    if !md.is_file() {
        return Err("not a regular file".into());
    }
    if md.len() > max {
        return Err(format!("larger than the {} this reads", butterfly_model::limits::human(max)));
    }
    let mut buf = Vec::with_capacity(md.len() as usize);
    f.take(max.saturating_add(1)).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    if buf.len() as u64 > max {
        return Err(format!("grew past the {} this reads", butterfly_model::limits::human(max)));
    }
    Ok(Some(buf))
}

/// What a change outside the build's recorded files is, for the advice
/// the doubt gives: what to do differs, the reason it is a doubt does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stray {
    /// A versioned file that differs from the revision, is gone, is added
    /// but not committed, or is in conflict.
    Tracked,
    /// Staged content, type, membership or conflict, including measured paths.
    Index,
    /// A file the VCS neither holds nor ignores.
    Untracked,
    /// A directory the VCS neither holds nor ignores, or a nested
    /// repository or external whose contents are not looked through.
    Directory,
    /// The working copy, or a submodule in it, that could not be read.
    Unread,
}

fn origin_doubt(req: &Request, doubt: &mut Option<String>, file: &str, kind: Stray) {
    if req.audit_origins() && doubt.is_none() {
        *doubt = Some(stray_doubt(file, kind));
    }
}

/// The doubt for a change outside the build's recorded files: never
/// excused, since a remapped source or a unit built without debug
/// information could have read it, and no map rules that out. What to do
/// about it is said; nothing is changed for the user (review of v6).
pub(crate) fn stray_doubt(file: &str, kind: Stray) -> String {
    let (what, advice) = match kind {
        Stray::Index => {
            return format!("{file}: Git index differs from HEAD. Commit or restore the staged change and repeat the build check. Until then test-result credit is withheld")
        }
        Stray::Tracked => ("a versioned file the build's recorded files do not include differs from the revision", "Commit or restore it."),
        Stray::Untracked => {
            ("untracked and not ignored", "If its directory holds only generated files, add that directory to .gitignore (svn:ignore in SVN) or build outside the working copy.")
        }
        Stray::Directory => (
            "a directory whose contents are not verified (untracked, a nested repository or an external)",
            "If it holds only generated files, add it to .gitignore (svn:ignore in SVN) or build outside the working copy; otherwise commit or remove it.",
        ),
        Stray::Unread => ("the working copy could not be read or verified in full", "Check read permissions and verification limits, then retry."),
    };
    format!(
        "{file}: {what}. {advice} Until then the source revision cannot be established: a change outside the build's recorded files could be a remapped source or a unit built without debug information, which a --source-origins map cannot rule out, so test-result credit is withheld"
    )
}

/// Compare the index itself. A status or diff query can omit assume-unchanged
/// entries, and identical working bytes say nothing about a staged replacement.
/// Use the raw paths and blob IDs of the same HEAD tree used by the disk audit.
fn staged_paths<'a>(index: &'a [u8], repo: &'a Repo) -> Result<BTreeSet<&'a [u8]>, String> {
    let mut seen = BTreeMap::<&[u8], u8>::new();
    let mut changed = BTreeSet::new();
    let invalid = || "git ls-files --stage returned an invalid or duplicate index record".to_string();
    for entry in index.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let tab = entry.iter().position(|b| *b == b'\t').ok_or_else(invalid)?;
        let mut fields = entry[..tab].split(|b| *b == b' ');
        let mode = fields.next().ok_or_else(invalid)?;
        let oid = std::str::from_utf8(fields.next().ok_or_else(invalid)?).map_err(|_| invalid())?;
        let stage_bit = match fields.next() {
            Some([v @ b'0'..=b'3']) => 1u8 << (v - b'0'),
            _ => return Err(invalid()),
        };
        let path = &entry[tab + 1..];
        if fields.next().is_some() || !valid_repo_path(path) || !matches!(mode, b"100644" | b"100755" | b"120000" | b"160000") || !is_object_id(oid) || oid.len() != repo.head.len()
        {
            return Err(invalid());
        }
        let stages = seen.entry(path).or_default();
        // Bit zero is the ordinary entry. Only conflict stages 1 to 3
        // may coexist for a path, and each is unique.
        if *stages & stage_bit != 0 || (*stages != 0 && (*stages | stage_bit) & 1 != 0) {
            return Err(invalid());
        }
        *stages |= stage_bit;
        let same = repo.tree.get(path).is_some_and(|e| {
            let regular = |m: &[u8]| matches!(m, b"100644" | b"100755");
            e.oid == oid && (mode == e.mode || (regular(mode) && regular(&e.mode)))
        });
        if stage_bit != 1 || !same {
            changed.insert(path);
        }
    }
    changed.extend(repo.tree.keys().map(Vec::as_slice).filter(|p| !seen.contains_key(p)));
    Ok(changed)
}

/// How many paths outside the build differ from HEAD: tracked files whose
/// content differs or that are gone, and untracked files git does not
/// ignore. Compare the index to HEAD, and the actual disk bytes independently.
/// Never rely on Git's stat shortcuts or invoke repository content filters.
/// A read or budget error invalidates the count but preserves the first blocker.
fn count_outside(
    git: &Git,
    top: &Path,
    repo: &Repo,
    build: &BTreeSet<Vec<u8>>,
    gitlinks: &BTreeSet<&[u8]>,
    req: &Request,
    changed: &mut Option<(String, Stray)>,
) -> Result<u64, String> {
    let mut spent = 0u64;
    let index = git.ok(top, &["ls-files", "-z", "--stage"])?;
    let staged = staged_paths(&index, repo)?;
    if let Some(rel) = staged.first() {
        let path = top.join(OsStr::from_bytes(rel));
        *changed = Some((path.display().to_string(), Stray::Index));
    }
    // A direct source still needs a separate byte comparison in judge.
    // Keep index and disk differences on the same path as one observation.
    let mut n = staged.iter().filter(|p| !build.contains(**p)).count() as u64;
    for (rel, e) in &repo.tree {
        if build.contains(rel) || e.mode == GITLINK {
            continue;
        }
        let p = top.join(OsStr::from_bytes(rel));
        // A failed read proves no difference. Preserve the path and the
        // diagnostic and leave the outside count unavailable.
        let unread = |why: String| format!("{}: {why}", p.display());
        let bytes = match p.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(unread(e.to_string())),
            Ok(md) if md.file_type().is_symlink() && e.mode == b"120000" => Some(std::fs::read_link(&p).map_err(|e| unread(e.to_string()))?.into_os_string().into_vec()),
            Ok(md) if md.is_file() && e.mode != b"120000" => {
                spent = spent.saturating_add(md.len());
                if spent > req.max_outside_bytes {
                    return Err(unread(format!("the tracked files outside the build hold more than {}", butterfly_model::limits::human(req.max_outside_bytes))));
                }
                read_file(&p, req.max_outside_bytes).map_err(unread)?
            }
            Ok(_) => None, // different node type
        };
        match bytes.as_deref().map(|b| compare(b, &e.oid)) {
            Some(Verdict::Same) => {}
            Some(Verdict::Collision) => return Err(unread("ambiguous blob checksum".into())),
            _ => {
                changed.get_or_insert_with(|| (p.display().to_string(), Stray::Tracked));
                if !staged.contains(rel.as_slice()) {
                    n += 1;
                }
            }
        }
    }
    // untracked files git does not ignore, and files added to the index
    // that HEAD does not hold (review of 4d39dca)
    // Never classify an added index entry as a temporary build product.
    let extra = |rel: &[u8]| !rel.is_empty() && !build.contains(rel) && !gitlinks.contains(rel) && !repo.tree.contains_key(rel);
    // Generated-looking data can itself be a build input (for example,
    // #embed or include_bytes!). Neither magic bytes nor a suffix prove ownership.
    let raw = git.ok(top, &["ls-files", "-z", "--others", "--exclude-standard"])?;
    // Git reports an untracked nested repository as a single "dir/".
    // Walking dir/.. proves nothing about that inventory. Keep the
    // directory marker distinct from a verified path in the build set.
    let others: BTreeSet<_> = raw.split(|b| *b == 0).filter(|p| p.ends_with(b"/") || (extra(p) && !staged.contains(*p))).collect();
    if others.len() > req.max_walk_entries {
        return Err(format!("the untracked files number more than {}", req.max_walk_entries));
    }
    let report_untracked_first = changed.is_none();
    if req.audit_origins() && report_untracked_first {
        if let Some(p) = others.first() {
            let path = top.join(OsStr::from_bytes(p));
            *changed = Some((path.display().to_string(), if p.ends_with(b"/") { Stray::Directory } else { Stray::Untracked }));
        }
    }
    if let Some((file, _)) = changed {
        // Include secondary blockers in the diagnostic without changing
        // which raw path is first or duplicating an entry observed twice.
        for path in staged.iter().skip(1).chain(others.iter().skip(usize::from(report_untracked_first))).take(7) {
            file.push_str(&format!(", {}", top.join(OsStr::from_bytes(path)).display()));
        }
    }
    Ok(n + others.len() as u64)
}

/// Which MD5 placements another file of the working copy could have made
/// (review of 23e46aa). An MD5 says which content the build read, not which
/// file: another file that ends with the name and has that content could be
/// the one the build read, and where one of the two is as HEAD holds it and
/// the other is not -- changed, or untracked and not ignored -- the record
/// would rest on a guess ([`Standing`]). A file that could not be read is
/// taken to be such a file. Where both differ from HEAD, the record is
/// modified whichever it was, and both are judged ([`Found::also`]). Ignored
/// files, and files inside a submodule, are not looked at; nor are more
/// untracked files than [`Request::max_walk_entries`], past which none of
/// the placements is judged.
fn git_ambiguous(git: &Git, top: &Path, repo: &Repo, prepared: &Prepared, req: &Request) -> Ambiguity {
    let mut found = Found::default();
    let names = prepared.by_file_name();
    if names.is_empty() {
        return Ok(found);
    }
    let regular = |e: &Entry| e.mode == b"100644" || e.mode == b"100755";
    let gitlinks: Vec<&[u8]> = repo.tree.iter().filter(|(_, e)| e.mode == GITLINK).map(|(p, _)| p.as_slice()).collect();
    let in_sub = |rel: &[u8]| gitlinks.iter().any(|g| rel.len() > g.len() && rel.starts_with(g) && rel[g.len()] == b'/');
    let show = |rel: &[u8]| String::from_utf8_lossy(rel).into_owned();
    // as HEAD holds it: a regular file of HEAD's tree, byte for byte
    let as_head = |rel: &[u8], bytes: &[u8]| repo.tree.get(rel).is_some_and(|e| regular(e) && matches!(compare(bytes, &e.oid), Verdict::Same));
    let dirs = tree_dirs(&repo.tree);
    // a name on the way to a file as `judge` finds it: as HEAD holds it or
    // one it says nothing of, changed, or a doubt or judged in a submodule,
    // which is not known here
    let name_standing = |l: &Path| -> Standing {
        let Ok(rel) = l.strip_prefix(top) else { return Standing::Same };
        let rel = rel.as_os_str().as_bytes();
        if rel.is_empty() {
            return Standing::Same;
        }
        if in_sub(rel) {
            return Standing::Elsewhere;
        }
        let held = repo.tree.get(rel);
        let leaf = held.is_some_and(|e| e.mode != GITLINK);
        let changed = |c: bool| if c { Standing::Changed } else { Standing::Same };
        match l.symlink_metadata() {
            Ok(m) if m.file_type().is_symlink() => match held {
                Some(e) if e.mode == b"120000" => match std::fs::read_link(l).map(|t| blob_id(t.as_os_str().as_bytes(), e.oid.len() == 64)) {
                    Ok((id, false)) => changed(id != e.oid),
                    _ => Standing::Elsewhere,
                },
                Some(_) => Standing::Changed,
                None => changed(dirs.contains(rel)),
            },
            Ok(m) if m.is_dir() => changed(leaf),
            Ok(m) if m.is_file() => match held {
                Some(e) => changed(e.mode == b"120000"),
                None => changed(dirs.contains(rel)),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => changed(leaf),
            _ => Standing::Same,
        }
    };
    let links = |through: &mut dyn Iterator<Item = &PathBuf>| through.fold(Standing::Same, |s, l| s.and(name_standing(l)));
    // the file the build reads by `p`, and every link on the way there:
    // what the record would say had the build read it by that name
    // (review of 4d39dca)
    let reads = |p: &Path, rel: &[u8], bytes: &[u8]| -> Standing {
        let real = real_path(p);
        if real == p {
            return if as_head(rel, bytes) { Standing::Same } else { Standing::Changed };
        }
        let file = match real.strip_prefix(top) {
            Ok(r) if !in_sub(r.as_os_str().as_bytes()) => {
                if as_head(r.as_os_str().as_bytes(), bytes) {
                    Standing::Same
                } else {
                    Standing::Changed
                }
            }
            _ => Standing::Elsewhere,
        };
        file.and(links(&mut resolve(p).through.iter()))
    };
    let named = |rel: &[u8]| Path::new(OsStr::from_bytes(rel)).file_name().is_some_and(|n| names.contains_key(&prepared.key(n)));
    // HEAD's files and links, the index's -- a file added and not committed
    // is one the build could have read -- and the untracked files git does
    // not ignore (review of 4d39dca)
    let mut candidates: Vec<Vec<u8>> = repo.tree.iter().filter(|(rel, e)| (regular(e) || e.mode == b"120000") && named(rel)).map(|(rel, _)| rel.clone()).collect();
    let cached = git.ok(top, &["ls-files", "-z", "--cached"])?;
    candidates.extend(cached.split(|b| *b == 0).filter(|r| !r.is_empty() && !repo.tree.contains_key(*r) && named(r)).map(<[u8]>::to_vec));
    let others = git.ok(top, &["ls-files", "-z", "--others", "--exclude-standard"])?;
    let others: Vec<&[u8]> = others.split(|b| *b == 0).filter(|r| !r.is_empty()).collect();
    if others.len() > req.max_walk_entries {
        return Err(format!("the untracked files number more than {}", req.max_walk_entries));
    }
    candidates.extend(others.into_iter().filter(|r| named(r)).map(<[u8]>::to_vec));
    // in one order, so the record is the same each time
    candidates.sort();
    candidates.dedup();
    // the standing of each placement, once, and how its file is shown
    let mut standing: HashMap<usize, (String, Standing)> = HashMap::new();
    let mut spent = 0u64;
    for rel in candidates {
        let rel_path = Path::new(OsStr::from_bytes(&rel));
        let p = top.join(rel_path);
        // a link to the placed file is another name the build could have
        // read it by: only the placed file's own name is not another
        let ids: Vec<usize> = prepared.could_name(&names, rel_path).into_iter().filter(|&i| !prepared.placed_by(i, &p)).collect();
        if ids.is_empty() || in_sub(&rel) {
            continue;
        }
        // a link to a directory, or to nothing, names no file; one that
        // cannot be followed may, and is judged unread
        if p.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink()) && names_no_file(&p) {
            continue;
        }
        let real = real_path(&p);
        let bytes = match read_file(&p, req.max_file_bytes) {
            Ok(Some(b)) => Some(b),
            Ok(None) => continue,
            Err(_) => None,
        };
        spent = spent.saturating_add(bytes.as_ref().map_or(0, |b| b.len() as u64));
        if spent > req.max_outside_bytes {
            return Err(format!("the files that end with their names hold more than {}", butterfly_model::limits::human(req.max_outside_bytes)));
        }
        let digest = bytes.as_deref().map(md5);
        let here = bytes.as_deref().map(|b| reads(&p, &rel, b));
        let through: BTreeSet<PathBuf> = resolve(&p).through.into_iter().collect();
        for i in ids {
            let m = &prepared.by_md5[i];
            if digest.is_some_and(|d| d != m.want) {
                continue;
            }
            let (at_shown, placed) = standing.entry(i).or_insert_with(|| {
                // the links on the way are judged wherever the file stands
                let Ok(rel) = m.at.strip_prefix(top) else {
                    return (format!("{} (outside the working copy)", m.at.display()), Standing::Elsewhere.and(links(&mut m.through.iter())));
                };
                let rel = rel.as_os_str().as_bytes();
                if in_sub(rel) {
                    return (format!("{} (in a submodule)", show(rel)), Standing::Elsewhere.and(links(&mut m.through.iter())));
                }
                // with every link the build went through to it
                let file = if read_file(&m.at, req.max_file_bytes).ok().flatten().is_some_and(|b| as_head(rel, &b)) { Standing::Same } else { Standing::Changed };
                (show(rel), file.and(links(&mut m.through.iter())))
            });
            let other = if digest.is_some() { show(&rel) } else { format!("{} (unread)", show(&rel)) };
            let shown = prepared.shown_as(i, top, at_shown);
            match placed.against(here) {
                Between::Alike => {}
                Between::Differs => found.ambiguous.entry(i).or_insert_with(|| vec![shown.clone()]).push(other),
                Between::BothChanged => {
                    let (shown_all, real_all) = found.also.entry(i).or_insert_with(|| (vec![shown.clone()], Vec::new()));
                    shown_all.push(other);
                    real_all.push((real.clone(), through.clone()));
                }
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_placed_only_by_one_md5_from_every_unit_that_gives_it() {
        use crate::objectcode::NameMd5;
        let n = |md5: &[[u8; 16]], without| NameMd5 { md5: md5.iter().copied().collect(), without, ..Default::default() };
        assert_eq!(Recorded::from(&n(&[], true)), Recorded::Nothing);
        assert_eq!(Recorded::from(&n(&[], false)), Recorded::Nothing);
        assert_eq!(Recorded::from(&n(&[[1; 16]], false)), Recorded::Md5([1; 16]));
        assert_eq!(Recorded::from(&n(&[[1; 16]], true)), Recorded::Partly([1; 16]), "one unit records it, another not");
        assert_eq!(Recorded::from(&n(&[[1; 16], [2; 16]], false)), Recorded::Conflicting);
    }

    #[test]
    fn blob_ids_match_git_in_both_object_formats() {
        // `printf 'hello\n' | git hash-object --stdin` and the same with
        // `--object-format=sha256`
        assert_eq!(blob_id(b"hello\n", false).0, "ce013625030ba8dba906f756967f9e9ca394464a");
        assert_eq!(blob_id(b"hello\n", true).0, "2cf8d83d9ee29543b34a87727421fdecb7e3f3a183d337639025de576db9ebb4");
        assert_eq!(blob_id(b"", false).0, "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391");
    }

    #[test]
    fn credentials_are_removed_from_urls() {
        assert_eq!(strip_credentials("https://user:pw@example.com/a.git"), "https://example.com/a.git");
        assert_eq!(strip_credentials("https://ghp_token@example.com/a.git?x=1"), "https://example.com/a.git");
        assert_eq!(strip_credentials("ssh://git@example.com:22/a.git"), "ssh://example.com:22/a.git");
        assert_eq!(strip_credentials("git@example.com:team/a.git"), "git@example.com:team/a.git");
        assert_eq!(strip_credentials("user:pw@example.com:team/a.git"), "example.com:team/a.git");
        assert_eq!(strip_credentials("/srv/repos/a.git"), "/srv/repos/a.git");
    }

    /// The helper's cleared environment is what keeps `GIT_DIR`,
    /// `GIT_WORK_TREE`, `GIT_INDEX_FILE` and `GIT_CONFIG_*` from redirecting
    /// the git this runs.
    #[test]
    fn no_git_variable_reaches_the_git_this_runs() {
        assert!(helper::PASSED_ENV.iter().all(|k| !k.starts_with("GIT_")));
    }

    #[test]
    fn line_ending_conversions() {
        assert_eq!(crlf_to_lf(b"a\r\nb\r\n\r"), b"a\nb\n\r");
        assert_eq!(lf_to_crlf(b"a\nb"), b"a\r\nb");
    }
}

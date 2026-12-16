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
//! * **paths** match against the path the coverage export *recorded*, never
//!   the shortened display path: matching the display path, which may be a
//!   bare `limits.c`, let `other/limits.c` resolve to `src/limits.c` (#325
//!   C1). An **absolute** path names one file, and matches only the file
//!   recorded at exactly that path: `/src/owner.c` is not
//!   `/work/src/owner.c`. A **relative** path matches the file recorded at
//!   exactly that path; failing one, on whole components from the right,
//!   where the shorter of the two is a suffix of the longer (`src/limits.c`
//!   against `/work/src/limits.c`; `limits.c` matches `src/limits.c`,
//!   `mylimits.c` does not) -- and then only where it names **one file**. A
//!   path that ends the paths of two files (`guard.c` against `left/guard.c`
//!   and `right/guard.c`) does not say which, and the claim is reported
//!   ambiguous, its candidates named, whichever of them holds the symbol:
//!   a coverage export can lack a function the program has, so a symbol
//!   found in one file only is no proof the claim meant that file (tag
//!   audit, findings 2 and 3). Two recorded paths are two files where they
//!   start apart, whatever their components: `/w/src/guard.c` and the
//!   relative `w/src/guard.c` (tag re-review of 6d2f071).
//! * a path is read **as the host that read the evidence's files reads
//!   one** ([`Provenance::path_syntax`](crate::Provenance::path_syntax)).
//!   Ingest opened every analysed file there, at the path the coverage
//!   recorded, and the tags a code claim is checked against are in what it
//!   read. On Windows `\` and `/` alike separate directories; elsewhere only
//!   `/` does, and a `\` is part of a file's name: `src\sensor.c` there is
//!   a file of that name, not `sensor.c` in `src`, which may be another
//!   file with other code (tag audit re-review). The recorded paths do not
//!   say which: a `\` in one may be a name's elsewhere, a leading `C:` may
//!   be a directory's (tag re-review of 6d2f071), and on Windows a path may
//!   begin with `/`. Evidence that does not record it is read both ways,
//!   and a claim whose two readings name different code is not checked
//!   (`code-path-unclear`): never agreed, and what it names either way not
//!   reported as tagged and unclaimed (the re-review of 9ebce70).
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
//!
//! And a line is the function's only where the function's own code ran
//! there ([`nesting::owner`]): line coverage counts a line once, whichever
//! code on it ran, so where two functions share a line, a hit there is the
//! claimed function's only if it ran and no other code holding the line
//! that ran is part of its text. A hit a neighbour supplies is no reach
//! (`test-does-not-reach`); one the measurement cannot tell apart is not
//! checked (`test-reach-unclear`) -- unless every other function that ran
//! there claims the requirement too (tag audit, finding 1).
//!
//! # Only an implements tag says code implements a requirement
//!
//! A verifies tag (`@verifies X`) cites a requirement as a test does; it
//! implements nothing, and is never read here as code that does (tag audit,
//! finding 7). Evidence an older ingest read kept no tag's role, and its
//! reader could take a tag from a string or from compiled-out code; an
//! earlier version of the comment reader could still place a tag on a
//! function it was not written for
//! ([`Provenance::tag_reader`](crate::Provenance::tag_reader)): such tags
//! say nothing this module can check a code claim, or a test's reach,
//! against, so those claims are not checked (`tags-from-older-ingest`)
//! until it is ingested again. Nor are they where a newer reader than this
//! build knows read the tags (`tags-from-newer-ingest`).

use crate::nesting::{self, Owner};
use crate::reqtext::Requirements;
use crate::{Evidence, TestRun};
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
    /// What every result above depends on, for a reader to weigh them by:
    /// that the tags were read by an older ingest, or that a tag in a
    /// function's body was read as claiming the whole of it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// Split `path::symbol` at the *first* `::`.
///
/// A file path has no `::` in it; a C++ or Rust symbol may have several. So
/// the first separator is the boundary and everything after it is the
/// symbol, namespaces included. Splitting at the last one instead read
/// `demo.cpp::ns::foo` as `foo` inside a file named `demo.cpp::ns`, and then
/// failed to resolve a claim that was perfectly correct (review of #57).
///
/// Both halves as written: a file's name may begin or end with a space,
/// beside the `::` too, and the file named without it is another (the tag
/// re-review of c6d2957).
fn split_claim(c: &str) -> Option<(&str, &str)> {
    let i = c.find("::")?;
    let (p, s) = (&c[..i], &c[i + 2..]);
    (!p.is_empty() && !s.is_empty()).then_some((p, s))
}

/// Where a path starts from: what, with its components, says which file it
/// names. Two paths with the same components from different starts are
/// different files: `/w/src/guard.c` and the relative `w/src/guard.c`, read
/// from wherever the build ran (tag re-review of 6d2f071).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Root {
    /// Relative: from the directory the build ran in.
    Relative,
    /// A root: `/`, or on Windows `\` too, or a drive (`C:\`, `C:/`), the
    /// drive then the first component.
    Absolute,
    /// A share, on Windows: `\\host\share`, the host the first component.
    Share,
}

/// A path's start and components, empty and `.` components dropped, as a
/// host on Windows (`windows`) spells paths: `\` and `/` both separate, and
/// a path starts from a drive (`C:`), a share (`\\host`) or a root; or as
/// one elsewhere does: only `/` separates, and is the root, and a `\` or a
/// leading `C:` is part of a name. Each name as written, white space and
/// all: ` sensor.c` is not `sensor.c`.
fn components(p: &str, windows: bool) -> (Root, Vec<String>) {
    let b = p.as_bytes();
    let sep = |c: u8| c == b'/' || (windows && c == b'\\');
    let root = match b {
        [a, c, ..] if windows && sep(*a) && sep(*c) => Root::Share,
        [a, ..] if sep(*a) => Root::Absolute,
        [d, b':', ..] if windows && d.is_ascii_alphabetic() => Root::Absolute,
        _ => Root::Relative,
    };
    let parts: Vec<&str> = if windows { p.split(['/', '\\']).collect() } else { p.split('/').collect() };
    (root, parts.into_iter().filter(|s| !s.is_empty() && *s != ".").map(str::to_string).collect())
}

/// How the paths `ev` records are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Grammar {
    /// As on Windows: `\` and `/` both separate directories.
    Windows,
    /// As elsewhere: only `/` does, and a `\` is part of a name.
    Posix,
    /// Not established: the evidence does not record it.
    Unknown,
}

/// How the evidence's paths name files: as the host ingest ran on reads a
/// path ([`Provenance::path_syntax`](crate::Provenance::path_syntax)).
/// Ingest opened each analysed file there, at the path the coverage
/// recorded, and embedded what it read; the tags this module checks a code
/// claim against are in that text, so a claim names the code they credit
/// only where it names that file as that host reads a path. Nothing in the
/// recorded paths themselves says: elsewhere than Windows a file may be
/// named `src\sensor.c`, and a directory `C:` (tag re-review of 6d2f071),
/// and on Windows a path may begin with `/`. Evidence that does not record
/// it is read both ways.
fn grammar(ev: &Evidence) -> Grammar {
    match ev.provenance.path_syntax {
        Some(crate::PathSyntax::Windows) => Grammar::Windows,
        Some(crate::PathSyntax::Posix) => Grammar::Posix,
        None => Grammar::Unknown,
    }
}

/// Is `short` a component-wise suffix of `long`?
fn ends_with(long: &[String], short: &[String]) -> bool {
    !short.is_empty() && short.len() <= long.len() && long.ends_with(short)
}

/// The analysed files a claim's path names.
#[derive(Debug, PartialEq, Eq)]
enum Files {
    /// One file (listed more than once only if the evidence records its path
    /// more than once).
    One(Vec<usize>),
    /// Files at different paths, each of which it may name.
    Ambiguous(Vec<usize>),
    None,
}

/// The analysed files `path` names, read as Windows does (`windows`) or as
/// elsewhere: an absolute path the file recorded at exactly that path; a
/// relative one the file recorded at exactly that path, or else, component
/// by component, the files whose recorded path ends with it. Never one
/// whose recorded path it is longer than: a relative path the coverage
/// recorded is read from the source root, so a claim on `other/src/a.c` is
/// a claim on another file than the recorded `src/a.c`, and nothing the
/// evidence records places the components it adds. Files are told apart by
/// their start as well as their components: `/w/src/guard.c` and the
/// relative `w/src/guard.c` are two files, and `guard.c` may name either.
fn files_named(ev: &Evidence, path: &str, windows: bool) -> Files {
    let (root, want) = components(path, windows);
    if want.is_empty() {
        return Files::None;
    }
    let recorded: Vec<(Root, Vec<String>)> = ev.files.iter().map(|f| components(&f.path, windows)).collect();
    let exact: Vec<usize> = recorded.iter().enumerate().filter(|(_, r)| r.0 == root && r.1 == want).map(|(i, _)| i).collect();
    if !exact.is_empty() {
        return Files::One(exact);
    }
    if root != Root::Relative {
        return Files::None;
    }
    let near: Vec<usize> = recorded.iter().enumerate().filter(|(_, (_, c))| ends_with(c, &want)).map(|(i, _)| i).collect();
    let paths: BTreeSet<&(Root, Vec<String>)> = near.iter().map(|&i| &recorded[i]).collect();
    match paths.len() {
        0 => Files::None,
        1 => Files::One(near),
        _ => Files::Ambiguous(near),
    }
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

/// What a code claim resolves to.
enum Resolved {
    /// The functions of that name in the one file it names.
    Fns(Vec<usize>),
    /// Why it resolves to none.
    NotFound(String),
    /// The files it may name.
    Ambiguous(Vec<usize>),
    /// It names different code as `\` does or does not separate
    /// directories, which the evidence does not establish: why, and the
    /// functions it names either way.
    Unclear(String, Vec<usize>),
}

/// What `r`, a claim's path read one way, names: for [`Resolved::Unclear`].
fn named(ev: &Evidence, r: &Resolved) -> String {
    let files = |fs: &mut dyn Iterator<Item = usize>| fs.map(|i| format!("`{}`", ev.files[i].path)).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>().join(" or ");
    match r {
        Resolved::Fns(fns) => format!(
            "names {}",
            fns.iter().map(|&f| format!("`{}` in {}", ev.functions[f].name, files(&mut std::iter::once(ev.functions[f].file_id)))).collect::<Vec<_>>().join(", ")
        ),
        Resolved::NotFound(_) => "names no analysed function".into(),
        Resolved::Ambiguous(fs) => format!("may name {}", files(&mut fs.iter().copied())),
        Resolved::Unclear(..) => String::new(),
    }
}

/// A code claim, read as the host that read the evidence's files reads a
/// path ([`grammar`]). Where that is not recorded, the claim is read both
/// ways, and where the two differ it is [`Resolved::Unclear`]: neither
/// reading is the evidence's to choose.
fn resolve(ev: &Evidence, claim: &str) -> Resolved {
    match grammar(ev) {
        Grammar::Windows => resolve_as(ev, claim, true, true),
        Grammar::Posix => resolve_as(ev, claim, false, true),
        Grammar::Unknown => {
            let (posix, windows) = (resolve_as(ev, claim, false, false), resolve_as(ev, claim, true, false));
            let same = match (&posix, &windows) {
                (Resolved::Fns(a), Resolved::Fns(b)) => a == b,
                (Resolved::NotFound(_), Resolved::NotFound(_)) => true,
                (Resolved::Ambiguous(a), Resolved::Ambiguous(b)) => a == b,
                _ => false,
            };
            if same {
                return posix;
            }
            let why = format!(
                "the evidence does not record how the host that read its files reads a path -- an ingest before that was recorded wrote it -- and the claim's path {} where only `/` separates directories, and {} where `\\` does too; write the path as the coverage recorded it, or re-run ingest",
                named(ev, &posix),
                named(ev, &windows)
            );
            let fns = [posix, windows].into_iter().flat_map(|r| if let Resolved::Fns(f) = r { f } else { Vec::new() }).collect::<BTreeSet<_>>().into_iter().collect();
            Resolved::Unclear(why, fns)
        }
    }
}

/// A code claim, its path read as Windows does (`windows`) or as elsewhere;
/// `settled` where the evidence establishes that reading.
fn resolve_as(ev: &Evidence, claim: &str, windows: bool, settled: bool) -> Resolved {
    const NONE: &str = "no function of that name in that file was analysed — renamed, deleted, or never built";
    let Some((path, symbol)) = split_claim(claim) else { return Resolved::NotFound(NONE.into()) };
    let files = match files_named(ev, path, windows) {
        Files::One(files) => files,
        Files::Ambiguous(files) => return Resolved::Ambiguous(files),
        Files::None => {
            let (root, want) = components(path, windows);
            let absolute = root != Root::Relative;
            let named: Vec<&str> = match want.last() {
                Some(name) if absolute => ev.files.iter().filter(|f| components(&f.path, windows).1.last() == Some(name)).map(|f| f.path.as_str()).collect(),
                _ => Vec::new(),
            };
            let mut why = if named.is_empty() {
                NONE.to_string()
            } else {
                format!("no file was analysed at that path: an absolute path names one file, exactly as the coverage recorded it, and it recorded {}", named.join(", "))
            };
            // a relative claim longer than a path the coverage recorded
            if !absolute {
                let shorter: BTreeSet<&str> = ev
                    .files
                    .iter()
                    .filter(|f| matches!(components(&f.path, windows), (Root::Relative, c) if c.len() < want.len() && ends_with(&want, &c)))
                    .map(|f| f.path.as_str())
                    .collect();
                if !shorter.is_empty() {
                    why.push_str(&format!(
                        "; the coverage recorded {}, which the claim's path ends with: a relative path the coverage recorded is read from the source root, so the directories the claim adds name another file there, and nothing the evidence records places them; write the path as the coverage recorded it, or its last components",
                        shorter.into_iter().map(|p| format!("`{p}`")).collect::<Vec<_>>().join(" and ")
                    ));
                }
            }
            if settled && !windows {
                // the two spellings: the claim's, and the coverage's of the
                // files it names where `\\` separates directories too
                let read_so: BTreeSet<&str> = match files_named(ev, path, true) {
                    Files::One(fs) | Files::Ambiguous(fs) => fs.iter().map(|&i| ev.files[i].path.as_str()).filter(|p| p.contains('\\')).collect(),
                    Files::None => BTreeSet::new(),
                };
                let mut held = Vec::new();
                if path.contains('\\') {
                    held.push("the claim's path".to_string());
                }
                if !read_so.is_empty() {
                    held.push(format!("the path the coverage recorded ({})", read_so.into_iter().map(|p| format!("`{p}`")).collect::<Vec<_>>().join(" or ")));
                }
                if !held.is_empty() {
                    why.push_str(&format!(
                        "; the host that read the analysed files reads a path with only `/` between directories, so a `\\` in {} is part of a file's name, not a separator",
                        held.join(" and in ")
                    ));
                }
            }
            return Resolved::NotFound(why);
        }
    };
    let fns: Vec<usize> = ev.functions.iter().filter(|f| files.contains(&f.file_id) && symbol_matches(&f.name, symbol)).map(|f| f.id).collect();
    if fns.is_empty() {
        Resolved::NotFound(NONE.into())
    } else {
        Resolved::Fns(fns)
    }
}

/// What a test's run shows of the lines a requirement claims.
enum Reach {
    Yes,
    /// The claimed lines it hit, as `line N of f`, all of them run as other
    /// code: it never entered the function claiming them.
    No(Vec<String>),
    /// Lines it hit whose code it cannot be told ran: what to say of each.
    Unclear(Vec<String>),
}

/// Did `t` run code of a function on a line that function claims for the
/// requirement (`scoped`: function -> lines)? A hit on a line is the
/// function's only where [`nesting::owner`] says so, or where every other
/// function that ran there claims the requirement on it too.
fn reach(ev: &Evidence, t: &TestRun, scoped: &BTreeMap<usize, BTreeSet<u32>>) -> Reach {
    let mut claiming: BTreeMap<(usize, u32), Vec<usize>> = BTreeMap::new();
    for (&f, lines) in scoped {
        for &ln in lines {
            claiming.entry((ev.functions[f].file_id, ln)).or_default().push(f);
        }
    }
    let (mut unclear, mut others_code) = (Vec::new(), Vec::new());
    for (&f, lines) in scoped {
        let func = &ev.functions[f];
        let Some(ranges) = t.lines.get(&func.file_id) else { continue };
        for &(a, b) in ranges {
            for &ln in lines.range(a..=b.max(a)) {
                match nesting::owner(ev, &t.functions, f, ln) {
                    Owner::Its => return Reach::Yes,
                    Owner::Unclear(others) => {
                        if others.iter().all(|g| claiming[&(func.file_id, ln)].contains(g)) {
                            return Reach::Yes;
                        }
                        let names: Vec<String> = others.iter().map(|&g| format!("`{}`", ev.functions[g].name)).collect();
                        let hold = if names.len() == 1 { "holds" } else { "hold" };
                        unclear.push(format!("line {ln} of `{}`, which {} also {hold}", func.name, names.join(" and ")));
                    }
                    Owner::NotRun => others_code.push(format!("line {ln} of `{}`", func.name)),
                }
            }
        }
    }
    if unclear.is_empty() {
        Reach::No(others_code)
    } else {
        Reach::Unclear(unclear)
    }
}

/// Why a claim the tags answer is not checked in evidence an older ingest
/// read.
const OLDER_INGEST: &str = "this evidence's requirement tags were read by an older ingest, which kept no tag's role -- it filed verifies tags as implementations -- and could take a tag from a string or from compiled-out code, so what they say implements a requirement, and where, is not established; re-run ingest";

/// Why, in evidence an earlier version of the comment reader read.
const EARLIER_INGEST: &str = "this evidence's requirement tags were read by an earlier version of ingest's tag reader, which could place a tag on a function it was not written for -- from a prototype beside it, from a macro's arguments, from a block of code that closes before it, or from a conditional arm the function is not compiled with -- widen a tag in a body whose brace a macro makes to the whole function, and count as an implementation a tag a verifies pattern also took, so what they say implements a requirement, and where, is not established; re-run ingest";

/// Why, in evidence a reader newer than this build read.
const NEWER_INGEST: &str = "this evidence's requirement tags were read by a newer tag reader than this butterfly knows, so what they say implements a requirement, and where, is not established here; check it with the butterfly that wrote it, or re-run ingest with this one";

/// What the claims the tags answer are, where this build's reader did not
/// read them ([`Provenance::tags_trusted`](crate::Provenance::tags_trusted)):
/// the kind they are not checked as, and why. `None` where it did.
fn untrusted(ev: &Evidence) -> Option<(&'static str, &'static str)> {
    match ev.provenance.tag_reader {
        crate::TAG_READER => None,
        0 => Some(("tags-from-older-ingest", OLDER_INGEST)),
        r if r < crate::TAG_READER => Some(("tags-from-older-ingest", EARLIER_INGEST)),
        _ => Some(("tags-from-newer-ingest", NEWER_INGEST)),
    }
}

/// Compare the document with the measurement.
pub fn compare(ev: &Evidence, reqs: &Requirements) -> Report {
    // the tags are the current reader's, so each says what it is: an
    // implements tag implements, a verifies tag cites
    let current = ev.provenance.tags_trusted();
    let (unread, why_unread) = untrusted(ev).unwrap_or(("", ""));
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
    // requirement -> function -> the lines it actually claims there. A tag
    // above a function claims its whole body; a tag on a line claims that
    // line. By function, not by file: a line is the requirement's only as
    // the code of the function that claims it.
    let mut scope: BTreeMap<&str, BTreeMap<usize, BTreeSet<u32>>> = BTreeMap::new();
    for f in &ev.functions {
        let file = &ev.files[f.file_id];
        // clamped to the file: a range the evidence never checked must not
        // become a four-billion-step loop here
        let last = file.lines.len().min(u32::MAX as usize) as u32;
        let body: Vec<u32> = (f.line_start.max(1)..=f.line_end.min(last)).collect();
        for r in &f.requirements {
            scope.entry(r.as_str()).or_default().entry(f.id).or_default().extend(body.iter().copied());
        }
        for (&line, rs) in &f.line_requirements {
            for r in rs {
                scope.entry(r.as_str()).or_default().entry(f.id).or_default().insert(line);
            }
        }
    }
    // requirement -> the functions that cite it in a verifies tag
    let mut cited: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
    for f in &ev.functions {
        for r in f.verifies.iter().chain(f.line_verifies.values().flatten()) {
            cited.entry(r.as_str()).or_default().insert(f.id);
        }
    }
    // what the tags were read with: ingest records `<scope> (lookback N)`
    let widened = ev.provenance.build_info.get("requirement_scope").and_then(|s| s.split_whitespace().next()).filter(|s| *s == "body" || *s == "both");

    let test_by_name: BTreeMap<&str, usize> = ev.tests.iter().map(|t| (t.name.as_str(), t.id)).collect();
    let per_test = !ev.tests.is_empty();
    // Monarch's verdicts answer a test claim too, but only from results
    // bound to this build (#18): another build's verdicts say nothing
    // about this one.
    let bound = ev.test_results.as_ref().filter(|r| r.is_bound());
    let unbound = ev.test_results.as_ref().filter(|r| !r.is_bound());

    let mut out = Report::default();
    if !current {
        out.notes.push(format!("code claims, and whether a test reached the code a requirement claims, were not checked: {why_unread}"));
    }
    if let Some(s) = widened {
        out.notes.push(format!(
            "the tags were read with [requirements] scope = \"{s}\": a tag in a function's body claims the whole function, so a test claim agrees when the test reached any line of it, which does not show it reached the tagged line, or the branch that line is on"
        ));
    }
    for req in &reqs.entries {
        let measured: &BTreeSet<usize> = tagged.get(req.id.as_str()).unwrap_or(&EMPTY);
        let before = out.disagreements.len();
        let before_unchecked = out.not_checked.len();

        // 1. code the document claims, that the evidence does not show
        let mut claimed_fns: BTreeSet<usize> = BTreeSet::new();
        for c in &req.claim.code {
            let hits = match resolve(ev, c) {
                Resolved::Fns(hits) => hits,
                Resolved::Unclear(reason, fns) => {
                    // what it names either way is claimed, so that neither
                    // reading's function is reported as tagged and unclaimed
                    claimed_fns.extend(fns);
                    out.not_checked.push(NotChecked { kind: "code-path-unclear".into(), requirement: req.id.clone(), claimed: c.clone(), reason });
                    continue;
                }
                Resolved::NotFound(why) => {
                    out.disagreements.push(Disagreement { kind: "code-not-found".into(), requirement: req.id.clone(), claimed: c.clone(), measured: why });
                    continue;
                }
                Resolved::Ambiguous(files) => {
                    let paths: BTreeSet<&str> = files.iter().map(|&i| ev.files[i].path.as_str()).collect();
                    out.disagreements.push(Disagreement {
                        kind: "code-ambiguous".into(),
                        requirement: req.id.clone(),
                        claimed: c.clone(),
                        measured: format!(
                            "its path names none of the analysed files alone: it may be {}; name the one meant by a longer path",
                            paths.into_iter().collect::<Vec<_>>().join(" or ")
                        ),
                    });
                    continue;
                }
            };
            if !current {
                claimed_fns.extend(hits.iter().copied());
                out.not_checked.push(NotChecked { kind: unread.into(), requirement: req.id.clone(), claimed: c.clone(), reason: why_unread.into() });
                continue;
            }
            for h in &hits {
                claimed_fns.insert(*h);
                if !measured.contains(h) {
                    let name = &ev.functions[*h].name;
                    let mut why = format!("`{name}` carries no implements tag for this requirement");
                    if cited.get(req.id.as_str()).is_some_and(|c| c.contains(h)) {
                        why.push_str("; it cites it in a verifies tag, which implements nothing");
                    }
                    for n in ev.tag_notes.iter().filter(|n| n.requirement == req.id && n.functions.contains(h)) {
                        why.push_str(&format!("; the {} tag naming it on line {} counts for nothing: {}", n.role, n.line, n.why));
                    }
                    out.disagreements.push(Disagreement { kind: "claimed-not-tagged".into(), requirement: req.id.clone(), claimed: c.clone(), measured: why });
                }
            }
        }

        // 2. code the evidence shows, that the document does not claim.
        // Only when the document claims *something*: a requirement with no
        // traceability block has not made a wrong statement, it has made
        // none, and that is `unclaimed` below.
        if current && !req.claim.code.is_empty() {
            for f in measured.difference(&claimed_fns) {
                out.disagreements.push(Disagreement {
                    kind: "tagged-not-claimed".into(),
                    requirement: req.id.clone(),
                    claimed: "not in the document's traceability".into(),
                    measured: format!("`{}` is tagged with it in the source", ev.functions[*f].name),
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
            if !current && test_by_name.contains_key(name) {
                // the test ran; what it should have reached is the tags' to say
                out.not_checked.push(NotChecked { kind: unread.into(), requirement: req.id.clone(), claimed: t.clone(), reason: why_unread.into() });
                continue;
            }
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
                        reason: "this evidence carries no per-test coverage, so no test claim can be checked — re-run ingest with --tests".into(),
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
                    m.entry(*f).or_default().extend(func.line_start.max(1)..=func.line_end.min(last));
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
            match reach(ev, &ev.tests[id], &scoped) {
                Reach::Yes => {}
                Reach::No(hit) => out.disagreements.push(Disagreement {
                    kind: "test-does-not-reach".into(),
                    requirement: req.id.clone(),
                    claimed: t.clone(),
                    measured: if hit.is_empty() {
                        format!("`{name}` ran, but executed none of the lines this requirement claims")
                    } else {
                        format!(
                            "`{name}` ran, but executed none of the code this requirement claims: it hit {}, but never entered the function, so the code it ran there is another's",
                            hit.into_iter().take(3).collect::<Vec<_>>().join(", ")
                        )
                    },
                }),
                Reach::Unclear(lines) => out.not_checked.push(NotChecked {
                    kind: "test-reach-unclear".into(),
                    requirement: req.id.clone(),
                    claimed: t.clone(),
                    reason: format!(
                        "`{name}` executed {}, and entered them too: line coverage cannot tell whose code ran there, so whether it reached this requirement's code was not checked",
                        lines.join("; ")
                    ),
                }),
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
                    });
                }
            }
        }

        // 4. said to be built, with nothing behind it. `planned` is expected
        // to have none, which is why status is carried at all.
        if req.status.as_deref() == Some("implemented") && req.claim.code.is_empty() && !current {
            out.not_checked.push(NotChecked { kind: unread.into(), requirement: req.id.clone(), claimed: "status: implemented".into(), reason: why_unread.into() });
        } else if req.status.as_deref() == Some("implemented") && measured.is_empty() && req.claim.code.is_empty() {
            out.disagreements.push(Disagreement {
                kind: "implemented-no-code".into(),
                requirement: req.id.clone(),
                claimed: "status: implemented".into(),
                measured: "no code is tagged with it and the document names none".into(),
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
    for (id, fns, how) in tagged.iter().map(|(id, f)| (id, f, "is tagged with it")).chain(cited.iter().map(|(id, f)| (id, f, "cites it in a verifies tag"))) {
        if reqs.get(id).is_some() {
            continue;
        }
        for f in fns {
            out.disagreements.push(Disagreement {
                kind: "tag-not-in-document".into(),
                requirement: (*id).to_string(),
                claimed: "not in the requirements document".into(),
                measured: format!("`{}` {how} in the source", ev.functions[*f].name),
            });
        }
    }
    // A tag that counts for no function -- withheld from one, ambiguous,
    // compiled out, or standing in none -- is a tag still, and a typo in it
    // is as much a hole: its ID is checked as any other's, once for each
    // place it stands, unless each function it would have been on already
    // carries that ID (said above), or it may be no tag at all (a comment
    // only some readings find). Its owner not being established says
    // nothing of what it names (the tag re-review of reader 11). Notes an
    // earlier reader wrote do not say which are disputed, so only this
    // reader's are read.
    if current {
        // A single tag can have several withholding reasons or candidate
        // owners. Distinct comments on one line have distinct byte columns.
        let mut said = BTreeSet::new();
        for n in ev.tag_notes.iter().filter(|n| !n.disputed && reqs.get(&n.requirement).is_none()) {
            let id = n.requirement.as_str();
            let carried = |f: &usize| tagged.get(id).is_some_and(|s| s.contains(f)) || cited.get(id).is_some_and(|s| s.contains(f));
            if !n.functions.is_empty() && n.functions.iter().all(carried) {
                continue;
            }
            if !said.insert((id, n.role.as_str(), n.file_id, n.line, n.column)) {
                continue;
            }
            let file = ev.files.get(n.file_id).map_or("?", |f| f.display.as_str());
            let column = n.column.map_or_else(String::new, |col| format!(":{col}"));
            out.disagreements.push(Disagreement {
                kind: "tag-not-in-document".into(),
                requirement: id.to_string(),
                claimed: "not in the requirements document".into(),
                measured: format!("the {} tag naming it at {file}:{}{column} is in the source, and counts for no function: {}", n.role, n.line, n.why),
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
            provenance: crate::Provenance { tag_reader: crate::TAG_READER, ..Default::default() },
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

    /// Evidence an older ingest read is caveated where any function carries
    /// a tag, and only there; the current reader's never is. So is evidence
    /// an earlier version of this reader read (the tag audit's re-reviews:
    /// 2a0027f and 9ebce70 both wrote reader 2), and evidence a reader newer
    /// than this build read, each in its own words.
    #[test]
    fn tags_an_older_ingest_read_are_caveated() {
        let mut ev = make_ev();
        assert_eq!(ev.tag_caveat(), None);
        ev.provenance.tag_reader = 0;
        assert_eq!(ev.tag_caveat(), Some(crate::OLDER_TAGS));
        ev.functions[0].requirements.clear();
        assert_eq!(ev.tag_caveat(), None, "no tag to caveat");
        ev.functions[0].line_requirements.insert(1, vec!["REQ-1".into()]);
        assert_eq!(ev.tag_caveat(), Some(crate::OLDER_TAGS));
        for (reader, said) in [(2, crate::EARLIER_TAGS), (crate::TAG_READER - 1, crate::EARLIER_TAGS), (crate::TAG_READER + 1, crate::NEWER_TAGS)] {
            ev.provenance.tag_reader = reader;
            assert!(!ev.provenance.tags_trusted(), "{reader}");
            assert_eq!(ev.tag_caveat(), Some(said), "{reader}");
        }
        ev.provenance.tag_reader = crate::TAG_READER;
        assert!(ev.provenance.tags_trusted());
        assert_eq!(ev.tag_caveat(), None);

        // BF-TAGS-003 also applies to evidence with citations alone.
        ev.functions[0].line_requirements.clear();
        for (reader, expected) in
            [(0, Some(crate::OLDER_TAGS)), (crate::TAG_READER - 1, Some(crate::EARLIER_TAGS)), (crate::TAG_READER, None), (crate::TAG_READER + 1, Some(crate::NEWER_TAGS))]
        {
            ev.provenance.tag_reader = reader;
            ev.functions[0].verifies.push("REQ-1".into());
            assert_eq!(ev.tag_caveat(), expected, "function citation, reader {reader}");
            ev.functions[0].verifies.clear();
            ev.functions[0].line_verifies.insert(1, vec!["REQ-1".into()]);
            assert_eq!(ev.tag_caveat(), expected, "line citation, reader {reader}");
            ev.functions[0].line_verifies.clear();
            assert_eq!(ev.tag_caveat(), None);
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
}

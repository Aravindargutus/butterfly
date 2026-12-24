// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Contract 3, code: what links a requirement to the code in the evidence
//! (§7), and the two obligations decided from it, `O-LLR-CODE` and
//! `O-CODE-REQ`.
//!
//! Two sources say which code implements which requirement:
//! - **claims**: `traceability.code` in a record, `path::symbol`, resolved
//!   by this module's own exact resolver (§7.2). `butterfly claims` keeps
//!   its own, looser resolver and output; nothing here calls it, because a
//!   resolver that may return several functions for one claim is fit for
//!   reporting disagreements and not for giving credit;
//! - **tags**: the role-labelled patterns of `[trace.tags]` (§7.3), matched
//!   against the *comments* of the source text the evidence embeds -- never
//!   the working tree, and never a string or code. What is a comment depends
//!   on how the file was compiled, which nothing in the evidence says: not
//!   its name, and not a function's symbol. The `comments` module reads the
//!   file every way it may have been compiled, and a tag counts where all
//!   agree. A tag in the comment block above a function scopes to the whole
//!   function; a tag inside its body scopes to that line.
//!
//! Every link is an [`Edge`] with a role, a source and a resolution. Only a
//! resolved edge gives credit; an ambiguous or unresolved one is a finding,
//! and is kept so it can be shown.
//!
//! What counts as one function, and as one function within another, takes
//! evidence; lines in common never suffice, since two functions written on
//! one line share it:
//! - **one item** is one function: the same name at the same file, lines
//!   and columns, as when one function is compiled more than once (see
//!   `declaration`). A template's instances, and what one macro writes, are
//!   items of their own: their names cannot show that they share one
//!   definition;
//! - **a function within another** (a closure in its function) is shown by
//!   their columns, by lines strictly inside the other's, or by a name that
//!   continues the other's path (`outer::{closure#0}`);
//! - **a tag** belongs to the function whose code holds it. It also belongs
//!   to each function written at the same place to the column, since they
//!   share that text. Where the functions that may hold it are neither one
//!   within another nor written at one place (two on one line, without
//!   columns to tell them apart), it is ambiguous (`TR-K-02`) and credits
//!   none of them.
//!
//! A `verifies` tag never implements anything (§7.3): it is a test citing
//! the requirement it verifies, kept for the results cross-check.
//!
//! Code under `[trace] exclude` -- a test harness -- implements nothing: a
//! claim or an implements tag that lands there resolves *out of scope*
//! (§7.1), credits nothing and disputes nothing. A verifies tag there is
//! what it should be, a test citing what it verifies.
//!
//! Codes this module adds to the draft-3 catalogue:
//! - `TR-K-05`, a tag naming an ID that no record defines;
//! - `TR-K-07`, a claim (an error) or an implements tag (a warning) that
//!   names code under `[trace] exclude`;
//! - `TR-K-08`, a warning: a tag that is in a comment under only some of
//!   the ways its file may have been compiled. It is not counted, and is
//!   reported so that it is not dropped in silence;
//! - `TR-K-06`, evidence none of whose functions is the project's code. A
//!   function outside the source root, or excluded, is *not applicable* to
//!   `O-CODE-REQ` (an inlined system header, a test harness), so with every
//!   function so -- a wrong `source_root` or `exclude`, another project's
//!   evidence, or evidence with no function at all -- the obligation would
//!   pass with nothing checked.

use crate::comments;
use crate::config::{CodeLink, Config};
use crate::finding::Finding;
use crate::model::{Class, Kind, Obligation, Outcome};
use crate::records::{Record, Set};
use butterfly_model::claimcheck::RootFrom;
use butterfly_model::limits::{self, Limits};
use butterfly_model::nesting::{colocated, within};
use butterfly_model::{Evidence, Function};
use regex::Regex;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};

/// A place in the code: one function of the evidence, or some of its lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    /// Relative to the source root, written with `/`.
    pub file: String,
    pub function: String,
    /// The evidence's id for the function. Copies of one declaration -- a
    /// generic's, a template's -- are one place, named by the first.
    pub function_id: usize,
    /// The function's lines, or the one line of an in-body tag.
    pub lines: (u32, u32),
    /// The whole function, rather than lines inside it.
    pub whole: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    Implements,
    Verifies,
}

/// Where an edge was declared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Source {
    /// A `traceability.code` claim in a record's YAML.
    Yaml { claim: String, file: String, line: usize },
    /// A source comment, with the pattern that matched it.
    Tag { pattern: String, file: String, line: u32 },
}

/// What an edge's target turned out to be.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "outcome")]
pub enum Resolution {
    Resolved {
        place: Place,
    },
    Ambiguous {
        candidates: Vec<Place>,
    },
    Unresolved {
        reason: String,
    },
    /// It names code that implements nothing: under `[trace] exclude` (§7.1).
    OutOfScope {
        reason: String,
    },
}

/// One link between a requirement and code (§7.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Edge {
    pub role: Role,
    pub requirement: String,
    pub source: Source,
    pub resolution: Resolution,
    /// Why a resolved edge still credits nothing: the requirement it names
    /// is undefined, retired or not a requirement; its claim and tags
    /// dispute the link; or `code_link = both` is not met.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub no_credit: Option<String>,
}

impl Edge {
    fn place(&self) -> Option<&Place> {
        match &self.resolution {
            Resolution::Resolved { place } => Some(place),
            _ => None,
        }
    }
}

/// Where an analysed function stands with respect to the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CodeScope {
    /// Under the source root, and not excluded: the project's code.
    In,
    /// Under the source root, and matched by `[trace] exclude`.
    Excluded,
    /// Not under the source root, or not shown to be.
    Outside,
}

/// One analysed function, as `O-CODE-REQ` names it: so that a reader of a
/// report can find the function an obligation is about (the trace view).
/// It is not written into any report's JSON, so a sidecar records exactly
/// what it did before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FunctionItem {
    /// The `O-CODE-REQ` item.
    pub item: String,
    /// The evidence's id for the function: the first copy of its
    /// declaration, as a [`Place`] names it.
    pub function_id: usize,
    /// The evidence's id for its file.
    pub file_id: usize,
    /// Its file relative to the source root, written with `/`; `None` when
    /// it lies outside the root.
    pub file: Option<String>,
    pub scope: CodeScope,
    pub lines: (u32, u32),
}

/// What the evidence says about the code obligations.
#[derive(Debug, Clone, Default)]
pub struct Code {
    pub edges: Vec<Edge>,
    pub findings: Vec<Finding>,
    /// Every analysed function `O-CODE-REQ` is decided for, in its order.
    pub items: Vec<FunctionItem>,
    llr: BTreeMap<String, (Outcome, String)>,
    /// `O-CODE-REQ`, one per analysed function, in evidence order.
    functions: Vec<(String, Outcome, String)>,
    by_item: HashMap<String, usize>,
}

impl crate::obligations::Evidence for Code {
    fn outcome(&self, o: Obligation, item: &str) -> Option<(Outcome, String)> {
        match o {
            Obligation::LlrCode => self.llr.get(item).cloned(),
            Obligation::CodeReq => self.by_item.get(item).map(|&i| (self.functions[i].1, self.functions[i].2.clone())),
            _ => None,
        }
    }
    fn functions(&self) -> Option<Vec<String>> {
        Some(self.functions.iter().map(|f| f.0.clone()).collect())
    }
}

/// `path` with `.` dropped and `..` taken back, as `/`-separated
/// components. `None` when `..` would climb above where it starts.
fn normalise(p: &Path) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop()?;
            }
            Component::Normal(s) => out.push(s.to_string_lossy().into_owned()),
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(out)
}

/// An absolute evidence path relative to the source root, compared as
/// written: never resolved on this machine, where a link put in after ingest
/// would move a file the evidence placed outside the root into it (review of
/// a96be5b). `None` when it lies outside the root.
fn relative_abs(p: &Path, roots: &[PathBuf]) -> Option<Vec<String>> {
    roots.iter().find_map(|r| p.strip_prefix(r).ok().and_then(normalise))
}

/// `p` made absolute against the working directory, `.` and `..` read as
/// written: what the configuration says, not where links lead now.
pub fn lexical(p: &Path) -> PathBuf {
    let p = if p.is_absolute() { p.to_path_buf() } else { std::env::current_dir().map(|d| d.join(p)).unwrap_or_else(|_| p.to_path_buf()) };
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// A relative evidence path -- a prefix-mapped build records them -- placed
/// under the source root only when the file there is the file the evidence
/// read: the same SHA-256. A relative path is relative to wherever the
/// coverage tool ran, which the evidence does not say, so its spelling alone
/// places nothing.
fn anchored(p: &Path, sha256: &str, root: &Path, limits: &Limits) -> Option<Vec<String>> {
    let rel = normalise(p).filter(|r| !r.is_empty())?;
    let at = rel.iter().fold(root.to_path_buf(), |acc, c| acc.join(c));
    let bytes = limits::read_bounded(&at, limits::Kind::Source, limits).ok()?;
    (format!("{:x}", Sha256::digest(&bytes)) == sha256).then_some(rel)
}

/// Where an evidence file stands with respect to the project.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Scope {
    /// Under the source root, and not excluded: the project's code.
    In(Vec<String>),
    /// Under the source root, but matched by `[trace] exclude`: a test
    /// harness, say. Its `verifies` tags are citations; nothing in it
    /// implements a requirement.
    Excluded(Vec<String>),
    /// Not under the source root, or not shown to be.
    Outside,
}

impl Scope {
    fn rel(&self) -> Option<&Vec<String>> {
        match self {
            Scope::In(r) | Scope::Excluded(r) => Some(r),
            Scope::Outside => None,
        }
    }
}

/// Split `path::symbol` at the *first* `::`, as `butterfly claims` does:
/// a path has no `::` in it, and a symbol may have several.
fn split_claim(c: &str) -> Option<(&str, &str)> {
    let i = c.find("::")?;
    let (p, s) = (c[..i].trim(), c[i + 2..].trim());
    (!p.is_empty() && !s.is_empty()).then_some((p, s))
}

/// The function is the symbol: by name exactly, or in the evidence's own
/// `file.c:name` spelling of a file-scoped static -- that form and no other.
fn symbol_matches(fn_name: &str, symbol: &str) -> bool {
    if fn_name == symbol {
        return true;
    }
    match fn_name.split_once(':') {
        Some((file, rest)) => !file.is_empty() && !file.contains(':') && !rest.starts_with(':') && rest == symbol,
        None => false,
    }
}

/// What makes two functions one item: the same file, lines and columns,
/// and the same name. That is one function compiled more than once: an
/// inline function in several units, or one generic instance in several
/// crates.
///
/// Nothing weaker establishes a shared definition (#22). A template's
/// instances, and the explicit specializations or overloads that one macro
/// writes, all share one place and differ only in their names, so each of
/// them is an item of its own. They do share their source text, and a tag
/// in that text is in each of them (see [`butterfly_model::nesting::colocated`]).
type Declaration = (usize, u32, u32, Option<u32>, Option<u32>, String);

fn declaration(f: &Function) -> Declaration {
    (f.file_id, f.line_start, f.line_end, f.col_start, f.col_end, f.name.clone())
}

/// How a position stands to a function's code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Inside {
    Yes,
    /// On a first or last line the evidence gives no column for: the
    /// position may lie on either side of where the function starts or ends.
    Maybe,
}

/// Is (`line`, `col`) in the code of `f`?
fn inside(f: &Function, line: u32, col: u32) -> Option<Inside> {
    if line < f.line_start || line > f.line_end {
        return None;
    }
    let mut maybe = false;
    if line == f.line_start {
        match f.col_start {
            Some(c) if col <= c => return None,
            Some(_) => {}
            None => maybe = true,
        }
    }
    if line == f.line_end {
        match f.col_end {
            Some(c) if col >= c => return None,
            Some(_) => {}
            None => maybe = true,
        }
    }
    Some(if maybe { Inside::Maybe } else { Inside::Yes })
}

/// The lines above a function that hold its header comment (§7.3), as
/// ingest reads a header but by what the lines hold, not how they begin:
/// going up from the line before `start`, at most `lookback` lines, over
/// lines holding only comments, white space, a preprocessor directive or an
/// attribute, and stopping at the first that holds code: the first `blocks`
/// marks, under any way the file may have been compiled.
fn header(blocks: &[bool], start: u32, lookback: usize) -> Option<(u32, u32)> {
    let mut lo = start;
    let mut l = start as usize;
    let mut looked = 0;
    while l > 1 && looked < lookback {
        l -= 1;
        looked += 1;
        if blocks.get(l - 1).copied().unwrap_or(false) {
            break;
        }
        lo = l as u32;
    }
    (lo < start).then(|| (lo, start - 1))
}

/// Where a tag stands (§7.3).
enum Placed {
    /// In no function, and above none: it names nothing.
    Nowhere,
    /// The places it is on: one function, or a function and those it lies
    /// within.
    In(Vec<Place>),
    /// The functions it may be in, none of them within another.
    Ambiguous(Vec<Place>),
}

/// The evidence, indexed for resolving: where each file stands, and each
/// distinct function place.
struct Index<'a> {
    ev: &'a Evidence,
    /// Per file id.
    scope: HashMap<usize, Scope>,
    /// One per distinct declaration: (first function id, all of its ids).
    places: Vec<(usize, Vec<usize>)>,
    /// Per file id, its declarations: indices into `places`.
    by_file: HashMap<usize, Vec<usize>>,
    /// Function id to its position in `ev.functions`.
    at: HashMap<usize, usize>,
    /// The recorded owners of functions the measurement left out, as the
    /// evidence writes them, and where each stands: a claim's path is
    /// matched against them as against the analysed files (ownership
    /// contract R10, R12).
    owners: Vec<(String, Scope)>,
}

impl<'a> Index<'a> {
    fn new(cfg: &Config, ev: &'a Evidence, roots: &[PathBuf]) -> Index<'a> {
        let limits = Limits::from_env();
        let scope = ev
            .files
            .iter()
            .map(|f| {
                let p = Path::new(&f.path);
                let rel = if p.is_absolute() { relative_abs(p, roots) } else { anchored(p, &f.sha256, &roots[0], &limits) };
                let s = match rel {
                    None => Scope::Outside,
                    Some(r) if cfg.exclude.iter().any(|g| crate::glob::matches(g, &r.join("/"))) => Scope::Excluded(r),
                    Some(r) => Scope::In(r),
                };
                (f.id, s)
            })
            .collect();
        let mut seen: BTreeMap<Declaration, usize> = BTreeMap::new();
        let mut places: Vec<(usize, Vec<usize>)> = Vec::new();
        let mut by_file: HashMap<usize, Vec<usize>> = HashMap::new();
        for f in &ev.functions {
            let key = declaration(f);
            match seen.get(&key) {
                Some(&i) => places[i].1.push(f.id),
                None => {
                    seen.insert(key, places.len());
                    by_file.entry(f.file_id).or_default().push(places.len());
                    places.push((f.id, vec![f.id]));
                }
            }
        }
        let at = ev.functions.iter().enumerate().map(|(i, f)| (f.id, i)).collect();
        let mut owners: Vec<(String, Scope)> = Vec::new();
        for o in ev.provenance.unmeasured_functions.iter().filter(|u| u.owners_known).flat_map(|u| u.files.iter()) {
            if owners.iter().any(|(p, _)| p == o) {
                continue;
            }
            let p = Path::new(o);
            let rel = if p.is_absolute() { relative_abs(p, roots) } else { normalise(p) };
            let s = match rel {
                None => Scope::Outside,
                Some(r) if cfg.exclude.iter().any(|g| crate::glob::matches(g, &r.join("/"))) => Scope::Excluded(r),
                Some(r) => Scope::In(r),
            };
            owners.push((o.clone(), s));
        }
        Index { ev, scope, places, by_file, at, owners }
    }

    fn function(&self, id: usize) -> Option<&Function> {
        self.at.get(&id).map(|&i| &self.ev.functions[i])
    }

    /// The function a declaration is named by: its first copy.
    fn first(&self, group: usize) -> &Function {
        self.function(self.places[group].0).expect("a declaration's first id is a function")
    }

    fn scope_of(&self, file_id: usize) -> &Scope {
        self.scope.get(&file_id).unwrap_or(&Scope::Outside)
    }

    /// Does the evidence show the function `inner` to lie within `outer`
    /// (each a place's `function_id`)?
    fn within_ids(&self, inner: usize, outer: usize) -> bool {
        match (self.function(inner), self.function(outer)) {
            (Some(i), Some(o)) => within(i, o),
            _ => false,
        }
    }

    /// Is the tag at `t` on the code a claim names, `c`: the same function,
    /// or one the evidence shows to lie within it? Lines in common are not
    /// enough.
    fn on(&self, t: &Place, c: &Place) -> bool {
        t.function_id == c.function_id || self.within_ids(t.function_id, c.function_id)
    }

    /// Do a tag and a claim name the same code, for a dispute (§7.3)? The
    /// tag is on the claimed code, or is a header tag over a whole function
    /// the claimed one lies within.
    fn agree(&self, t: &Place, c: &Place) -> bool {
        self.on(t, c) || (t.whole && self.within_ids(c.function_id, t.function_id))
    }

    /// Where a tag at `line`, `col` of a file stands, given the file's
    /// declarations and the header lines of each.
    /// - In a function's code, it is on that line of it. Above a function,
    ///   within its header, it is on the whole function.
    /// - A comment surely in a function's code heads only a function within
    ///   that one: a comment inside `f` is not the header of the `g` that
    ///   begins on `f`'s last line.
    /// - Several functions may hold it when one lies within another (a tag
    ///   in a closure is in its function too). Then it is on each, except
    ///   one it is only `Maybe` in beside one it is surely in.
    /// - Several that are not one within another (two functions on one line,
    ///   without columns to place it in one) make it ambiguous.
    fn place_tag(&self, groups: &[usize], headers: &[Option<(u32, u32)>], line: u32, col: u32) -> Placed {
        let (mut body, mut above, mut maybe) = (Vec::new(), Vec::new(), Vec::new());
        for (k, &g) in groups.iter().enumerate() {
            match inside(self.first(g), line, col) {
                Some(Inside::Yes) => body.push(g),
                Some(Inside::Maybe) => maybe.push(g),
                None if headers[k].is_some_and(|(lo, hi)| lo <= line && line <= hi) => above.push(g),
                None => {}
            }
        }
        above.retain(|&h| body.iter().all(|&f| within(self.first(h), self.first(f))));
        let sure: Vec<(usize, bool)> = body.iter().map(|&g| (g, false)).chain(above.iter().map(|&g| (g, true))).collect();
        let all: Vec<usize> = sure.iter().map(|s| s.0).chain(maybe.iter().copied()).collect();
        if all.is_empty() {
            return Placed::Nowhere;
        }
        let whole = |g: usize| self.place(self.places[g].0);
        let ambiguous = || Placed::Ambiguous(all.iter().filter_map(|&g| whole(g)).collect());
        let together = |a: usize, b: usize| {
            let (x, y) = (self.first(a), self.first(b));
            within(x, y) || within(y, x) || colocated(x, y)
        };
        if !all.iter().enumerate().all(|(i, &a)| all[i + 1..].iter().all(|&b| together(a, b))) {
            return ambiguous();
        }
        let members = match (sure.is_empty(), maybe.as_slice()) {
            (false, _) => sure,
            (true, &[only]) => vec![(only, false)],
            (true, _) => return ambiguous(),
        };
        Placed::In(members.into_iter().filter_map(|(g, on_whole)| whole(g).map(|p| if on_whole { p } else { Place { lines: (line, line), whole: false, ..p } })).collect())
    }

    /// The place of the function `first`, when its file is under the root.
    fn place(&self, first: usize) -> Option<Place> {
        let f = self.function(first)?;
        let file = self.scope_of(f.file_id).rel()?.join("/");
        Some(Place { file, function: f.name.clone(), function_id: first, lines: (f.line_start, f.line_end), whole: true })
    }

    /// The files a claim's path selects (§7.2, ownership contract R10, R12):
    /// the analysed files, and the recorded owners of functions left out of
    /// the measurement, whose path is `want`; failing any, those whose path
    /// is longer and ends with it. Excluded files are taken out of the tier;
    /// a tier of excluded files only is out of scope, and an excluded exact
    /// file never falls through to the suffix tier.
    #[allow(clippy::type_complexity)]
    fn select(&self, want: &[String]) -> Result<(BTreeSet<usize>, Vec<String>, &'static str), Resolution> {
        let shown = want.join("/");
        let tier = |pred: &dyn Fn(&Vec<String>) -> bool| {
            let (mut inside, mut excluded, mut owners_in, mut owners_ex) = (BTreeSet::new(), 0usize, Vec::new(), 0usize);
            for (&id, s) in &self.scope {
                match s {
                    Scope::In(r) if pred(r) => {
                        inside.insert(id);
                    }
                    Scope::Excluded(r) if pred(r) => excluded += 1,
                    _ => {}
                }
            }
            for (p, s) in &self.owners {
                match s {
                    Scope::In(r) if pred(r) => owners_in.push(p.clone()),
                    Scope::Excluded(r) if pred(r) => owners_ex += 1,
                    _ => {}
                }
            }
            (inside, owners_in, excluded + owners_ex)
        };
        let (exact_in, exact_owners, exact_ex) = tier(&|r| r[..] == want[..]);
        if !exact_in.is_empty() || !exact_owners.is_empty() {
            return Ok((exact_in, exact_owners, "is"));
        }
        if exact_ex > 0 {
            return Err(Resolution::OutOfScope { reason: format!("{shown} is excluded by [trace] exclude") });
        }
        let (suffix_in, suffix_owners, suffix_ex) = tier(&|r| r.len() > want.len() && r.ends_with(want));
        if suffix_in.is_empty() && suffix_owners.is_empty() && suffix_ex > 0 {
            return Err(Resolution::OutOfScope { reason: format!("the only analysed files ending with {shown} are excluded by [trace] exclude") });
        }
        Ok((suffix_in, suffix_owners, "ends with"))
    }

    /// The function left out of the measurement a claim may name, among the
    /// in-scope files of the tier its path selects (ownership contract R1).
    fn withheld(&self, claim: &str) -> Option<&'a butterfly_model::UnmeasuredFunction> {
        let (path, symbol) = split_claim(claim)?;
        let want = normalise(Path::new(path)).filter(|w| !w.is_empty())?;
        let (files, owners, _) = self.select(&want).ok()?;
        let paths: BTreeSet<&str> = files.iter().filter_map(|&id| self.ev.files.iter().find(|f| f.id == id)).map(|f| f.path.as_str()).collect();
        butterfly_model::claimcheck::possible_owner(self.ev, symbol, &|p| paths.contains(p) || owners.iter().any(|o| o == p))
    }

    /// §7.2: the exact path first; failing any file at that exact path, the
    /// files whose path ends with it, component by component and in that
    /// direction only. One function is resolved; more is ambiguous. Code
    /// under `[trace] exclude` implements nothing: a claim that can only land
    /// there is out of scope, and an excluded file is never a candidate
    /// beside the project's own.
    fn resolve(&self, claim: &str) -> Resolution {
        let Some((path, symbol)) = split_claim(claim) else {
            return Resolution::Unresolved { reason: format!("{claim:?} is not written as path::symbol") };
        };
        let Some(want) = normalise(Path::new(path)).filter(|w| !w.is_empty()) else {
            return Resolution::Unresolved { reason: format!("{path:?} is not a path under the source root") };
        };
        let shown = want.join("/");
        let (files, how) = match self.select(&want) {
            Ok((files, _, how)) => (files, how),
            Err(r) => return r,
        };
        if files.is_empty() {
            return Resolution::Unresolved { reason: format!("no analysed file is or ends with {shown}") };
        }
        let mut hits: Vec<Place> = Vec::new();
        for (first, ids) in &self.places {
            let matched = ids.iter().filter_map(|&id| self.function(id)).any(|f| files.contains(&f.file_id) && symbol_matches(&f.name, symbol));
            if matched {
                if let Some(p) = self.place(*first) {
                    hits.push(p);
                }
            }
        }
        match hits.len() {
            0 => Resolution::Unresolved { reason: format!("no function {symbol} in the analysed file that {how} {shown}") },
            1 => Resolution::Resolved { place: hits.remove(0) },
            _ => Resolution::Ambiguous { candidates: hits },
        }
    }
}

/// How an item names a function: its file and its name, with the
/// evidence's `file.c:` prefix on a file-scoped static dropped when the file
/// already says it.
pub(crate) fn item_name(file: &str, function: &str) -> String {
    let base = file.rsplit('/').next().unwrap_or(file);
    let name = function.strip_prefix(base).and_then(|r| r.strip_prefix(':')).filter(|r| !r.starts_with(':')).unwrap_or(function);
    format!("{file}::{name}")
}

/// How a place is written in a reason or an export: a whole function as
/// `file::function`, lines inside one as `file:line`.
pub(crate) fn place_name(p: &Place) -> String {
    if p.whole {
        item_name(&p.file, &p.function)
    } else {
        format!("{}:{}", p.file, p.lines.0)
    }
}

/// The prefix of an unresolved claim that may name a function left out of
/// the measurement: not checked, never missing code.
const LEFT_OUT: &str = "may name code the measurement left out: ";

/// The prefix of a claim of evidence that records no source root and fits
/// several, under which the claim names different code: not checked, never
/// missing code (ownership contract draft 4.1, L).
const ROOT_UNAVAILABLE: &str = "root-unavailable: ";

/// The source root the evidence identifies, as saved: the one ingest
/// recorded, or for evidence that records none, the only one its labels fit
/// ([`RootFrom::of`], the decision claims takes too).
pub fn evidence_root(ev: &Evidence) -> Option<PathBuf> {
    if let Some(r) = ev.provenance.source_root.as_deref() {
        return Some(PathBuf::from(r));
    }
    match RootFrom::of(ev) {
        RootFrom::Known(Some(c)) => Some(PathBuf::from(butterfly_model::claimcheck::root_path(&c))),
        _ => None,
    }
}

/// The configuration's source root against the root the evidence
/// identifies (draft 4.1, Q): `Some((ours, theirs))` when the configuration
/// names another folder. It names the saved root when, as written or
/// resolved now, it is that root; the saved root itself is never resolved
/// again, so no change on disk since ingest -- a link in its place or in
/// place of a folder above it -- moves it (reviews of 51e3c49, a96be5b).
pub fn source_root_conflict(cfg: &Config, ev: &Evidence) -> Option<(PathBuf, PathBuf)> {
    let theirs = evidence_root(ev)?;
    let written = lexical(&cfg.source_root);
    let resolved = cfg.source_root.canonicalize().ok();
    let named = cfg.source_root_named.as_deref().map(lexical);
    let same = written == theirs || resolved.as_ref() == Some(&theirs) || named.as_ref() == Some(&theirs);
    (!same).then(|| (resolved.unwrap_or(written), theirs))
}

/// What a resolution names, whatever root its places are shown from.
fn named(r: &Resolution) -> (u8, Vec<usize>, bool) {
    match r {
        Resolution::Resolved { place } => (0, vec![place.function_id], false),
        Resolution::Ambiguous { candidates } => {
            let mut ids: Vec<usize> = candidates.iter().map(|p| p.function_id).collect();
            ids.sort_unstable();
            (1, ids, false)
        }
        Resolution::Unresolved { reason } => (2, vec![], reason.starts_with(LEFT_OUT)),
        Resolution::OutOfScope { .. } => (3, vec![], false),
    }
}

/// Why a disputed link credits nothing: the prefix the other passes look for.
const DISPUTED: &str = "disputed: its claim and its implements tags name different code (TR-K-03)";

/// Decide the code obligations from `ev`.
///
/// `Err` only when the source root cannot be found on this machine: then no
/// file can be placed under it, and saying so is better than resolving
/// nothing in silence.
pub fn analyse(cfg: &Config, set: &Set, ev: &Evidence) -> Result<Code, String> {
    let canon = cfg.source_root.canonicalize().map_err(|e| format!("[trace] source_root {}: {e}", cfg.source_root.display()))?;
    // one root for claims and trace, whoever asks for the analysis
    if let Some((ours, theirs)) = source_root_conflict(cfg, ev) {
        return Err(format!(
            "[trace] source_root is {}, but the evidence's source root is {}: claims would be read against other files than the ones measured",
            ours.display(),
            theirs.display()
        ));
    }
    let absolute = lexical(&cfg.source_root);
    let mut roots = vec![canon];
    if absolute != roots[0] {
        roots.push(absolute);
    }
    // files are placed under the root the evidence identifies, as saved;
    // only evidence that identifies none is placed under the configuration's
    if let Some(saved) = evidence_root(ev) {
        roots = vec![saved];
    }
    let idx = Index::new(cfg, ev, &roots);
    // evidence that records no source root and fits several: each of them
    // is read too, and a claim decided only where they agree (draft 4.1, L)
    let plausible = match RootFrom::of(ev) {
        RootFrom::Plausible(v) => v,
        RootFrom::Known(_) => vec![],
    };
    let others: Vec<Index> = plausible.iter().map(|c| PathBuf::from(butterfly_model::claimcheck::root_path(c))).map(|p| Index::new(cfg, ev, &[p])).collect();
    let decide = |ix: &Index, claim: &str| {
        let mut resolution = ix.resolve(claim);
        // a function the measurement left out may be the one, in the
        // tier and scope the claim's path selects: the claim is not
        // missing code and credits no measured function it also matches;
        // the requirement is decided not checked below (ownership
        // contract R1, R12)
        if !matches!(resolution, Resolution::OutOfScope { .. }) {
            if let Some(u) = ix.withheld(claim) {
                resolution = Resolution::Unresolved { reason: format!("{LEFT_OUT}{} is in the program, and left out of the measurement: {}", u.name, u.reason) };
            }
        }
        resolution
    };
    let mut code = Code::default();

    // ---- claims ----
    for r in set.records.iter().filter(|r| r.class != Class::Retired && r.kind.is_some_and(Kind::is_requirement)) {
        for claim in &r.code_claims {
            let mut resolution = decide(&idx, claim);
            if others.iter().any(|o| named(&decide(o, claim)) != named(&resolution)) {
                resolution = Resolution::Unresolved { reason: format!("{ROOT_UNAVAILABLE}{}", butterfly_model::claimcheck::root_unavailable(&plausible)) };
            }
            match &resolution {
                Resolution::Unresolved { reason } if reason.starts_with(LEFT_OUT) || reason.starts_with(ROOT_UNAVAILABLE) => {}
                Resolution::Unresolved { reason } => {
                    code.findings.push(Finding::error("TR-K-01", format!("{}: claim {claim} is unresolved: {reason}", r.id)).on(&r.id).at(&r.file, r.line))
                }
                Resolution::Ambiguous { candidates } => {
                    let names: Vec<String> = candidates.iter().map(|p| format!("{} (line {})", place_name(p), p.lines.0)).collect();
                    code.findings
                        .push(Finding::error("TR-K-02", format!("{}: claim {claim} is ambiguous, and credits none of {}", r.id, names.join(", "))).on(&r.id).at(&r.file, r.line))
                }
                Resolution::OutOfScope { reason } => {
                    code.findings.push(Finding::error("TR-K-07", format!("{}: claim {claim} names code that implements nothing: {reason}", r.id)).on(&r.id).at(&r.file, r.line))
                }
                Resolution::Resolved { .. } => {}
            }
            code.edges.push(Edge {
                role: Role::Implements,
                requirement: r.id.clone(),
                source: Source::Yaml { claim: claim.clone(), file: r.file.clone(), line: r.line },
                resolution,
                no_credit: None,
            });
        }
    }

    // ---- tags: the comments of the source the evidence embeds ----
    let patterns: Vec<(Role, &String)> = cfg.tags.implements.iter().map(|p| (Role::Implements, p)).chain(cfg.tags.verifies.iter().map(|p| (Role::Verifies, p))).collect();
    let regexes: Vec<Regex> = patterns.iter().map(|(_, p)| Regex::new(p).expect("validated when the configuration was read")).collect();
    for file in &ev.files {
        let Some(groups) = idx.by_file.get(&file.id) else { continue }; // no function in it
        let (rel, excluded) = match idx.scope_of(file.id) {
            Scope::In(r) => (r.join("/"), false),
            Scope::Excluded(r) => (r.join("/"), true),
            Scope::Outside => continue,
        };
        // What is a comment depends on how the file was compiled, which the
        // evidence does not say: it is read every way, and a tag counts
        // where all agree.
        let read = comments::read(&file.text, &regexes);
        let headers: Vec<Option<(u32, u32)>> = groups.iter().map(|&g| header(&read.blocks, idx.first(g).line_start, cfg.tags.lookback)).collect();
        for tag in &read.tags {
            let (role, pattern) = patterns[tag.pattern];
            let resolutions = match idx.place_tag(groups, &headers, tag.line, tag.col) {
                Placed::Nowhere => continue,
                // an implements tag in excluded code implements nothing; a
                // verifies tag there is a test citing what it verifies
                _ if excluded && role == Role::Implements => vec![Resolution::OutOfScope { reason: format!("{rel} is excluded by [trace] exclude") }],
                Placed::In(places) => places.into_iter().map(|place| Resolution::Resolved { place }).collect(),
                Placed::Ambiguous(candidates) => vec![Resolution::Ambiguous { candidates }],
            };
            for resolution in resolutions {
                code.edges.push(Edge {
                    role,
                    requirement: tag.id.clone(),
                    source: Source::Tag { pattern: pattern.clone(), file: rel.clone(), line: tag.line },
                    resolution,
                    no_credit: None,
                });
            }
        }
        // a tag only some readings find is not counted, and is reported
        for (tag, without) in &read.disputed {
            let (role, _) = patterns[tag.pattern];
            if excluded && role == Role::Implements {
                continue;
            }
            let names: BTreeSet<String> = match idx.place_tag(groups, &headers, tag.line, tag.col) {
                Placed::Nowhere => continue,
                Placed::In(places) | Placed::Ambiguous(places) => places.iter().map(|p| item_name(&p.file, &p.function)).collect(),
            };
            code.findings.push(
                Finding::warning(
                    "TR-K-08",
                    format!(
                        "the {} tag naming {} is not counted for {}: the evidence does not record how that code was compiled, and the tag is not in a comment when the file is read as {without}",
                        if role == Role::Implements { "implements" } else { "verifies" },
                        tag.id,
                        names.into_iter().collect::<Vec<_>>().join(", ")
                    ),
                )
                .at(&rel, tag.line as usize),
            );
        }
    }
    // the same link found twice -- one tag on a line two patterns both match
    // is two edges, each with its pattern; this drops only exact repeats
    let mut seen = BTreeSet::new();
    code.edges.retain(|e| seen.insert(format!("{e:?}")));

    // ---- what each tag names, and what each edge can credit ----
    // one tag placed on several functions (a closure and the function it lies
    // in, instances of one generic) is one tag: what it names is said once
    let mut named: BTreeSet<(&str, String, String, usize)> = BTreeSet::new();
    for e in code.edges.iter_mut() {
        let role = match e.role {
            Role::Implements => "implements",
            Role::Verifies => "verifies",
        };
        if let Source::Tag { file, line, .. } = &e.source {
            let at = (file.clone(), *line as usize);
            if let Resolution::Ambiguous { candidates } = &e.resolution {
                let names: Vec<String> = candidates.iter().map(place_name).collect();
                let blind = candidates.iter().any(|p| idx.function(p.function_id).is_some_and(|f| f.col_start.is_none() || f.col_end.is_none()));
                code.findings.push(
                    Finding::error(
                        "TR-K-02",
                        format!(
                            "an {role} tag naming {} is ambiguous: it may belong to {}, and the evidence shows none of them to lie within another{}; it credits none of them",
                            e.requirement,
                            names.join(" or "),
                            if blind { " (it records no columns that would place the tag)" } else { "" }
                        ),
                    )
                    .at(&at.0, at.1),
                );
            }
            match &e.resolution {
                Resolution::OutOfScope { reason } => {
                    code.findings.push(Finding::warning("TR-K-07", format!("an {role} tag naming {} implements nothing: {reason}", e.requirement)).at(&at.0, at.1))
                }
                _ if !named.insert((role, e.requirement.clone(), at.0.clone(), at.1)) => {}
                _ => match set.get(&e.requirement) {
                    None => code.findings.push(Finding::error("TR-K-05", format!("an {role} tag names {}, which no record defines", e.requirement)).at(&at.0, at.1)),
                    Some(t) if !t.kind.is_some_and(Kind::is_requirement) => code
                        .findings
                        .push(Finding::error("TR-L-02", format!("an {role} tag names {}, which is not a requirement", e.requirement)).on(&e.requirement).at(&at.0, at.1)),
                    Some(t) if t.class == Class::Retired => code.findings.push(
                        Finding::error("TR-K-04", format!("an {role} tag names {}, which is retired ({})", e.requirement, t.status.as_deref().unwrap_or("")))
                            .on(&e.requirement)
                            .at(&at.0, at.1),
                    ),
                    Some(_) => {}
                },
            }
        }
        if e.place().is_some() {
            e.no_credit = match set.get(&e.requirement) {
                None => Some("it names no defined requirement".into()),
                Some(t) if !t.kind.is_some_and(Kind::is_requirement) => Some(format!("{} is not a requirement", t.id)),
                Some(t) if t.class == Class::Retired => Some(format!("{} is retired", t.id)),
                Some(_) => None,
            };
        }
    }
    // disputes, and code_link = both: per requirement, over the implements
    // edges still able to credit
    let requirements: BTreeSet<String> = code.edges.iter().filter(|e| e.role == Role::Implements).map(|e| e.requirement.clone()).collect();
    for req in &requirements {
        let live = |e: &Edge, yaml: bool| {
            e.role == Role::Implements && e.requirement == *req && e.no_credit.is_none() && e.place().is_some() && matches!(e.source, Source::Yaml { .. }) == yaml
        };
        let claims: Vec<Place> = code.edges.iter().filter(|e| live(e, true)).filter_map(|e| e.place().cloned()).collect();
        let tags: Vec<Place> = code.edges.iter().filter(|e| live(e, false)).filter_map(|e| e.place().cloned()).collect();
        let disputed = !claims.is_empty() && !tags.is_empty() && !tags.iter().any(|t| claims.iter().any(|c| idx.agree(t, c)));
        // said of every requirement disputed, at whatever level: a claim on
        // a high-level or a system requirement is resolved like any other
        if let (true, Some(r)) = (disputed, set.get(req)) {
            let shown = |ps: &[Place]| ps.iter().map(place_name).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>().join(", ");
            code.findings.push(
                Finding::error("TR-K-03", format!("{}: its claim names {}, but its implements tags are only at {}", r.id, shown(&claims), shown(&tags)))
                    .on(&r.id)
                    .at(&r.file, r.line),
            );
        }
        for e in code.edges.iter_mut() {
            let yaml = matches!(e.source, Source::Yaml { .. });
            if !live(e, yaml) {
                continue;
            }
            let p = e.place().cloned().expect("live edges are resolved");
            e.no_credit = if disputed {
                Some(DISPUTED.into())
            } else if cfg.code_link == CodeLink::Both && yaml && !tags.iter().any(|t| idx.on(t, &p)) {
                Some("code_link = both: no implements tag is on it".into())
            } else if cfg.code_link == CodeLink::Both && !yaml && !claims.iter().any(|c| idx.on(&p, c)) {
                Some("code_link = both: no claim names this code".into())
            } else {
                None
            };
        }
    }

    // ---- O-LLR-CODE ----
    for r in set.records.iter().filter(|r| r.kind == Some(Kind::LowLevel) && r.class != Class::Retired) {
        let decided = llr_code(cfg, r, &code.edges, ev);
        code.llr.insert(r.id.clone(), decided);
    }

    // ---- O-CODE-REQ, over the analysed functions (§11.1) ----
    let (mut open, mut in_scope, mut outside, mut excluded) = (0usize, 0usize, 0usize, 0usize);
    let mut names: BTreeMap<String, usize> = BTreeMap::new();
    for (first, _) in &idx.places {
        let Some(f) = idx.function(*first) else { continue };
        let (item, outcome) = match (idx.scope_of(f.file_id), idx.place(*first)) {
            (Scope::In(_), Some(place)) => {
                in_scope += 1;
                let decided = code_req(set, &code.edges, &place);
                if decided.0 == Outcome::Gap {
                    open += 1;
                }
                (item_name(&place.file, &place.function), decided)
            }
            (Scope::Excluded(_), Some(place)) => {
                excluded += 1;
                (item_name(&place.file, &place.function), (Outcome::NotApplicable, "excluded by [trace] exclude".to_string()))
            }
            _ => {
                outside += 1;
                let shown = ev.files.iter().find(|x| x.id == f.file_id).map_or_else(|| f.name.clone(), |x| item_name(&x.display, &f.name));
                (shown, (Outcome::NotApplicable, "outside the source root".to_string()))
            }
        };
        // two functions of one name in one file: told apart by their line,
        // and on one line by their column, or failing that their order
        let n = names.entry(item.clone()).or_default();
        *n += 1;
        let k = *n;
        let mut item = if k == 1 { item } else { format!("{item}@{}", f.line_start) };
        if code.by_item.contains_key(&item) {
            item = match f.col_start {
                Some(c) => format!("{item}:{c}"),
                None => format!("{item}#{k}"),
            };
        }
        if code.by_item.contains_key(&item) {
            item = format!("{item}#{k}");
        }
        let scope = match idx.scope_of(f.file_id) {
            Scope::In(_) => CodeScope::In,
            Scope::Excluded(_) => CodeScope::Excluded,
            Scope::Outside => CodeScope::Outside,
        };
        code.items.push(FunctionItem {
            item: item.clone(),
            function_id: *first,
            file_id: f.file_id,
            file: idx.scope_of(f.file_id).rel().map(|r| r.join("/")),
            scope,
            lines: (f.line_start, f.line_end),
        });
        code.by_item.insert(item.clone(), code.functions.len());
        code.functions.push((item, outcome.0, outcome.1));
    }
    if in_scope == 0 {
        let why = if idx.places.is_empty() {
            "the evidence holds no analysed function at all, so nothing in it can be checked against these records".to_string()
        } else {
            format!(
                "{outside} lie outside the source root {} and {excluded} are excluded by [trace] exclude. \
                 The evidence describes other sources, or source_root or exclude is wrong; nothing in it can be checked against these records",
                cfg.source_root.display()
            )
        };
        code.findings.push(Finding::error("TR-K-06", format!("no analysed function is the project's code: {why}")));
    }
    if open > 0 {
        code.findings.push(Finding::warning("TR-U-03", format!("{open} of {in_scope} analysed functions implement no requirement")));
    }
    Ok(code)
}

/// `O-LLR-CODE` for the LLR `r` (§7.3), from its implements edges as
/// [`analyse`] marked them. A dispute is said there, of every requirement.
fn llr_code(cfg: &Config, r: &Record, edges: &[Edge], ev: &Evidence) -> (Outcome, String) {
    let mine: Vec<&Edge> = edges.iter().filter(|e| e.role == Role::Implements && e.requirement == r.id).collect();
    let shown = |es: &[&&Edge]| es.iter().filter_map(|e| e.place()).map(place_name).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>().join(", ");
    let yaml = |e: &&&Edge| matches!(e.source, Source::Yaml { .. });

    if mine.iter().any(|e| e.no_credit.as_deref() == Some(DISPUTED)) {
        let claims: Vec<&&Edge> = mine.iter().filter(|e| e.no_credit.as_deref() == Some(DISPUTED)).filter(yaml).collect();
        let tags: Vec<&&Edge> = mine.iter().filter(|e| e.no_credit.as_deref() == Some(DISPUTED)).filter(|e| !yaml(e)).collect();
        return (Outcome::Gap, format!("claim and tag disagree: claim {}, tag {}", shown(&claims), shown(&tags)));
    }
    let credited: Vec<&&Edge> = mine.iter().filter(|e| e.place().is_some() && e.no_credit.is_none()).collect();
    if !credited.is_empty() {
        let claims: Vec<&&Edge> = credited.iter().copied().filter(yaml).collect();
        let tags: Vec<&&Edge> = credited.iter().copied().filter(|e| !yaml(e)).collect();
        return match cfg.code_link {
            CodeLink::Both => (Outcome::Satisfied, format!("by claim and tag at {}", shown(&claims))),
            CodeLink::Either if !claims.is_empty() => (Outcome::Satisfied, format!("by claim {}", shown(&claims))),
            CodeLink::Either => (Outcome::Satisfied, format!("by tag at {}", shown(&tags))),
        };
    }
    // its code is, or may be, a function the measurement left out (its tag
    // there, or a claim of one): not checked, never "no code" (review of
    // a147880, P2-1)
    let tagged = ev.provenance.unmeasured_functions.iter().find(|u| u.requirements.contains(&r.id));
    if let Some(u) = tagged {
        return (Outcome::NotChecked, format!("not measured: its code is, or may be, {}, which the measurement left out ({})", u.name, u.reason));
    }
    let claimed = mine.iter().find_map(|e| match (&e.source, &e.resolution) {
        (Source::Yaml { .. }, Resolution::Unresolved { reason }) => reason.strip_prefix(LEFT_OUT),
        _ => None,
    });
    if let Some(why) = claimed {
        return (Outcome::NotChecked, format!("not measured: its code may be a function the measurement left out ({why})"));
    }
    let unplaced = mine.iter().find_map(|e| match (&e.source, &e.resolution) {
        (Source::Yaml { .. }, Resolution::Unresolved { reason }) => reason.strip_prefix(ROOT_UNAVAILABLE),
        _ => None,
    });
    if let Some(why) = unplaced {
        return (Outcome::NotChecked, format!("not checked: {why}"));
    }
    let mut why: Vec<String> = Vec::new();
    for e in &mine {
        let what = match &e.source {
            Source::Yaml { claim, .. } => format!("claim {claim}"),
            Source::Tag { file, line, .. } => format!("tag at {file}:{line}"),
        };
        match (&e.resolution, &e.no_credit) {
            (Resolution::Unresolved { .. }, _) => why.push(format!("{what} unresolved")),
            (Resolution::Ambiguous { .. }, _) => why.push(format!("{what} ambiguous")),
            (Resolution::OutOfScope { reason }, _) => why.push(format!("{what} out of scope: {reason}")),
            (Resolution::Resolved { .. }, Some(w)) => why.push(format!("{what}: {w}")),
            (Resolution::Resolved { .. }, None) => {}
        }
    }
    if why.is_empty() {
        (Outcome::Gap, "no claim or implements tag names it".to_string())
    } else {
        (Outcome::Gap, why.into_iter().collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>().join("; "))
    }
}

/// `O-CODE-REQ` for the function at `at`: an implements edge on it, able to
/// credit, to an active low-level requirement. A tag in a closure is placed
/// on the closure and on the function it lies within, so its edges are that
/// function's own; a tag merely on a line it shares with another is on
/// neither.
fn code_req(set: &Set, edges: &[Edge], at: &Place) -> (Outcome, String) {
    let mut active = BTreeSet::new();
    let mut other = BTreeSet::new();
    for e in edges.iter().filter(|e| e.role == Role::Implements && e.place().is_some_and(|p| p.function_id == at.function_id)) {
        if let Some(w) = &e.no_credit {
            other.insert(format!("{} ({w})", e.requirement));
            continue;
        }
        match set.get(&e.requirement) {
            Some(r) if r.kind == Some(Kind::LowLevel) && r.class == Class::Active => {
                active.insert(e.requirement.clone());
            }
            Some(r) if r.kind == Some(Kind::LowLevel) => {
                other.insert(format!("{} ({})", e.requirement, r.status.as_deref().unwrap_or("no status")));
            }
            Some(r) => {
                other.insert(format!("{} (not a low-level requirement)", r.id));
            }
            None => {
                other.insert(format!("{} (not defined)", e.requirement));
            }
        }
    }
    if !active.is_empty() {
        return (Outcome::Satisfied, format!("implements {}", active.into_iter().collect::<Vec<_>>().join(", ")));
    }
    if other.is_empty() {
        (Outcome::Gap, "implements no requirement".to_string())
    } else {
        (Outcome::Gap, format!("implements no active low-level requirement: {}", other.into_iter().collect::<Vec<_>>().join(", ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claims_split_at_the_first_double_colon() {
        assert_eq!(split_claim("src/a.cpp::ns::f"), Some(("src/a.cpp", "ns::f")));
        assert_eq!(split_claim("::f"), None);
        assert_eq!(split_claim("a.c::"), None);
        assert_eq!(split_claim("a.c:f"), None);
    }

    #[test]
    fn a_static_matches_only_in_the_evidences_own_spelling() {
        assert!(symbol_matches("limits.c:band_of", "band_of"));
        assert!(symbol_matches("band_of", "band_of"));
        assert!(!symbol_matches("ns::band_of", "band_of"));
        assert!(!symbol_matches("a:b:band_of", "band_of"));
    }

    #[test]
    fn an_item_drops_the_static_prefix_the_file_already_states() {
        assert_eq!(item_name("src/tests.c", "tests.c:t_clamp"), "src/tests.c::t_clamp");
        assert_eq!(item_name("src/limits.c", "clamp_alt"), "src/limits.c::clamp_alt");
        assert_eq!(item_name("src/a.cpp", "a.cpp::ns::f"), "src/a.cpp::a.cpp::ns::f", "only the one-colon static form");
        assert_eq!(item_name("src/a.c", "b.c:f"), "src/a.c::b.c:f", "only the file's own name");
    }

    fn func(name: &str, lines: (u32, u32), cols: Option<(u32, u32)>) -> Function {
        Function { name: name.into(), line_start: lines.0, line_end: lines.1, col_start: cols.map(|c| c.0), col_end: cols.map(|c| c.1), ..Default::default() }
    }

    #[test]
    fn one_item_is_one_name_at_one_place() {
        let c = Some((27, 38));
        // one function compiled twice
        assert_eq!(declaration(&func("id", (1, 1), None)), declaration(&func("id", (1, 1), None)));
        assert_eq!(declaration(&func("largest::<i32>", (3, 9), c)), declaration(&func("largest::<i32>", (3, 9), c)));
        // distinct names are distinct items, wherever they are
        for (a, b) in [
            ("int max_of<int>(int, int)", "double max_of<double>(double, double)"),
            ("int f<1>()", "int f<2>()"),
            ("f(int)", "f(double)"),
            ("f", "g"),
            ("largest::<i32>", "largest::<u64>"),
        ] {
            assert_ne!(declaration(&func(a, (1, 1), c)), declaration(&func(b, (1, 1), c)), "{a} and {b}");
        }
    }

    #[test]
    fn a_position_on_a_boundary_line_without_columns_may_be_on_either_side() {
        let f = func("f", (2, 4), None);
        assert_eq!(inside(&f, 3, 1), Some(Inside::Yes));
        assert_eq!(inside(&f, 2, 30), Some(Inside::Maybe));
        assert_eq!(inside(&f, 4, 1), Some(Inside::Maybe));
        assert_eq!(inside(&f, 5, 1), None);
        let f = func("f", (2, 4), Some((12, 2)));
        assert_eq!(inside(&f, 2, 30), Some(Inside::Yes));
        assert_eq!(inside(&f, 2, 3), None, "before its start");
        assert_eq!(inside(&f, 4, 5), None, "after its end");
    }

    #[test]
    fn a_header_runs_up_over_comments_and_directives_and_stops_at_code() {
        let text: Vec<String> = ["int x = 1;", "/* @satisfies LLR-1 */", "#ifdef A", "", "// more", "int f(void) {", "}"].iter().map(|s| s.to_string()).collect();
        let blocks = comments::read(&text, &[]).blocks;
        assert_eq!(header(&blocks, 6, 30), Some((2, 5)));
        assert_eq!(header(&blocks, 6, 2), Some((4, 5)), "at most lookback lines");
        assert_eq!(header(&blocks, 1, 30), None);
    }

    #[test]
    fn paths_are_normalised_and_may_not_climb_out() {
        assert_eq!(normalise(Path::new("./src/../src/a.c")), Some(vec!["src".to_string(), "a.c".to_string()]));
        assert_eq!(normalise(Path::new("../a.c")), None);
    }
}

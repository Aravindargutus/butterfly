// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Contract 3, code: what links a requirement to the code in the evidence
//! (§7), and the two obligations decided from it, `O-LLR-CODE` and
//! `O-CODE-REQ`.
//!
//! Two sources say which code implements which requirement:
//! - **claims**: `traceability.code` in a record, `path::symbol`, resolved
//!   by this module's own exact resolver (§7.2). `butterfly claims` keeps
//!   its own resolver and output, which has no source root and asks a path
//!   to name one file; nothing here calls it, because a resolver that may
//!   return several functions for one claim (overloads in one file) is fit
//!   for reporting disagreements and not for giving credit;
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
//! the requirement it verifies, kept for the results cross-check. Nor does
//! an implements tag whose text a verifies pattern matches too (`TR-K-10`).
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
//! - `TR-K-09`, a warning: a tag in an arm of a conditional group (`#if`,
//!   `#ifdef`, `#else` ...) that holds no code the build instrumented. The
//!   text does not say which arm the preprocessor kept, and only code
//!   compiled from an arm shows that it was; a tag in one that shows none
//!   may be compiled out, and is kept, shown, and credits nothing. So is a
//!   header tag in an arm the function lies outside, in another arm of the
//!   group or after it: an arm with code shows that some unit compiled it,
//!   not that the unit compiling the function did (a header two units
//!   compile, one each way), so the build may compile the function without
//!   it, in every copy;
//! - `TR-K-10`, a warning: an implements tag whose text a verifies pattern
//!   matches too (`implements = ['(LLR-[0-9]+)']` takes the ID of every
//!   `@verifies LLR-1`). It may be a test citing the requirement, so it is
//!   kept, shown, and credits nothing; the verifies tag stands. Two tags
//!   written apart, one of each role, are both counted;
//! - `TR-K-11`, a warning: a tag the text does not show to be the
//!   function's it stands in -- in a macro invocation's arguments, before
//!   another declaration ends, or where whether it is in the body is not
//!   established. It is kept, shown on each such function, and credits
//!   nothing; what it names is checked as any tag's is, as is what a tag on
//!   no function names;
//! - `TR-K-06`, evidence none of whose functions is the project's code. A
//!   function outside the source root, or excluded, is *not applicable* to
//!   `O-CODE-REQ` (an inlined system header, a test harness), so with every
//!   function so -- a wrong `source_root` or `exclude`, another project's
//!   evidence, or evidence with no function at all -- the obligation would
//!   pass with nothing checked.

use crate::config::{CodeLink, Config};
use crate::finding::Finding;
use crate::model::{Class, Kind, Obligation, Outcome};
use crate::records::{Record, Set};
use butterfly_model::comments;
use butterfly_model::limits::{self, Limits};
use butterfly_model::nesting::within;
use butterfly_model::placement::{self, both_roles, header};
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
    Tag { pattern: String, file: String, line: u32, column: u32 },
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
/// written and, failing that, as both resolve on this machine. `None` when
/// it lies outside the root.
fn relative_abs(p: &Path, roots: &[PathBuf]) -> Option<Vec<String>> {
    for r in roots {
        if let Ok(rel) = p.strip_prefix(r) {
            return normalise(rel);
        }
    }
    let canon = p.canonicalize().ok()?;
    roots.iter().find_map(|r| canon.strip_prefix(r).ok().and_then(normalise))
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
    // as written: a file's name may begin or end with a space, and one
    // trimmed away is another file's (the tag re-review of c6d2957)
    let i = c.find("::")?;
    let (p, s) = (&c[..i], &c[i + 2..]);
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
/// and the same name in the source. That is one function compiled more
/// than once: an inline function in several units, or one generic instance
/// in several crates. A file-scoped static a header defines, compiled into
/// two units, llvm-cov names after each unit (`on.c:f`, `off.c:f`): one
/// declaration still, and a tag in it credits it only where every copy
/// holds the tag (the tag re-review of c6d2957).
///
/// Nothing weaker establishes a shared definition (#22). A template's
/// instances, and the explicit specializations or overloads that one macro
/// writes, all share one place and differ only in their names, so each of
/// them is an item of its own. They do share their source text, and a tag
/// in that text is in each of them (see [`butterfly_model::nesting::colocated`]).
type Declaration = (usize, u32, u32, Option<u32>, Option<u32>, String);

fn declaration(f: &Function) -> Declaration {
    (f.file_id, f.line_start, f.line_end, f.col_start, f.col_end, source_name(&f.name).to_string())
}

/// A function's name as its source declares it: without the unit llvm-cov
/// names before a file-scoped static's (`on.c:f`, `C:\w\on.c:f`,
/// `on.cpp:ns::f`). That unit is a file's path and ends at the last single
/// `:` before the name's first `::`: a C++ or Rust path (`ns::f`,
/// `f::{closure#0}`) has none before its first `::`, and a `:` after it is
/// the name's own -- the character `':'` in a Rust instance
/// `probe::scale::<u8, ':'>`, which is another instance than
/// `probe::scale::<u32, ':'>` (the tag review of 5c91c6e).
fn source_name(name: &str) -> &str {
    let b = name.as_bytes();
    let path = name.find("::").unwrap_or(b.len());
    let single = (1..path).rev().find(|&i| b[i] == b':' && b[i - 1] != b':');
    match single {
        Some(i) if i + 1 < b.len() => &name[i + 1..],
        _ => name,
    }
}

/// Where a tag stands (§7.3), as the engine names functions.
enum Placed {
    /// In no function, and above none: it names nothing.
    Nowhere,
    /// The places it is on: one function, or a function and those it lies
    /// within.
    In(Vec<Place>),
    /// The functions it may be in, none of them within another.
    Ambiguous(Vec<Place>),
    /// The functions it stands in the code, header or declaration of, each
    /// with why it is not shown to be on it ([`placement::Placed::Withheld`]).
    Withheld(Vec<(Place, String)>),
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
    /// A declaration's first function id to its index in `places`.
    group_of: HashMap<usize, usize>,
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
        let group_of = places.iter().enumerate().map(|(i, p)| (p.0, i)).collect();
        Index { ev, scope, places, by_file, at, group_of }
    }

    /// Every copy of the declaration whose first function id is `first`.
    fn copies(&self, first: usize) -> &[usize] {
        self.group_of.get(&first).map_or(&[], |&g| self.places[g].1.as_slice())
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
    fn place_tag(&self, read: &comments::Read, groups: &[usize], headers: &[Option<(u32, u32)>], line: u32, col: u32) -> Placed {
        let fns: Vec<&Function> = groups.iter().map(|&g| self.first(g)).collect();
        let whole = |k: usize| self.place(self.places[groups[k]].0);
        match placement::place_tag(read, &fns, headers, line, col) {
            placement::Placed::Nowhere => Placed::Nowhere,
            placement::Placed::Ambiguous(ks) => Placed::Ambiguous(ks.into_iter().filter_map(whole).collect()),
            placement::Placed::In(ks) => {
                Placed::In(ks.into_iter().filter_map(|(k, on_whole)| whole(k).map(|p| if on_whole { p } else { Place { lines: (line, line), whole: false, ..p } })).collect())
            }
            placement::Placed::Withheld(ws) => Placed::Withheld(ws.into_iter().filter_map(|(k, why)| whole(k).map(|p| (p, why))).collect()),
        }
    }

    /// The place of the function `first`, when its file is under the root.
    fn place(&self, first: usize) -> Option<Place> {
        let f = self.function(first)?;
        let file = self.scope_of(f.file_id).rel()?.join("/");
        Some(Place { file, function: f.name.clone(), function_id: first, lines: (f.line_start, f.line_end), whole: true })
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
        let files_where = |pred: &dyn Fn(&Vec<String>) -> bool| -> (BTreeSet<usize>, BTreeSet<usize>) {
            let (mut inside, mut excluded) = (BTreeSet::new(), BTreeSet::new());
            for (&id, s) in &self.scope {
                match s {
                    Scope::In(r) if pred(r) => {
                        inside.insert(id);
                    }
                    Scope::Excluded(r) if pred(r) => {
                        excluded.insert(id);
                    }
                    _ => {}
                }
            }
            (inside, excluded)
        };
        let shown = want.join("/");
        let (exact_in, exact_ex) = files_where(&|r| *r == want);
        let (files, how) = if !exact_in.is_empty() {
            (exact_in, "is")
        } else if !exact_ex.is_empty() {
            return Resolution::OutOfScope { reason: format!("{shown} is excluded by [trace] exclude") };
        } else {
            let (suffix_in, suffix_ex) = files_where(&|r| r.len() > want.len() && r.ends_with(&want));
            if suffix_in.is_empty() && !suffix_ex.is_empty() {
                return Resolution::OutOfScope { reason: format!("the only analysed files ending with {shown} are excluded by [trace] exclude") };
            }
            (suffix_in, "ends with")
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

/// Why a disputed link credits nothing: the prefix the other passes look for.
const DISPUTED: &str = "disputed: its claim and its implements tags name different code (TR-K-03)";

/// Decide the code obligations from `ev`.
///
/// `Err` only when the source root cannot be found on this machine: then no
/// file can be placed under it, and saying so is better than resolving
/// nothing in silence.
pub fn analyse(cfg: &Config, set: &Set, ev: &Evidence) -> Result<Code, String> {
    let canon = cfg.source_root.canonicalize().map_err(|e| format!("[trace] source_root {}: {e}", cfg.source_root.display()))?;
    let absolute = std::env::current_dir().map(|d| d.join(&cfg.source_root)).unwrap_or_else(|_| cfg.source_root.clone());
    let mut roots = vec![canon];
    if absolute != roots[0] {
        roots.push(absolute);
    }
    let idx = Index::new(cfg, ev, &roots);
    let mut code = Code::default();

    // ---- claims ----
    for r in set.records.iter().filter(|r| r.class != Class::Retired && r.kind.is_some_and(Kind::is_requirement)) {
        for claim in &r.code_claims {
            let resolution = idx.resolve(claim);
            match &resolution {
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
        // An embedded header can hold an executed macro and no function.
        let groups = idx.by_file.get(&file.id).map_or(&[][..], Vec::as_slice);
        let (rel, excluded) = match idx.scope_of(file.id) {
            Scope::In(r) => (r.join("/"), false),
            Scope::Excluded(r) => (r.join("/"), true),
            Scope::Outside => continue,
        };
        // What is a comment depends on how the file was compiled, which the
        // evidence does not say: it is read every way, and a tag counts
        // where all agree.
        let read = comments::read(&file.text, &regexes);
        let headers: Vec<Option<(u32, u32)>> = groups.iter().map(|&g| header(&read, idx.first(g).line_start, cfg.tags.lookback)).collect();
        // a line the build instrumented: code compiled from it
        let compiled = |l: u32| l > 0 && file.lines.get((l - 1) as usize).is_some_and(|c| c.count.is_some());
        // every function of the file, copies included, with the arms of its
        // body it was compiled with: as the evidence records them, where
        // this build's reader read it; where an earlier one did, which did
        // not record them, those only the file's lines show compiled and no
        // other function spans (BF-TAGS-002)
        let all: Vec<&Function> = ev.functions.iter().filter(|f| f.file_id == file.id).collect();
        let k_of: HashMap<usize, usize> = all.iter().enumerate().map(|(k, f)| (f.id, k)).collect();
        let arms: Vec<Option<Vec<(u32, u32)>>> = if ev.provenance.tags_trusted() {
            all.iter().map(|f| f.compiled_arms.clone()).collect()
        } else {
            (0..all.len()).map(|k| placement::compiled_arms(&read, &all, k, &compiled, None)).collect()
        };
        // why the conditional groups around a tag withhold it from a place:
        // from any copy of its declaration the evidence does not show
        // compiled with the tag's arm, for that is code it names too
        // -- and the copy it is withheld from, by its name
        let withheld = |place: &Place, line: u32| {
            idx.copies(place.function_id)
                .iter()
                .filter_map(|id| k_of.get(id))
                .find_map(|&k| placement::arm_withholds(&read, &all, &arms, k, line, place.whole, &compiled).map(|why| (why, all[k].name.clone())))
        };
        // Validate each recognized occurrence before placement. Exclusion,
        // lack of an owner and the number of copies cannot change the ID.
        // Only disputed readings (handled separately below) may be no tag.
        let mut named = BTreeSet::new();
        for tag in &read.tags {
            let (role, pattern) = patterns[tag.pattern];
            let role_name = if role == Role::Implements { "implements" } else { "verifies" };
            if named.insert((role_name, &tag.id, tag.line, tag.col)) {
                code.findings.extend(id_finding(set, role_name, &tag.id, &rel, tag.line, tag.col));
            }
            // with why it is withheld from the place, where it is
            let resolutions: Vec<(Resolution, Option<String>)> = match idx.place_tag(&read, groups, &headers, tag.line, tag.col) {
                _ if excluded && role == Role::Implements => vec![(Resolution::OutOfScope { reason: format!("{rel} is excluded by [trace] exclude") }, None)],
                Placed::Nowhere => vec![(Resolution::Unresolved { reason: "the tag stands in no function's code, header or declaration".into() }, None)],
                Placed::In(places) => places.into_iter().map(|place| (Resolution::Resolved { place }, None)).collect(),
                Placed::Ambiguous(candidates) => vec![(Resolution::Ambiguous { candidates }, None)],
                // where its owner is not established -- in a macro's
                // arguments, before another declaration ends, or where
                // whether it is in a body is not known -- it is shown on
                // each function it stands in, and credits none of them
                // (TR-K-11); its ID is checked as any other's
                Placed::Withheld(ws) => ws.into_iter().map(|(place, why)| (Resolution::Resolved { place }, Some(why))).collect(),
            };
            // In an arm of a conditional group that holds no code the build
            // compiled, the tag may be compiled out with it; heading a
            // function outside the arm it is in, the build may compile the
            // function without it; in an arm of a function's body that one
            // copy of it was compiled without, that copy does not hold it.
            // Each way: kept, shown and reported, and crediting nothing there.
            // An implements tag whose text a verifies pattern matches too may
            // be a test citing the requirement: kept, shown and reported, and
            // crediting nothing; the verifies tag stands.
            let both = (role == Role::Implements)
                .then(|| read.tags.iter().chain(read.disputed.iter().map(|d| &d.0)).find(|v| patterns[v.pattern].0 == Role::Verifies && v.overlaps(tag)))
                .flatten()
                .map(|v| both_roles(pattern, patterns[v.pattern].1));
            let mut on: Vec<(String, Vec<String>)> = Vec::new();
            let mut cited: Vec<String> = Vec::new();
            let mut unowned: Vec<(String, Vec<String>)> = Vec::new();
            for (resolution, unsure) in resolutions {
                if let (Resolution::Resolved { place }, Some(why)) = (&resolution, unsure) {
                    match unowned.iter_mut().find(|o| o.0 == why) {
                        Some(o) => o.1.push(place_name(place)),
                        None => unowned.push((why.clone(), vec![place_name(place)])),
                    }
                    code.edges.push(Edge {
                        role,
                        requirement: tag.id.clone(),
                        source: Source::Tag { pattern: pattern.clone(), file: rel.clone(), line: tag.line, column: tag.col },
                        resolution,
                        no_credit: Some(why),
                    });
                    continue;
                }
                let arm = match &resolution {
                    Resolution::Resolved { place } => withheld(place, tag.line),
                    _ => None,
                };
                let no_credit = match (&resolution, arm, &both) {
                    (Resolution::Resolved { place }, Some((why, copy)), _) => {
                        // a line in a body two functions share is named
                        // with the function it is withheld from: the copy
                        // compiled without it, where one declaration has
                        // several
                        let name = if place.whole { place_name(place) } else { format!("{} in {copy}", place_name(place)) };
                        match on.iter_mut().find(|o| o.0 == why) {
                            Some(o) => o.1.push(name),
                            None => on.push((why.clone(), vec![name])),
                        }
                        Some(why)
                    }
                    (Resolution::Resolved { place }, None, Some(why)) => {
                        cited.push(place_name(place));
                        Some(why.clone())
                    }
                    _ => None,
                };
                code.edges.push(Edge {
                    role,
                    requirement: tag.id.clone(),
                    source: Source::Tag { pattern: pattern.clone(), file: rel.clone(), line: tag.line, column: tag.col },
                    resolution,
                    no_credit,
                });
            }
            for (why, mut names) in on {
                names.sort();
                names.dedup();
                code.findings.push(
                    Finding::warning(
                        "TR-K-09",
                        format!("the {} tag naming {} is not counted for {}: {why}", if role == Role::Implements { "implements" } else { "verifies" }, tag.id, names.join(", ")),
                    )
                    .at(&rel, tag.line as usize)
                    .column(tag.col),
                );
            }
            if let (Some(why), false) = (&both, cited.is_empty()) {
                cited.sort();
                cited.dedup();
                code.findings.push(
                    Finding::warning("TR-K-10", format!("the implements tag naming {} is not counted for {}: {why}", tag.id, cited.join(", ")))
                        .at(&rel, tag.line as usize)
                        .column(tag.col),
                );
            }
            for (why, mut names) in unowned {
                names.sort();
                names.dedup();
                code.findings.push(
                    Finding::warning(
                        "TR-K-11",
                        format!("the {} tag naming {} is not counted for {}: {why}", if role == Role::Implements { "implements" } else { "verifies" }, tag.id, names.join(", ")),
                    )
                    .at(&rel, tag.line as usize)
                    .column(tag.col),
                );
            }
        }
        // a tag only some readings find is not counted, and is reported
        for (tag, without) in &read.disputed {
            let (role, _) = patterns[tag.pattern];
            if excluded && role == Role::Implements {
                continue;
            }
            let names: BTreeSet<String> = match idx.place_tag(&read, groups, &headers, tag.line, tag.col) {
                Placed::Nowhere => continue,
                Placed::In(places) | Placed::Ambiguous(places) => places.iter().map(|p| item_name(&p.file, &p.function)).collect(),
                Placed::Withheld(ws) => ws.iter().map(|(p, _)| item_name(&p.file, &p.function)).collect(),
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
                .at(&rel, tag.line as usize).column(tag.col),
            );
        }
    }
    // the same link found twice -- one tag on a line two patterns both match
    // is two edges, each with its pattern; this drops only exact repeats
    let mut seen = BTreeSet::new();
    code.edges.retain(|e| seen.insert(format!("{e:?}")));

    // ---- what each edge can credit ----
    for e in code.edges.iter_mut() {
        let role = match e.role {
            Role::Implements => "implements",
            Role::Verifies => "verifies",
        };
        if let Source::Tag { file, line, column, .. } = &e.source {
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
                    .at(file, *line as usize)
                    .column(*column),
                );
            }
            if let Resolution::OutOfScope { reason } = &e.resolution {
                code.findings
                    .push(Finding::warning("TR-K-07", format!("an {role} tag naming {} implements nothing: {reason}", e.requirement)).at(file, *line as usize).column(*column));
            }
        }
        // a tag that may be compiled out keeps that reason
        if e.place().is_some() && e.no_credit.is_none() {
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
        let decided = llr_code(cfg, r, &code.edges);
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

/// What a tag of `role` naming `id`, at `at`, is found to name wrongly: an
/// ID no record defines (`TR-K-05`), a record that is no requirement
/// (`TR-L-02`), or a retired one (`TR-K-04`); `None` for a live
/// requirement. Said of every tag every reading finds, whether or not it is
/// placed on a function.
fn id_finding(set: &Set, role: &str, id: &str, file: &str, line: u32, column: u32) -> Option<Finding> {
    let f = match set.get(id) {
        None => Finding::error("TR-K-05", format!("an {role} tag names {id}, which no record defines")),
        Some(t) if !t.kind.is_some_and(Kind::is_requirement) => Finding::error("TR-L-02", format!("an {role} tag names {id}, which is not a requirement")).on(id),
        Some(t) if t.class == Class::Retired => Finding::error("TR-K-04", format!("an {role} tag names {id}, which is retired ({})", t.status.as_deref().unwrap_or(""))).on(id),
        Some(_) => return None,
    };
    Some(f.at(file, line as usize).column(column))
}

/// `O-LLR-CODE` for the LLR `r` (§7.3), from its implements edges as
/// [`analyse`] marked them. A dispute is said there, of every requirement.
fn llr_code(cfg: &Config, r: &Record, edges: &[Edge]) -> (Outcome, String) {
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
        // as written: a file's name may begin or end with a space
        assert_eq!(split_claim(" a.c::f"), Some((" a.c", "f")));
        assert_eq!(split_claim("a.c ::f"), Some(("a.c ", "f")));
    }

    #[test]
    fn a_statics_unit_is_no_part_of_its_name_in_the_source() {
        for (name, source) in [
            ("on.c:f", "f"),
            ("C:\\w\\on.c:f", "f"),
            ("on.cpp:ns::f", "ns::f"),
            ("ns::f", "ns::f"),
            ("f::{closure#0}", "f::{closure#0}"),
            ("f", "f"),
            ("a.c:", "a.c:"),
            ("::f", "::f"),
            // a `:` after the first `::` is the name's own: a Rust instance's
            // character constant, an anonymous namespace in a static's unit
            ("probe::scale::<u8, ':'>", "probe::scale::<u8, ':'>"),
            ("probe::scale::<u32, ':'>", "probe::scale::<u32, ':'>"),
            ("<probe::S as core::fmt::Debug>::fmt", "<probe::S as core::fmt::Debug>::fmt"),
            ("on.cpp:(anonymous namespace)::f()", "(anonymous namespace)::f()"),
            ("C:\\w\\on.c:ns::f", "ns::f"),
        ] {
            assert_eq!(source_name(name), source, "{name}");
        }
        // one declaration: a static's copies, at one place, to the column
        let f = |id: usize, name: &str, line_start: u32| Function {
            id,
            name: name.into(),
            line_start,
            line_end: line_start + 2,
            col_start: Some(1),
            col_end: Some(2),
            ..Default::default()
        };
        assert_eq!(declaration(&f(0, "on.c:shared", 1)), declaration(&f(1, "off.c:shared", 1)));
        // two: distinct functions sharing lines, or one name at two places
        assert_ne!(declaration(&f(0, "on", 1)), declaration(&f(1, "off", 1)));
        // three: a generic's instances, a `:` in each name
        let scale = ["probe::scale::<u8, ':'>", "probe::scale::<u32, ':'>", "probe::scale::<u16, 'x'>"].map(|n| declaration(&f(0, n, 1)));
        assert!(scale[0] != scale[1] && scale[1] != scale[2] && scale[0] != scale[2]);
        assert_ne!(declaration(&f(0, "on.c:shared", 1)), declaration(&f(1, "off.c:shared", 2)));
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
    fn a_header_runs_up_over_comments_and_directives_and_stops_at_code() {
        let text: Vec<String> = ["int x = 1;", "/* @satisfies LLR-1 */", "#ifdef A", "", "// more", "int f(void) {", "}"].iter().map(|s| s.to_string()).collect();
        let read = comments::read(&text, &[]);
        assert_eq!(header(&read, 6, 30), Some((2, 5)));
        assert_eq!(header(&read, 6, 2), Some((4, 5)), "at most lookback lines");
        assert_eq!(header(&read, 1, 30), None);
    }

    #[test]
    fn paths_are_normalised_and_may_not_climb_out() {
        assert_eq!(normalise(Path::new("./src/../src/a.c")), Some(vec!["src".to_string(), "a.c".to_string()]));
        assert_eq!(normalise(Path::new("../a.c")), None);
    }
}

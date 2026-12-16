// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Project configuration (`butterfly.toml`): how requirement tags are found.
//!
//! ```toml
//! [requirements]
//! patterns = ['@satisfies\s+([A-Za-z0-9_.:-]+)', 'REQ-[0-9]+']
//! scope = "header"      # header | body | both
//! lookback = 30          # comment lines above the function to scan
//! ```
use anyhow::{Context, Result};
use butterfly_model::comments;
use butterfly_model::placement::{self, Placed};
use butterfly_model::{nesting, Function};
use regex::Regex;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Config {
    #[serde(default)]
    pub requirements: Requirements,
    #[serde(default)]
    pub change: Change,
}

/// `[change]`: how tickets are recognised in commit messages, and which
/// files are not walked.
///
/// ```toml
/// [change]
/// patterns = ['\b([A-Z]{2,10}-\d+)\b', 'refs #(\d+)']
/// exclude  = ["vendor/**", "generated/**"]
/// ```
#[derive(Debug, Clone, Deserialize)]
pub struct Change {
    #[serde(default = "default_ticket_patterns")]
    pub patterns: Vec<String>,
    /// Glob patterns (`*`, `**`, `?`) on repository-relative paths.
    #[serde(default)]
    pub exclude: Vec<String>,
}
impl Default for Change {
    fn default() -> Self {
        Self { patterns: default_ticket_patterns(), exclude: Vec::new() }
    }
}
/// Jira-style `ABC-123`. Deliberately narrow: it still matches things like
/// `DO-178` in a message, which is why the tickets found are listed in the
/// evidence for a human to sanity-check.
fn default_ticket_patterns() -> Vec<String> {
    vec![r"\b([A-Z][A-Z0-9]{1,9}-[0-9]{1,6})\b".into()]
}

#[derive(Debug, Clone, Deserialize)]
pub struct Requirements {
    /// The tags that implement a requirement: group 1 is its ID.
    #[serde(default = "default_patterns")]
    pub patterns: Vec<String>,
    /// The tags that cite a requirement a test verifies, which implement
    /// nothing.
    #[serde(default = "default_verifies")]
    pub verifies: Vec<String>,
    #[serde(default = "default_scope")]
    pub scope: String,
    #[serde(default = "default_lookback")]
    pub lookback: usize,
    /// Which keys hold what in the requirement documents `butterfly
    /// requirements` reads.
    ///
    /// Every project shapes its requirements file differently, so the reader
    /// must not assume one. The defaults are the shape this was measured
    /// against; a project with other names says so here and needs no code
    /// change -- the same principle the tag `patterns` above already follow.
    #[serde(default)]
    pub keys: Keys,
}
impl Default for Requirements {
    fn default() -> Self {
        Self { patterns: default_patterns(), verifies: default_verifies(), scope: default_scope(), lookback: default_lookback(), keys: Keys::default() }
    }
}

fn k_list() -> String {
    "requirements".into()
}
fn k_id() -> String {
    "id".into()
}
fn k_text() -> String {
    "text".into()
}
fn k_kind() -> String {
    "type".into()
}
fn k_kinds() -> Vec<String> {
    // `derived` counts: it is a low-level requirement with no parent, and
    // DO-178C 5.1.2.h routes it to the safety assessment for that reason.
    vec!["low-level".into(), "derived".into()]
}
fn k_status() -> String {
    "status".into()
}
fn k_parent() -> String {
    "parent".into()
}
fn k_trace() -> String {
    "traceability".into()
}
fn k_code() -> String {
    "code".into()
}
fn k_tests() -> String {
    "tests".into()
}
fn k_detail() -> Vec<String> {
    vec!["rationale".into(), "safety".into(), "verification_criteria".into(), "source".into()]
}
/// What separates several claims inside one CSV cell.
///
/// A comma is out: it separates the cells themselves. A colon is out too:
/// a claim is `path::symbol`, split at its first `::`
/// (`butterfly_model::claimcheck`), so a colon separator could not be told
/// from the claim's own. A semicolon is what a spreadsheet writes when it is
/// asked for a list in one cell, and appears in no path or symbol.
fn k_csv_list_separator() -> String {
    ";".into()
}

/// Where each field lives in a requirement document.
#[derive(Debug, Clone, Deserialize)]
pub struct Keys {
    #[serde(default = "k_list")]
    pub list: String,
    #[serde(default = "k_id")]
    pub id: String,
    #[serde(default = "k_text")]
    pub text: String,
    #[serde(default = "k_kind")]
    pub kind: String,
    #[serde(default = "k_kinds")]
    pub kinds: Vec<String>,
    #[serde(default = "k_status")]
    pub status: String,
    #[serde(default = "k_parent")]
    pub parent: String,
    #[serde(default = "k_trace")]
    pub traceability: String,
    #[serde(default = "k_code")]
    pub code: String,
    #[serde(default = "k_tests")]
    pub tests: String,
    /// Kept whole, out of the inline path.
    #[serde(default = "k_detail")]
    pub detail: Vec<String>,
    /// CSV only: what separates several claims inside one `code` or `tests`
    /// cell. CSV has no lists, so the cell needs a separator of its own.
    #[serde(default = "k_csv_list_separator")]
    pub csv_list_separator: String,
}
impl Default for Keys {
    fn default() -> Self {
        Self {
            list: k_list(),
            id: k_id(),
            text: k_text(),
            kind: k_kind(),
            kinds: k_kinds(),
            status: k_status(),
            parent: k_parent(),
            traceability: k_trace(),
            code: k_code(),
            tests: k_tests(),
            detail: k_detail(),
            csv_list_separator: k_csv_list_separator(),
        }
    }
}
fn default_patterns() -> Vec<String> {
    vec![r"@satisfies\s+([A-Za-z0-9_.:/-]+)".into(), r"@req(?:uirement)?\s+([A-Za-z0-9_.:/-]+)".into()]
}
fn default_verifies() -> Vec<String> {
    vec![r"@verifies\s+([A-Za-z0-9_.:/-]+)".into()]
}
fn default_scope() -> String {
    "header".into()
}
fn default_lookback() -> usize {
    30
}

/// A TOML error as its message and position, without toml's source excerpt
/// (#342).
///
/// `toml::de::Error`'s `Display` quotes the offending line of the input with a
/// caret under it; this leaves that out. The message itself is not
/// content-free, though: a type mismatch reads `invalid type: string "…",
/// expected …`, quoting the value from the file (#346 review). So this is for
/// a file the operator chose; a config named by an evidence file or found
/// beside one is reported through [`toml_error_untrusted`].
pub fn toml_error(text: &str, e: &toml::de::Error) -> String {
    let msg = e.message().trim();
    match toml_position(text, e) {
        Some(at) => format!("{msg} ({at})"),
        None => msg.to_string(),
    }
}

/// A TOML error as a fixed sentence and its position: nothing of the file.
///
/// For a config the operator did not name. Its contents may be any file they
/// can read, and both toml's excerpt and serde's message can carry them, so
/// the error says only that the file is not a valid config and where.
pub fn toml_error_untrusted(text: &str, e: &toml::de::Error) -> String {
    match toml_position(text, e) {
        Some(at) => format!("not a valid butterfly config ({at})"),
        None => "not a valid butterfly config".to_string(),
    }
}

/// `line L, column C` of the error, counted in the input, if toml gave a span.
fn toml_position(text: &str, e: &toml::de::Error) -> Option<String> {
    let r = e.span()?;
    let before = &text.as_bytes()[..r.start.min(text.len())];
    let line = before.iter().filter(|&&b| b == b'\n').count() + 1;
    let start = before.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
    let column = String::from_utf8_lossy(&before[start..]).chars().count() + 1;
    Some(format!("line {line}, column {column}"))
}

/// How far a requirement tag reaches (`[requirements] scope`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// A tag above a function, or on its declaration, claims the whole of
    /// it; a tag in its body claims its line.
    Header,
    /// A tag in the body claims the whole function; tags above it, and on
    /// its declaration, are not read.
    Body,
    /// Tags above the function, on its declaration and in its body all claim
    /// the whole of it.
    Both,
}

impl Scope {
    /// The scope a configuration names; anything else is refused, so that a
    /// misspelt scope never reads tags some other way in silence.
    pub fn parse(s: &str) -> Result<Scope> {
        match s {
            "header" => Ok(Scope::Header),
            "body" => Ok(Scope::Body),
            "both" => Ok(Scope::Both),
            other => anyhow::bail!("[requirements] scope {other:?} is none of \"header\", \"body\" and \"both\""),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Scope::Header => "header",
            Scope::Body => "body",
            Scope::Both => "both",
        }
    }

    /// Tags above a function and on its declaration are read.
    fn reads_headers(self) -> bool {
        self != Scope::Body
    }

    /// A tag in the body claims the whole function, not its line: a test
    /// that reached any line of it reaches what the tag claims, which does
    /// not show that it reached the tagged line.
    pub fn widens(self) -> bool {
        self != Scope::Header
    }
}

impl std::fmt::Display for Scope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The requirement tags of a project's source, read as the trace reads them:
/// from the comments of each file, every way it may have been compiled
/// ([`butterfly_model::comments`]), and placed on functions by the one rule
/// the trace places them by ([`butterfly_model::placement`]).
pub struct TagFinder {
    /// The implements patterns, then the verifies patterns, compiled.
    pub res: Vec<Regex>,
    /// How many of `res` are implements patterns.
    pub implements: usize,
    pub scope: Scope,
    pub lookback: usize,
    /// The implements patterns as written.
    pub patterns: Vec<String>,
    /// The verifies patterns as written.
    pub verifies: Vec<String>,
}

/// What a file's tags give one of its functions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FnTags {
    /// Implements tags claiming the whole function.
    pub requirements: Vec<String>,
    /// Implements tags in the body, by the line each is about.
    pub line_requirements: BTreeMap<u32, Vec<String>>,
    /// Verifies tags above the function or on its declaration.
    pub verifies: Vec<String>,
    /// Verifies tags in the body, by the line each is about.
    pub line_verifies: BTreeMap<u32, Vec<String>>,
    /// The arms of conditional groups inside its lines that it was compiled
    /// with ([`placement::compiled_arms`]); `None` where they hold none.
    pub compiled_arms: Option<Vec<(u32, u32)>>,
}

/// A tag that counts for no function, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unplaced {
    pub line: u32,
    pub column: u32,
    pub requirement: String,
    /// `implements` or `verifies`.
    pub role: &'static str,
    /// The functions it would have been on, or may be on: indices into the
    /// list read.
    pub functions: Vec<usize>,
    pub why: String,
    /// It is in a comment only some of the ways the file may be read: it
    /// may be no tag, so its ID is not checked either.
    pub disputed: bool,
}

/// What a file's tags give its functions, in the order they were given, and
/// the tags that count for none of them.
#[derive(Debug, Clone, Default)]
pub struct FileTags {
    pub functions: Vec<FnTags>,
    pub notes: Vec<Unplaced>,
}

/// A sample verifies tag: an implements pattern that matches it would file
/// verifies tags as implementations.
const VERIFIES_SAMPLE: &str = "@verifies X-1";

impl Config {
    /// Parse a config that has already been read.
    ///
    /// The caller does the reading so it happens once, under the run's
    /// budget, and the same bytes serve the parse and the provenance hash.
    /// `load` read the file a second time for provenance, and neither read
    /// was bounded (review of #5).
    ///
    /// A parse error names the file and the position, never the line: toml
    /// prints the offending source line under its message, and a config path
    /// can come from an evidence file, so the "config" may be any file the
    /// operator can read (#342).
    pub fn parse(text: &str, path: &Path) -> Result<Self> {
        toml::from_str(text).map_err(|e| anyhow::anyhow!("parsing {}: {}", path.display(), toml_error(text, &e)))
    }

    /// [`parse`](Self::parse) for a config the operator did not name -- one an
    /// evidence file names, or one found beside it. Its error carries the file
    /// and the position but nothing the file says (#346 review).
    pub fn parse_untrusted(text: &str, path: &Path) -> Result<Self> {
        toml::from_str(text).map_err(|e| anyhow::anyhow!("parsing {}: {}", path.display(), toml_error_untrusted(text, &e)))
    }

    /// Read and parse, under the run's budget, for callers that do not also
    /// need the bytes.
    pub fn load(path: &Path) -> Result<Self> {
        let lim = butterfly_model::limits::Limits::from_env();
        let t = butterfly_model::limits::read_bounded_string(path, butterfly_model::limits::Kind::Auxiliary, &lim).map_err(|e| anyhow::anyhow!("{e}"))?;
        Self::parse(&t, path)
    }
    /// The tag finder `[requirements]` describes. Refused: a pattern that
    /// does not compile; a scope that is none of the three; and an
    /// implements pattern that matches a verifies tag, which would file what
    /// a test cites as what the code implements.
    pub fn finder(&self) -> Result<TagFinder> {
        let r = &self.requirements;
        let scope = Scope::parse(&r.scope)?;
        let mut res = Vec::new();
        for p in &r.patterns {
            let re = Regex::new(p).with_context(|| format!("requirement pattern {p:?}"))?;
            if re.is_match(VERIFIES_SAMPLE) {
                anyhow::bail!(
                    "requirement pattern {p:?} matches the verifies tag `{VERIFIES_SAMPLE}`: [requirements] patterns are the tags that implement a requirement, \
                     and a verifies tag cites the requirement a test verifies; list its pattern under [requirements] verifies"
                );
            }
            res.push(re);
        }
        for p in &r.verifies {
            res.push(Regex::new(p).with_context(|| format!("verifies pattern {p:?}"))?);
        }
        Ok(TagFinder { res, implements: r.patterns.len(), scope, lookback: r.lookback, patterns: r.patterns.clone(), verifies: r.verifies.clone() })
    }
}

impl TagFinder {
    /// The tags of `fns`, the functions of one file, read from `text`, the
    /// file's lines; `instrumented(l)` says the build compiled code from
    /// line `l`.
    ///
    /// Each tag is placed by [`placement::place_tag`]: above a function or
    /// on its declaration, on the whole of it; in its body, on the line
    /// [`placement::tag_line`] makes it about. Copies of one declaration
    /// (one function compiled more than once) take the same tags, but for
    /// an arm of a conditional group one of them was compiled without. A tag
    /// counts for no function, and is noted with why, where it may be on
    /// several functions none within another, where it is in an arm of a
    /// conditional group that holds no code the build compiled, where it
    /// heads a function outside the arm it is in, which the build may
    /// compile without it ([`placement::outside_arm`]), where it is in an arm
    /// of the function's body it was compiled without
    /// ([`placement::without_arm`]), or where it is in a
    /// comment only some of the ways the file may be read. An
    /// implements tag whose text a verifies pattern matches too counts for
    /// no function, and is noted with both patterns
    /// ([`placement::both_roles`]); the verifies tag stands.
    pub fn read_file(&self, text: &[String], instrumented: &dyn Fn(u32) -> bool, fns: &[&Function]) -> FileTags {
        self.read_file_with(text, instrumented, fns, &|_| None)
    }

    /// [`read_file`](Self::read_file), where `own(k)` gives, line by line
    /// (index 0 is line 1), whether every coverage record of `fns[k]` holds
    /// code there; `None` where it has none. A tag in an arm of a
    /// conditional group inside a function's lines is the function's only
    /// where they show it compiled with the arm ([`placement::arm_withholds`]),
    /// each copy of a declaration as its own records show: one text compiled
    /// twice with opposite `#if`s holds the tag in one copy only. Each
    /// function's arms are returned ([`FnTags::compiled_arms`]).
    pub fn read_file_with(&self, text: &[String], instrumented: &dyn Fn(u32) -> bool, fns: &[&Function], own: &dyn Fn(usize) -> Option<Vec<bool>>) -> FileTags {
        let read = comments::read(text, &self.res);
        let arms: Vec<Option<Vec<(u32, u32)>>> = (0..fns.len())
            .map(|k| {
                placement::body_arms(&read, fns[k]).next()?;
                let lines = own(k);
                let at = lines.as_ref().map(|v| move |l: u32| l >= 1 && v.get((l - 1) as usize).copied().unwrap_or(false));
                placement::compiled_arms(&read, fns, k, instrumented, at.as_ref().map(|f| f as &dyn Fn(u32) -> bool))
            })
            .collect();
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for (i, f) in fns.iter().enumerate() {
            match groups.iter_mut().find(|g| nesting::same_declaration(fns[g[0]], f)) {
                Some(g) => g.push(i),
                None => groups.push(vec![i]),
            }
        }
        let firsts: Vec<&Function> = groups.iter().map(|g| fns[g[0]]).collect();
        let headers: Vec<Option<(u32, u32)>> = firsts.iter().map(|f| placement::header(&read, f.line_start, self.lookback)).collect();
        let members = |ks: &[usize]| -> Vec<usize> { ks.iter().flat_map(|&k| groups[k].iter().copied()).collect() };
        let add = |v: &mut Vec<String>, id: &str| {
            if !v.iter().any(|x| x == id) {
                v.push(id.to_string());
            }
        };
        let mut out = FileTags { functions: vec![FnTags::default(); fns.len()], notes: Vec::new() };
        for tag in &read.tags {
            let verifies = tag.pattern >= self.implements;
            let role = if verifies { "verifies" } else { "implements" };
            let on = match placement::place_tag(&read, &firsts, &headers, tag.line, tag.col) {
                // a tag still, whose ID the claims check reads: it is noted,
                // and counts for nothing (the tag re-review of reader 11)
                Placed::Nowhere => {
                    out.notes.push(Unplaced {
                        line: tag.line,
                        column: tag.col,
                        requirement: tag.id.clone(),
                        role,
                        functions: Vec::new(),
                        why: "it stands in no function's code, header or declaration".into(),
                        disputed: false,
                    });
                    continue;
                }
                Placed::Withheld(ws) => {
                    let mut by_why: Vec<(String, Vec<usize>)> = Vec::new();
                    for (k, why) in ws {
                        match by_why.iter_mut().find(|w| w.0 == why) {
                            Some(w) => w.1.push(k),
                            None => by_why.push((why, vec![k])),
                        }
                    }
                    for (why, ks) in by_why {
                        out.notes.push(Unplaced { line: tag.line, column: tag.col, requirement: tag.id.clone(), role, functions: members(&ks), why, disputed: false });
                    }
                    continue;
                }
                Placed::Ambiguous(ks) => {
                    let names: Vec<&str> = ks.iter().map(|&k| firsts[k].name.as_str()).collect();
                    out.notes.push(Unplaced {
                        line: tag.line,
                        column: tag.col,
                        requirement: tag.id.clone(),
                        role,
                        functions: members(&ks),
                        why: format!("it may be in {}, and the evidence shows none of them to lie within another", names.join(" or ")),
                        disputed: false,
                    });
                    continue;
                }
                Placed::In(on) => on,
            };
            // the same text taken as a verifies tag too: it may be a test's
            // citation, and implements nothing
            if !verifies {
                let cited = read.tags.iter().chain(read.disputed.iter().map(|d| &d.0)).find(|v| v.pattern >= self.implements && v.overlaps(tag));
                if let Some(v) = cited {
                    let ks: Vec<usize> = on.iter().map(|o| o.0).collect();
                    let why = placement::both_roles(&self.patterns[tag.pattern], &self.verifies[v.pattern - self.implements]);
                    out.notes.push(Unplaced { line: tag.line, column: tag.col, requirement: tag.id.clone(), role, functions: members(&ks), why, disputed: false });
                    continue;
                }
            }
            // the conditional groups around it, each copy as the evidence
            // shows it compiled: in an arm with no compiled code, a header in
            // an arm the function lies outside, or in an arm of its body it
            // was compiled without, the tag counts for nothing there
            let mut withheld: Vec<(String, Vec<usize>)> = Vec::new();
            let mut kept: Vec<(usize, bool)> = Vec::new();
            for &(k, whole) in &on {
                for &i in &groups[k] {
                    match placement::arm_withholds(&read, fns, &arms, i, tag.line, whole, instrumented) {
                        Some(why) => match withheld.iter_mut().find(|w| w.0 == why) {
                            Some(w) => w.1.push(i),
                            None => withheld.push((why, vec![i])),
                        },
                        None => kept.push((i, whole)),
                    }
                }
            }
            for (why, functions) in withheld {
                out.notes.push(Unplaced { line: tag.line, column: tag.col, requirement: tag.id.clone(), role, functions, why, disputed: false });
            }
            for (i, whole) in kept {
                let t = &mut out.functions[i];
                if whole {
                    if self.scope.reads_headers() {
                        add(if verifies { &mut t.verifies } else { &mut t.requirements }, &tag.id);
                    }
                    continue;
                }
                let l = placement::tag_line(&read, tag.line, fns[i].line_end, instrumented);
                add((if verifies { &mut t.line_verifies } else { &mut t.line_requirements }).entry(l).or_default(), &tag.id);
                if !verifies && self.scope.widens() {
                    add(&mut t.requirements, &tag.id);
                }
            }
        }
        for (t, a) in out.functions.iter_mut().zip(arms) {
            t.compiled_arms = a;
        }
        for (tag, without) in &read.disputed {
            let ks: Vec<usize> = match placement::place_tag(&read, &firsts, &headers, tag.line, tag.col) {
                Placed::Nowhere => continue,
                Placed::In(on) => on.iter().map(|o| o.0).collect(),
                Placed::Ambiguous(ks) => ks,
                Placed::Withheld(ws) => ws.into_iter().map(|w| w.0).collect(),
            };
            out.notes.push(Unplaced {
                line: tag.line,
                column: tag.col,
                requirement: tag.id.clone(),
                role: if tag.pattern >= self.implements { "verifies" } else { "implements" },
                functions: members(&ks),
                why: format!("it is in a comment only some of the ways the file may be compiled: not when it is read as {without}"),
                disputed: true,
            });
        }
        out
    }

    /// The tags claiming the whole of a function alone in `text`, at
    /// `line_start..=line_end` with no columns and its lines all compiled:
    /// [`read_file`](Self::read_file) for one function.
    pub fn find(&self, text: &[String], line_start: u32, line_end: u32) -> Vec<String> {
        let f = Function { line_start, line_end, ..Default::default() };
        let compiled = |l: u32| line_start <= l && l <= line_end;
        self.read_file(text, &compiled, &[&f]).functions.swap_remove(0).requirements
    }

    /// The implements tags in the body of a function alone in `text`, at
    /// `line_start..=line_end` with no columns, by the line each is about;
    /// `has_code(l)` says the build compiled code from line `l`.
    pub fn find_lines(&self, text: &[String], line_start: u32, line_end: u32, has_code: impl Fn(u32) -> bool) -> BTreeMap<u32, Vec<String>> {
        let f = Function { line_start, line_end, ..Default::default() };
        self.read_file(text, &has_code, &[&f]).functions.swap_remove(0).line_requirements
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lines(src: &str) -> Vec<String> {
        src.lines().map(str::to_string).collect()
    }

    /// Tag audit, finding 10: a scope is one of three, and anything else is
    /// refused rather than read some other way.
    #[test]
    fn the_scope_is_one_of_three() {
        for (scope, ok) in [("header", true), ("body", true), ("both", true), ("hedaer", false), ("Header", false), ("", false)] {
            let mut c = Config::default();
            c.requirements.scope = scope.into();
            match c.finder() {
                Ok(f) => assert!(ok && f.scope.as_str() == scope, "{scope}"),
                Err(e) => assert!(!ok && e.to_string().contains("is none of \"header\", \"body\" and \"both\""), "{scope}: {e}"),
            }
        }
    }

    /// Tag audit, finding 7: implements and verifies patterns are kept apart,
    /// and an implements pattern that would take a verifies tag is refused.
    #[test]
    fn a_verifies_tag_is_never_an_implementation() {
        for p in [r"@verifies\s+(\S+)", r"@\w+\s+(\S+)", r"(X-1)"] {
            let mut c = Config::default();
            c.requirements.patterns.push(p.into());
            let e = c.finder().err().unwrap_or_else(|| panic!("{p} accepted")).to_string();
            assert!(e.contains("matches the verifies tag") && e.contains("[requirements] verifies"), "{e}");
        }
        let f = Config::default().finder().unwrap();
        let text = lines("/* @verifies REQ-V */\n/* @satisfies REQ-S */\nint f(void) {\n    x(); /* @verifies REQ-L */\n    y(); /* @req REQ-R */\n}\n");
        let func = Function { line_start: 3, line_end: 6, ..Default::default() };
        let t = f.read_file(&text, &|_| true, &[&func]).functions.remove(0);
        assert_eq!(t.requirements, ["REQ-S"]);
        assert_eq!(t.verifies, ["REQ-V"]);
        assert_eq!(t.line_requirements, BTreeMap::from([(5, vec!["REQ-R".to_string()])]));
        assert_eq!(t.line_verifies, BTreeMap::from([(4, vec!["REQ-L".to_string()])]));
    }

    /// Tag audit re-review, finding 7: an implements pattern that takes the
    /// text of a verifies tag too, from its start or from within it, credits
    /// nothing with it: the tag is noted with both patterns, and the
    /// verifies tag stands. Two tags written apart keep each its role.
    #[test]
    fn a_tag_both_roles_match_implements_nothing() {
        let text = lines("int f(void) {\n    return 7; /* @verifies LLR-CHECK */\n}\n");
        let func = Function { line_start: 1, line_end: 3, ..Default::default() };
        for p in [r"@verifies\s+(LLR-[A-Z]+)", r"(LLR-[A-Z]+)"] {
            let mut c = Config::default();
            c.requirements.patterns = vec![p.into()];
            let f = c.finder().unwrap_or_else(|e| panic!("{p}: {e}"));
            let r = f.read_file(&text, &|_| true, &[&func]);
            let t = &r.functions[0];
            assert!(t.requirements.is_empty() && t.line_requirements.is_empty(), "{p}: {t:?}");
            assert_eq!(t.line_verifies, BTreeMap::from([(2, vec!["LLR-CHECK".to_string()])]), "{p}");
            assert_eq!(r.notes.len(), 1, "{p}: {:?}", r.notes);
            let n = &r.notes[0];
            assert_eq!((n.line, n.requirement.as_str(), n.role, n.functions.clone()), (2, "LLR-CHECK", "implements", vec![0]), "{p}");
            assert!(n.why.contains(&format!("the implements pattern `{p}` and the verifies pattern `@verifies")), "{}", n.why);
        }
        let f = Config::default().finder().unwrap();
        let text = lines("int f(void) {\n    return 7; /* @satisfies LLR-CHECK @verifies LLR-CHECK */\n}\n");
        let r = f.read_file(&text, &|_| true, &[&func]);
        assert!(r.notes.is_empty(), "{:?}", r.notes);
        assert_eq!(r.functions[0].line_requirements, BTreeMap::from([(2, vec!["LLR-CHECK".to_string()])]));
        assert_eq!(r.functions[0].line_verifies, BTreeMap::from([(2, vec!["LLR-CHECK".to_string()])]));
    }

    /// One function compiled twice (two template instantiations, written at
    /// one place) takes its tags twice; two functions on one line without
    /// columns take none, and the tag is noted with both.
    #[test]
    fn copies_share_their_tags_and_neighbours_without_columns_take_none() {
        let f = Config::default().finder().unwrap();
        let at = |name: &str, cols: Option<(u32, u32)>| Function {
            name: name.into(),
            line_start: 2,
            line_end: 2,
            col_start: cols.map(|c| c.0),
            col_end: cols.map(|c| c.1),
            ..Default::default()
        };
        let text = lines("/// @satisfies REQ-T\ntemplate <int N> int f() { return N; /* @satisfies REQ-L */ }\n");
        let (a, b) = (at("int f<1>()", Some((25, 52))), at("int f<2>()", Some((25, 52))));
        let r = f.read_file(&text, &|_| true, &[&a, &b]);
        for t in &r.functions {
            assert_eq!(t.requirements, ["REQ-T"]);
            assert_eq!(t.line_requirements, BTreeMap::from([(2, vec!["REQ-L".to_string()])]));
        }
        assert!(r.notes.is_empty());
        // and so without columns (gcov), where only the name says they are
        // one function's copies, not two functions on one line
        let (a, b) = (at("int f<1>()", None), at("int f<1>()", None));
        let r = f.read_file(&text, &|_| true, &[&a, &b]);
        for t in &r.functions {
            assert_eq!(t.requirements, ["REQ-T"]);
        }
        assert!(r.notes.is_empty(), "{:?}", r.notes);
        let text = lines("int a() { return 1; } int b() { return 2; /* @satisfies REQ-X */ }\n");
        let (a, b) = (at("a", None), at("b", None));
        let (a, b) = (Function { line_start: 1, line_end: 1, ..a }, Function { line_start: 1, line_end: 1, ..b });
        let r = f.read_file(&text, &|_| true, &[&a, &b]);
        assert!(r.functions.iter().all(|t| *t == FnTags::default()), "{:?}", r.functions);
        assert_eq!(r.notes.len(), 1);
        assert_eq!((r.notes[0].requirement.as_str(), r.notes[0].functions.clone()), ("REQ-X", vec![0, 1]));
        assert!(r.notes[0].why.contains("it may be in a or b"), "{}", r.notes[0].why);
    }

    /// Tag audit re-review of 9ebce70, P1 on conditional groups: a header in
    /// an arm the function lies outside credits nothing, though every arm
    /// shows compiled code (a shared header two units compile, one each
    /// way): the tag is noted, and why.
    #[test]
    fn a_header_in_an_arm_the_function_lies_outside_credits_nothing() {
        let f = Config::default().finder().unwrap();
        let func = |name: &str, line: u32| Function { name: name.into(), line_start: line, line_end: line, ..Default::default() };
        let (anchor, target) = (func("anchor_on", 2), func("shared_target", 5));
        let untagged = |t: &FnTags| t.requirements.is_empty() && t.line_requirements.is_empty() && t.verifies.is_empty() && t.line_verifies.is_empty();
        for (src, arms) in [
            // the other arm, which is the target's own: compiled, as every
            // line is here, and no other function spans it
            (
                "#if ENABLED\nstatic inline int anchor_on(void) { return 1; }\n/* @satisfies REQ-1 */\n#else\nstatic inline int shared_target(void) { return 7; }\n#endif\n",
                [None, Some(vec![(5, 5)])],
            ),
            // after the group
            ("#if ENABLED\nstatic inline int anchor_on(void) { return 1; }\n/* @satisfies REQ-1 */\n#endif\nstatic inline int shared_target(void) { return 7; }\n", [None, None]),
        ] {
            let r = f.read_file(&lines(src), &|_| true, &[&anchor, &target]);
            assert!(r.functions.iter().all(untagged), "{src}: {:?}", r.functions);
            let got: Vec<Option<Vec<(u32, u32)>>> = r.functions.iter().map(|t| t.compiled_arms.clone()).collect();
            assert_eq!(got, arms, "{src}");
            assert_eq!(r.notes.len(), 1, "{src}: {:?}", r.notes);
            assert_eq!((r.notes[0].line, r.notes[0].functions.clone()), (3, vec![1]), "{src}");
            assert!(r.notes[0].why.contains("(lines 2-3) that the function below it lies outside"), "{}", r.notes[0].why);
        }
        // in the function's own arm it is the function's
        let src = "#if ENABLED\n/* @satisfies REQ-1 */\nstatic inline int shared_target(void) { return 7; }\n#else\nstatic inline int anchor_on(void) { return 1; }\n#endif\n";
        let r = f.read_file(&lines(src), &|_| true, &[&func("shared_target", 3), &func("anchor_on", 5)]);
        assert_eq!(r.functions[0].requirements, ["REQ-1"]);
        assert!(r.notes.is_empty(), "{:?}", r.notes);
    }

    /// Tag audit re-review of b32b892, P1 on conditional bodies: a header
    /// two units compile with opposite `#if`s holds two copies of one body.
    /// A tag in an arm of it is the copy's whose own records show code
    /// compiled from the arm, and only that copy's; the other is noted, and
    /// why. The file's lines need show neither: one copy's skipped region
    /// may lie over the other's code.
    #[test]
    fn a_tag_in_an_arm_of_a_body_is_only_the_copys_compiled_with_it() {
        let f = Config::default().finder().unwrap();
        let text = lines("#if ENABLED\nstatic inline int on(int x) {\n#else\nstatic inline int off(int x) {\n#endif\n#if ENABLED\n    x += 2; /* @satisfies REQ-1 */\n#else\n    x += 4;\n#endif\n    return x;\n}\n");
        // as Clang records them: from each `{` to the one `}`
        let func = |name: &str, line: u32, col: u32| Function { name: name.into(), line_start: line, line_end: 12, col_start: Some(col), col_end: Some(2), ..Default::default() };
        let (on, off) = (func("on", 2, 29), func("off", 4, 30));
        let file = |l: u32| matches!(l, 2 | 4 | 9 | 11);
        let own = |k: usize| -> Option<Vec<bool>> {
            let mine: &[u32] = if k == 0 { &[2, 7, 11] } else { &[4, 9, 11] };
            Some((1..=text.len() as u32).map(|l| mine.contains(&l)).collect())
        };
        let r = f.read_file_with(&text, &file, &[&on, &off], &own);
        assert_eq!(r.functions[0].line_requirements, BTreeMap::from([(7, vec!["REQ-1".to_string()])]), "on: {:?}", r.notes);
        assert!(r.functions[1].line_requirements.is_empty() && r.functions[1].requirements.is_empty(), "{:?}", r.functions[1]);
        assert_eq!(r.notes.len(), 1, "{:?}", r.notes);
        assert_eq!((r.notes[0].line, r.notes[0].functions.clone()), (7, vec![1]));
        assert!(r.notes[0].why.contains("compiled code from, but not into this function"), "{}", r.notes[0].why);
        assert_eq!(r.functions.iter().map(|t| t.compiled_arms.clone()).collect::<Vec<_>>(), [Some(vec![(2, 2), (7, 7)]), Some(vec![(4, 4), (9, 9)])]);
        // without the copies' records, the arm both span is neither's
        let r = f.read_file(&text, &file, &[&on, &off]);
        assert!(r.functions.iter().all(|t| t.line_requirements.is_empty()), "{:?}", r.functions);
        assert_eq!(r.notes.len(), 1, "{:?}", r.notes);
    }

    /// Aravindargutus/butterfly#12: a tag above a function whose opening
    /// brace is on a line of its own, where the coverage region starts.
    #[test]
    fn a_tag_above_an_allman_brace_function_is_found() {
        let f = Config::default().finder().unwrap();
        let text = lines("/* @satisfies REQ-1 */\nint knr(int x) {\n    return x;\n}\n\n/* @satisfies REQ-2 */\nint allman(int x)\n{\n    return x;\n}\n");
        assert_eq!(f.find(&text, 2, 4), ["REQ-1"], "K&R, as before");
        assert_eq!(f.find(&text, 8, 10), ["REQ-2"], "the region starts at the brace on line 8");
        // a declaration over several lines
        let text = lines("// @satisfies REQ-3\nstatic int\nwide(int a,\n     int b)\n{\n    return a + b;\n}\n");
        assert_eq!(f.find(&text, 5, 7), ["REQ-3"]);
        // the declaration's lines do not use up the comment lookback
        let narrow = Config { requirements: Requirements { lookback: 1, ..Config::default().requirements }, ..Config::default() }.finder().unwrap();
        assert_eq!(narrow.find(&text, 5, 7), ["REQ-3"], "one comment line above, after a three-line declaration");
        // a brace on its own line inside a function is not a declaration's:
        // the skip stops at the line ending the statement above
        let text = lines("/* @satisfies REQ-4 */\nint g(void) {\n    int x = 1;\n    {\n        x++;\n    }\n    return x;\n}\n");
        assert!(f.find(&text, 4, 6).is_empty(), "the inner block takes no tag from above the function");
    }

    /// The skip never reaches past the previous function, and never takes a
    /// tag that is not directly above the declaration.
    #[test]
    fn the_declaration_skip_stops_at_the_previous_function() {
        let f = Config::default().finder().unwrap();
        let text = lines("/* @satisfies REQ-1 */\nint a(void)\n{\n    return 1;\n}\nint b(void)\n{\n    return 2;\n}\n");
        assert_eq!(f.find(&text, 3, 5), ["REQ-1"]);
        assert!(f.find(&text, 7, 9).is_empty(), "b carries no tag; a's is not b's");
        // a prototype above is a statement: it ends the skip
        let text = lines("/* @satisfies REQ-1 */\nint proto(void);\nint c(void)\n{\n    return 3;\n}\n");
        assert!(f.find(&text, 4, 6).is_empty());
    }

    /// Aravindargutus/butterfly#13, the signature line: a tag at the end of
    /// a K&R signature line is read. It was read by neither the header scan
    /// (lines above the first) nor `find_lines` (lines after it). After the
    /// opening brace it is in the body, on its line, as the trace places it:
    /// a statement may come first (`{ if (x < 0) return 0; /* tag */`), and
    /// the line runs whenever the function does (tag audit, finding 5).
    #[test]
    fn a_tag_on_the_declaration_is_the_functions() {
        let f = Config::default().finder().unwrap();
        let text = lines("int limit(int x, int lo, int hi) {   /* @satisfies REQ-A */\n    if (x < lo) return lo;   /* @satisfies REQ-C */\n    return x;\n}\n");
        assert!(f.find(&text, 1, 4).is_empty(), "the signature line is in the body; REQ-C is line-level only");
        let m = f.find_lines(&text, 1, 4, |_| true);
        assert_eq!(m.into_iter().collect::<Vec<_>>(), [(1, vec!["REQ-A".to_string()]), (2, vec!["REQ-C".to_string()])]);
        // Allman: on the signature line, on a declaration line, and in a
        // comment between the signature and its brace; the header comment
        // still comes first
        let text = lines("/* @satisfies REQ-1 */\nint allman(int x) /* @satisfies REQ-2 */\n{\n    return x;\n}\n");
        assert_eq!(f.find(&text, 3, 5), ["REQ-1", "REQ-2"]);
        let text = lines("// @satisfies REQ-1\nstatic int\nwide(int a, // @satisfies REQ-2\n     int b)\n/* @satisfies REQ-3 */\n{\n    return a + b;\n}\n");
        assert_eq!(f.find(&text, 6, 8), ["REQ-1", "REQ-2", "REQ-3"]);
        // a comment between the signature and the brace
        let text = lines("/* @satisfies REQ-1 */\nint a(void)\n{\n    return 1;\n}\nint b(void)\n/* @satisfies REQ-5 */\n{\n    return 2;\n}\n");
        assert_eq!(f.find(&text, 8, 10), ["REQ-5"]);
        // a comment between a brace and the end of the previous function,
        // with no declaration, takes nothing from above that function
        let text = lines("/* @satisfies REQ-1 */\nint a(void)\n{\n    return 1;\n}\n/* @satisfies REQ-5 */\n{\n    return 2;\n}\n");
        assert_eq!(f.find(&text, 7, 9), ["REQ-5"]);
        // body scope is unchanged: it reads the first line as before
        let body = Config { requirements: Requirements { scope: "body".into(), ..Config::default().requirements }, ..Config::default() }.finder().unwrap();
        let text = lines("/* @satisfies REQ-1 */\nint f(void) {   /* @satisfies REQ-A */\n    return 1;\n}\n");
        assert_eq!(body.find(&text, 2, 4), ["REQ-A"]);
    }

    /// Aravindargutus/butterfly#13, a comment line of its own: its tag is the
    /// next code line's, not the comment line's (0 of 0 lines).
    #[test]
    fn a_tag_on_a_comment_line_in_the_body_is_the_next_code_lines() {
        let f = Config::default().finder().unwrap();
        let text = lines(
            "int limit(int x, int lo, int hi) {\n    /* @satisfies REQ-B */\n    if (x < lo) return lo;\n    if (x > hi) return hi;   /* @satisfies REQ-C */\n    return x;\n}\n",
        );
        // lines 1 and 3 to 6 hold code; line 2 is the comment
        let code = |l: u32| l != 2;
        let m = f.find_lines(&text, 1, 6, code);
        assert_eq!(m.into_iter().collect::<Vec<_>>(), [(3, vec!["REQ-B".to_string()]), (4, vec!["REQ-C".to_string()])]);
        // over a block comment, to the next source line; merged with that
        // line's own tag. A comment line's own count does not keep the tag
        // there: llvm-cov can give one the count of the region around it.
        let text = lines("void g(void) {\n    /*\n     * @satisfies REQ-1\n     */\n    y = h();   // @satisfies REQ-2\n}\n");
        let m = f.find_lines(&text, 1, 6, |_| true);
        assert_eq!(m.into_iter().collect::<Vec<_>>(), [(5, vec!["REQ-1".to_string(), "REQ-2".to_string()])]);
        // with no code line after it in the function, the tag stays put
        let text = lines("void k(void) {\n    work();\n    // @satisfies REQ-9\n}\n");
        let m = f.find_lines(&text, 1, 4, |l| l <= 2);
        assert_eq!(m.into_iter().collect::<Vec<_>>(), [(3, vec!["REQ-9".to_string()])]);
    }

    /// The move never credits a tag to code it was not written for (review of
    /// ea52431): it stops at the next source line, and stays when that line
    /// holds no instrumented code, is a preprocessor line or a closing brace.
    #[test]
    fn a_comment_lines_tag_does_not_move_past_the_next_source_line() {
        let f = Config::default().finder().unwrap();
        let at = |src: &str, end: u32, code: &dyn Fn(u32) -> bool| f.find_lines(&lines(src), 1, end, code).into_keys().collect::<Vec<_>>();
        // the code under it is compiled out: the tag is not the live line's,
        // and, in an arm that shows nothing compiled, counts for nothing
        let src = "void control_step(int x) {\n#ifdef ENABLE_LIMITER\n    /* @satisfies REQ-LIM */\n    apply_limit(x);\n#endif\n    send_output(x);\n}\n";
        assert!(at(src, 7, &|l| l == 1 || l >= 6).is_empty());
        // a declaration with nothing to run
        assert_eq!(at("void g(void) {\n    // @satisfies REQ-1\n    int y;\n    y = h();\n}\n", 5, &|l| l != 2 && l != 3), [2]);
        // a preprocessor line, and a closing brace
        assert_eq!(at("void g(void) {\n    // @satisfies REQ-1\n#if X\n    y = h();\n#endif\n}\n", 6, &|_| true), [2]);
        assert_eq!(at("void g(int x) {\n    if (x) {\n        // @satisfies REQ-1\n    }\n    return;\n}\n", 6, &|_| true), [3]);
        // lines of code that start like a comment are code: they keep their
        // own tag
        for src in [
            "void g(int *p) {\n    *p = 0;   // @satisfies REQ-3\n    done();\n}\n",
            "void g(int n) {\n    --n;   // @satisfies REQ-3\n    done();\n}\n",
            "void g(void) {\n    /* x */ x = 0;   // @satisfies REQ-3\n    done();\n}\n",
        ] {
            assert_eq!(at(src, 4, &|l| l != 2), [2], "{src}");
        }
        // a `//` inside a string is not a comment, and the tag in it no tag
        assert!(at("void g(void) {\n    puts(\"// @satisfies REQ-3\");\n    done();\n}\n", 4, &|l| l != 2).is_empty());
    }

    /// The declaration skip judges lines by their code, comments taken out
    /// (review of 134b5ff and ea52431).
    #[test]
    fn the_declaration_skip_reads_code_not_comments() {
        let f = Config::default().finder().unwrap();
        let find = |src: &str, start: u32, end: u32| f.find(&lines(src), start, end);
        // a statement or block ending in a trailing comment still ends the skip
        assert!(find("/* @satisfies REQ-1 */\nint proto(void);   /* forward declaration */\nint c(void)\n{\n    return 3;\n}\n", 4, 6).is_empty());
        assert!(find("int a(void)\n{\n    return 1;   /* @satisfies REQ-A */\n} /* end a */\nint b(void)\n{\n    return 2;\n}\n", 6, 8).is_empty());
        // and a declaration line with a trailing comment does not end it
        assert_eq!(find("// @satisfies REQ-1\nint f(int a, /* lower */\n      int b) // two\n{\n    return a;\n}\n", 4, 6), ["REQ-1"]);
        // a C++ member initialiser is the declaration's
        assert_eq!(find("// @satisfies REQ-1\nWidget::Widget(int x)\n    : value{x}\n{\n}\n", 4, 5), ["REQ-1"]);
        // a declaration line that starts with `*` is code
        assert_eq!(find("/* @satisfies REQ-1 */\nstatic const char\n*find_item(\n    int id)\n{\n    return 0;\n}\n", 5, 7), ["REQ-1"]);
        // a comment inside the parameter list, and a block comment with no
        // leading `*` between the signature and the brace
        assert_eq!(find("/* @satisfies REQ-1 */\nint wide(\n    /* lower bound */\n    int lo,\n    int hi)\n{\n    return lo + hi;\n}\n", 6, 8), ["REQ-1"]);
        assert_eq!(find("/* @satisfies REQ-1 */\nint f(int x)\n/* a note\n   @satisfies REQ-2 */\n{\n    return x;\n}\n", 5, 7), ["REQ-1", "REQ-2"]);
        // an escaped quote in a character literal does not open a string that
        // swallows the comment after it (review of 9df8416)
        assert!(find("/* @satisfies REQ-1 */\nstatic const char q[] = {'\\'','\"'}; /* quote chars */\nint g(void)\n{\n    return 0;\n}\n", 4, 6).is_empty());
        let text = lines("void f(void) {\n    const char q[] = {'\\'','\"'}; /*\n     * @satisfies REQ-1\n     */\n    work();\n}\n");
        assert_eq!(f.find_lines(&text, 1, 6, |_| true).into_keys().collect::<Vec<_>>(), [5]);
    }

    /// A long block comment above a declaration is comment, not a
    /// declaration, however far above it opens and whatever it holds: the
    /// skip does not walk into it and carry the header scan past `lookback`
    /// (review of 9df8416 and c9b5ca9).
    #[test]
    fn a_long_block_comment_above_a_declaration_is_not_code() {
        let mut src = String::from("/*\n");
        for n in 2..=64 {
            src += match n {
                10 => " * @satisfies REQ-FAR\n",
                35 => " * @satisfies REQ-OUTSIDE\n",
                _ => " * note\n",
            };
        }
        src += " */\nint f(int x)\n{\n    return x;\n}\n";
        let f = Config::default().finder().unwrap();
        assert!(f.find(&lines(&src), 67, 69).is_empty(), "both tags are more than lookback = 30 lines above");
        let mut src = String::from("/*\n");
        for _ in 2..=33 {
            src += " * note\n";
        }
        src += " * @satisfies REQ-1\n */\nint f(int x)\n{\n    return x;\n}\n";
        let none = Config { requirements: Requirements { lookback: 0, ..Config::default().requirements }, ..Config::default() }.finder().unwrap();
        assert!(none.find(&lines(&src), 37, 39).is_empty(), "lookback = 0 reads no comment above");
        // a `//` (a URL) or a `/*` inside the comment, before its `*/`
        // (the brace is on line 37; with the default lookback, the tag two
        // lines above the signature is read, so these look at the right lines)
        let src = src.replace(" */\nint f", " * See https://example.com/spec */\nint f");
        assert_eq!(f.find(&lines(&src), 37, 39), ["REQ-1"]);
        assert!(none.find(&lines(&src), 37, 39).is_empty(), "a URL on the closing line");
        let src = src.replacen(" * note\n", " * note /* not nested\n", 1);
        assert_eq!(f.find(&lines(&src), 37, 39), ["REQ-1"]);
        assert!(none.find(&lines(&src), 37, 39).is_empty(), "a `/*` inside the comment");
        // a lookback that cannot be added to does not panic
        let huge = Config { requirements: Requirements { lookback: usize::MAX, ..Config::default().requirements }, ..Config::default() }.finder().unwrap();
        assert_eq!(huge.find(&lines("// @satisfies REQ-1\nint f(int x)\n{\n    return x;\n}\n"), 3, 5), ["REQ-1"]);
    }

    /// What stands above an Allman declaration and ends it (review of
    /// c9b5ca9): an access specifier or label, and the body of a multi-line
    /// macro. A C++ member initialiser is the declaration's, on the
    /// signature line or in trailing-comma style.
    #[test]
    fn access_specifiers_macros_and_initialisers_around_a_declaration() {
        let f = Config::default().finder().unwrap();
        let find = |src: &str, start: u32, end: u32| f.find(&lines(src), start, end);
        assert!(find("class Widget {\nprivate:\n    int x;\n    // @satisfies REQ-PRIV\npublic:\n    int get(void)\n    {\n        return x;\n    }\n};\n", 7, 9).is_empty());
        assert!(find("/* @satisfies REQ-MACRO */\n#define LIMIT(x) \\\n    ((x) > 10 ? 10 : (x))\nint f(int x)\n{\n    return x;\n}\n", 5, 7).is_empty());
        assert_eq!(find("// @satisfies REQ-1\nWidget::Widget(int x) : value{x}\n{\n}\n", 3, 4), ["REQ-1"]);
        assert_eq!(find("// @satisfies REQ-1\nWidget::Widget(int x, int y)\n    : a{x},\n      b{y}\n{\n}\n", 5, 6), ["REQ-1"]);
        // a one-line body above is a previous function's, not a declaration
        assert!(find("/* @satisfies REQ-1 */\nint a(void) {}\nint b(void)\n{\n    return 2;\n}\n", 4, 6).is_empty());
        assert!(find("/* @satisfies REQ-1 */\nint a(void) { return 1; }\nint b(void)\n{\n    return 2;\n}\n", 4, 6).is_empty());
    }

    /// Review of 7374ce1: the header scan judges lines by their code; a
    /// one-line body with a qualifier or a comment before its braces is not
    /// an initialiser; a constructor's multi-line parameter list ending in
    /// `) :` is the declaration's; strings are followed across lines.
    #[test]
    fn header_scan_bodies_constructors_and_strings() {
        let f = Config::default().finder().unwrap();
        let find = |src: &str, start: u32, end: u32| f.find(&lines(src), start, end);
        // a statement that starts with a comment or a `*` ends the header
        assert!(find("/* @satisfies REQ-1 */\n/* forward decl */ int proto(void);\nint f(int x)\n{\n    return x;\n}\n", 4, 6).is_empty());
        assert!(find("static const char\n*table_name = \"default\"; /* @satisfies REQ-VAR */\nint f(int x)\n{\n    return x;\n}\n", 4, 6).is_empty());
        assert!(find("/* @satisfies REQ-1 */\n/* forward decl */ int proto(void);\nint f(int x) {\n    return x;\n}\n", 3, 5).is_empty(), "K&R too");
        // a block comment's lines with no leading `*` are comment
        assert_eq!(find("/*\n   Clamp input to range.\n   @satisfies REQ-1\n*/\nint f(int x)\n{\n    return x;\n}\n", 6, 8), ["REQ-1"]);
        assert_eq!(find("/*\n   @satisfies REQ-1\n*/\nint f(int x) {\n    return x;\n}\n", 4, 6), ["REQ-1"]);
        // attributes are still read through; `--` opens no comment in C,
        // C++ or Rust, so the tag after it is code and names nothing
        assert_eq!(find("/// @satisfies REQ-1\n#[inline]\nfn f() {\n}\n", 3, 4), ["REQ-1"]);
        assert!(find("-- @satisfies REQ-1\nfunction f\n", 2, 2).is_empty());
        // one-line bodies above are a previous function's
        for body in ["void a(void) /* stub */ {}", "void a() const {}", "void a() noexcept {}", "void a() const{}", "Widget::Widget(int x) : v(x) {}", "namespace detail {}"] {
            assert!(find(&format!("/* @satisfies REQ-1 */\n{body}\nvoid b(void)\n{{\n    return;\n}}\n"), 4, 6).is_empty(), "{body}");
        }
        // a constructor whose parameter list ends on a later line in `) :`
        assert_eq!(find("// @satisfies REQ-1\nWidget::Widget(\n    int a,\n    int b) :\n    a_(a),\n    b_(b)\n{\n}\n", 7, 8), ["REQ-1"]);
        // raw and multi-line strings do not open a comment
        let text = lines("void a(void) {\n    const char *s = R\"(quote \" /* not a comment)\";\n}\nvoid b(void) {\n    // @satisfies REQ-1\n    work();\n}\n");
        assert_eq!(f.find_lines(&text, 4, 7, |_| true).into_keys().collect::<Vec<_>>(), [6]);
        let text = lines("fn a() {\n    let s = r#\"quote \" /* not a comment\"#;\n}\nfn b() {\n    // @satisfies REQ-1\n    work();\n}\n");
        assert_eq!(f.find_lines(&text, 4, 7, |_| true).into_keys().collect::<Vec<_>>(), [6]);
        let text = lines("fn a() {\n    let s = \"two\n    lines /* not a comment\";\n}\nfn b() {\n    // @satisfies REQ-1\n    work();\n}\n");
        assert_eq!(f.find_lines(&text, 5, 8, |_| true).into_keys().collect::<Vec<_>>(), [7]);
    }

    /// Review of 7f9139b: an initialiser is told from a body by the word
    /// before its brace group, and raw strings are told from macros.
    #[test]
    fn initialisers_bodies_and_raw_strings_told_apart() {
        let f = Config::default().finder().unwrap();
        let find = |src: &str, start: u32, end: u32| f.find(&lines(src), start, end);
        for init in ["is_final{f}", "data{{0, 0}}", "data{ {0, 0} }"] {
            assert_eq!(find(&format!("// @satisfies REQ-1\nState::State(bool f)\n    : {init}\n{{\n}}\n"), 4, 5), ["REQ-1"], "{init}");
        }
        for body in ["fn a() -> Point { Point{x: 0} }", "void a() volatile{}", "namespace detail{}"] {
            assert!(find(&format!("/// @satisfies REQ-1\n{body}\nfn b()\n{{\n    work();\n}}\n"), 4, 6).is_empty(), "{body}");
        }
        let at = |src: &str, start: u32, end: u32| f.find_lines(&lines(src), start, end, |_| true).into_keys().collect::<Vec<_>>();
        assert_eq!(at("fn a() {\n    let s = cr#\"quote \" /* not a comment\"#;\n}\nfn b() {\n    // @satisfies REQ-1\n    work();\n}\n", 4, 7), [6]);
        // `R` a macro before an ordinary string: not a raw string
        let src = "#define R \"prefix/\"\nvoid a(void) {\n    use(R\"file\", f(1));\n}\n/* @satisfies REQ-1 */\nvoid b(void) {\n    work();\n}\n";
        assert_eq!(find(src, 6, 8), ["REQ-1"]);
        assert_eq!(find(&src.replace("use(R\"file\", f(1));", "log(R\"bad (x)\");"), 6, 8), ["REQ-1"]);
    }

    /// A coverage export names a function starting past the end of the source
    /// file on disk -- a stale export, evidence from another build, or a file
    /// edited since ingest. The header lookback walked backwards from that
    /// line and indexed the text directly.
    #[test]
    fn a_function_starting_past_the_end_of_the_file_does_not_panic() {
        let cfg = Config::default().finder().unwrap();
        let text: Vec<String> = ["int f(void) {", "  return 1;", "}"].iter().map(|s| s.to_string()).collect();
        // the file has 3 lines; the export claims the function starts at 40
        let tags = cfg.find(&text, 40, 45);
        assert!(tags.is_empty(), "nothing to find, and nothing to panic over: {tags:?}");
        let per_line = cfg.find_lines(&text, 40, 45, |_| true);
        assert!(per_line.is_empty());
    }

    /// The message and where, never the line itself (#342).
    #[test]
    fn a_parse_error_names_the_position_but_not_the_source_line() {
        let text = "[requirements]\nSECRET-342 has no equals sign\n";
        let e = format!("{:#}", Config::parse(text, Path::new("/x/butterfly.toml")).unwrap_err());
        assert!(e.contains("/x/butterfly.toml") && e.contains("line 2, column"), "{e}");
        assert!(!e.contains("SECRET-342"), "the offending line is not echoed: {e}");
        assert!(!e.contains('|'), "nor toml's source excerpt: {e}");
    }

    /// serde's message quotes a mistyped value; an untrusted config's error
    /// does not carry it (#346 review). A syntax error is still placed.
    #[test]
    fn an_untrusted_parse_error_carries_no_value_from_the_file() {
        let typed = "requirements = \"DUMMY_PRIVATE_VALUE\"\n";
        let e = format!("{:#}", Config::parse_untrusted(typed, Path::new("/x/butterfly.toml")).unwrap_err());
        assert!(e.contains("/x/butterfly.toml") && e.contains("line 1, column"), "{e}");
        assert!(!e.contains("DUMMY_PRIVATE_VALUE"), "the mistyped value is not echoed: {e}");

        let syntax = "[requirements]\nSECRET-346 has no equals sign\n";
        let e = format!("{:#}", Config::parse_untrusted(syntax, Path::new("/x/butterfly.toml")).unwrap_err());
        assert!(e.contains("line 2, column") && !e.contains("SECRET-346"), "{e}");
    }

    #[test]
    fn custom_patterns_and_scopes() {
        let cfg: Config = toml::from_str(
            r#"[requirements]
patterns = ['REQ-[0-9]+', 'Implements:\s*(\S+)']
scope = "both"
"#,
        )
        .unwrap();
        let f = cfg.finder().unwrap();
        let text: Vec<String> = ["// Implements: SRS-42", "int f(void) {", "  /* REQ-7 */", "}"].iter().map(|s| s.to_string()).collect();
        assert_eq!(f.find(&text, 2, 4), vec!["SRS-42".to_string(), "REQ-7".to_string()]);
        let d = Config::default().finder().unwrap();
        let text: Vec<String> = ["/* @satisfies LLR-1 */", "int g() {}"].iter().map(|s| s.to_string()).collect();
        assert_eq!(d.find(&text, 2, 2), vec!["LLR-1".to_string()]);
    }
}

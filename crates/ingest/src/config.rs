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
use regex::Regex;
use serde::Deserialize;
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
    #[serde(default = "default_patterns")]
    pub patterns: Vec<String>,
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
        Self { patterns: default_patterns(), scope: default_scope(), lookback: default_lookback(), keys: Keys::default() }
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
    vec![r"@satisfies\s+([A-Za-z0-9_.:/-]+)".into(), r"@verifies\s+([A-Za-z0-9_.:/-]+)".into(), r"@req(?:uirement)?\s+([A-Za-z0-9_.:/-]+)".into()]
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

pub struct TagFinder {
    pub res: Vec<Regex>,
    pub scope: String,
    pub lookback: usize,
    pub patterns: Vec<String>,
}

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
    pub fn finder(&self) -> Result<TagFinder> {
        let mut res = Vec::new();
        for p in &self.requirements.patterns {
            res.push(Regex::new(p).with_context(|| format!("requirement pattern {p:?}"))?);
        }
        Ok(TagFinder { res, scope: self.requirements.scope.clone(), lookback: self.requirements.lookback, patterns: self.requirements.patterns.clone() })
    }
}

impl TagFinder {
    fn tags_in(&self, line: &str, out: &mut Vec<String>) {
        for re in &self.res {
            for c in re.captures_iter(line) {
                let tag = c.get(1).map(|m| m.as_str()).unwrap_or_else(|| c.get(0).unwrap().as_str()).to_string();
                if !tag.is_empty() && !out.contains(&tag) {
                    out.push(tag);
                }
            }
        }
    }

    /// Tags on individual lines of the body, regardless of scope: the object
    /// code of those lines implements them. `has_code(l)` says whether line
    /// `l` holds instrumented code.
    ///
    /// A tag on a comment line of its own is the next line's that holds
    /// source code, when that line holds instrumented code: on the comment
    /// line it claimed 0 of 0 lines, a requirement no test could verify
    /// (#13). It moves over blank and comment lines only. When the next
    /// source line holds no instrumented code (compiled out, or a declaration
    /// with nothing to run), or is a preprocessor line or a closing brace, or
    /// there is none in the function, the tag stays where it is: moving past
    /// such a line would credit it to code it was not written for.
    pub fn find_lines(&self, text: &[String], line_start: u32, line_end: u32, has_code: impl Fn(u32) -> bool) -> std::collections::BTreeMap<u32, Vec<String>> {
        self.find_lines_in(text, &SourceCode::of(text), line_start, line_end, has_code)
    }

    /// [`find_lines`](Self::find_lines) with the file's [`SourceCode`] read
    /// once for all its functions.
    pub fn find_lines_in(
        &self,
        text: &[String],
        code: &SourceCode,
        line_start: u32,
        line_end: u32,
        has_code: impl Fn(u32) -> bool,
    ) -> std::collections::BTreeMap<u32, Vec<String>> {
        let mut m: std::collections::BTreeMap<u32, Vec<String>> = std::collections::BTreeMap::new();
        let last = text.len().min(u32::MAX as usize) as u32;
        let Some(start) = line_start.checked_add(1) else { return m };
        let end = line_end.min(last);
        if start > end {
            return m;
        }
        for l in start..=end {
            if let Some(s) = text.get((l - 1) as usize) {
                let mut tags = Vec::new();
                self.tags_in(s, &mut tags);
                if tags.is_empty() {
                    continue;
                }
                let on = m.entry(tag_line(code, l, end, &has_code)).or_default();
                for t in tags {
                    if !on.contains(&t) {
                        on.push(t);
                    }
                }
            }
        }
        m
    }

    /// Tags for the function at `line_start..=line_end` (1-based). With the
    /// header scope, the comment block above the function -- above its first
    /// line, or above its declaration when that first line is an opening
    /// brace of its own -- and the declaration itself: the first line (a K&R
    /// signature line), and with an Allman brace the declaration's lines and
    /// any comment between them and the brace (#13).
    pub fn find(&self, text: &[String], line_start: u32, line_end: u32) -> Vec<String> {
        self.find_in(text, &SourceCode::of(text), line_start, line_end)
    }

    /// [`find`](Self::find) with the file's [`SourceCode`] read once for all
    /// its functions.
    pub fn find_in(&self, text: &[String], code: &SourceCode, line_start: u32, line_end: u32) -> Vec<String> {
        let mut tags = Vec::new();
        if self.scope == "header" || self.scope == "both" {
            let mut header = Vec::new();
            let mut l = line_start as usize;
            let mut looked = 0;
            // A C function's coverage region starts at its opening brace. On
            // a line of its own (Allman style) the declaration sits between
            // that line and the comment above it, so the scan below stopped
            // at the signature and the tag was never seen. Skip back over the
            // declaration first: its lines, however many, up to a blank or
            // comment line or one ending a previous statement or block.
            // Bounded on its own, so `lookback` still counts only the comment
            // lines above.
            //
            // The declaration is the function's, so a tag on it is too: the
            // first line read by neither this scan nor `find_lines` (a K&R
            // signature ending in `{   /* @satisfies X */`), the declaration's
            // lines, and comments between them and the brace or among them
            // (#13).
            //
            // Lines are judged by their code with comments taken out, so a
            // trailing comment neither hides a `;` or `}` that ends the line
            // above nor makes one, and a line of code that starts with `*`
            // or `--` is code (review of 134b5ff).
            let mut first = Vec::new();
            if let Some(line) = text.get(l.wrapping_sub(1)) {
                self.tags_in(line, &mut first);
            }
            let mut declared: std::collections::BTreeMap<usize, Vec<String>> = std::collections::BTreeMap::new();
            // A line continuing a macro definition (`#define F(x) \`) is
            // the macro's, never a declaration's or a header's. Judged by
            // the code of the line above, so a comment ending in `\` (a
            // doc comment's hard line break) continues nothing.
            let in_macro = |n: usize| n >= 2 && code.line(n - 1).ends_with('\\');
            if l >= 2 && code.line(l).starts_with('{') {
                let code_of = |n: usize| code.line(n);
                // Blank, and not inside a block comment.
                let blank = |n: usize| !code.in_comment(n) && text.get(n - 1).is_none_or(|t| t.trim().is_empty());
                let mut skipped = 0;
                while l > 1 && skipped < DECLARATION_LINES {
                    let n = l - 1;
                    if blank(n) || in_macro(n) {
                        break;
                    }
                    if code_of(n).is_empty() {
                        // A block of comment lines: the declaration's when
                        // the line above it continues a declaration, else the
                        // header above the declaration.
                        let mut top = n;
                        while top > 1 && code_of(top - 1).is_empty() && !blank(top - 1) && skipped + (n - top + 1) <= DECLARATION_LINES {
                            top -= 1;
                        }
                        if top <= 1 || skipped + (n - top + 1) > DECLARATION_LINES || in_macro(top - 1) || !continues_declaration(code_of(top - 1)) {
                            break;
                        }
                        for k in top..=n {
                            self.tags_in(&text[k - 1], declared.entry(k).or_default());
                        }
                        skipped += n - top + 1;
                        l = top;
                        continue;
                    }
                    if !continues_declaration(code_of(n)) {
                        break;
                    }
                    self.tags_in(&text[n - 1], declared.entry(n).or_default());
                    l = n;
                    skipped += 1;
                }
            }
            while l > 1 && looked < self.lookback {
                l -= 1;
                looked += 1;
                // `line_start` comes from the coverage export and the text
                // from the file on disk, and the two need not agree: a stale
                // export, evidence handed over from another build, or a file
                // edited since ingest all name lines the file no longer has.
                // The two body loops in this file already ask with `get`;
                // this one indexed directly and panicked mid-ingest, before
                // `Evidence::validate` exists to have an opinion.
                let Some(line) = text.get(l - 1) else { continue };
                let s = line.trim();
                // Comment or blank by its code, comments taken out, so a
                // statement that starts with a comment or a `*` ends the
                // header, and a block comment's lines with no leading `*` do
                // not (review of 7374ce1). An attribute or preprocessor line
                // is read through, as before, judged by its code so a comment
                // before it does not change that; a `--` comment by how it
                // starts.
                if !code.line(l).is_empty() && (in_macro(l) || !(code.line(l).starts_with('#') || s.starts_with("--"))) {
                    break;
                }
                self.tags_in(s, &mut header);
            }
            header.reverse();
            for t in header.into_iter().chain(declared.into_values().flatten()).chain(first) {
                if !tags.contains(&t) {
                    tags.push(t);
                }
            }
        }
        if self.scope == "body" || self.scope == "both" {
            let last = text.len().min(u32::MAX as usize) as u32;
            for l in line_start.max(1)..=line_end.min(last) {
                if let Some(s) = text.get((l - 1) as usize) {
                    self.tags_in(s, &mut tags);
                }
            }
        }
        tags
    }
}

/// The most lines of a declaration skipped back over to reach the comment
/// above a function whose opening brace is on a line of its own.
const DECLARATION_LINES: usize = 32;

/// Whether `code`, a line's code with its comments taken out, can be a line of
/// a declaration above an opening brace: not empty, not a preprocessor line,
/// not ending a statement or opening a block, and not an access specifier,
/// label or case (`public:`). A line ending in `}` is a C++ member
/// initialiser (`: value{x}`, `b{y}`) and still the declaration's, unless it
/// closes a block (`}`) or is a body on one line (`int a(void) { return 1; }`,
/// `void f() {}`).
fn continues_declaration(code: &str) -> bool {
    if code.is_empty() || code.starts_with('#') || code.ends_with(';') || code.ends_with('{') {
        return false;
    }
    if code.ends_with(':') && !code.contains(['(', ')']) {
        return false;
    }
    if code.ends_with('}') {
        // An initialiser's braces follow its name or type with nothing
        // between (`value{x}`, `data{{0, 0}}`, `vector<int>{}`); a body's
        // follow a `)`, a qualifier or a space (`f() {}`, `f() const{}`,
        // `fn a() -> P { P{x: 0} }`), and a namespace's its name. The braces
        // are the line's last group, matched from its end.
        let b = code.as_bytes();
        let mut depth = 0usize;
        let mut open = None;
        for (k, &c) in b.iter().enumerate().rev() {
            match c {
                b'}' => depth += 1,
                b'{' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        open = Some(k);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(open) = open else { return false };
        let word_start = b[..open].iter().rposition(|&c| !(c.is_ascii_alphanumeric() || c == b'_')).map_or(0, |k| k + 1);
        let word = &code[word_start..open];
        let named = match b[..open].last() {
            Some(b'>') => true,
            Some(c) if c.is_ascii_alphanumeric() || *c == b'_' => !["const", "volatile", "noexcept", "override", "final", "mutable"].contains(&word),
            _ => false,
        };
        return named && !code.starts_with("namespace") && !code.starts_with('}') && !code.contains(';');
    }
    true
}

/// A source file's lines with their comments taken out, read once per file
/// from its first line so every block comment is followed from where it
/// opens (review of c9b5ca9).
pub struct SourceCode(Vec<(String, bool)>);

impl SourceCode {
    pub fn of(text: &[String]) -> Self {
        SourceCode(code_parts(text))
    }
    /// Whether line `n` (1-based) starts inside a block comment.
    fn in_comment(&self, n: usize) -> bool {
        n.checked_sub(1).and_then(|i| self.0.get(i)).is_some_and(|c| c.1)
    }
    /// Line `n`'s code (1-based); empty for a blank or comment-only line, or
    /// one the file does not have.
    fn line(&self, n: usize) -> &str {
        n.checked_sub(1).and_then(|i| self.0.get(i)).map_or("", |c| c.0.as_str())
    }
}

/// The line an in-body requirement tag on line `l` is about: its own where
/// it holds code; on a comment line of its own, the next line with code up to
/// `end`, where the compiler emitted code for it (`has_code`) and it neither
/// closes a block nor is a preprocessor line; else its own. One rule for the
/// ingest's line tags and the trace view's (T3), so that the two never
/// place one tag on two lines.
pub fn tag_line(code: &SourceCode, l: u32, end: u32, has_code: impl Fn(u32) -> bool) -> u32 {
    let code_of = |n: u32| code.line(n as usize);
    if !code_of(l).is_empty() {
        return l;
    }
    let Some(next) = l.checked_add(1) else { return l };
    match (next..=end).find(|&n| !code_of(n).is_empty()) {
        Some(n) if has_code(n) && !code_of(n).starts_with(['}', '#']) => n,
        _ => l,
    }
}

/// Every line of `text` with comments taken out and trimmed: `//` to the end
/// of the line, and `/* */` followed across lines. String literals are kept
/// whole, so a `//` or `/*` in one is not a comment, and followed across
/// lines: a string continued on the next line (Rust, or C with a `\`), a C++
/// raw string (`R"delim(...)delim"`) and a Rust raw string (`r#"..."#`). A
/// line of comment only, or blank, is empty. Each line comes with whether it
/// starts inside a block comment, so a blank line there is comment.
fn code_parts(text: &[String]) -> Vec<(String, bool)> {
    /// Where a line starts: in code, in a block comment, or in a string that
    /// ends at `end` (`None`: a `"` not escaped by `\`).
    enum In {
        Code,
        Comment,
        Str(Option<Vec<u8>>),
    }
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut out: Vec<(String, bool)> = Vec::with_capacity(text.len());
    let mut state = In::Code;
    for line in text {
        let starts_in_comment = matches!(state, In::Comment);
        let b = line.as_bytes();
        let mut code = Vec::new();
        let mut i = 0;
        while i < b.len() {
            match &state {
                In::Comment => {
                    if b[i..].starts_with(b"*/") {
                        state = In::Code;
                        i += 2;
                    } else {
                        i += 1;
                    }
                    continue;
                }
                In::Str(end) => {
                    match end {
                        None if b[i] == b'\\' => {
                            code.extend_from_slice(&b[i..(i + 2).min(b.len())]);
                            i += 2;
                        }
                        None if b[i] == b'"' => {
                            code.push(b'"');
                            state = In::Code;
                            i += 1;
                        }
                        Some(e) if b[i..].starts_with(e) => {
                            code.extend_from_slice(e);
                            i += e.len();
                            state = In::Code;
                        }
                        _ => {
                            code.push(b[i]);
                            i += 1;
                        }
                    }
                    continue;
                }
                In::Code => {}
            }
            if b[i..].starts_with(b"//") {
                break;
            }
            if b[i..].starts_with(b"/*") {
                state = In::Comment;
                code.push(b' ');
                i += 2;
                continue;
            }
            let free = |k: usize| k == 0 || !ident(b[k - 1]);
            // A Rust raw string: r"..", r#".."#, br#".."#, cr#".."#.
            if b[i] == b'r' && (free(i) || (matches!(b[i - 1], b'b' | b'c') && free(i - 1))) {
                let hashes = b[i + 1..].iter().take_while(|&&c| c == b'#').count();
                if b.get(i + 1 + hashes) == Some(&b'"') {
                    let mut end = vec![b'"'];
                    end.extend(std::iter::repeat_n(b'#', hashes));
                    code.extend_from_slice(&b[i..i + 2 + hashes]);
                    i += 2 + hashes;
                    state = In::Str(Some(end));
                    continue;
                }
            }
            // A C++ raw string: R"delim(..)delim", with an encoding prefix
            // (u8R, uR, UR, LR) or none.
            if b[i] == b'R'
                && b.get(i + 1) == Some(&b'"')
                && (free(i) || [&b"u8"[..], b"u", b"U", b"L"].iter().any(|p| i >= p.len() && &b[i - p.len()..i] == *p && free(i - p.len())))
            {
                // The delimiter is at most 16 characters, none of them a
                // space, `(`, `)`, `\` or `"`; otherwise this is not a raw
                // string (`R` a macro before an ordinary one).
                let open = b[i + 2..].iter().take(17).position(|&c| c == b'(');
                if let Some(open) = open.filter(|&o| !b[i + 2..i + 2 + o].iter().any(|c| c.is_ascii_whitespace() || matches!(c, b')' | b'\\' | b'"'))) {
                    let delim = &b[i + 2..i + 2 + open];
                    let mut end = vec![b')'];
                    end.extend_from_slice(delim);
                    end.push(b'"');
                    code.extend_from_slice(&b[i..i + 3 + open]);
                    i += 3 + open;
                    state = In::Str(Some(end));
                    continue;
                }
            }
            if b[i] == b'"' {
                code.push(b'"');
                i += 1;
                state = In::Str(None);
                continue;
            }
            // A character literal: one byte ('x'), an escape ('\n', '\'',
            // '\x41'), or one UTF-8 character. A lone ' (a Rust lifetime) is
            // code.
            let close = if b[i] == b'\'' {
                match b.get(i + 1) {
                    Some(b'\\') => (i + 3..b.len().min(i + 13)).find(|&j| b[j] == b'\''),
                    Some(c) if *c >= 0x80 => (i + 2..b.len().min(i + 6)).find(|&j| b[j] == b'\''),
                    Some(_) => (b.get(i + 2) == Some(&b'\'')).then_some(i + 2),
                    None => None,
                }
            } else {
                None
            };
            match close {
                Some(j) => {
                    code.extend_from_slice(&b[i..=j]);
                    i = j + 1;
                }
                None => {
                    code.push(b[i]);
                    i += 1;
                }
            }
        }
        out.push((String::from_utf8_lossy(&code).trim().to_string(), starts_in_comment));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lines(src: &str) -> Vec<String> {
        src.lines().map(str::to_string).collect()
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
    /// a K&R signature line is the function's. It was read by neither the
    /// header scan (lines above the first) nor `find_lines` (lines after it).
    #[test]
    fn a_tag_on_the_declaration_is_the_functions() {
        let f = Config::default().finder().unwrap();
        let text = lines("int limit(int x, int lo, int hi) {   /* @satisfies REQ-A */\n    if (x < lo) return lo;   /* @satisfies REQ-C */\n    return x;\n}\n");
        assert_eq!(f.find(&text, 1, 4), ["REQ-A"], "the signature line; REQ-C is line-level only");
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
        // the code under it is compiled out: the tag is not the live line's
        let src = "void control_step(int x) {\n#ifdef ENABLE_LIMITER\n    /* @satisfies REQ-LIM */\n    apply_limit(x);\n#endif\n    send_output(x);\n}\n";
        assert_eq!(at(src, 7, &|l| l == 1 || l >= 6), [3]);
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
        // a `//` inside a string is not a comment
        assert_eq!(at("void g(void) {\n    puts(\"// @satisfies REQ-3\");\n    done();\n}\n", 4, &|l| l != 2), [2]);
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
        // attributes and `--` comments are still read through
        assert_eq!(find("/// @satisfies REQ-1\n#[inline]\nfn f() {\n}\n", 3, 4), ["REQ-1"]);
        assert_eq!(find("-- @satisfies REQ-1\nfunction f\n", 2, 2), ["REQ-1"]);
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

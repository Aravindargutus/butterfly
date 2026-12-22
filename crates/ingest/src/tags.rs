// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Produce a source definition index from Universal Ctags.
//!
//! Optional and self-contained: it runs an external `ctags`, and if there is
//! no usable one, `produce` says so and nothing else is affected. It reads the
//! source set from the evidence, so the index describes exactly the files the
//! evidence covers, plus the headers those files pull in.

use anyhow::{bail, Context, Result};
use butterfly_model::tags::{Tag, Tags, TAGS_SCHEMA};
use butterfly_model::Evidence;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Find a Universal Ctags and confirm it is one -- BSD/Exuberant ctags do not
/// speak the JSON we parse. Order: an explicit path, then `BUTTERFLY_CTAGS`,
/// then `ctags` on `PATH`.
pub fn find_ctags(explicit: Option<&Path>) -> Option<PathBuf> {
    find_ctags_in(explicit, std::env::var_os("BUTTERFLY_CTAGS").as_deref(), std::env::var_os("PATH").as_deref())
}

/// [`find_ctags`] with its inputs explicit, so it can be tested.
///
/// An explicit choice -- the flag, or the variable when there is no flag --
/// is honoured or refused, never quietly swapped for a different binary on
/// PATH: a wrong choice should surface, not hide. The variable used to be one
/// candidate ahead of `ctags` on PATH, so a `BUTTERFLY_CTAGS` that was not
/// Universal Ctags fell through to whatever PATH held (#246). Every answer
/// is an absolute path, because that is what runs and what is recorded.
fn find_ctags_in(explicit: Option<&Path>, env: Option<&std::ffi::OsStr>, path_var: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    let chosen = explicit.map(Path::to_path_buf).or_else(|| env.filter(|e| !e.is_empty()).map(PathBuf::from));
    let bin = match chosen {
        Some(p) => std::path::absolute(&p).unwrap_or(p),
        None => crate::provenance::resolve_in(path_var?, "ctags")?,
    };
    is_universal(&bin).then_some(bin)
}

/// The first line of a candidate's `--version`, or `None`.
///
/// The candidate is whatever the operator or PATH named, so the probe is
/// untrusted too: it runs as a bounded helper probe, which answers at once
/// or not at all (review of #32, #246).
fn version_line(bin: &Path) -> Option<String> {
    let out = crate::helper::run(bin, &[std::ffi::OsStr::new("--version")], None, crate::helper::Bounds::probe()).ok()?;
    Some(String::from_utf8_lossy(&out).lines().next().unwrap_or_default().to_string())
}

/// Is this a Universal Ctags? BSD and Exuberant ctags do not speak the JSON we
/// parse, and both would otherwise pass a bare existence check.
fn is_universal(bin: &Path) -> bool {
    version_line(bin).map(|v| v.contains("Universal Ctags")).unwrap_or(false)
}

/// The line of `file.text` that ctags' line `line`, counted at `\n` alone,
/// stands for. Where the file's compiler ends a line at a lone `\r` too, one
/// ctags line is several of the evidence's, and ctags' definition is on one
/// of them:
///
/// * an analysed function's, whose coverage starts at `body` (on this `\n`
///   line, or after it where the brace is on a later one): the last of them
///   up to `body` that holds its name, the declarator rather than a
///   prototype before it; else `body` if it is on this `\n` line, else the
///   first;
/// * any other: the first of them that holds its name, else the first.
///
/// A name is looked for only where ctags gives a plain one, identifiers
/// joined by `::`, and then as its last identifier, a whole word: the line
/// that defines it holds it, so the first line that holds it is never past
/// the definition. ctags normalises the spelling of the rest -- `operator +`,
/// `~S`, `operator const char*` -- and the source need not spell them so;
/// they take the first line, or `body`. Past the file's end the line is left
/// as ctags gave it.
fn text_line(file: &butterfly_model::SourceFile, line: u32, name: &str, body: Option<u32>) -> u32 {
    let Some((first, last)) = file.newline_line_span(line) else { return line };
    let body = body.filter(|&b| b >= first);
    let on_it = body.filter(|&b| b <= last);
    let Some(word) = plain_name(name).filter(|_| first != last) else { return on_it.unwrap_or(first) };
    let named = |l: &u32| l.checked_sub(1).and_then(|i| file.text.get(i as usize)).is_some_and(|t| holds_word(t, word));
    match body {
        Some(b) => (first..=b.min(last)).rev().find(named).or(on_it).unwrap_or(first),
        None => (first..=last).find(named).unwrap_or(first),
    }
}

/// The line of `file.text` that ctags' end line `end`, counted at `\n`
/// alone, stands for: the analysed function's own last line `body_end` where
/// it falls within that `\n` line, so a function sharing it with the next
/// one ends where it ends; else the `\n` line's last. Past the file's end the
/// line is left as ctags gave it.
fn text_end(file: &butterfly_model::SourceFile, end: u32, body_end: Option<u32>) -> u32 {
    match file.newline_line_span(end) {
        Some((first, last)) => body_end.filter(|b| (first..=last).contains(b)).unwrap_or(last),
        None => end,
    }
}

/// A tag's first and last lines in `file.text`, from ctags' `line` and
/// `end`, counted at `\n` alone. `func` is the analysed function the tag is
/// linked to by name. Its coverage lines speak for the tag only where they
/// lie within the tag's own: from the first line of its `\n` line to the
/// last of the `\n` line ctags ends it on (or of its own `\n` line, where
/// ctags gives no end). Then the tag is its definition -- its body may start
/// on a later `\n` line than its name -- and they place the tag within `\n`
/// lines it shares with others. A tag linked to a function defined
/// elsewhere -- the other arm of an `#if`, a member of the same name -- is
/// placed as an unlinked one is. The last line is never before the first.
fn tag_lines(file: &butterfly_model::SourceFile, line: u32, end: Option<u32>, name: &str, func: Option<&butterfly_model::Function>) -> (u32, Option<u32>) {
    let own = file.newline_line_span(line).and_then(|(first, last)| {
        let upto = end.and_then(|e| file.newline_line_span(e)).map_or(last, |(_, el)| el).max(last);
        func.filter(|g| first <= g.line_start && g.line_start <= g.line_end && g.line_end <= upto)
    });
    let start = text_line(file, line, name, own.map(|g| g.line_start));
    (start, end.map(|e| text_end(file, e, own.map(|g| g.line_end)).max(start)))
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The last identifier of a ctags name made only of identifiers joined by
/// `::` (`f`, `n::S::f`); `None` for any other (`operator +`, `~S`,
/// `S::operator N::Bar`).
fn plain_name(name: &str) -> Option<&str> {
    let ident = |s: &str| s.chars().next().is_some_and(|c| !c.is_ascii_digit()) && s.chars().all(is_ident);
    name.split("::").all(ident).then(|| name.rsplit("::").next()).flatten()
}

/// Does source line `t` hold the identifier `word` as a whole word?
fn holds_word(t: &str, word: &str) -> bool {
    t.match_indices(word).any(|(at, _)| !t[..at].chars().next_back().is_some_and(is_ident) && !t[at + word.len()..].chars().next().is_some_and(is_ident))
}

/// One raw ctags JSON record, only the fields we use.
#[derive(serde::Deserialize)]
struct Raw {
    name: String,
    path: String,
    line: u32,
    kind: Option<String>,
    #[serde(default)]
    end: Option<u32>,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    scope: Option<String>,
    #[serde(rename = "_type")]
    ty: Option<String>,
}

/// Build the definition index for `ev`, whose file was read from `evidence_path`.
///
/// `source_root` bounds where sources are looked for, exactly as ingest does;
/// `ctags` is the binary from [`find_ctags`].
/// How long `ctags` may run, and how much it may say.
///
/// `produce` points a source parser at a tree butterfly does not control, so
/// the parser is untrusted too (review of #32). It runs as a helper (#246)
/// with its own, tighter ceiling: its whole output is optional.
const CTAGS_MAX_SECS: u64 = 300;
const CTAGS_MAX_STDOUT: u64 = 256 * 1024 * 1024;

pub fn produce(ev: &Evidence, evidence_path: &Path, source_root: &Path, ctags: &Path) -> Result<Outcome> {
    // The filenames in an evidence document are untrusted -- the same input
    // that made arbitrary local files readable in #1. ctags would parse
    // whatever they name and put its symbol names in the index, so every
    // candidate is resolved and required to be inside the source root before
    // it is handed to ctags. One that is not is skipped and counted, never
    // read.
    let root = source_root.canonicalize().with_context(|| format!("resolving the source root {}", source_root.display()))?;

    let mut scan: Vec<PathBuf> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut outside: Vec<String> = Vec::new();
    {
        let mut consider = |p: PathBuf, display: Option<&str>| {
            use std::os::unix::ffi::OsStrExt;
            // Open once and ask the kernel where the descriptor really points,
            // refusing anything outside `root` or hard-linked (#248).
            let Ok(placed) = crate::fsauth::open_placed(&root, &p) else { return };
            if placed.standing != crate::fsauth::Standing::Inside {
                outside.push(display.map(str::to_string).unwrap_or_else(|| placed.real.display().to_string()));
                return;
            }
            if !placed.meta.is_file() {
                return;
            }
            // `ctags -L -` splits paths on newlines; a filename containing
            // `\n`, `\r`, or `\0` would inject arbitrary paths into `-L -`.
            if placed.real.as_os_str().as_bytes().iter().any(|&b| matches!(b, b'\n' | b'\r' | 0)) {
                outside.push(display.map(str::to_string).unwrap_or_else(|| placed.real.display().to_string()));
                return;
            }
            if seen.insert(placed.real.clone()) {
                scan.push(placed.real);
            }
        };
        for f in &ev.files {
            consider(PathBuf::from(&f.path), Some(&f.display));
        }
        collect_headers(&root, 0, &mut |p| consider(p, None));
    }
    outside.sort();
    outside.dedup();
    if scan.is_empty() {
        bail!(
            "no source files inside {} to index{}",
            root.display(),
            if outside.is_empty() { String::new() } else { format!(" ({} named by the evidence resolve outside it)", outside.len()) }
        );
    }

    // ctags, JSON, with the fields we map. `--options=NONE` prevents loading
    // `.ctags.d/*.ctags` from an untrusted working directory or home.
    // `--fields=+neKSZ`: end line, kind (long name), signature, scope. Feed
    // the file list on stdin so a huge argv is not a problem.
    let mut list = Vec::new();
    for p in &scan {
        use std::os::unix::ffi::OsStrExt;
        list.extend_from_slice(p.as_os_str().as_bytes());
        list.push(b'\n');
    }
    let args: Vec<&std::ffi::OsStr> = ["--options=NONE", "--output-format=json", "--fields=+neKSZ", "--extras=+q", "-L", "-", "-f", "-"].iter().map(std::ffi::OsStr::new).collect();
    let bounds = crate::helper::Bounds::standard().with_deadline(std::time::Duration::from_secs(CTAGS_MAX_SECS)).with_stdout(CTAGS_MAX_STDOUT);
    let stdout = match crate::helper::run(ctags, &args, Some(list), bounds) {
        Ok(out) => out,
        Err(crate::helper::HelperError::Failed { stderr, .. }) => bail!("ctags failed: {}", stderr.trim()),
        Err(e) => bail!("{e} The definition index is optional: re-run `butterfly tags` over a smaller --source-root, or leave it out."),
    };

    // evidence path (absolute) -> file_id, and function name -> id for the
    // analysed-function link. A name maps to a function only when it is
    // unambiguous; a name defined in two files is left unlinked rather than
    // linked to the wrong one.
    let file_id: HashMap<PathBuf, usize> = ev.files.iter().enumerate().filter_map(|(i, f)| PathBuf::from(&f.path).canonicalize().ok().map(|c| (c, i))).collect();
    // Keyed by (file, name), not name alone. Two translation units can each
    // have a `static helper`, and linking by name would attach both tags to
    // whichever one the evidence analysed -- sending the viewer to the wrong
    // function's control-flow graph.
    //
    // The bare name is not enough on its own, though. An inline function
    // defined in a header is compiled into *every* translation unit that
    // includes it, so the evidence carries one analysed function per unit --
    // `geom.c:geom_clamp` and `main.c:geom_clamp`, both pointing at the same
    // header line. ctags sees one definition. Matching the qualified form as
    // well finds them, and finding more than one is the answer: there is no
    // single control-flow graph for that definition, so it is left unlinked
    // and the viewer sends the reader to the source line instead. Ambiguity
    // within one file (a C++ overload set) resolves the same way.
    let mut fn_by_place: HashMap<(usize, &str), Option<usize>> = HashMap::new();
    for f in &ev.functions {
        // `sched.c:task_climb` is butterfly's own disambiguation; index the
        // bare name too so a ctags tag can find it
        let bare = f.name.rsplit(':').next().unwrap_or(f.name.as_str());
        // Deduplicated: an unprefixed name is its own bare form, and
        // inserting it twice would mark it ambiguous against itself.
        let mut keys = vec![f.name.as_str()];
        if bare != f.name {
            keys.push(bare);
        }
        for key in keys {
            fn_by_place.entry((f.file_id, key)).and_modify(|e| *e = None).or_insert(Some(f.id));
        }
    }
    let display_of: HashMap<PathBuf, String> = ev.files.iter().filter_map(|f| PathBuf::from(&f.path).canonicalize().ok().map(|c| (c, f.display.clone()))).collect();

    let mut entries = Vec::new();
    for line in String::from_utf8_lossy(&stdout).lines() {
        let r: Raw = match serde_json::from_str(line) {
            Ok(r) => r,
            Err(_) => continue, // ctags prints a leading non-tag line or two
        };
        if r.ty.as_deref() != Some("tag") {
            continue;
        }
        let abs = PathBuf::from(&r.path).canonicalize().unwrap_or_else(|_| PathBuf::from(&r.path));
        let fid = file_id.get(&abs).copied();
        let kind = r.kind.unwrap_or_default();
        // a function tag links to the analysed function only when the evidence
        // has exactly one of that name -- so the viewer can route it to the
        // control-flow view; a header-only inline or a bare type stays a
        // source-line jump.
        let function_id = match (kind.as_str(), fid) {
            ("function", Some(f)) => fn_by_place.get(&(f, r.name.as_str())).copied().flatten(),
            // a function in a file the evidence does not carry cannot be one
            // of its analysed functions
            _ => None,
        };
        let file = fid.and_then(|i| ev.files.get(i)).map(|f| f.display.clone()).or_else(|| display_of.get(&abs).cloned()).unwrap_or_else(|| display_name(&abs, Some(&root)));
        // ctags counts lines at `\n` alone; the evidence, as the compiler
        // does, also at a lone `\r`
        let (line, end) = match fid.and_then(|i| ev.files.get(i)) {
            Some(f) => tag_lines(f, r.line, r.end, &r.name, function_id.and_then(|i| ev.functions.get(i))),
            None => (r.line, r.end),
        };
        entries.push(Tag { name: r.name, kind, language: r.language.unwrap_or_default(), file, line, end, file_id: fid, function_id, scope: r.scope });
    }
    entries.sort_by(|a, b| (a.file.as_str(), a.line, a.name.as_str()).cmp(&(b.file.as_str(), b.line, b.name.as_str())));

    let generator = version_line(ctags).unwrap_or_else(|| "Universal Ctags".to_string());
    // Bounded like every other evidence read: `produce` is a library entry
    // point, so it cannot lean on the CLI having sized the file first, and
    // an evidence whose hash cannot be taken under the cap is one whose hash
    // is simply not recorded -- as it already was for any unreadable file
    // (#231).
    let lim = butterfly_model::limits::Limits::from_env();
    let evidence_sha256 = butterfly_model::limits::read_bounded(evidence_path, butterfly_model::limits::Kind::Evidence, &lim).ok().map(|b| sha_hex(&b)).unwrap_or_default();
    Ok(Outcome { tags: Tags { schema: TAGS_SCHEMA.into(), generator, evidence_sha256, entries }, outside })
}

/// The index, and the evidence-named files that were refused for being
/// outside the source root -- reported so a surprising result is visible
/// rather than silent.
pub struct Outcome {
    pub tags: Tags,
    pub outside: Vec<String>,
}

/// Every `.h`/`.hpp`/`.hh`/`.hxx` under the source root, recursively.
///
/// Directory *symlinks* are not followed: `is_dir()` follows them, so a link
/// pointing at an ancestor is an infinite descent, and one pointing outside
/// the root would walk out of the very boundary the caller enforces on each
/// candidate.
/// Depth is bounded too, so an unusually deep tree cannot exhaust the stack.
fn collect_headers(dir: &Path, depth: u32, push: &mut impl FnMut(PathBuf)) {
    const MAX_DEPTH: u32 = 64;
    if depth > MAX_DEPTH {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(md) = std::fs::symlink_metadata(&p) else { continue };
        if md.file_type().is_symlink() {
            continue;
        }
        if md.is_dir() {
            collect_headers(&p, depth + 1, push);
        } else if md.is_file() && matches!(p.extension().and_then(|x| x.to_str()), Some("h" | "hpp" | "hh" | "hxx" | "H")) {
            push(p);
        }
    }
}

fn display_name(abs: &Path, root: Option<&Path>) -> String {
    root.and_then(|r| abs.strip_prefix(r).ok())
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| abs.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| abs.display().to_string()))
}

fn sha_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ctags line in a file whose compiler ended lines at a lone `\r` is
    /// the first of its compiler lines that names the definition as a word:
    /// not one where the name is part of a longer one, and the last part of
    /// a qualified name is the one looked for.
    #[test]
    fn a_ctags_line_lands_on_the_compiler_line_that_names_the_definition() {
        let s = crate::source_lines::split("int fg, gf; /* f_ */\rint f(void) { return 0; }\rnamespace n { int h; }\n", crate::constructs::Lang::C);
        let file = butterfly_model::SourceFile { text: s.text, newline_lines: s.newline_lines, ..Default::default() };
        assert_eq!(text_line(&file, 1, "f", None), 2, "`fg`, `gf` and `f_` are not `f`");
        assert_eq!(text_line(&file, 1, "n::h", None), 3);
        // a name on none of them falls back to the first; past the end, as is
        assert_eq!(text_line(&file, 1, "zz", None), 1);
        assert_eq!(text_line(&file, 7, "f", None), 7);
        // where the numberings agree, ctags' line is the line
        let plain = butterfly_model::SourceFile { text: vec!["a".into(), "int f;".into()], ..Default::default() };
        assert_eq!(text_line(&plain, 1, "f", None), 1);
        // an analysed function's definition: the declarator up to its body,
        // past a prototype or a comment naming it on the same `\n` line,
        // and the line before the body where the brace is on its own
        let s = crate::source_lines::split("int f(void); /* f */\rint f(void)\r{ return 0; }\n", crate::constructs::Lang::C);
        let file = butterfly_model::SourceFile { text: s.text, newline_lines: s.newline_lines, ..Default::default() };
        assert_eq!(text_line(&file, 1, "f", None), 1, "unlinked, the first naming line");
        assert_eq!(text_line(&file, 1, "f", Some(3)), 2, "the declarator above the body at line 3");
        assert_eq!(text_line(&file, 1, "f", Some(2)), 2);
        assert_eq!(text_line(&file, 1, "zz", Some(2)), 2, "no line names it: the body");
        // a body on a later `\n` line (its brace there): the last line of
        // this one that names it; one before the `\n` line says nothing
        assert_eq!(text_line(&file, 1, "f", Some(9)), 2);
        assert_eq!(text_line(&file, 1, "zz", Some(9)), 1);
        // a name ctags normalises is not looked for: the first line, or the
        // function's own -- never a line that merely shares a word with it
        let s = crate::source_lines::split(
            "namespace N {\rstruct Bar {};\rstruct S {\r  operator N::Bar() const { return {}; }\r  virtual~S() {}\r};\r}\n",
            crate::constructs::Lang::Cpp,
        );
        let file = butterfly_model::SourceFile { text: s.text, newline_lines: s.newline_lines, ..Default::default() };
        assert_eq!(text_line(&file, 1, "N::S::operator N::Bar", None), 1, "not `struct Bar` on line 2");
        assert_eq!(text_line(&file, 1, "operator N::Bar", Some(4)), 4);
        assert_eq!(text_line(&file, 1, "~S", None), 1);
        assert_eq!(text_line(&file, 1, "N::S", None), 3, "a qualified plain name is its last identifier");
    }

    /// Two functions on one `\n` line: ctags ends both on it, and each ends
    /// on its own last line, not on the `\n` line's.
    #[test]
    fn a_ctags_end_line_is_the_functions_own_last_line_within_its_newline_line() {
        let s = crate::source_lines::split("int f(void) {\r  return 1;\r}\rint g(void) {\r  return 2;\r}\nint h;\n", crate::constructs::Lang::C);
        let file = butterfly_model::SourceFile { text: s.text, newline_lines: s.newline_lines, ..Default::default() };
        assert_eq!(text_end(&file, 1, Some(3)), 3, "f ends on its brace");
        assert_eq!(text_end(&file, 1, Some(6)), 6, "g on its own");
        // not a linked function, or one whose end is elsewhere: the `\n` line's last
        assert_eq!(text_end(&file, 1, None), 6);
        assert_eq!(text_end(&file, 1, Some(7)), 6);
        assert_eq!(text_end(&file, 2, None), 7);
        // past the end, as ctags gave it
        assert_eq!(text_end(&file, 9, Some(3)), 9);
    }

    /// A tag linked by name to a function defined elsewhere is not placed by
    /// that function's lines: the `#else` arm's `f` here, with coverage for
    /// the `#ifdef` arm's on lines 2-4, starts and ends within its own `\n`
    /// line, the last line never before the first.
    #[test]
    fn a_tag_linked_to_a_function_defined_elsewhere_is_placed_on_its_own_lines() {
        let s = crate::source_lines::split("#ifdef A\nvoid f(void) {\n  return;\r}\r#else\rvoid f(void) { return; }\r#endif\n", crate::constructs::Lang::C);
        let file = butterfly_model::SourceFile { text: s.text, newline_lines: s.newline_lines, ..Default::default() };
        assert_eq!(file.newline_lines, vec![1, 2, 3]);
        let f = butterfly_model::Function { line_start: 2, line_end: 4, ..Default::default() };
        // ctags: the `#ifdef` arm's at line 2, ending on 3; the `#else` arm's at 3
        assert_eq!(tag_lines(&file, 2, Some(3), "f", Some(&f)), (2, Some(4)), "the definition coverage saw");
        assert_eq!(tag_lines(&file, 3, Some(3), "f", Some(&f)), (6, Some(7)), "the other arm's, on its own lines");
        // and an end ctags gives before its line is moved up to it
        assert_eq!(tag_lines(&file, 3, Some(2), "f", None), (6, Some(6)));
    }

    /// A function whose brace is on a later `\n` line than its name: its
    /// coverage starts at the brace, and still places the tag -- on the
    /// declarator, not the prototype before it, and ending on its own brace,
    /// not on the function after it. Coverage (clang) has `f` on 3-5.
    #[test]
    fn a_function_whose_brace_is_on_a_later_newline_line_is_still_its_tags() {
        let s = crate::source_lines::split(
            "int f(void);\rint f(void)\n{\r  return 1;\r}\rint g(void) { return 2; }\nint main(void) { return f() + g() - 3; }\n",
            crate::constructs::Lang::C,
        );
        let file = butterfly_model::SourceFile { text: s.text, newline_lines: s.newline_lines, ..Default::default() };
        assert_eq!(file.newline_lines, vec![1, 3, 7]);
        let f = butterfly_model::Function { line_start: 3, line_end: 5, ..Default::default() };
        // ctags: f at line 1, ending on 2
        assert_eq!(tag_lines(&file, 1, Some(2), "f", Some(&f)), (2, Some(5)));
        // a function that does not lie wholly within the tag's lines is not
        // its definition: it runs past them, or is not a range at all
        let past = butterfly_model::Function { line_start: 3, line_end: 9, ..Default::default() };
        assert_eq!(tag_lines(&file, 1, Some(2), "f", Some(&past)), (1, Some(6)));
        let reversed = butterfly_model::Function { line_start: 7, line_end: 3, ..Default::default() };
        assert_eq!(tag_lines(&file, 1, Some(2), "f", Some(&reversed)), (1, Some(6)));
        // a body before the tag's `\n` line says nothing about it
        assert_eq!(text_line(&file, 2, "g", Some(1)), 6);
        // only the tag's own `\n` line is searched, not the brace's
        let s = crate::source_lines::split("int f(void);\rint f(void)\n{ /* f */\r  return 1;\r}\n", crate::constructs::Lang::C);
        let file = butterfly_model::SourceFile { text: s.text, newline_lines: s.newline_lines, ..Default::default() };
        assert_eq!(text_line(&file, 1, "f", Some(3)), 2);
        // an end ctags gives before the tag's line does not shut out the
        // function on it, which still picks its declarator over a prototype
        let s = crate::source_lines::split("int f(void)\n{\r  return 1;\r}\rint g(void);\rint g(void) { return 2; }\n", crate::constructs::Lang::C);
        let file = butterfly_model::SourceFile { text: s.text, newline_lines: s.newline_lines, ..Default::default() };
        let g = butterfly_model::Function { line_start: 6, line_end: 6, ..Default::default() };
        assert_eq!(tag_lines(&file, 2, Some(1), "g", Some(&g)), (6, Some(6)));
        // without a prototype, and the whole name line its own
        let s = crate::source_lines::split("int f(void)\n{\r  return 1;\r}\rint g(void) { return 2; }\n", crate::constructs::Lang::C);
        let file = butterfly_model::SourceFile { text: s.text, newline_lines: s.newline_lines, ..Default::default() };
        let f = butterfly_model::Function { line_start: 2, line_end: 4, ..Default::default() };
        assert_eq!(tag_lines(&file, 1, Some(2), "f", Some(&f)), (1, Some(4)));
    }

    /// Which ctags names are looked for, and how.
    #[test]
    fn only_a_plain_name_is_looked_for_and_as_a_whole_word() {
        assert_eq!(plain_name("f"), Some("f"));
        assert_eq!(plain_name("n::S::f_2"), Some("f_2"));
        for odd in ["operator +", "S::operator ==", "operator N::Bar", "N::S::operator N::Bar", "~S", "S::~S", "operator new[]", "", "a::", "::a", "2x"] {
            assert_eq!(plain_name(odd), None, "{odd:?}");
        }
        assert!(holds_word("int f(void) {", "f"));
        assert!(!holds_word("int fg, gf, f_;", "f"));
        assert!(holds_word("é f", "f"), "a multi-byte neighbour is sliced on its boundary");
    }

    /// A stand-in that answers `--version` the way Universal Ctags does.
    fn fake_ctags(tag: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let d = butterfly_testsupport::scratch_dir(&format!("ctags-{tag}"));
        let p = d.join("ctags");
        std::fs::write(&p, "#!/bin/sh\necho 'Universal Ctags 6.1.0'\n").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    /// `BUTTERFLY_CTAGS` is an explicit choice, honoured or refused. It used
    /// to fall through to `ctags` on PATH when it was not Universal Ctags, so
    /// the index could be built by a binary nobody chose (#246).
    #[test]
    fn a_configured_ctags_that_is_not_universal_is_refused_not_replaced() {
        let good = fake_ctags("path");
        let path = std::env::join_paths([good.parent().unwrap()]).unwrap();
        assert_eq!(find_ctags_in(None, None, Some(&path)).as_deref(), Some(good.as_path()), "the control: PATH finds it");
        assert_eq!(find_ctags_in(None, Some(std::ffi::OsStr::new("/usr/bin/true")), Some(&path)), None, "the variable is not swapped for PATH's");
        assert_eq!(find_ctags_in(Some(Path::new("/usr/bin/true")), None, Some(&path)), None, "nor is the flag");
    }

    #[test]
    fn the_ctags_that_is_chosen_is_recorded_absolute() {
        let good = fake_ctags("abs");
        let cwd = std::env::current_dir().unwrap().canonicalize().unwrap();
        let rel: PathBuf = cwd.components().skip(1).map(|_| "..").collect::<PathBuf>().join(good.strip_prefix("/").unwrap());
        let got = find_ctags_in(Some(&rel), None, None).expect("it is Universal Ctags");
        assert!(got.is_absolute(), "{got:?}");
    }
}

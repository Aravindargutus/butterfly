// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! A YAML document as a tree that remembers where each node was written.
//!
//! `yaml_rust2`'s loader forgets positions, and a trace finding that cannot
//! say which line it is about sends the reader hunting. So the tree is built
//! here from the parser's event stream, which keeps them -- after
//! [`butterfly_ingest::reqtext::prescan`] has refused aliases, anchors and
//! excessive depth, so the walk costs what the file looks like.
//!
//! Two things the loader does silently are refused instead:
//! - **a key written twice in one mapping.** The loader keeps the last value,
//!   so a second `parents:` would quietly replace the first;
//! - **a key that is not a plain value** (a mapping or a list used as a key).

use yaml_rust2::parser::{Event, Parser, Tag};
use yaml_rust2::scanner::{Scanner, TScalarStyle, TokenType};

/// One node and the 1-based line it starts on.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub line: usize,
    pub value: Value,
    /// A scalar written whole on the line it starts on: not a `|` or `>`
    /// block, and not a plain or quoted value continued onto a later line.
    /// YAML folds those into one line of text, so the value alone cannot
    /// tell; a field whose syntax is "one line" asks this instead. Decided
    /// from the scalar's own token (see [`on_one_line`]). Always `false` for
    /// a list or a mapping.
    pub one_line: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// `~`, `null`, or nothing at all.
    Null,
    /// Every other scalar, as written: `true` and `12` are text here, and a
    /// field that wants a number says so where it reads it.
    Text(String),
    List(Vec<Node>),
    /// Keys in the order written.
    Map(Vec<(String, Node)>),
}

impl Node {
    /// The value under `key`, when this is a mapping that has it.
    pub fn get(&self, key: &str) -> Option<&Node> {
        match &self.value {
            Value::Map(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// The text of a scalar, trimmed; `None` for anything else, and for an
    /// empty or blank one -- "an empty string counts as missing" (§5.2).
    pub fn text(&self) -> Option<&str> {
        self.untrimmed().map(str::trim)
    }

    /// Keep a nonblank scalar exactly as decoded. Whitespace inside a
    /// quoted identifier belongs to the identity, even at either end.
    pub(crate) fn untrimmed(&self) -> Option<&str> {
        match &self.value {
            Value::Text(s) if !s.trim().is_empty() => Some(s),
            _ => None,
        }
    }

    /// Present with content: a non-blank scalar, a non-empty list or a
    /// non-empty mapping.
    pub fn is_filled(&self) -> bool {
        match &self.value {
            Value::Null => false,
            Value::Text(s) => !s.trim().is_empty(),
            Value::List(v) => !v.is_empty(),
            Value::Map(m) => !m.is_empty(),
        }
    }

    /// What kind of node this is, for a message.
    pub fn kind(&self) -> &'static str {
        match &self.value {
            Value::Null => "empty",
            Value::Text(_) => "a value",
            Value::List(_) => "a list",
            Value::Map(_) => "a mapping",
        }
    }
}

/// Parse `text` into one node per document.
///
/// `what` names the file in errors. The caller has already run `prescan`; a
/// document that uses an alias anyway is refused here too, rather than read
/// as the empty value the alias would otherwise leave behind.
pub fn parse(text: &str, what: &str) -> Result<Vec<Node>, String> {
    butterfly_ingest::reqtext::prescan(text, what)?;
    // Events contain the resolved tag. Reject directives before a custom
    // handle can become indistinguishable from the supported core tags.
    if text.contains('%') {
        for token in Scanner::new(text.chars()) {
            if matches!(token.1, TokenType::TagDirective(..)) {
                return Err(format!("{what}:{}: YAML tag directives are unsupported", token.0.line()));
            }
        }
    }
    let mut p = Reader { p: Parser::new_from_str(text), what, text, lines: line_spans(text) };
    let mut docs = Vec::new();
    loop {
        match p.next()? {
            (Event::StreamEnd, _) => return Ok(docs),
            (Event::DocumentStart, _) => {
                let (first, at) = p.next()?;
                if matches!(first, Event::DocumentEnd) {
                    continue;
                }
                docs.push(p.node(first, at)?);
                let (end, Pos { line, .. }) = p.next()?;
                if !matches!(end, Event::DocumentEnd) {
                    return Err(format!("{what}:{line}: expected the end of the document"));
                }
            }
            _ => {}
        }
    }
}

/// Where an event's token starts: the 1-based line, and the 0-based column
/// in characters, as the scanner counts them.
#[derive(Debug, Clone, Copy)]
struct Pos {
    line: usize,
    col: usize,
}

struct Reader<'a> {
    p: Parser<std::str::Chars<'a>>,
    what: &'a str,
    text: &'a str,
    /// Each line's byte range in `text`, its line break excluded.
    lines: Vec<(usize, usize)>,
}

/// The byte range of each line of `text`, split where the YAML scanner
/// splits them: at CR LF, a lone LF, or a lone CR. `str::lines` does not
/// split at a lone CR, and its line numbers would then drift from the
/// scanner's.
fn line_spans(text: &str) -> Vec<(usize, usize)> {
    let b = text.as_bytes();
    let (mut spans, mut start, mut i) = (Vec::new(), 0, 0);
    while i < b.len() {
        match b[i] {
            b'\r' => {
                spans.push((start, i));
                i += if b.get(i + 1) == Some(&b'\n') { 2 } else { 1 };
                start = i;
            }
            b'\n' => {
                spans.push((start, i));
                i += 1;
                start = i;
            }
            _ => i += 1,
        }
    }
    spans.push((start, b.len()));
    spans
}

/// Is a scalar of `style`, whose token starts at the beginning of `rest` (the
/// rest of its first line), written whole on that line?
///
/// Decided from the token itself, scanned as the YAML scanner scans it, and
/// never by searching the line for the value -- a line can hold the same
/// text elsewhere, in a neighbouring value:
/// - a `|` or `>` block starts its content on the next line: never;
/// - a single-quoted scalar ends at the first `'` that is not doubled
///   (`''` is an escaped quote): one line when that is on this line;
/// - a double-quoted one ends at the first `"` not escaped by `\`, and a `\`
///   at the end of the line continues it: one line when the closing quote is
///   on this line, whatever escapes stand before it (`"rev \u0043"`);
/// - a plain scalar has no escapes, so on one line its value is exactly the
///   characters it starts with; continued onto another line, the value holds
///   a folded break the line does not.
pub fn on_one_line(style: TScalarStyle, value: &str, rest: &[char]) -> bool {
    match style {
        TScalarStyle::Literal | TScalarStyle::Folded => false,
        TScalarStyle::Plain => {
            let v: Vec<char> = value.chars().collect();
            !v.contains(&'\n') && rest.starts_with(&v)
        }
        TScalarStyle::SingleQuoted => {
            if rest.first() != Some(&'\'') {
                return false;
            }
            let mut i = 1;
            while i < rest.len() {
                if rest[i] == '\'' {
                    if rest.get(i + 1) == Some(&'\'') {
                        i += 2;
                        continue;
                    }
                    return true;
                }
                i += 1;
            }
            false
        }
        TScalarStyle::DoubleQuoted => {
            if rest.first() != Some(&'"') {
                return false;
            }
            let mut i = 1;
            while i < rest.len() {
                match rest[i] {
                    '\\' => i += 2,
                    '"' => return true,
                    _ => i += 1,
                }
            }
            false
        }
    }
}

/// Trace uses text and null only. A plain key is text even when its
/// spelling would imply null in a value position.
fn scalar_is_null(s: &str, style: TScalarStyle, tag: Option<Tag>, key: bool) -> Result<bool, &'static str> {
    let null = matches!(s, "" | "~" | "null" | "Null" | "NULL");
    let Some(tag) = tag else { return Ok(!key && style == TScalarStyle::Plain && null) };
    match (tag.handle.as_str(), tag.suffix.as_str()) {
        ("tag:yaml.org,2002:", "str") | ("", "tag:yaml.org,2002:str") => Ok(false),
        ("tag:yaml.org,2002:", "null") | ("", "tag:yaml.org,2002:null") if !key && null => Ok(true),
        _ => Err("unsupported YAML tag or invalid tagged scalar in a trace document"),
    }
}

impl Reader<'_> {
    fn next(&mut self) -> Result<(Event, Pos), String> {
        let (ev, mark) = self.p.next_token().map_err(|e| format!("{}: {e}", self.what))?;
        // The scanner counts lines from 1; take it as given, but never 0.
        Ok((ev, Pos { line: mark.line().max(1), col: mark.col() }))
    }

    /// The characters of line `line` (1-based) from column `col` on.
    fn rest_of_line(&self, at: Pos) -> Vec<char> {
        self.lines.get(at.line - 1).map(|&(s, e)| self.text[s..e].chars().skip(at.col).collect()).unwrap_or_default()
    }

    fn node(&mut self, ev: Event, at: Pos) -> Result<Node, String> {
        let line = at.line;
        let mut one_line = false;
        let value = match ev {
            Event::Scalar(s, style, _, tag) => {
                one_line = on_one_line(style, &s, &self.rest_of_line(at));
                let null = scalar_is_null(&s, style, tag, false).map_err(|e| format!("{}:{line}: {e}", self.what))?;
                if null {
                    Value::Null
                } else {
                    Value::Text(s)
                }
            }
            Event::SequenceStart(_, Some(_)) | Event::MappingStart(_, Some(_)) => return Err(format!("{}:{line}: tagged collections are unsupported", self.what)),
            Event::SequenceStart(..) => {
                let mut items = Vec::new();
                loop {
                    let (ev, l) = self.next()?;
                    if matches!(ev, Event::SequenceEnd) {
                        break;
                    }
                    items.push(self.node(ev, l)?);
                }
                Value::List(items)
            }
            Event::MappingStart(..) => {
                let mut entries: Vec<(String, Node)> = Vec::new();
                loop {
                    let (k, Pos { line: kl, .. }) = self.next()?;
                    let key = match k {
                        Event::MappingEnd => break,
                        Event::Scalar(s, style, _, tag) => {
                            scalar_is_null(&s, style, tag, true).map_err(|e| format!("{}:{kl}: {e}", self.what))?;
                            s
                        }
                        _ => return Err(format!("{}:{kl}: a mapping key must be a plain value, not a list or a mapping", self.what)),
                    };
                    let (v, vat) = self.next()?;
                    let value = self.node(v, vat)?;
                    if entries.iter().any(|(e, _)| *e == key) {
                        return Err(format!("{}:{kl}: key `{key}` is written twice in one mapping; a YAML loader keeps only the last, so one of them would be lost", self.what));
                    }
                    entries.push((key, value));
                }
                Value::Map(entries)
            }
            Event::Alias(_) => return Err(format!("{}:{line}: uses a YAML alias", self.what)),
            other => return Err(format!("{}:{line}: unexpected {other:?}", self.what)),
        };
        Ok(Node { line, value, one_line })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_where_the_node_is_written() {
        let docs = parse("a: 1\nlist:\n  - id: X\n    text: hi\n", "t").unwrap();
        assert_eq!(docs.len(), 1);
        let list = docs[0].get("list").unwrap();
        let Value::List(items) = &list.value else { panic!() };
        assert_eq!(items[0].get("id").unwrap().line, 3);
        assert_eq!(items[0].get("text").unwrap().line, 4);
    }

    #[test]
    fn a_key_written_twice_is_refused() {
        let e = parse("x:\n  parents: [A]\n  parents: [B]\n", "t").unwrap_err();
        assert!(e.contains("written twice"), "{e}");
    }

    #[test]
    fn plain_null_spellings_are_null_and_quoted_ones_are_text() {
        let d = &parse("a: ~\nb:\nc: 'null'\nd: none\n", "t").unwrap()[0];
        assert_eq!(d.get("a").unwrap().value, Value::Null);
        assert_eq!(d.get("b").unwrap().value, Value::Null);
        assert_eq!(d.get("c").unwrap().value, Value::Text("null".into()));
        assert_eq!(d.get("d").unwrap().text(), Some("none"));
    }

    #[test]
    fn only_explicit_core_string_and_null_tags_are_supported() {
        let data = parse("a: !!str null\nb: !<tag:yaml.org,2002:str> ~\nc: !!null 'Null'\nd: !<tag:yaml.org,2002:null> null\n!!str null: '%TAG is data'\n", "tagged").unwrap();
        let n = &data[0];
        assert_eq!(n.get("a").unwrap().text(), Some("null"));
        assert_eq!(n.get("b").unwrap().text(), Some("~"));
        for key in ["c", "d"] {
            assert_eq!(n.get(key).unwrap().value, Value::Null);
        }
        assert_eq!(n.get("null").unwrap().text(), Some("%TAG is data"));
        for bad in [
            "!!null null: A",
            "a: !!null other",
            "a: !!bool true",
            "a: !!str [b]",
            "a: !!map {}",
            "!local k: v",
            "a: ! abc",
            "%TAG !t! tag:yaml.org,2002:\n---\na: !t!str hello",
            "%TAG !! tag:yaml.org,2002:\n---\na: !!str hello",
        ] {
            assert!(parse(bad, "tagged").is_err(), "{bad}");
        }
    }

    #[test]
    fn aliases_are_refused_before_the_tree_is_built() {
        assert!(parse("a: &x 1\nb: *x\n", "t").is_err());
    }

    #[test]
    fn a_scalar_is_one_line_only_when_written_whole_on_its_first_line() {
        let d = &parse(
            "a: SVR-12 rev C  # a comment\nb: 'SVR-12 rev C'\nc: \"SVR-12 rev C\"\nd: |\n  SVR-12\n  rev C\ne: >-\n  SVR-12\n  rev C\nf: SVR-12\n  rev C\ng: 'SVR-12\n  rev C'\n",
            "t",
        )
        .unwrap()[0];
        for (k, want) in [("a", true), ("b", true), ("c", true), ("d", false), ("e", false), ("f", false), ("g", false)] {
            assert_eq!(d.get(k).unwrap().one_line, want, "{k}: {:?}", d.get(k).unwrap().value);
        }
        // e and f fold to exactly the text of a: only how they were written differs
        assert_eq!(d.get("e").unwrap().text(), Some("SVR-12 rev C"));
        assert_eq!(d.get("f").unwrap().text(), Some("SVR-12 rev C"));
    }

    #[test]
    fn one_line_is_decided_from_the_token_not_by_searching_the_line() {
        // the review of 80d033e: a continued value whose folded text already
        // stands on its first line, in a neighbouring value
        let d = &parse("v: { doc: SVR-12 rev C, version: SVR-12\n  rev C }\nw: { doc: \"C D\", version: \"C\n  D\" }\n", "t").unwrap()[0];
        let (v, w) = (d.get("v").unwrap(), d.get("w").unwrap());
        assert_eq!(v.get("version").unwrap().text(), Some("SVR-12 rev C"));
        assert!(v.get("doc").unwrap().one_line);
        assert!(!v.get("version").unwrap().one_line, "continued onto the next line");
        assert_eq!(w.get("version").unwrap().text(), Some("C D"));
        assert!(!w.get("version").unwrap().one_line, "continued onto the next line");
        // and a value on one line whose escapes change its text
        let d = &parse("a: \"SVR-12 rev \\u0043\"\nb: 'it''s one line'\nc: \"ends in a backslash \\\\\"\nd: \"continued \\\n  here\"\n", "t").unwrap()[0];
        assert_eq!(d.get("a").unwrap().text(), Some("SVR-12 rev C"));
        assert!(d.get("a").unwrap().one_line, "an escape is still one line");
        assert_eq!(d.get("b").unwrap().text(), Some("it's one line"));
        assert!(d.get("b").unwrap().one_line);
        assert_eq!(d.get("c").unwrap().text(), Some("ends in a backslash \\"));
        assert!(d.get("c").unwrap().one_line, "an escaped backslash does not escape the closing quote");
        assert!(!d.get("d").unwrap().one_line, "a backslash at the end of the line continues it");
    }

    #[test]
    fn lines_split_where_the_scanner_splits_them() {
        // CR LF, and a lone CR, each end a line
        let d = &parse("a: one\r\nb: two\rc: \"three\"\n", "t").unwrap()[0];
        assert_eq!((d.get("b").unwrap().line, d.get("c").unwrap().line), (2, 3));
        assert!(d.get("b").unwrap().one_line && d.get("c").unwrap().one_line);
    }

    #[test]
    fn an_empty_file_has_no_documents() {
        assert!(parse("", "t").unwrap().is_empty());
        assert!(parse("# only a comment\n", "t").unwrap().is_empty());
    }
}

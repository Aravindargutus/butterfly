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

use yaml_rust2::parser::{Event, Parser};
use yaml_rust2::scanner::TScalarStyle;

/// One node and the 1-based line it starts on.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub line: usize,
    pub value: Value,
    /// A scalar written whole on the line it starts on: not a `|` or `>`
    /// block, and not a plain or quoted value continued onto a later line.
    /// YAML folds those into one line of text, so the value alone cannot
    /// tell; a field whose syntax is "one line" asks this instead. Always
    /// `false` for a list or a mapping.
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
        match &self.value {
            Value::Text(s) if !s.trim().is_empty() => Some(s.trim()),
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
    let mut p = Reader { p: Parser::new_from_str(text), what, lines: text.lines().collect() };
    let mut docs = Vec::new();
    loop {
        match p.next()? {
            (Event::StreamEnd, _) => return Ok(docs),
            (Event::DocumentStart, _) => {
                let (first, line) = p.next()?;
                if matches!(first, Event::DocumentEnd) {
                    continue;
                }
                docs.push(p.node(first, line)?);
                let (end, line) = p.next()?;
                if !matches!(end, Event::DocumentEnd) {
                    return Err(format!("{what}:{line}: expected the end of the document"));
                }
            }
            _ => {}
        }
    }
}

struct Reader<'a> {
    p: Parser<std::str::Chars<'a>>,
    what: &'a str,
    lines: Vec<&'a str>,
}

impl Reader<'_> {
    fn next(&mut self) -> Result<(Event, usize), String> {
        let (ev, mark) = self.p.next_token().map_err(|e| format!("{}: {e}", self.what))?;
        // The scanner counts lines from 1; take it as given, but never 0.
        Ok((ev, mark.line().max(1)))
    }

    fn node(&mut self, ev: Event, line: usize) -> Result<Node, String> {
        let mut one_line = false;
        let value = match ev {
            Event::Scalar(s, style, ..) => {
                // Whole on its first line: the text of the line holds the
                // value as read, which a folded or continued one cannot.
                one_line = !matches!(style, TScalarStyle::Literal | TScalarStyle::Folded) && !s.contains('\n') && self.lines.get(line - 1).is_some_and(|l| l.contains(s.trim()));
                let null = matches!(style, TScalarStyle::Plain) && matches!(s.as_str(), "" | "~" | "null" | "Null" | "NULL");
                if null {
                    Value::Null
                } else {
                    Value::Text(s)
                }
            }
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
                    let (k, kl) = self.next()?;
                    let key = match k {
                        Event::MappingEnd => break,
                        Event::Scalar(s, ..) => s,
                        _ => return Err(format!("{}:{kl}: a mapping key must be a plain value, not a list or a mapping", self.what)),
                    };
                    let (v, vl) = self.next()?;
                    let value = self.node(v, vl)?;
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
    fn an_empty_file_has_no_documents() {
        assert!(parse("", "t").unwrap().is_empty());
        assert!(parse("# only a comment\n", "t").unwrap().is_empty());
    }
}

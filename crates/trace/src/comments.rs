// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The tags in a source file's comments (§7.3).
//!
//! A tag counts only where its text is a comment for the compiler that
//! compiled the file. A tag spelled in a string, a character literal or
//! code names nothing, so `return "@satisfies LLR-1";` implements no
//! requirement.
//!
//! **Which compiler, the evidence does not say.**
//! - A file's name does not: a `.c` file included from C++ is C++.
//! - A function's symbol does not, for the source sets it:
//!   `#[export_name = "_Z1fv"]` gives a Rust function a C++ function's
//!   symbol, and `extern "C"` gives a C++ function a C function's.
//! - Nothing else in the evidence records a function's language.
//!
//! **Nor which dialect.** The evidence records neither the language
//! standard nor the compiler's options, and in C and C++ they decide what
//! is a comment:
//! - **raw strings** `R"d(...)d"`: C++11 and GNU C read one literal; ISO C
//!   and C++98 read an identifier and ordinary strings;
//! - **trigraphs**: ISO C before C23 and C++ before C++17 read `??/` as a
//!   backslash and `??'` as `^`; GNU modes and the later standards do not;
//! - **digit separators**: C++14 and C23 read the `'` of `1'000` as part of
//!   the number; earlier standards read it as a quote;
//! - **the sign of a hexadecimal exponent** (`0x1p+1`) is part of the number
//!   from C99 and C++17, which decides whether a `'` after it separates
//!   digits;
//! - **`//` under strict C90**: GCC and Clang read `//*` as a division and a
//!   block comment, and GCC reads a `//` in a directive as two divisions;
//! - **an include's file name**: Clang reads a backslash in it as an escape,
//!   and GCC does not.
//!
//! So every file is read as C, as C++ and as Rust, in every such dialect,
//! and a tag counts only when every reading finds that tag, in a comment, at
//! that place ([`read`]). One that only some readings find is reported and
//! not counted. A reading is repeated under another dialect only where the
//! text can tell the two apart, so an ordinary file is read twice: once as
//! C and C++, and once as Rust.
//!
//! Only build evidence could narrow this: a record of how each unit was
//! compiled, which the evidence does not yet hold. A name or a symbol never
//! should.
//!
//! **Each reading** takes the file as one text, in the order its compiler
//! does.
//! - C and C++:
//!   - trigraphs, when they are replaced, come first;
//!   - then line splicing: a backslash ending a line joins it to the next
//!     before anything else is decided, so a comment, a literal, a token or
//!     a tag's ID may run across it. White space may stand between the
//!     backslash and the line's end, as GCC and Clang allow. A lone carriage
//!     return ends a line, as it does for both;
//!   - `//` comments and `/* */` comments, which do not nest;
//!   - string and character literals with their escapes; an unterminated
//!     one ends with its line;
//!   - raw strings, in which splicing and trigraphs are undone, with any
//!     delimiter C++ allows (up to 16 characters, `"` among them);
//!   - numbers as the preprocessor reads them, which is what makes a `'` a
//!     digit separator;
//!   - the file name of an `#include`, `#include_next`, `#import` or
//!     `#embed`, and of `__has_include` and its kin: `<a//b>` holds no
//!     comment.
//! - Rust: no splicing; `//` comments; `/* */` comments, which nest;
//!   strings, which may span lines; raw strings `r#"..."#`, `br` and `cr`;
//!   and a character literal (`'a'`, `'\''`, `b'"'`) told apart from a
//!   lifetime or a label (`'a`).
//!
//! A tag is matched in one logical line of a comment at a time, so its ID
//! is read whole across a splice. Its place is where it starts in the file
//! as written.

use regex::Regex;
use std::collections::{BTreeMap, HashSet};

/// A tag found in a comment.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Tag {
    /// Where it starts in the file as written: line, and 1-based byte column.
    pub line: u32,
    pub col: u32,
    /// Which of the patterns matched it.
    pub pattern: usize,
    /// What it names: the pattern's group 1, or its whole match.
    pub id: String,
}

/// A file, read in every way it may have been compiled.
#[derive(Debug, Clone, Default)]
pub(crate) struct Read {
    /// The tags every reading finds, in file order.
    pub tags: Vec<Tag>,
    /// The tags only some readings find, each with a reading that does not.
    pub disputed: Vec<(Tag, String)>,
    /// Per line: under some reading it holds code that is no directive's or
    /// attribute's, so a header comment does not reach above it.
    pub blocks: Vec<bool>,
}

/// How a C compiler reads `//`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum LineComments {
    /// C99 and later, GNU C89, and every C++: it opens a comment.
    Yes,
    /// GCC under strict C90: `//*` is a division and a block comment, and a
    /// `//` in a directive is two divisions. Any other `//` is an error
    /// there, so a file that compiled holds none.
    GccC90,
    /// Clang under strict C90: `//*` is a division and a block comment up
    /// to the file's first `//` comment, and a comment after it.
    ClangC90,
}

/// One way a C or C++ compiler may read a file. Each field is something the
/// evidence does not record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Dialect {
    raw_strings: bool,
    trigraphs: bool,
    digit_separators: bool,
    /// The sign after `p` in a number belongs to the number.
    p_sign: bool,
    /// A backslash in an include's file name escapes what follows.
    header_escapes: bool,
    line_comments: LineComments,
}

impl Dialect {
    /// What a current GCC or Clang reads when given no options.
    const BASE: Dialect = Dialect { raw_strings: true, trigraphs: false, digit_separators: true, p_sign: true, header_escapes: true, line_comments: LineComments::Yes };

    /// The dialects that may read the text differently from this one, given
    /// what reading it under this one came across. A dialect that differs
    /// only in something the text never put to the test reads it the same.
    fn alternatives(self, used: Used) -> Vec<Dialect> {
        let mut v = Vec::new();
        if used.raw_strings {
            v.push(Dialect { raw_strings: !self.raw_strings, ..self });
        }
        if used.trigraphs {
            v.push(Dialect { trigraphs: !self.trigraphs, ..self });
        }
        if used.digit_separators {
            v.push(Dialect { digit_separators: !self.digit_separators, ..self });
        }
        if used.p_sign {
            v.push(Dialect { p_sign: !self.p_sign, ..self });
        }
        if used.header_escapes {
            v.push(Dialect { header_escapes: !self.header_escapes, ..self });
        }
        // Strict C90 differs from the usual reading only at a `//*`, and
        // GCC's at a `//` in a directive besides. Each is reached from the
        // usual reading, and leads back to it: where the usual reading of
        // the same text meets neither, all three read alike.
        if used.star_comment || used.directive_comment {
            if self.line_comments == LineComments::Yes {
                v.push(Dialect { line_comments: LineComments::GccC90, ..self });
                if used.star_comment {
                    v.push(Dialect { line_comments: LineComments::ClangC90, ..self });
                }
            } else {
                v.push(Dialect { line_comments: LineComments::Yes, ..self });
            }
        }
        v
    }
}

/// One way to read a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Reading {
    C(Dialect),
    Rust,
}

impl Reading {
    /// For a message.
    fn describe(self) -> String {
        let Reading::C(d) = self else { return "Rust".to_string() };
        let mut how: Vec<&str> = Vec::new();
        match d.line_comments {
            LineComments::Yes => {}
            LineComments::GccC90 => how.push("strict C90 as GCC reads it"),
            LineComments::ClangC90 => how.push("strict C90 as Clang reads it"),
        }
        how.push(if d.raw_strings { "raw string literals" } else { "no raw string literals" });
        how.push(if d.trigraphs { "trigraphs" } else { "no trigraphs" });
        how.push(if d.digit_separators { "digit separators" } else { "no digit separators" });
        if !d.p_sign {
            how.push("no signed hexadecimal exponents");
        }
        if !d.header_escapes {
            how.push("no escapes in an include's file name");
        }
        format!("C or C++ ({})", how.join("; "))
    }
}

/// Which of a dialect's choices a reading came to depend on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Used {
    raw_strings: bool,
    trigraphs: bool,
    digit_separators: bool,
    p_sign: bool,
    header_escapes: bool,
    /// A `//*` in code.
    star_comment: bool,
    /// A `//` in a directive.
    directive_comment: bool,
}

/// What one reading made of a file.
struct Lexed {
    /// Per byte: the comment it belongs to (1-based), or 0.
    comment: Vec<u32>,
    /// Per byte: it is part of a line splice.
    spliced: Vec<bool>,
    /// Per byte: it is code, or part of a literal.
    code: Vec<bool>,
    /// Per byte, of a Rust reading: it is part of a string, raw string or
    /// character literal.
    literal: Vec<bool>,
    /// The logical lines that are preprocessing directives: byte ranges.
    directives: Vec<(usize, usize)>,
    used: Used,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Code,
    LineComment,
    Block {
        depth: u32,
    },
    /// A string, with escapes.
    Str,
    /// A C or C++ character literal, with escapes.
    Chr,
}

/// What a directive is still waiting for.
#[derive(Debug, Clone, Copy, Default)]
struct Dir {
    /// Its name has been read.
    named: bool,
    /// The next token may be a file name: `<...>` or `"..."`.
    header: bool,
    /// `__has_include` or one of its kin was read: a `(` comes first.
    paren: bool,
}

const TRIGRAPHS: [(u8, u8); 9] = [(b'=', b'#'), (b'(', b'['), (b'/', b'\\'), (b')', b']'), (b'\'', b'^'), (b'<', b'{'), (b'!', b'|'), (b'>', b'}'), (b'-', b'~')];
const RAW_C: [&[u8]; 5] = [b"R", b"u8R", b"uR", b"UR", b"LR"];
const RAW_RUST: [&[u8]; 3] = [b"r", b"br", b"cr"];
const INCLUDES: [&[u8]; 4] = [b"include", b"include_next", b"import", b"embed"];
const HAS_INCLUDE: [&[u8]; 3] = [b"__has_include", b"__has_include_next", b"__has_embed"];

/// A character of a C or C++ identifier or number: GCC and Clang take `$`.
fn c_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b >= 0x80
}

fn rust_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

/// The end of a Rust character literal opening at `i` (the `'`): the index
/// after its closing quote. `None` when it is a lifetime or a label.
fn rust_char_end(text: &str, i: usize) -> Option<usize> {
    let b = text.as_bytes();
    let j = i + 1;
    match b.get(j)? {
        b'\\' => {
            let k = match b.get(j + 1)? {
                b'u' if b.get(j + 2) == Some(&b'{') => j + 3 + b[j + 3..].iter().position(|&c| c == b'}')? + 1,
                b'x' => j + 4,
                _ => j + 2,
            };
            (b.get(k) == Some(&b'\'')).then_some(k + 1)
        }
        b'\'' | b'\n' => None,
        _ => {
            let c = text[j..].chars().next()?;
            let k = j + c.len_utf8();
            (b.get(k) == Some(&b'\'')).then_some(k + 1)
        }
    }
}

/// The index after `close` in `b` from `from`, or the end when it is never
/// found: an unterminated raw string takes the rest of the file.
fn after(b: &[u8], from: usize, close: &[u8]) -> usize {
    match b[from.min(b.len())..].windows(close.len()).position(|w| w == close) {
        Some(p) => from + p + close.len(),
        None => b.len(),
    }
}

/// A file, read one way.
struct Reader<'a> {
    text: &'a str,
    b: &'a [u8],
    /// `None`: Rust.
    d: Option<Dialect>,
    out: Lexed,
    /// Where the logical line being read starts.
    line_start: usize,
    /// Some code has been read on it.
    first_code: bool,
    /// It is a directive.
    dir: Option<Dir>,
    /// Clang's C90: a `//` comment has been read.
    seen_line_comment: bool,
}

impl<'a> Reader<'a> {
    fn new(text: &'a str, d: Option<Dialect>) -> Reader<'a> {
        let n = text.len();
        Reader {
            text,
            b: text.as_bytes(),
            d,
            out: Lexed { comment: vec![0; n], spliced: vec![false; n], code: vec![false; n], literal: vec![false; n], directives: Vec::new(), used: Used::default() },
            line_start: 0,
            first_code: false,
            dir: None,
            seen_line_comment: false,
        }
    }

    fn rust(&self) -> bool {
        self.d.is_none()
    }

    /// The character at `i` once trigraphs are replaced, and its width.
    fn phase1(&mut self, i: usize) -> Option<(u8, usize)> {
        let c = *self.b.get(i)?;
        if let Some(d) = self.d {
            if c == b'?' && self.b.get(i + 1) == Some(&b'?') {
                if let Some(&(_, to)) = self.b.get(i + 2).and_then(|x| TRIGRAPHS.iter().find(|t| t.0 == *x)) {
                    self.out.used.trigraphs = true;
                    if d.trigraphs {
                        return Some((to, 3));
                    }
                }
            }
        }
        Some((c, 1))
    }

    /// A line end at `i`, and its width. C and C++ end a line at a lone
    /// carriage return too; Rust does not.
    fn newline(&self, i: usize) -> Option<usize> {
        match (*self.b.get(i)?, self.rust()) {
            (b'\n', _) => Some(1),
            (b'\r', false) => Some(if self.b.get(i + 1) == Some(&b'\n') { 2 } else { 1 }),
            _ => None,
        }
    }

    /// The character at or after `i` once lines are spliced: what it is,
    /// where it starts, and where the next one begins. A line end reads as
    /// `\n`. The bytes between `i` and where it starts are splices.
    fn cur(&mut self, mut i: usize) -> Option<(u8, usize, usize)> {
        loop {
            if let Some(n) = self.newline(i) {
                return Some((b'\n', i, i + n));
            }
            let (c, w) = self.phase1(i)?;
            if c == b'\\' && !self.rust() {
                let mut j = i + w;
                while matches!(self.b.get(j), Some(b' ' | b'\t' | 0x0b | 0x0c)) {
                    j += 1;
                }
                if let Some(n) = self.newline(j) {
                    i = j + n;
                    continue;
                }
            }
            return Some((c, i, i + w));
        }
    }

    fn code(&mut self, from: usize, to: usize) {
        for k in from..to.min(self.b.len()) {
            self.out.code[k] = true;
        }
    }

    /// Code that is a literal's.
    fn literal(&mut self, from: usize, to: usize) {
        self.code(from, to);
        for k in from..to.min(self.b.len()) {
            self.out.literal[k] = true;
        }
    }

    /// Bytes of the comment `id`: `from..at` are splices in it, `at..to` its
    /// text.
    fn comment(&mut self, from: usize, at: usize, to: usize, id: u32) {
        for k in from..to.min(self.b.len()) {
            self.out.comment[k] = id;
            if k < at {
                self.out.spliced[k] = true;
            }
        }
    }

    /// The logical line ends at `at`.
    fn end_line(&mut self, at: usize) {
        if self.dir.is_some() {
            self.out.directives.push((self.line_start, at));
        }
        self.first_code = false;
        self.dir = None;
    }

    /// Does the `//` ending at `after` open a comment?
    fn line_comment_opens(&mut self, after: usize) -> bool {
        let Some(d) = self.d else { return true };
        let star = matches!(self.cur(after), Some((b'*', ..)));
        let in_directive = self.dir.is_some();
        self.out.used.star_comment |= star;
        self.out.used.directive_comment |= in_directive;
        match d.line_comments {
            LineComments::Yes => true,
            LineComments::GccC90 => !(star || in_directive),
            LineComments::ClangC90 if star && !self.seen_line_comment => false,
            LineComments::ClangC90 => {
                self.seen_line_comment = true;
                true
            }
        }
    }

    fn run(mut self) -> Lexed {
        let mut state = State::Code;
        let mut id = 0u32;
        let mut i = 0;
        while let Some((c, at, next)) = self.cur(i) {
            // `i..at` are line splices
            for k in i..at {
                self.out.spliced[k] = true;
                match state {
                    State::LineComment | State::Block { .. } => self.out.comment[k] = id,
                    State::Str | State::Chr => self.literal(k, k + 1),
                    State::Code => {}
                }
            }
            match state {
                State::LineComment => {
                    if c == b'\n' {
                        // the line end is the line's, not the comment's
                        state = State::Code;
                        i = at;
                        continue;
                    }
                    self.comment(at, at, next, id);
                    i = next;
                }
                State::Block { depth } => {
                    self.comment(at, at, next, id);
                    i = next;
                    match (c, self.cur(next)) {
                        (b'*', Some((b'/', a2, n2))) => {
                            self.comment(next, a2, n2, id);
                            i = n2;
                            state = if depth == 1 { State::Code } else { State::Block { depth: depth - 1 } };
                        }
                        (b'/', Some((b'*', a2, n2))) if self.rust() => {
                            self.comment(next, a2, n2, id);
                            i = n2;
                            state = State::Block { depth: depth + 1 };
                        }
                        _ => {}
                    }
                }
                State::Str | State::Chr => {
                    if c == b'\n' && !self.rust() {
                        // an unterminated literal ends with its line
                        state = State::Code;
                        i = at;
                        continue;
                    }
                    self.literal(at, next);
                    i = next;
                    if c == b'\\' {
                        // the escaped character is the next one read
                        if let Some((e, _, n2)) = self.cur(next) {
                            if e != b'\n' || self.rust() {
                                self.literal(next, n2);
                                i = n2;
                            }
                        }
                    } else if c == if state == State::Str { b'"' } else { b'\'' } {
                        state = State::Code;
                    }
                }
                State::Code => {
                    i = next;
                    if c == b'\n' {
                        self.end_line(at);
                        self.line_start = next;
                        continue;
                    }
                    if matches!(c, b' ' | b'\t' | b'\r' | 0x0b | 0x0c) {
                        continue;
                    }
                    let peek = self.cur(next);
                    if c == b'/' {
                        match peek {
                            Some((b'/', a2, n2)) if self.line_comment_opens(n2) => {
                                id += 1;
                                self.comment(at, at, next, id);
                                self.comment(next, a2, n2, id);
                                i = n2;
                                state = State::LineComment;
                                continue;
                            }
                            Some((b'*', a2, n2)) => {
                                id += 1;
                                self.comment(at, at, next, id);
                                self.comment(next, a2, n2, id);
                                i = n2;
                                state = State::Block { depth: 1 };
                                continue;
                            }
                            _ => {}
                        }
                    }
                    let first = !self.first_code;
                    self.first_code = true;
                    self.code(at, next);
                    i = if self.rust() { self.rust_code(c, at, next, &mut state) } else { self.c_code(c, at, next, peek, first, &mut state) };
                }
            }
        }
        self.end_line(self.b.len());
        self.out
    }

    /// One token of Rust code starting at `at`: the index to read on from.
    fn rust_code(&mut self, c: u8, at: usize, next: usize, state: &mut State) -> usize {
        match c {
            b'"' => {
                *state = State::Str;
                self.literal(at, next);
                next
            }
            // a character literal, or else a lifetime or a label
            b'\'' => match rust_char_end(self.text, at) {
                Some(e) => {
                    self.literal(at, e);
                    e
                }
                None => next,
            },
            _ if rust_ident(c) => {
                let mut j = next;
                while self.b.get(j).is_some_and(|&x| rust_ident(x)) {
                    j += 1;
                }
                self.code(at, j);
                if RAW_RUST.contains(&&self.b[at..j]) {
                    let hashes = self.b[j..].iter().take_while(|&&h| h == b'#').count();
                    if self.b.get(j + hashes) == Some(&b'"') {
                        let close: Vec<u8> = std::iter::once(b'"').chain(std::iter::repeat_n(b'#', hashes)).collect();
                        let end = after(self.b, j + hashes + 1, &close);
                        self.literal(at, end);
                        return end;
                    }
                    // else a raw identifier, `r#type`
                }
                j
            }
            _ => next,
        }
    }

    /// One token of C or C++ code starting at `at`: the index to read on
    /// from. `peek` is the character after it, and `first` says it is the
    /// first code of its logical line.
    fn c_code(&mut self, c: u8, at: usize, next: usize, peek: Option<(u8, usize, usize)>, first: bool, state: &mut State) -> usize {
        // a directive begins with `#`, or with the digraph `%:`
        if first && c == b'#' {
            self.dir = Some(Dir::default());
            return next;
        }
        if first && c == b'%' {
            if let Some((b':', _, n2)) = peek {
                self.code(next, n2);
                self.dir = Some(Dir::default());
                return n2;
            }
        }
        // the file name an include was waiting for
        if let Some(dir) = self.dir {
            if dir.header && (c == b'<' || c == b'"') {
                self.dir = Some(Dir { header: false, ..dir });
                if let Some(end) = self.header_name(at, next, c) {
                    return end;
                }
            }
        }
        let word = c_ident(c) && !c.is_ascii_digit();
        if !word {
            self.directive_sees(None, c);
        }
        match c {
            b'"' => {
                *state = State::Str;
                next
            }
            b'\'' => {
                *state = State::Chr;
                next
            }
            b'0'..=b'9' => self.number(next),
            b'.' if matches!(peek, Some((d, ..)) if d.is_ascii_digit()) => self.number(next),
            _ if word => self.c_word(at, next),
            _ => next,
        }
    }

    /// A directive reads a word, or else the character `c`.
    fn directive_sees(&mut self, word: Option<&[u8]>, c: u8) {
        let Some(mut dir) = self.dir else { return };
        match word {
            Some(w) if !dir.named => dir.header = INCLUDES.contains(&w),
            Some(w) => {
                dir.paren = HAS_INCLUDE.contains(&w);
                dir.header = false;
            }
            None => {
                dir.header = dir.paren && c == b'(';
                dir.paren = false;
            }
        }
        dir.named = true;
        self.dir = Some(dir);
    }

    /// An include's file name opening at `at` with `<` or `"`: the index
    /// after it. `None` for a `<` with no `>` on its line, which is then an
    /// ordinary `<`. An unclosed `"` takes the rest of its line.
    fn header_name(&mut self, at: usize, next: usize, open: u8) -> Option<usize> {
        let close = if open == b'<' { b'>' } else { b'"' };
        let escapes = self.d.is_some_and(|d| d.header_escapes);
        let mut j = next;
        let mut end = self.b.len();
        while let Some((c, a, n)) = self.cur(j) {
            if c == b'\n' {
                end = a;
                break;
            }
            j = n;
            if c == b'\\' {
                self.out.used.header_escapes = true;
                if escapes {
                    if let Some((e, _, n2)) = self.cur(j) {
                        if e != b'\n' {
                            j = n2;
                        }
                    }
                }
            } else if c == close {
                self.code(at, j);
                return Some(j);
            }
        }
        if open == b'<' {
            return None;
        }
        self.code(at, end);
        Some(end)
    }

    /// The rest of a number, as the preprocessor reads one, from `next`: the
    /// index after it.
    fn number(&mut self, next: usize) -> usize {
        let d = self.d.unwrap_or(Dialect::BASE);
        let mut j = next;
        while let Some((c, _, n)) = self.cur(j) {
            if c_ident(c) || c == b'.' {
                self.code(j, n);
                j = n;
                // an exponent's sign belongs to the number
                if matches!(c, b'e' | b'E' | b'p' | b'P') {
                    if let Some((b'+' | b'-', _, n2)) = self.cur(j) {
                        let p = matches!(c, b'p' | b'P');
                        self.out.used.p_sign |= p;
                        if !p || d.p_sign {
                            self.code(j, n2);
                            j = n2;
                        }
                    }
                }
            } else if c == b'\'' && matches!(self.cur(n), Some((x, ..)) if x.is_ascii_alphanumeric() || x == b'_') {
                // a digit separator, where the dialect has them
                self.out.used.digit_separators = true;
                if !d.digit_separators {
                    break;
                }
                self.code(j, n);
                j = n;
            } else {
                break;
            }
        }
        j
    }

    /// The rest of an identifier that starts at `at`, and the raw string it
    /// may be the prefix of: the index after them.
    fn c_word(&mut self, at: usize, next: usize) -> usize {
        let mut word = vec![self.b[at]];
        let mut j = next;
        while let Some((c, _, n)) = self.cur(j) {
            if !c_ident(c) {
                break;
            }
            self.code(j, n);
            word.push(c);
            j = n;
        }
        self.directive_sees(Some(&word), 0);
        if let Some((b'"', _, open)) = self.cur(j) {
            if RAW_C.contains(&word.as_slice()) {
                self.out.used.raw_strings = true;
                if self.d.is_some_and(|d| d.raw_strings) {
                    // read as written from the quote on: a delimiter of at
                    // most 16 characters, any but these, and then `(`
                    let b = self.b;
                    let delimiter = b[open..].iter().take(16).take_while(|&&x| !matches!(x, b'(' | b')' | b'\\' | b' ' | b'\t' | 0x0b | 0x0c | b'\n' | b'\r')).count();
                    if b.get(open + delimiter) == Some(&b'(') {
                        let close: Vec<u8> = [b")", &b[open..open + delimiter], b"\""].concat();
                        let end = after(b, open + delimiter + 1, &close);
                        self.code(j, end);
                        return end;
                    }
                    // no valid delimiter: the quote opens an ordinary string
                }
            }
        }
        j
    }
}

/// Whether the code of one line, read as Rust, holds code: its code bytes,
/// each with whether it is part of a literal. A line whose code begins
/// with `#` is an attribute's, or in C a directive's, unless it is
/// attributes (`#[...]`, `#![...]`) with code after them, as
/// `#[inline] fn g() {}`. `open` is the depth of brackets of an attribute
/// still open at the line's start, and is left as it stands at its end: the
/// lines an attribute runs on over are the attribute's too, up to code after
/// its last bracket. A bracket in a literal is the literal's, as the lexer
/// read it.
fn rust_code(code: &[(u8, bool)], open: &mut usize) -> bool {
    let at = |i: usize| code.get(i).filter(|(_, lit)| !lit).map(|&(c, _)| c);
    let skip_space = |i: &mut usize| {
        while code.get(*i).is_some_and(|(c, lit)| !lit && c.is_ascii_whitespace()) {
            *i += 1;
        }
    };
    let mut i = 0;
    let mut first = true;
    loop {
        if *open == 0 {
            skip_space(&mut i);
            if i == code.len() {
                return false;
            }
            if at(i) != Some(b'#') {
                // code, after attributes or with none before it
                return true;
            }
            i += 1; // the `#`
            if at(i) == Some(b'!') {
                i += 1;
            }
            skip_space(&mut i);
            if at(i) != Some(b'[') {
                // not an attribute: a directive's line, or code after attributes
                return !first;
            }
        }
        first = false;
        // to the bracket that closes it
        while i < code.len() {
            let c = at(i);
            i += 1;
            match c {
                Some(b'[') => *open += 1,
                Some(b']') if *open > 0 => {
                    *open -= 1;
                    if *open == 0 {
                        break;
                    }
                }
                _ => {}
            }
        }
        if *open > 0 {
            return false; // it runs on past this line
        }
    }
}

/// The tags `lexed` holds in its comments, and the lines that hold code.
fn outcome(text: &str, lines: &[String], starts: &[usize], lexed: &Lexed, rust: bool, patterns: &[Regex]) -> (HashSet<Tag>, Vec<bool>) {
    let b = text.as_bytes();
    let mut in_directive = vec![false; b.len()];
    for &(s, e) in &lexed.directives {
        in_directive[s.min(b.len())..e.min(b.len())].fill(true);
    }
    // an attribute still open, from one line to the next
    let mut open = 0usize;
    let blocks = starts
        .iter()
        .zip(lines)
        .map(|(&s, line)| {
            let mut code = (s..s + line.len()).filter(|&k| lexed.code[k]);
            if rust {
                rust_code(&code.map(|k| (b[k], lexed.literal[k])).collect::<Vec<_>>(), &mut open)
            } else {
                code.any(|k| !in_directive[k])
            }
        })
        .collect();

    let mut tags = HashSet::new();
    let mut k = 0;
    while k < b.len() {
        let id = lexed.comment[k];
        if id == 0 {
            k += 1;
            continue;
        }
        // one logical line of this comment: its text with the splices taken
        // out, and where each run of it stands in the file
        let mut line: Vec<u8> = Vec::new();
        let mut runs: Vec<(usize, usize)> = Vec::new();
        let mut last = None;
        while k < b.len() && lexed.comment[k] == id {
            if lexed.spliced[k] {
                k += 1;
                continue;
            }
            if b[k] == b'\n' {
                k += 1;
                break;
            }
            if last.is_none_or(|p| p + 1 != k) {
                runs.push((line.len(), k));
            }
            line.push(b[k]);
            last = Some(k);
            k += 1;
        }
        // a comment starts and ends at ASCII, and so does a splice
        let Ok(line) = std::str::from_utf8(&line) else { continue };
        for (pattern, re) in patterns.iter().enumerate() {
            for c in re.captures_iter(line) {
                let whole = c.get(0).expect("a match has a whole");
                let id = c.get(1).unwrap_or(whole).as_str();
                if id.is_empty() {
                    continue;
                }
                let (at, byte) = runs[runs.partition_point(|r| r.0 <= whole.start()) - 1];
                let byte = byte + (whole.start() - at);
                let n = starts.partition_point(|&s| s <= byte) - 1;
                tags.insert(Tag { line: u32::try_from(n + 1).unwrap_or(u32::MAX), col: u32::try_from(byte - starts[n] + 1).unwrap_or(u32::MAX), pattern, id: id.to_string() });
            }
        }
    }
    (tags, blocks)
}

/// Every reading of `text`, each as far as it can differ from the others:
/// as C and C++ in each dialect the text can tell apart, and as Rust.
fn readings(text: &str) -> Vec<(Reading, Lexed)> {
    let mut done = Vec::new();
    let mut seen = HashSet::new();
    let mut todo = vec![Dialect::BASE];
    while let Some(d) = todo.pop() {
        if !seen.insert(d) {
            continue;
        }
        let lexed = Reader::new(text, Some(d)).run();
        todo.extend(d.alternatives(lexed.used));
        done.push((Reading::C(d), lexed));
    }
    done.push((Reading::Rust, Reader::new(text, None).run()));
    done
}

/// Read `lines`, the evidence's text of one file without its line ends: the
/// tags the `patterns` find in its comments.
///
/// The file is read in every way it may have been compiled. A tag counts
/// only if every reading finds it: the same pattern naming the same ID at
/// the same place. Any one reading could take string data for a comment:
/// - `R"x(a"b)x"; // a` holds a comment only without raw strings;
/// - `"x??/"; // a` holds one only without trigraphs;
/// - `S(1'a // a ')` holds one only with digit separators;
/// - `r#"a " // a "#` holds one only in C and C++;
/// - `/* /* */ "a" */` holds `"a"` in a comment only in Rust.
pub(crate) fn read(lines: &[String], patterns: &[Regex]) -> Read {
    let text = lines.join("\n");
    let starts: Vec<usize> = lines
        .iter()
        .scan(0usize, |at, l| {
            let s = *at;
            *at += l.len() + 1;
            Some(s)
        })
        .collect();
    let read: Vec<(Reading, HashSet<Tag>, Vec<bool>)> = readings(&text)
        .into_iter()
        .map(|(r, lexed)| {
            let (tags, blocks) = outcome(&text, lines, &starts, &lexed, r == Reading::Rust, patterns);
            (r, tags, blocks)
        })
        .collect();
    let mut found: BTreeMap<&Tag, usize> = BTreeMap::new();
    for (_, tags, _) in &read {
        for t in tags {
            *found.entry(t).or_default() += 1;
        }
    }
    let mut out = Read { blocks: (0..lines.len()).map(|n| read.iter().any(|r| r.2[n])).collect(), ..Read::default() };
    for (t, n) in found {
        if n == read.len() {
            out.tags.push(t.clone());
        } else if let Some((without, ..)) = read.iter().find(|r| !r.1.contains(t)) {
            out.disputed.push((t.clone(), without.describe()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(src: &str) -> Vec<String> {
        src.split('\n').map(str::to_string).collect()
    }

    fn patterns() -> Vec<Regex> {
        vec![Regex::new(r"@satisfies\s+([A-Za-z0-9_.:/-]+)").unwrap()]
    }

    fn shown(tags: impl IntoIterator<Item = Tag>) -> Vec<(u32, String)> {
        let mut v: Vec<(u32, String)> = tags.into_iter().map(|t| (t.line, t.id)).collect();
        v.sort();
        v
    }

    /// The tags that count in `src`: (line, ID).
    fn tags(src: &str) -> Vec<(u32, String)> {
        shown(read(&lines(src), &patterns()).tags)
    }

    /// The tags only some readings find.
    fn disputed(src: &str) -> Vec<(u32, String)> {
        shown(read(&lines(src), &patterns()).disputed.into_iter().map(|d| d.0))
    }

    /// What one reading makes of `src`: the tags it finds, and the lines
    /// that block a header.
    fn one_reading(src: &str, reading: Reading) -> (Vec<(u32, String)>, Vec<bool>) {
        let l = lines(src);
        let text = l.join("\n");
        let starts: Vec<usize> = l
            .iter()
            .scan(0usize, |at, x| {
                let s = *at;
                *at += x.len() + 1;
                Some(s)
            })
            .collect();
        let d = match reading {
            Reading::C(d) => Some(d),
            Reading::Rust => None,
        };
        let (tags, blocks) = outcome(&text, &l, &starts, &Reader::new(&text, d).run(), d.is_none(), &patterns());
        (shown(tags), blocks)
    }

    /// The tags one reading finds.
    fn under(src: &str, reading: Reading) -> Vec<(u32, String)> {
        one_reading(src, reading).0
    }

    /// C or C++ as a current compiler reads it by default.
    const C: Reading = Reading::C(Dialect::BASE);
    const RUST: Reading = Reading::Rust;

    fn one(line: u32) -> Vec<(u32, String)> {
        vec![(line, "X".to_string())]
    }

    fn none() -> Vec<(u32, String)> {
        Vec::new()
    }

    #[test]
    fn a_tag_in_a_literal_is_none_and_one_in_a_comment_counts() {
        assert_eq!(tags(r#"s = "// @satisfies X";"#), none());
        assert_eq!(tags(r#"s = "/* @satisfies X */";"#), none());
        assert_eq!(tags(r#"s = "\" @satisfies X";"#), none());
        assert_eq!(tags(r#"s = "\" x"; // @satisfies X"#), one(1));
        assert_eq!(tags(r#"c = '"'; // @satisfies X"#), one(1));
        assert_eq!(tags(r#"c = '\''; s = "x"; /* @satisfies X */ y"#), one(1));
        assert_eq!(tags(r#"u = "http://x"; // @satisfies X"#), one(1));
        assert_eq!(tags("// @satisfies X\n/// @satisfies X\n/* @satisfies X */"), [(1, "X".to_string()), (2, "X".to_string()), (3, "X".to_string())]);
    }

    #[test]
    fn a_tag_is_placed_where_it_starts_in_the_file() {
        let found = read(&lines("int f(void) { /* a @satisfies X */ return 1; } // @satisfies Y"), &patterns()).tags;
        assert_eq!(found.iter().map(|t| (t.line, t.col, t.id.as_str())).collect::<Vec<_>>(), [(1, 20, "X"), (1, 51, "Y")]);
    }

    #[test]
    fn block_comments_nest_only_in_rust_so_a_tag_in_a_nested_one_does_not_count() {
        let src = "/* a /* b */ @satisfies X */";
        assert_eq!(under(src, C), none(), "in C the comment ends at the first */");
        assert_eq!(under(src, RUST), one(1));
        assert_eq!(tags(src), none());
        assert_eq!(disputed(src), one(1));
    }

    #[test]
    fn c_lines_are_spliced_before_quotes_and_comments_are_decided() {
        // `\\` ending a line leaves one backslash, which escapes the next
        // line's quote: the `//` after it is string data
        assert_eq!(under("s = \"a\\\\\n\"; // @satisfies X \";", C), none());
        // with the second backslash written out, a comment
        assert_eq!(under("s = \"a\\\\\"; // @satisfies X", C), one(1));
        // a string, and a comment, continued by a splice
        assert_eq!(under("s = \"a\\\n// @satisfies X\";", C), none());
        assert_eq!(under("// one \\\n@satisfies X\nint y;", C), one(2));
        assert_eq!(under("// one \\ \t\n@satisfies X", C), one(2), "white space after the backslash");
        assert_eq!(under("// one \\\x0c\n@satisfies X", C), one(2), "a form feed after it");
        assert_eq!(under("s = \"a\\\x0b\n// @satisfies X\";", C), none(), "a vertical tab after it");
        // comment markers split by a splice
        assert_eq!(under("x = 1; /\\\n/ @satisfies X", C), one(2));
        assert_eq!(under("/* a *\\\n/ s = \"@satisfies X\";", C), none());
        // an unterminated literal ends with its line
        assert_eq!(under("s = \"a\n// @satisfies X", C), one(2));
        // Rust splices nothing, and its strings run on
        assert_eq!(under("// one \\\n@satisfies X", RUST), none());
        assert_eq!(under("x /\\\n/ @satisfies X", RUST), none());
        assert_eq!(under("let s = \"a\n// @satisfies X\n\"; // @satisfies X", RUST), one(3));
        // so a tag only a splice puts in a comment does not count
        assert_eq!(tags("// one \\\n@satisfies X\nint y;"), none());
        assert_eq!(disputed("// one \\\n@satisfies X\nint y;"), one(2));
    }

    #[test]
    fn a_tag_is_read_whole_across_a_splice() {
        assert_eq!(under("// @satisfies LLR-1\\\n0", C), [(1, "LLR-10".to_string())]);
        assert_eq!(under("/* @satisfies LLR-1\\\n0 */", C), [(1, "LLR-10".to_string())]);
        // an unspliced line end ends the ID
        assert_eq!(under("/* @satisfies LLR-1\n0 */", C), [(1, "LLR-1".to_string())]);
        assert_eq!(tags("/* @satisfies LLR-1\n0 */"), [(1, "LLR-1".to_string())]);
        // Rust does not splice: the two readings name different requirements,
        // and neither is counted
        assert_eq!(under("/* @satisfies LLR-1\\\n0 */", RUST), [(1, "LLR-1".to_string())]);
        assert_eq!(tags("/* @satisfies LLR-1\\\n0 */"), none());
        assert_eq!(disputed("/* @satisfies LLR-1\\\n0 */"), [(1, "LLR-1".to_string()), (1, "LLR-10".to_string())]);
    }

    #[test]
    fn a_lone_carriage_return_ends_a_c_line() {
        // the comment ends at it, and the string after it is code
        assert_eq!(under("// one \r s = \"@satisfies X\";", C), none());
        assert_eq!(under("// one \r // @satisfies X", C), one(1));
        // not in Rust
        assert_eq!(under("// one \r s = \"@satisfies X\";", RUST), one(1));
        assert_eq!(tags("// one \r s = \"@satisfies X\";"), none());
        assert_eq!(tags("// one \r // @satisfies X"), one(1));
    }

    #[test]
    fn a_raw_string_holds_no_comment_and_which_text_is_one_depends_on_the_language() {
        let raw = Reading::C(Dialect::BASE);
        let plain = Reading::C(Dialect { raw_strings: false, ..Dialect::BASE });
        // the review's C++ fixture: the delimiter is `q"`
        let fixture = r#"return R"q"(foo // @satisfies X )q"";"#;
        assert_eq!(under(fixture, raw), none());
        assert_eq!(under(fixture, plain), one(1), "without raw strings: an identifier, a string and a comment");
        assert_eq!(tags(fixture), none());
        assert_eq!(disputed(fixture), one(1));
        // a comment after the closing delimiter is one every way
        assert_eq!(tags(r#"return R"q"(foo)q""; // @satisfies X"#), one(1));
        // a comment after a raw string that holds one quote is none without them
        assert_eq!(tags(r#"s = R"x(")x"; // @satisfies X"#), none());
        // the review's Rust fixture: a raw string in Rust; in C, a string and a comment
        let rust = r###"let s = r#"quote " // @satisfies X "#;"###;
        assert_eq!(under(rust, RUST), none());
        assert_eq!(under(rust, C), one(1));
        assert_eq!(tags(rust), none());
        assert_eq!(disputed(rust), one(1));
        // on a line of its own the annotation is a comment every way
        assert_eq!(tags("// @satisfies X\nlet s = r#\"quote \" \"#;"), one(1));
        // after that raw string on its line it is not: C reads from the
        // third quote to the line's end as a string
        assert_eq!(tags(r###"let s = r#"quote " "#; // @satisfies X"###), none());
        // C++ raw strings, read as C++ reads them
        assert_eq!(under("s = u8R\"d(a\n// @satisfies X\n)\" )d\"; // @satisfies X", raw), one(3));
        assert_eq!(under(r#"s = R"0123456789abcdef(// @satisfies X)0123456789abcdef";"#, raw), none(), "16 characters");
        // an identifier spliced is one token, so `R"` still opens one; in it
        // the splice is undone, so `)x\` and `"` do not close it
        assert_eq!(under("s = R\\\n\"(// @satisfies X)\";", raw), none());
        assert_eq!(under("s = R\"x(a)x\\\n\"; // @satisfies X", raw), none());
        // an identifier that only ends in R is no prefix
        assert_eq!(under(r#"s = fooR"x("; // @satisfies X"#, raw), one(1));
        assert_eq!(under(r#"s = $R"x("; // @satisfies X"#, raw), one(1), "GCC and Clang take $ in an identifier");
        // Rust's own
        assert_eq!(under(r###"let s = r#"a "// @satisfies X" b"#; // @satisfies X"###, RUST), one(1));
        assert_eq!(under("let s = br\"// @satisfies Y\"; let r#type = 1; // @satisfies X", RUST), one(1));
    }

    #[test]
    fn trigraphs_are_read_both_ways() {
        let tri = Reading::C(Dialect { trigraphs: true, ..Dialect::BASE });
        // `??/` is a backslash: it escapes the quote
        assert_eq!(under("s = \"x??/\"; // @satisfies X", C), one(1));
        assert_eq!(under("s = \"x??/\"; // @satisfies X", tri), none());
        assert_eq!(tags("s = \"x??/\"; // @satisfies X"), none());
        // and splices the comment onto the next line
        assert_eq!(under("// why??/\ns = \"@satisfies X\";", tri), one(2));
        assert_eq!(tags("// why??/\ns = \"@satisfies X\";"), none());
        // a comment either way counts
        assert_eq!(tags("// why??/\ns = 0; // @satisfies X"), one(2));
        // `??'` is `^`, no quote
        assert_eq!(under("S(x = '??'; // @satisfies X '\n)", C), one(1));
        assert_eq!(under("S(x = '??'; // @satisfies X '\n)", tri), none());
        assert_eq!(tags("S(x = '??'; // @satisfies X '\n)"), none());
        // `??/` before a `/` leaves no `//`
        assert_eq!(under("x = y ??// @satisfies X", tri), none());
        // Rust has none
        assert_eq!(under("let s = \"x??/\"; // @satisfies X", RUST), one(1));
    }

    #[test]
    fn a_quote_in_a_number_separates_digits_only_in_some_dialects() {
        let without = Reading::C(Dialect { digit_separators: false, ..Dialect::BASE });
        assert_eq!(under("int n = 1'000'000; int h = 0xFF'FF; // @satisfies X", C), one(1));
        // before C++14 and C23 the quote opens a character constant
        let src = "s = S(1'a // @satisfies X '\n);";
        assert_eq!(under(src, C), one(1));
        assert_eq!(under(src, without), none());
        assert_eq!(tags(src), none());
        assert_eq!(disputed(src), one(1));
        // an identifier is no number
        assert_eq!(under("x1'a'; // @satisfies X", C), one(1));
        // the preprocessor's number takes a `.` and an exponent's sign
        assert_eq!(under("1.e'x'; // @satisfies X", C), none(), "1.e'x is the number, and a quote opens after it");
        assert_eq!(under("1e+'a'; // @satisfies X", C), none());
        // a hexadecimal exponent's sign, only from C99 and C++17
        let no_p = Reading::C(Dialect { p_sign: false, ..Dialect::BASE });
        assert_eq!(under("0x1p+a'b'; // @satisfies X", C), none());
        assert_eq!(under("0x1p+a'b'; // @satisfies X", no_p), one(1));
        assert_eq!(tags("0x1p+a'b'; // @satisfies X"), none());
    }

    #[test]
    fn strict_c90_reads_a_double_slash_its_own_way() {
        let gcc = Reading::C(Dialect { line_comments: LineComments::GccC90, ..Dialect::BASE });
        let clang = Reading::C(Dialect { line_comments: LineComments::ClangC90, ..Dialect::BASE });
        // `//*` is a division, then a block comment: the string is code
        let src = "x = 4 //* x */ 2 ; s = \"@satisfies X\"\n;";
        assert_eq!(under(src, C), one(1));
        assert_eq!(under(src, gcc), none());
        assert_eq!(under(src, clang), none());
        assert_eq!(tags(src), none());
        // a comment written `//*` is one every way
        assert_eq!(tags("//* @satisfies X"), one(1));
        // Clang reads `//*` as a comment once the file has had a `//` comment
        let after = "// first\nx = 4 //* x */ 2 ; s = \"@satisfies X\"\n;";
        assert_eq!(under(after, clang), one(2));
        assert_eq!(under(after, gcc), none());
        // GCC reads a `//` in a directive as two divisions
        let directive = "#define LIMIT 10 // @satisfies X";
        assert_eq!(under(directive, gcc), none());
        assert_eq!(under(directive, clang), one(1));
        assert_eq!(tags(directive), none());
        assert_eq!(tags("#define LIMIT 10 /* @satisfies X */"), one(1));
    }

    #[test]
    fn an_includes_file_name_holds_no_comment() {
        assert_eq!(tags("#include <x.h// @satisfies X>"), none());
        assert_eq!(tags("#  include_next <x.h/* @satisfies X>\nint y; /* */"), none());
        assert_eq!(tags("%:include <x.h// @satisfies X>"), none(), "the digraph");
        assert_eq!(tags("#if __has_include(<x.h// @satisfies X>)"), none());
        // only a name written there: a macro's `<` is an ordinary one
        assert_eq!(tags("#define H <x.h /* @satisfies X */"), one(1));
        assert_eq!(tags("#include <x.h> /* @satisfies X */"), one(1));
        // a `<` with no `>` on its line is no file name
        assert_eq!(under("#include <x.h // @satisfies X", C), one(1));
        // Clang reads a backslash in the name as an escape, and GCC does not
        let gcc = Reading::C(Dialect { header_escapes: false, ..Dialect::BASE });
        let src = "#include \"a\\\"b\" /* @satisfies X */";
        assert_eq!(under(src, C), one(1));
        assert_eq!(under(src, gcc), none(), "the name ends at the second quote, and a string opens at the third");
        assert_eq!(tags(src), none());
    }

    #[test]
    fn rust_tells_a_character_from_a_lifetime() {
        assert_eq!(under("fn f<'a>(x: &'a str) -> &'a str { x } // @satisfies X", RUST), one(1));
        assert_eq!(under("'outer: loop { break 'outer; } // @satisfies X", RUST), one(1));
        assert_eq!(under(r"let c = '\u{1F600}'; let d = b'\x7f'; let e = 'é'; // @satisfies X", RUST), one(1));
        assert_eq!(under(r#"let c = '"'; let s = "// @satisfies Y"; // @satisfies X"#, RUST), one(1));
        assert_eq!(under(r#"let c = '\''; let d = '"'; // @satisfies X"#, RUST), one(1));
        // C reads a lone quote to its line's end as a character constant
        assert_eq!(tags("fn f<'a>(x: &str) { // @satisfies X"), none());
        assert_eq!(tags("fn f<'a>(x: &'a str) { // @satisfies X"), one(1));
    }

    #[test]
    fn a_reading_is_repeated_only_where_the_text_can_tell_two_apart() {
        let count = |src: &str| readings(src).len();
        // an ordinary file: once as C and C++, and once as Rust
        assert_eq!(count("/* a */\nint f(void) { return '\\n' + \"x\"[0]; } // b"), 2);
        // each thing a dialect decides adds its other reading
        assert_eq!(count("s = R\"(x)\";"), 3);
        assert_eq!(count("s = \"??/\";"), 3);
        assert_eq!(count("n = 1'000;"), 3);
        assert_eq!(count("s = R\"(x)\"; n = 1'000;"), 5);
        // strict C90: GCC's and Clang's at a `//*`, GCC's alone at a `//` in a directive
        assert_eq!(count("x = a //* b */ c;"), 4);
        assert_eq!(count("#endif // X"), 3);
    }

    #[test]
    fn a_line_blocks_a_header_only_with_code_that_is_no_directives() {
        let blocks = |src: &str| read(&lines(src), &[]).blocks;
        let src = "int x = 1;\n/* c */\n#define N \"s\" // y\n\n   \n#define X(a) \\\n    do { a; } while (0)\n/* c */ int y;";
        // in C and C++ a directive's continuation line is part of it
        assert_eq!(one_reading(src, C).1, [true, false, false, false, false, false, false, true]);
        // in Rust it is code, and a line blocks if it does under any reading
        assert_eq!(one_reading(src, RUST).1, [true, false, false, false, false, false, true, true]);
        assert_eq!(blocks(src), [true, false, false, false, false, false, true, true]);
        // an attribute line
        assert_eq!(blocks("#[inline]\nfn f() {}"), [false, true]);
        // and in Rust one with code after its attributes is code
        assert_eq!(blocks("#[inline] fn g() {}\nfn f() {}"), [true, true]);
        assert_eq!(blocks("#[allow(dead_code)] const X: i32 = 1;\nfn f() {}"), [true, true]);
        // attributes alone, several, inner, with a bracket in a string or a
        // comment after them, are not
        assert_eq!(blocks("#[a] #![b] #[doc = \"]\"] // c\nfn f() {}"), [false, true]);
        // in Rust neither are the lines an attribute runs on over, up to code
        // after it; but in C the directive ends with its line, and what
        // follows is code, so the line blocks as it does under any reading
        let src = "#[cfg(any(\n  a,\n  b))]\n#[inline] #[cfg(x\n)] fn g() {}\nfn f() {}";
        assert_eq!(one_reading(src, RUST).1, [false, false, false, false, true, true]);
        assert_eq!(one_reading(src, C).1, [false, true, true, false, true, true]);
        assert_eq!(blocks(src), [false, true, true, false, true, true]);
        assert_eq!(blocks("#[a = ']'] #[b]\nfn f() {}"), [false, true]);
        // a raw string is read as the lexer reads it: no escape, and its
        // quotes and brackets are its own
        assert_eq!(blocks("#[doc = r\"\\\"] fn g() {}\nfn f() {}"), [true, true]);
        assert_eq!(blocks("#[doc = r#\"say \"hi\"#] fn g() {}\nfn f() {}"), [true, true]);
        assert_eq!(blocks("#[doc = r#\"a \"b]\" c\"#]\nfn f() {}"), [false, true]);
        // a comment that opens on a directive's line is part of it in C
        assert_eq!(one_reading("#define X /* a\nb */ 1\nint y;", C).1, [false, false, true]);
        assert_eq!(blocks("#define X /* a\nb */ 1\nint y;"), [false, true, true]);
    }
}

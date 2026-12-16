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
//! as written; a byte order mark opening the file is read as white space of
//! its width, so it neither hides a tag on the first line nor moves one.
//!
//! **Which arm of a conditional group the preprocessor kept**, the text
//! does not say either: `#if 0` and `#if 1` read alike. Each reading lists
//! the arms it sees ([`Read::arms`]); the evidence decides an arm was kept
//! only where it holds code the build instrumented ([`Read::dead_arm`]).
//! Whose code a tag is in, and whose header, is
//! [`placement`](crate::placement)'s to say.

use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};

/// A tag found in a comment.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tag {
    /// Where it starts in the file as written: line, and 1-based byte column.
    pub line: u32,
    pub col: u32,
    /// Which of the patterns matched it.
    pub pattern: usize,
    /// What it names: the pattern's group 1, or its whole match.
    pub id: String,
    /// Where its whole match ends: the line and 1-based byte column just
    /// after its last byte.
    pub end: (u32, u32),
}

impl Tag {
    /// Do `self` and `other` share text of the file: is one occurrence
    /// matched by both their patterns?
    pub fn overlaps(&self, other: &Tag) -> bool {
        (self.line, self.col) < other.end && (other.line, other.col) < self.end
    }
}

/// A file, read in every way it may have been compiled.
#[derive(Debug, Clone, Default)]
pub struct Read {
    /// The tags every reading finds, in file order.
    pub tags: Vec<Tag>,
    /// The tags only some readings find, each with a reading that does not.
    pub disputed: Vec<(Tag, String)>,
    /// Per line: under some reading it holds code that is no directive's or
    /// attribute's, so a header comment does not reach above it.
    pub blocks: Vec<bool>,
    /// Per line: under some reading it is part of a preprocessing directive.
    pub directive: Vec<bool>,
    /// Per line: under some reading it continues a directive begun on a line
    /// above (a multi-line macro's body).
    pub continues: Vec<bool>,
    /// Per line: white space only, and inside no comment under any reading.
    pub blank: Vec<bool>,
    /// Per line, per reading: the line's code with its comments and splices
    /// taken out, trimmed; a directive's line holds its directive. Empty for
    /// a line holding only comments or white space.
    pub code: Vec<Vec<String>>,
    /// Per line, per reading: the 1-based columns of the `{` that open a
    /// block of code there, in no literal and no directive.
    pub braces: Vec<Vec<Vec<u32>>>,
    /// Per line, per reading: the tokens of code there, in no literal, no
    /// comment and no directive, each at its 1-based column: a word (a
    /// name, keyword or number) as its [`word`] kind, any other byte as
    /// itself. A macro the file defines is what it stands for, each of its
    /// tokens at the word's column; an invocation of a function-like one,
    /// at the column of its `)`, on the line that `)` is on, after
    /// [`word::ARGS_END`] there and [`word::ARGS`] at its `(`, and the code it
    /// spans no other token. A word the file does not show the meaning of
    /// is [`word::UNSEEN`]. What a declaration is made of, for
    /// [`placement`](crate::placement) to tell where one ends.
    pub tokens: Vec<Vec<Vec<(u32, u8)>>>,
    /// The union of the physical argument lists of known and possible
    /// macro calls across readings. Each start maps to the furthest close
    /// seen up to that point, independent of declaration lookback.
    pub arguments: BTreeMap<(u32, u32), (u32, u32)>,
    /// The arms of the preprocessor's conditional groups some C or C++
    /// reading sees: each arm's first and last line, the lines between the
    /// directive that opens it (`#if`, `#ifdef`, `#ifndef`, `#elif`,
    /// `#else` and their kin) and the one that ends it. Smallest first.
    /// Which arm the preprocessor kept, the text does not say; the evidence
    /// can, where it holds code compiled from the arm ([`Read::dead_arm`]).
    pub arms: Vec<(u32, u32)>,
    /// Directive boundaries for structural walks, by reading and physical
    /// line. Unlike the nonempty coverage arms, these include empty arms
    /// and distinguish a final else from an optional group.
    pub(crate) branches: Vec<BTreeMap<u32, Branch>>,
    /// Per arm of [`Read::arms`]: its first and last line with the
    /// directives around it, from the first line of the one opening it to
    /// the last of the one closing it -- a directive's continuations, and a
    /// comment it runs on over, are its own lines (`#if A \` over two
    /// lines). A compiler may count those lines as the arm's.
    pub arm_spans: BTreeMap<(u32, u32), (u32, u32)>,
    /// Where the name of a use of a macro -- one the file defines, or a
    /// word whose meaning it does not show -- ends under some reading (its
    /// line, and the column just after it), and the column it starts at on
    /// that line (1 for a name spliced over lines). Clang starts a function
    /// whose opening brace a macro makes (`int f(int x) OPEN`) just after
    /// the macro's name, so a function the evidence starts there opens its
    /// body with what that macro stands for ([`crate::placement::brace`]).
    pub macro_ends: BTreeMap<(u32, u32), u32>,
}

impl Read {
    /// A comment in macro arguments belongs to neither the expansion nor
    /// a surrounding function, even when that line was executed.
    pub fn in_arguments(&self, line: u32, col: u32) -> bool {
        let at = (line, col);
        self.arguments.range(..at).next_back().is_some_and(|(_, &end)| at < end)
    }

    /// Line `n` (1-based) holds code or a directive under some reading.
    pub fn has_code(&self, n: u32) -> bool {
        n.checked_sub(1).and_then(|i| self.code.get(i as usize)).is_some_and(|c| c.iter().any(|s| !s.is_empty()))
    }

    /// Line `n`'s code under each reading; none for a line the file does
    /// not have.
    pub fn codes(&self, n: u32) -> &[String] {
        n.checked_sub(1).and_then(|i| self.code.get(i as usize)).map_or(&[], |c| c.as_slice())
    }

    /// The columns of the code `{` on line `n`, under each reading.
    pub fn opens(&self, n: u32) -> &[Vec<u32>] {
        n.checked_sub(1).and_then(|i| self.braces.get(i as usize)).map_or(&[], |c| c.as_slice())
    }

    /// The tokens of code on line `n`, by column, under each reading
    /// ([`Read::tokens`]).
    pub fn tokens(&self, n: u32) -> &[Vec<(u32, u8)>] {
        n.checked_sub(1).and_then(|i| self.tokens.get(i as usize)).map_or(&[], |c| c.as_slice())
    }

    /// Line `n` is part of a directive under some reading.
    pub fn is_directive(&self, n: u32) -> bool {
        n.checked_sub(1).and_then(|i| self.directive.get(i as usize)).copied().unwrap_or(false)
    }

    /// Line `n` continues a directive begun above it under some reading.
    pub fn continues_directive(&self, n: u32) -> bool {
        n.checked_sub(1).and_then(|i| self.continues.get(i as usize)).copied().unwrap_or(false)
    }

    /// Line `n` blocks a header: it holds code that is no directive's or
    /// attribute's under some reading.
    pub fn blocks(&self, n: u32) -> bool {
        n.checked_sub(1).and_then(|i| self.blocks.get(i as usize)).copied().unwrap_or(false)
    }

    /// Line `n` is white space in no comment.
    pub fn is_blank(&self, n: u32) -> bool {
        n.checked_sub(1).and_then(|i| self.blank.get(i as usize)).copied().unwrap_or(false)
    }

    /// The smallest arm holding line `n` that the evidence shows no code
    /// compiled from: no line of it is one `has_code` says the build
    /// instrumented. Code in an arm shows the preprocessor kept it; with
    /// none, nothing shows that it did, and what the arm holds -- a tag
    /// among it -- may be compiled out. `None` where every arm holding `n`
    /// holds compiled code, or none does.
    pub fn dead_arm(&self, n: u32, has_code: impl Fn(u32) -> bool) -> Option<(u32, u32)> {
        self.arms.iter().copied().filter(|&(a, z)| a <= n && n <= z).find(|&(a, z)| !(a..=z).any(&has_code))
    }

    /// The smallest arm holding line `n` that does not hold line `m`. What
    /// stands on `n` is then compiled only where that arm is kept, and
    /// what stands on `m` may be compiled without it: in a sibling arm of
    /// the group (`#if`/`#else`), never with it, or outside the group,
    /// where the arm is left out. `None` where every arm holding `n` holds
    /// `m` too, so `m` is never compiled without `n`.
    pub fn arm_apart(&self, n: u32, m: u32) -> Option<(u32, u32)> {
        self.arms.iter().copied().find(|&(a, z)| a <= n && n <= z && !(a <= m && m <= z))
    }
}

/// What a word of code is to a declaration ([`Read::tokens`]). Each kind is
/// a letter, so no byte of code standing for itself is one.
pub mod word {
    /// A name, keyword or number of no kind below.
    pub const PLAIN: u8 = b'w';
    /// Opens a parenthesised group that is no parameter list: `pub(crate)`,
    /// `sizeof(T)`, `_Pragma("x")`.
    pub const PREFIX: u8 = b'p';
    /// May follow a function's parameter list in its own declaration:
    /// `const`, `override`, `try`, `where`.
    pub const SUFFIX: u8 = b's';
    /// Both: an attribute or specifier with a group of its own, before a
    /// declaration or after its parameter list (`__attribute__((x))`,
    /// `noexcept(true)`, `alignas(8)`).
    pub const BOTH: u8 = b'b';
    /// A keyword that names a type: `int`, `unsigned`, `auto`. A
    /// declaration's specifiers hold one type, so a second after a name is
    /// a second declaration, whatever ended the first.
    pub const TYPE: u8 = b't';
    /// A keyword that begins a type the name after it names: `struct`,
    /// `union`, `enum`, `class`. A [`TYPE`] too, the name its own.
    pub const ELABORATED: u8 = b'e';
    /// Any other keyword a declaration's specifiers may hold, naming no
    /// type: `static`, `inline`, `extern`, Rust's `fn` and `unsafe`.
    pub const SPEC: u8 = b'k';
    /// An identifier whose expansion is unknown on at least one path.
    /// Even a keyword, qualifier or the function's own name can be a
    /// macro that introduces an intervening declaration.
    pub const UNSEEN: u8 = b'u';

    /// Where the arguments of an invocation of a function-like macro the
    /// file defines open, at its `(`, and close, at its `)`, before what it
    /// stands for ([`super::Read::tokens`]): no byte of code. A comment in
    /// them is in none of what it stands for -- the compiler takes it out
    /// with them -- so a tag there heads nothing (the tag review of b2f48a8).
    pub const ARGS: u8 = 0x01;
    pub const ARGS_END: u8 = 0x02;
    /// The physical argument limits of a possibly unexpanded call.
    /// These delimit the outermost call only. A replacement inside an
    /// argument cannot supply the parenthesis that closes the call.
    pub const POSSIBLE_OPEN: u8 = 0x03;
    pub const POSSIBLE_CLOSE: u8 = 0x04;
    /// An included file can supply an entire intervening declaration,
    /// even without a single visible identifier after the directive.
    pub const INCLUDE: u8 = 0x05;

    /// The kind of `w`, a word of code.
    pub fn kind(w: &[u8]) -> u8 {
        match w {
            b"__attribute__" | b"__attribute" | b"__declspec" | b"noexcept" | b"throw" | b"alignas" | b"_Alignas" | b"__asm__" | b"__asm" | b"asm" | b"requires" | b"decltype" => {
                BOTH
            }
            b"operator" | b"pub" | b"sizeof" | b"alignof" | b"_Alignof" | b"typeof" | b"__typeof__" | b"__typeof" | b"_Pragma" | b"__pragma" | b"explicit" => PREFIX,
            b"const" | b"volatile" | b"override" | b"final" | b"mutable" | b"try" | b"where" => SUFFIX,
            b"void" | b"char" | b"short" | b"int" | b"long" | b"float" | b"double" | b"signed" | b"unsigned" | b"__signed__" | b"__signed" | b"_Bool" | b"bool" | b"_Complex"
            | b"_Imaginary" | b"__int128" | b"_BitInt" | b"wchar_t" | b"char8_t" | b"char16_t" | b"char32_t" | b"auto" => TYPE,
            b"struct" | b"union" | b"enum" | b"class" => ELABORATED,
            b"static" | b"extern" | b"inline" | b"__inline" | b"__inline__" | b"register" | b"restrict" | b"__restrict" | b"__restrict__" | b"_Noreturn" | b"_Thread_local"
            | b"thread_local" | b"__thread" | b"constexpr" | b"consteval" | b"constinit" | b"virtual" | b"friend" | b"typedef" | b"__extension__" | b"fn" | b"unsafe"
            | b"async" | b"default" | b"template" | b"typename" | b"__forceinline" | b"__cdecl" | b"__stdcall" | b"__fastcall" | b"__vectorcall" | b"__thiscall" | b"__clrcall"
            | b"__regcall" => SPEC,
            _ => PLAIN,
        }
    }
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
    /// True only on a reading that replaces trigraphs before splicing.
    trigraphs: bool,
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
            out: Lexed {
                trigraphs: d.is_some_and(|d| d.trigraphs),
                comment: vec![0; n],
                spliced: vec![false; n],
                code: vec![false; n],
                literal: vec![false; n],
                directives: Vec::new(),
                used: Used::default(),
            },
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

    /// Bytes that are line splices: a token read on over them, as the
    /// compiler joins its lines before it reads one (`#el\` `se` is
    /// `#else`), holds none of them.
    fn splice(&mut self, from: usize, to: usize) {
        for k in from..to.min(self.b.len()) {
            self.out.spliced[k] = true;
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
                        if let Some((e, a2, n2)) = self.cur(next) {
                            if e != b'\n' || self.rust() {
                                self.splice(next, a2);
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
            if let Some((b':', a2, n2)) = peek {
                self.splice(next, a2);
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
            self.splice(j, a);
            j = n;
            if c == b'\\' {
                self.out.used.header_escapes = true;
                if escapes {
                    if let Some((e, a2, n2)) = self.cur(j) {
                        if e != b'\n' {
                            self.splice(j, a2);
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
        while let Some((c, a, n)) = self.cur(j) {
            if c_ident(c) || c == b'.' {
                self.splice(j, a);
                self.code(j, n);
                j = n;
                // an exponent's sign belongs to the number
                if matches!(c, b'e' | b'E' | b'p' | b'P') {
                    if let Some((b'+' | b'-', a2, n2)) = self.cur(j) {
                        let p = matches!(c, b'p' | b'P');
                        self.out.used.p_sign |= p;
                        if !p || d.p_sign {
                            self.splice(j, a2);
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
                self.splice(j, a);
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
        while let Some((c, a, n)) = self.cur(j) {
            if !c_ident(c) {
                break;
            }
            self.splice(j, a);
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
                // where the comment text's byte `i` stands in the file: its
                // line, and the 1-based column `past` bytes after it
                let place = |i: usize, past: usize| {
                    let (at, byte) = runs[runs.partition_point(|r| r.0 <= i) - 1];
                    let byte = byte + (i - at);
                    let n = starts.partition_point(|&s| s <= byte) - 1;
                    (u32::try_from(n + 1).unwrap_or(u32::MAX), u32::try_from(byte - starts[n] + 1 + past).unwrap_or(u32::MAX))
                };
                let (line, col) = place(whole.start(), 0);
                tags.insert(Tag { line, col, pattern, id: id.to_string(), end: place(whole.end() - 1, 1) });
            }
        }
    }
    (tags, blocks)
}

/// What one reading makes of each line, beyond its tags.
struct LineView {
    /// The line's code, comments and splices taken out, trimmed.
    code: Vec<String>,
    /// The line is part of a directive.
    directive: Vec<bool>,
    /// The line continues a directive begun above it.
    continues: Vec<bool>,
    /// The columns of the line's code `{`.
    braces: Vec<Vec<u32>>,
    /// The line's tokens of code, each at its column ([`Read::tokens`]).
    tokens: Vec<Vec<(u32, u8)>>,
    /// The line starts inside a block comment.
    in_comment: Vec<bool>,
    /// Where the name of each use of a macro ends -- its line, and the
    /// column just after it -- and the column it starts at
    /// ([`Read::macro_ends`]).
    macro_ends: Vec<((u32, u32), u32)>,
}

/// Splicing precedes tokenisation. Keep the physical offsets for attribution,
/// but compare directive and macro names by their logical spelling.
fn unspliced(lexed: &Lexed, mut j: usize, end: usize) -> usize {
    while j < end && lexed.spliced[j] {
        j += 1;
    }
    j
}

fn hash_end(b: &[u8], lexed: &Lexed, j: usize, end: usize) -> Option<usize> {
    if j >= end || lexed.comment[j] != 0 || lexed.literal[j] {
        return None;
    }
    match b[j] {
        b'#' => Some(j + 1),
        b'?' if lexed.trigraphs && b[j..end].starts_with(b"??=") => Some(j + 3),
        b'%' => {
            let colon = unspliced(lexed, j + 1, end);
            (colon < end && b[colon] == b':').then_some(colon + 1)
        }
        _ => None,
    }
}

/// Read one universal character name. Trigraph translation precedes
/// splicing. Numeric names have a known scalar. For a named escape the
/// spelling is uncertain without the compiler's Unicode name table.
fn universal(b: &[u8], lexed: &Lexed, start: usize, end: usize) -> Option<(Option<char>, usize)> {
    let next = |i| unspliced(lexed, i, end);
    let marker = next(match b[start] {
        b'\\' => start + 1,
        b'?' if lexed.trigraphs && b[start..end].starts_with(b"??/") => start + 3,
        _ => return None,
    });
    let bytes = &b[..end];
    let kind = *bytes.get(marker)?;
    let mut j = next(marker + 1);
    if kind == b'N' && bytes.get(j) == Some(&b'{') {
        j = next(j + 1);
        while matches!(bytes.get(j)?, b' ' | b'-' | b'_' | b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9') {
            j = next(j + 1);
        }
        return (bytes[j] == b'}').then_some((None, j + 1));
    }
    let count = match kind {
        b'u' if bytes.get(j) == Some(&b'{') => {
            j = next(j + 1);
            None
        }
        b'u' => Some(4),
        b'U' => Some(8),
        _ => return None,
    };
    let mut value = 0u32;
    let mut digits = 0;
    while count.map_or_else(|| bytes.get(j) != Some(&b'}'), |n| digits < n) {
        value = value.checked_mul(16)?.checked_add(char::from(*bytes.get(j)?).to_digit(16)?)?;
        digits += 1;
        j = next(j + 1);
    }
    let c = char::from_u32(value)?;
    (digits != 0 && (!c.is_ascii() || c == '$')).then_some((Some(c), j + usize::from(count.is_none())))
}

/// Return the spelling and the physical offset immediately after it. A
/// comment separates words. Only a splice can join their source bytes.
fn spelling<'a>(b: &'a [u8], lexed: &Lexed, start: usize, end: usize) -> Option<(std::borrow::Cow<'a, [u8]>, usize)> {
    let mut k = start;
    let mut part = start;
    let mut joined = Vec::new();
    while k < end {
        if lexed.spliced[k] {
            joined.extend_from_slice(&b[part..k]);
            k = unspliced(lexed, k, end);
            part = k;
        } else if lexed.comment[k] != 0 || lexed.literal[k] {
            break;
        } else if c_ident(b[k]) {
            k += 1;
        } else if let Some((c, after)) = universal(b, lexed, k, end) {
            joined.extend_from_slice(&b[part..k]);
            if let Some(scalar) = c {
                joined.extend_from_slice(scalar.encode_utf8(&mut [0; 4]).as_bytes());
            } else {
                // A bare backslash cannot occur in an identifier. Retain
                // it to signal uncertainty at both definitions and uses.
                joined.push(b'\\');
            }
            k = after;
            part = k;
        } else {
            break;
        }
    }
    if part == start {
        return (k > start).then(|| (std::borrow::Cow::Borrowed(&b[start..k]), k));
    }
    joined.extend_from_slice(&b[part..k]);
    (!joined.is_empty()).then_some((std::borrow::Cow::Owned(joined), k))
}

/// A directive's marker position, its name and where the name ends: `define` for `# /* c */ define`,
/// a comment being white space between a directive's tokens and a splice
/// nothing, as the compiler reads them. `None` for a line that opens with
/// no `#` (nor its digraph or trigraph).
fn directive_word(b: &[u8], lexed: &Lexed, s: usize, e: usize) -> Option<(usize, Vec<u8>, usize)> {
    let e = e.min(b.len());
    let skip = |k: &mut usize| {
        while *k < e && (lexed.spliced[*k] || lexed.comment[*k] != 0 || matches!(b[*k], b' ' | b'\t' | 0x0b | 0x0c | b'\r')) {
            *k += 1;
        }
    };
    let mut k = s;
    skip(&mut k);
    let hash = k;
    k = hash_end(b, lexed, k, e)?;
    skip(&mut k);
    let (word, end) = spelling(b, lexed, k, e)?;
    Some((hash, word.into_owned(), end))
}

/// The directives a C or C++ reading of a file has, as a preprocessor
/// reads them.
const C_DIRECTIVES: [&[u8]; 19] = [
    b"include",
    b"include_next",
    b"import",
    b"embed",
    b"define",
    b"undef",
    b"if",
    b"ifdef",
    b"ifndef",
    b"elif",
    b"elifdef",
    b"elifndef",
    b"else",
    b"endif",
    b"line",
    b"error",
    b"warning",
    b"pragma",
    b"ident",
];

/// A piece of a macro's replacement: a word, or any other byte of code.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Item {
    Word(Vec<u8>),
    Byte(u8),
    /// `##`, or its digraph `%:%:`: the tokens either side of it are one
    /// ([`Macros::expand`]).
    Paste,
}

/// What a name may stand for where it is used, as far as the file says.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Meaning {
    /// Itself, as written: the name of no macro, the file having defined
    /// none of it yet or undefined it. A macro the build defines (`-D`) is
    /// not in the file to be read: a word is taken as written before any
    /// `#include` the file makes.
    Written,
    /// What the file does not show: after an `#include`, whose header may
    /// define or undefine any name, or a `pop_macro`, which restores a
    /// definition pushed before. It may stand for anything.
    Unseen,
    /// A function-like macro the file defines that is not read: one taking
    /// `...` or naming `__VA_ARGS__`, a parameter twice or no closed list
    /// of them, or with `#`, `##` or a digraph of them in its replacement.
    /// An invocation of it may stand for anything, a `;` among it.
    /// Keep the spelling for argument boundaries even where it cannot
    /// establish the owner of a declaration.
    Opaque(Vec<Vec<u8>>, Vec<Item>),
    /// An object-like macro the file defines, and its replacement.
    Object(Vec<Item>),
    /// A function-like macro the file defines, its parameters and its
    /// replacement: an invocation of it stands for the replacement, each
    /// parameter its argument ([`Macros::invoke`]). Its name not followed
    /// by its arguments stands for itself, as the compiler leaves it.
    Function(Vec<Vec<u8>>, Vec<Item>),
}

/// The deepest one use of a macro the file defines is read to, macros in
/// replacements within macros: a use past it stands for a `;`, as one past
/// [`MACRO_WORK`] does, and is not a name -- which could pass for a type
/// (the tag review of f297895). A chain of aliases deeper than this loses
/// a tag before it that the compiler gives the function.
const MACRO_DEPTH: usize = 256;

/// The most uses of macros the file defines that one use is read to,
/// nested ones and an invocation's arguments included; a use past it
/// stands for a `;`. `M11`, each `M{k}` two of the one before and `M0`
/// nothing, is 4095 uses and read; `M12` is not, and loses a tag before it
/// that the compiler gives the function.
const MACRO_WORK: usize = 4096;

/// The most tokens one use of a macro the file defines is read to: those
/// its replacements put in its place, nested ones and an invocation's
/// arguments included, an argument's counting once for each time its
/// parameter is named. A token past it stands for a `;`, so a use is read
/// to a bounded length, however few macros multiply it (`T2`, 32 of `T1`,
/// each 32 of `T0`, 32 words: 32768 tokens from 1057 uses), and a use that
/// holds more loses a tag before it that the compiler gives the function
/// (the tag review of f297895).
const MACRO_TOKENS: usize = 65536;

/// What one use of a macro the file defines may still be read to
/// ([`MACRO_WORK`], [`MACRO_TOKENS`]).
#[derive(Debug, Clone, Copy)]
struct Work {
    uses: usize,
    tokens: usize,
    /// A truncated expansion may end in a callable name even though its
    /// representative token for the declaration scan is a semicolon.
    truncated: bool,
}

impl Work {
    fn new() -> Work {
        Work { uses: MACRO_WORK, tokens: MACRO_TOKENS, truncated: false }
    }

    fn stop(&mut self, out: &mut Vec<u8>) {
        self.truncated = true;
        out.push(b';');
    }

    /// Put token `t` in `out`, or, past the tokens a use is read to, a
    /// `;`. `false` once it is past them.
    fn put(&mut self, t: u8, out: &mut Vec<u8>) -> bool {
        if self.tokens == 0 {
            self.stop(out);
            return false;
        }
        self.tokens -= 1;
        out.push(t);
        true
    }
}

/// One directive, as far as the macros a file defines depend on it.
#[derive(Debug, Clone)]
enum Step {
    /// `#if`, `#ifdef`, `#ifndef`: a group opens, its first arm with it.
    Open,
    /// `#elif` and its kin, or `#else` (`true`): the next arm.
    Next(bool),
    /// `#endif`.
    Close,
    /// `#define` (an object-like macro's replacement; a function-like
    /// one's parameters and replacement, or `Opaque` for one not read) or
    /// `#undef` (`Written`).
    Set(Vec<u8>, Meaning),
    /// What may change a name out of the file's sight: an `#include` (or
    /// `#include_next`, `#import`), whose header may define or undefine
    /// any name (`None`), or `#pragma pop_macro("NAME")`, which restores a
    /// definition pushed before (`Some`, the name; `None` where the name
    /// cannot be read). The name may then also stand for what the file
    /// does not say.
    Loose(Option<Vec<u8>>),
}

/// The macros a reading's directives define, so a declaration is read as
/// the compiler reads it where the file says what a macro in it is:
/// `#define END ; int` makes `int x END f(void)` two declarations, and
/// `#define API` leaves `int API f(void)` one (BF-TAGS-001, the tag
/// re-review of c6d2957); and an invocation of a function-like one is read
/// as what it stands for (the tag review of f297895). Where a name stands for depends on the arms of
/// the conditional groups the file defines it in, which the text does not
/// decide: every meaning any of them gives it is kept, and where a group
/// may leave it to a definition elsewhere (no `#else`, or an arm that does
/// not define it), that it may mean what the file does not say.
///
/// Nor is a definition kept across what may change it out of the file's
/// sight (the tag review of 5c91c6e): after an `#include`, whose header
/// may `#undef API` and define it again, and after `#pragma pop_macro`,
/// which restores a definition pushed before, a name may also mean what
/// the file does not show ([`Meaning::Unseen`]) -- and after an `#include`,
/// so may any other word, the file having defined it or not (the tag
/// review of b2f48a8). A literal in a replacement is no token of a
/// declaration, as in code: `annotate("a;b")` ends nothing.
#[derive(Debug, Clone, Default)]
struct Macros {
    /// Each directive, with where it ends.
    steps: Vec<(usize, Step)>,
    /// Can a replacement leave a call open across its use in this file?
    /// Without such a replacement ordinary raw argument matching suffices.
    open_calls: bool,
    /// The names a `#define` or `#undef` names.
    named: HashSet<Vec<u8>>,
    /// The names a `#pragma pop_macro` read here names.
    popped: HashSet<Vec<u8>>,
    /// Per name, once looked up: after each directive that may change what
    /// it stands for, where that directive ends and what it may stand for.
    /// Every name neither set holds shares one, under the empty name: what
    /// an `#include` may make it.
    seen: HashMap<Vec<u8>, Vec<(usize, Vec<Meaning>)>>,
    /// The file names `pop_macro` other than in a `#pragma pop_macro` read
    /// here (`_Pragma("pop_macro(\"API\")")`, `__pragma`, a macro's
    /// replacement): what it restores, and where, the file does not say,
    /// so every name it defines may stand for what the file does not say.
    loose: bool,
}

impl Macros {
    fn of(text: &str, lexed: &Lexed) -> Macros {
        let b = text.as_bytes();
        let mut steps = Vec::new();
        // the `#pragma pop_macro` directives read here
        let mut pops: Vec<(usize, usize)> = Vec::new();
        let blank = |k: usize| lexed.spliced[k] || lexed.comment[k] != 0 || matches!(b[k], b' ' | b'\t' | 0x0b | 0x0c | b'\r');
        for &(s, e) in &lexed.directives {
            let e = e.min(b.len());
            let Some((_, word, mut k)) = directive_word(b, lexed, s, e) else { continue };
            let step = match word.as_slice() {
                b"if" | b"ifdef" | b"ifndef" => Step::Open,
                b"elif" | b"elifdef" | b"elifndef" => Step::Next(false),
                b"else" => Step::Next(true),
                b"endif" => Step::Close,
                name if INCLUDES.contains(&name) => Step::Loose(None),
                b"pragma" => {
                    while k < e && blank(k) {
                        k += 1;
                    }
                    let Some((what, end)) = spelling(b, lexed, k, e) else { continue };
                    if what.as_ref() != b"pop_macro" {
                        continue;
                    }
                    k = end;
                    pops.push((s, e));
                    // `( "NAME" )`: the name, as written between the quotes
                    let rest: Vec<u8> = (k..e).filter(|&j| !blank(j)).map(|j| b[j]).collect();
                    let name = rest
                        .strip_prefix(b"(\"")
                        .and_then(|r| r.iter().position(|&c| c == b'"').map(|q| r[..q].to_vec()))
                        .filter(|n| !n.is_empty() && n.iter().all(|&c| c_ident(c)) && rest.get(2 + n.len() + 1) == Some(&b')'));
                    Step::Loose(name)
                }
                b"define" | b"undef" => {
                    while k < e && (lexed.spliced[k] || lexed.comment[k] != 0 || matches!(b[k], b' ' | b'\t' | 0x0b | 0x0c | b'\r')) {
                        k += 1;
                    }
                    let Some((name, end)) = spelling(b, lexed, k, e) else { continue };
                    if name[0].is_ascii_digit() {
                        continue;
                    }
                    if name.contains(&b'\\') {
                        // This spelling might define a name subsequently
                        // written in UTF-8 or with a numeric escape.
                        steps.push((e, Step::Loose(None)));
                        continue;
                    }
                    let name = name.into_owned();
                    k = end;
                    // a replacement's items, from byte `k` to the directive's end
                    let items = |mut k: usize| {
                        let mut items = Vec::new();
                        while k < e {
                            // a literal is no token of a declaration, as in
                            // code: `"a;b"` holds no `;`
                            if lexed.spliced[k] || lexed.comment[k] != 0 || lexed.literal[k] || b[k].is_ascii_whitespace() {
                                k += 1;
                            } else if let Some(j) = hash_end(b, lexed, k, e) {
                                // `#`, or `##` -- two with nothing between
                                // but a splice -- in any supported spelling
                                match hash_end(b, lexed, unspliced(lexed, j, e), e) {
                                    Some(z) => {
                                        items.push(Item::Paste);
                                        k = z;
                                    }
                                    None => {
                                        items.push(Item::Byte(b'#'));
                                        k = j;
                                    }
                                }
                            } else if let Some((w, end)) = spelling(b, lexed, k, e) {
                                items.push(Item::Word(w.into_owned()));
                                k = end;
                            } else {
                                items.push(Item::Byte(b[k]));
                                k += 1;
                            }
                        }
                        items
                    };
                    if word == b"undef" {
                        Step::Set(name, Meaning::Written)
                    } else if k < e && b[k] == b'(' {
                        // a function-like macro: its parameters, each a name,
                        // then its replacement. One taking `...`, or with `#`
                        // or `##` in its replacement, is not read.
                        let mut params: Vec<Vec<u8>> = Vec::new();
                        let mut j = k + 1;
                        let mut closed = false;
                        loop {
                            while j < e && blank(j) {
                                j += 1;
                            }
                            if j < e && b[j] == b')' && params.is_empty() {
                                (closed, j) = (true, j + 1);
                                break;
                            }
                            // a name: not `...`, nor one named twice
                            let Some((p, end)) = spelling(b, lexed, j, e) else { break };
                            let p = p.into_owned();
                            j = end;
                            if p[0].is_ascii_digit() || p.contains(&b'\\') || p == b"__VA_ARGS__" || params.contains(&p) {
                                break;
                            }
                            params.push(p);
                            while j < e && blank(j) {
                                j += 1;
                            }
                            match (j < e).then(|| b[j]) {
                                Some(b',') => j += 1,
                                Some(b')') => {
                                    (closed, j) = (true, j + 1);
                                    break;
                                }
                                _ => break,
                            }
                        }
                        let replacement = items(j);
                        // `#` and `##`, or their digraphs `%:` and `%:%:`
                        let operator = replacement.iter().any(|i| matches!(i, Item::Byte(b'#') | Item::Paste));
                        if closed && !operator {
                            Step::Set(name, Meaning::Function(params, replacement))
                        } else {
                            // A variadic or pasted replacement may still open a
                            // call. Its end is independent of whether it suffices
                            // to prove a declaration.
                            let body = if closed {
                                replacement
                            } else {
                                params.push(b"__VA_ARGS__".to_vec());
                                items((j..e).find(|&i| b[i] == b')').map_or(e, |i| i + 1))
                            };
                            Step::Set(name, Meaning::Opaque(params, body))
                        }
                    } else {
                        Step::Set(name, Meaning::Object(items(k)))
                    }
                }
                _ => continue,
            };
            steps.push((e, step));
        }
        let named = steps
            .iter()
            .filter_map(|(_, s)| match s {
                Step::Set(n, _) => Some(n.clone()),
                _ => None,
            })
            .collect();
        let popped = steps
            .iter()
            .filter_map(|(_, s)| match s {
                Step::Loose(Some(n)) => Some(n.clone()),
                _ => None,
            })
            .collect();
        // `pop_macro` as a word anywhere but a comment and the directives
        // read above, its splices joined
        let joined: Vec<usize> = (0..b.len()).filter(|&k| !lexed.spliced[k] && lexed.comment[k] == 0).collect();
        let word = b"pop_macro";
        let loose = joined.windows(word.len()).enumerate().any(|(i, w)| {
            w.iter().zip(word).all(|(&k, &c)| b[k] == c)
                && (i == 0 || !c_ident(b[joined[i - 1]]))
                && joined.get(i + word.len()).is_none_or(|&k| !c_ident(b[k]))
                && !pops.iter().any(|&(s, e)| s <= w[0] && w[0] < e)
        });
        let open_calls = steps.iter().any(|(_, step)| match step {
            Step::Set(_, Meaning::Object(body) | Meaning::Function(_, body) | Meaning::Opaque(_, body)) => {
                body.iter().fold(0usize, |depth, t| match t {
                    Item::Byte(b'(') => depth + 1,
                    Item::Byte(b')') => depth.saturating_sub(1),
                    _ => depth,
                }) > 0
            }
            _ => false,
        });
        Macros { steps, open_calls, named, popped, seen: HashMap::new(), loose }
    }

    /// What `name` may stand for at byte `at`: every meaning a path through
    /// the conditional groups before it gives it. A name no `#define`,
    /// `#undef` or `#pragma pop_macro` names is itself until an `#include`,
    /// and after one, on a path through it, may be anything; and a name the
    /// file defines may be anything wherever `pop_macro` is named where it
    /// is not read ([`Macros::loose`]).
    fn meanings(&mut self, name: &[u8], at: usize) -> Vec<Meaning> {
        if name.contains(&b'\\') {
            return vec![Meaning::Unseen];
        }
        let own = self.named.contains(name) || self.popped.contains(name);
        let mut m = self.history(if own { name } else { b"" }, at);
        if self.loose && self.named.contains(name) && !m.contains(&Meaning::Unseen) {
            m.push(Meaning::Unseen);
        }
        m
    }

    /// What `name` may stand for at byte `at` by the directives before it
    /// that name it, and the `#include`s: under the empty name, by the
    /// `#include`s only.
    fn history(&mut self, name: &[u8], at: usize) -> Vec<Meaning> {
        if !self.seen.contains_key(name) {
            let mut now = vec![Meaning::Written];
            // per open group: what the name stood for as it opened, what
            // its arms so far leave it standing for, and whether one is an
            // `#else`
            let mut open: Vec<(Vec<Meaning>, Vec<Meaning>, bool)> = Vec::new();
            let mut points = Vec::new();
            let join = |into: &mut Vec<Meaning>, from: &[Meaning]| {
                for m in from {
                    if !into.contains(m) {
                        into.push(m.clone());
                    }
                }
            };
            for (end, step) in &self.steps {
                match step {
                    Step::Open => open.push((now.clone(), Vec::new(), false)),
                    Step::Next(otherwise) => {
                        let Some((before, after, has_else)) = open.last_mut() else { continue };
                        join(after, &now);
                        *has_else |= otherwise;
                        now = before.clone();
                    }
                    Step::Close => {
                        let Some((before, mut after, has_else)) = open.pop() else { continue };
                        join(&mut after, &now);
                        if !has_else {
                            join(&mut after, &before);
                        }
                        now = after;
                    }
                    Step::Set(n, m) if n.as_slice() == name => now = vec![m.clone()],
                    Step::Set(..) => continue,
                    Step::Loose(n) if n.as_ref().is_none_or(|n| n.as_slice() == name) => join(&mut now, &[Meaning::Unseen]),
                    Step::Loose(_) => continue,
                }
                points.push((*end, now.clone()));
            }
            self.seen.insert(name.to_vec(), points);
        }
        let points = &self.seen[name];
        let k = points.partition_point(|&(end, _)| end <= at);
        k.checked_sub(1).map_or_else(|| vec![Meaning::Written], |k| points[k].1.clone())
    }

    /// Prescan an ordinary argument in isolation. It cannot consume a
    /// group following the *outer* invocation. Its result can still supply
    /// a callee, punctuation or operands of a subsequent paste. This scan
    /// is only for possible argument boundaries, never declaration credit.
    fn prescan(&mut self, input: &[Item], at: usize, work: &mut Work, depth: usize) -> Option<Vec<Item>> {
        if depth >= MACRO_DEPTH || input.len() > work.tokens {
            return None;
        }
        work.tokens -= input.len();
        let mut pending: Vec<_> = input.iter().rev().cloned().collect();
        let mut out = Vec::new();
        while let Some(token) = pending.pop() {
            if let Item::Word(w) = &token {
                if self.named.contains(w) {
                    let mut defs = self.meanings(w, at);
                    if defs.len() != 1 {
                        return None;
                    }
                    let (params, body, args) = match defs.pop()? {
                        Meaning::Object(body) => (vec![], body, vec![]),
                        Meaning::Function(params, body) | Meaning::Opaque(params, body) if pending.last() == Some(&Item::Byte(b'(')) => {
                            pending.pop();
                            let mut rest = pending.as_slice();
                            let args = raw_arguments(&mut rest).ok()?;
                            pending.truncate(rest.len());
                            (params, body, args)
                        }
                        Meaning::Unseen => return None,
                        _ => {
                            out.push(token);
                            continue;
                        }
                    };
                    work.uses = work.uses.checked_sub(1)?;
                    let replaced = self.substitute(&params, &body, args, at, work, depth)?;
                    pending.extend(replaced.into_iter().rev());
                    continue;
                }
            }
            out.push(token);
        }
        Some(out)
    }

    /// Substitute fully collected arguments. Preserve the complete tail
    /// of a variadic invocation, including separators. Only stringified
    /// and pasted parameters bypass argument prescan.
    fn substitute(&mut self, params: &[Vec<u8>], body: &[Item], mut args: Vec<Vec<Item>>, at: usize, work: &mut Work, depth: usize) -> Option<Vec<Item>> {
        if params.last().is_some_and(|p| p == b"__VA_ARGS__") {
            let fixed = params.len() - 1;
            if args.len() < fixed {
                return None;
            }
            let mut tail = Vec::new();
            for (n, actual) in args.drain(fixed..).enumerate() {
                if n > 0 {
                    tail.push(Item::Byte(b','));
                }
                tail.extend(actual);
            }
            args.push(tail);
        }
        let mut items = Vec::new();
        for (index, token) in body.iter().enumerate() {
            let param = match token {
                Item::Word(n) => params.iter().position(|p| p == n),
                _ => None,
            };
            if let Some(k) = param {
                let raw = args.get(k)?;
                if matches!(items.last(), Some(Item::Byte(b'#'))) {
                    // The resulting string cannot open a call or act as a callee.
                    continue;
                }
                if !matches!(items.last(), Some(Item::Paste)) && body.get(index + 1) != Some(&Item::Paste) {
                    items.extend(self.prescan(raw, at, work, depth + 1)?);
                } else {
                    work.tokens = work.tokens.checked_sub(raw.len())?;
                    items.extend_from_slice(raw);
                }
            } else {
                work.tokens = work.tokens.checked_sub(1)?;
                items.push(token.clone());
            }
        }
        Some(pasted(&items)?.into_owned())
    }

    /// Find invocations whose opening parenthesis comes from an expansion
    /// but whose closing parenthesis lies in the *following source*. The
    /// declaration scanner reduces an identifier to its kind. Do this
    /// bounded scan before that reduction: `START -> OPEN() -> DROP(`
    /// needs the actual name OPEN, including when assembled by a paste,
    /// passed as a parameter or forwarded through an object alias.
    ///
    /// An item stack in reverse order is the remaining preprocessing
    /// tokens. The replacement goes back onto it for a rescan. A function
    /// consumes its unexpanded arguments, either from the stack or from
    /// the subsequent source groups. An incomplete group in the stack
    /// instead protects the following source to its raw matching close.
    /// Keep the union over conditional definitions. This analysis can
    /// suppress credit, never establish ownership of a declaration.
    fn exposed(&mut self, name: &[u8], at: usize, end: usize, opens: &mut HashMap<usize, usize>, source_args: impl Fn(usize) -> Option<(usize, Vec<Vec<Item>>)>) {
        if !self.open_calls || !self.named.contains(name) {
            return;
        }
        let mut paths = vec![(end, vec![Item::Word(name.to_vec())], 0usize)];
        let mut work = Work::new();
        let mut record = |pos, depth| {
            let n = opens.entry(pos).or_default();
            *n = (*n).max(depth);
        };
        while let Some((pos, mut rest, depth)) = paths.pop() {
            while let Some(token) = rest.pop() {
                let Item::Word(w) = token else { continue };
                let meanings = self.meanings(&w, at);
                let mut expanded = false;
                for meaning in meanings {
                    let mut next = pos;
                    let mut tail = rest.as_slice();
                    // For an argument list in a replacement, locate the
                    // raw matching ')' before considering *any* macros in
                    // the argument, including macros expanding to ')'.
                    let mut args = Vec::new();
                    let (params, body) = match meaning {
                        Meaning::Object(body) => (vec![], body),
                        Meaning::Function(..) | Meaning::Opaque(..) | Meaning::Unseen => {
                            if let Some((Item::Byte(b'('), more)) = tail.split_last() {
                                tail = more;
                                args = match raw_arguments(&mut tail) {
                                    Ok(actual) => actual,
                                    Err(level) => {
                                        record(pos, level);
                                        continue;
                                    }
                                };
                            } else if tail.is_empty() && !matches!(meaning, Meaning::Unseen) {
                                let Some((after, actual)) = source_args(pos) else { continue };
                                next = after;
                                args = actual;
                            } else {
                                continue;
                            }
                            match meaning {
                                Meaning::Function(params, body) | Meaning::Opaque(params, body) => (params, body),
                                // A callee supplied by an include may
                                // still have an incomplete group above.
                                _ => continue,
                            }
                        }
                        Meaning::Written => continue,
                    };
                    if depth >= MACRO_DEPTH || work.uses == 0 || tail.len() > work.tokens {
                        record(next, 1);
                        return;
                    }
                    work.uses -= 1;
                    work.tokens -= tail.len();
                    let Some(replacement) = self.substitute(&params, &body, args, at, &mut work, depth) else {
                        record(next, 1);
                        continue;
                    };
                    let mut pending = tail.to_vec();
                    pending.extend(replacement.iter().rev().cloned());
                    paths.push((next, pending, depth + 1));
                    expanded = true;
                }
                if expanded {
                    break;
                }
            }
        }
    }

    /// Emit the tokens a word stands for at this use. An unknown meaning
    /// on any path gives a possible declaration boundary. Among known
    /// replacements prefer one ending a declaration, then the one holding
    /// the most names, which a declaration has least room for.
    ///
    /// A macro is replaced before its name is read as a word, as the
    /// compiler does: a keyword or a calling convention the file defines
    /// (`#define inline unrelated; int`) is what it defines, and only where
    /// the file may leave it as written is it the keyword (the tag review of
    /// f297895). In a replacement, `##` makes the words either side of it
    /// one, which is then read as any word is (`unsigned ## long` is
    /// `unsignedlong`, and what the file defines that as); a paste of what
    /// is not two words is not read, and stands for a `;` (the tag review of
    /// b2f48a8).
    ///
    /// [`MACRO_WORK`] bounds the uses one use is read to, [`MACRO_TOKENS`]
    /// the tokens they put in its place, and [`MACRO_DEPTH`] how deep they
    /// nest: past any of them, the
    /// use stands for a `;`, so a tag before it heads nothing, rather than
    /// reading a file whose macros nest without end, or taking a name whose
    /// replacement is not read for a type.
    fn expand(&mut self, w: &[u8], at: usize, within: &mut Vec<Vec<u8>>, work: &mut Work, out: &mut Vec<u8>) {
        let kind = word::kind(w);
        // a name in its own replacement stands for itself, as the compiler
        // leaves it
        if within.iter().any(|n| n.as_slice() == w) {
            work.put(kind, out);
            return;
        }
        let meanings = self.meanings(w, at);
        let has = |p: fn(&Meaning) -> bool| meanings.iter().any(p);
        let written = has(|m| *m == Meaning::Written);
        // Even a matching symbol can have been emitted by a macro that
        // also declared something else. A number cannot be a macro name.
        if has(|m| matches!(m, Meaning::Unseen | Meaning::Opaque(..))) && !w[0].is_ascii_digit() {
            work.put(word::UNSEEN, out);
            return;
        }
        let function = has(|m| matches!(m, Meaning::Function(..)));
        if !has(|m| matches!(m, Meaning::Object(_))) {
            work.put(if function { word::UNSEEN } else { kind }, out);
            return;
        }
        if within.len() >= MACRO_DEPTH || work.uses == 0 || work.tokens == 0 {
            work.stop(out);
            return;
        }
        work.uses -= 1;
        let mut readings: Vec<Vec<u8>> = Vec::new();
        for m in meanings {
            let Meaning::Object(items) = m else { continue };
            within.push(w.to_vec());
            let mut r = Vec::new();
            match pasted(&items) {
                None => {
                    work.stop(&mut r);
                }
                Some(items) => {
                    for i in items.iter() {
                        if work.tokens == 0 {
                            work.stop(&mut r);
                            break;
                        }
                        match i {
                            Item::Word(v) => self.expand(v, at, within, work, &mut r),
                            Item::Byte(c) => {
                                work.put(*c, &mut r);
                            }
                            // none is left
                            Item::Paste => {}
                        }
                    }
                }
            }
            within.pop();
            readings.push(r);
        }
        // A declaration end on one arm does not rule out a callable
        // macro on another. Preserve both facts, including through aliases.
        let callable = function || readings.iter().any(|r| r.contains(&word::UNSEEN));
        let mut chosen = Vec::new();
        if let Some(ends) = readings.iter().find(|r| r.iter().any(|t| matches!(t, b';' | b'{' | b'}'))) {
            chosen.extend_from_slice(ends);
            if callable && !ends.contains(&word::UNSEEN) {
                chosen.push(word::UNSEEN);
            }
        } else if callable {
            chosen.push(word::UNSEEN);
        } else if written {
            chosen.push(kind);
        } else if let Some(most) = readings.iter().max_by_key(|r| r.iter().filter(|&&t| t == word::PLAIN).count()) {
            chosen.extend_from_slice(most);
        }
        // Preserve unmatched grouping tokens for the declaration scan.
        // Argument collection uses the raw source and exposed calls. A
        // replacement inside an argument cannot close its enclosing call.
        let (closes, opens) = readings.iter().map(|r| parens(r)).fold((0, 0), |(c, o), (rc, ro)| (c.max(rc), o.max(ro)));
        let (c0, o0) = parens(&chosen);
        out.extend(std::iter::repeat_n(b')', closes.saturating_sub(c0)));
        out.extend_from_slice(&chosen);
        out.extend(std::iter::repeat_n(b'(', opens.saturating_sub(o0)));
    }

    /// Is `name` at byte `at` a function-like macro the file defines, the
    /// same one on every path through its conditional groups, and nothing
    /// it does not say? Only then is an invocation of it read as what it
    /// stands for ([`Macros::invoke`]).
    fn callable(&mut self, name: &[u8], at: usize) -> bool {
        !self.loose && self.named.contains(name) && matches!(self.meanings(name, at).as_slice(), [Meaning::Function(..)])
    }

    /// The tokens an invocation of `name` at byte `at` stands for, given
    /// the tokens of its arguments (each read as the code it is, macros in
    /// it replaced): the replacement of the one function-like macro the
    /// file defines there, each parameter its argument, the macros in it
    /// replaced with `name` standing for itself. `None` where the file does
    /// not say that, or the arguments are not one per parameter: the
    /// invocation is then read as written, a name and a group. The
    /// declaration tokens discard names, so possible calls are rescanned
    /// separately, before that loss of information (see `exposed`).
    fn invoke(&mut self, name: &[u8], at: usize, args: &[Vec<u8>], work: &mut Work) -> Option<Vec<u8>> {
        if !self.callable(name, at) {
            return None;
        }
        let meanings = self.meanings(name, at);
        let [Meaning::Function(params, items)] = meanings.as_slice() else { return None };
        // `F()` is one empty argument, which a macro of none takes too
        let none = args.len() == 1 && args[0].is_empty();
        if params.len() != args.len() && !(params.is_empty() && none) {
            return None;
        }
        if work.uses == 0 || work.tokens == 0 {
            work.truncated = true;
            return Some(vec![b';']);
        }
        work.uses -= 1;
        let mut within = vec![name.to_vec()];
        let mut out = Vec::new();
        for item in items {
            if work.tokens == 0 {
                work.stop(&mut out);
                break;
            }
            match item {
                Item::Word(v) => match params.iter().position(|p| p == v) {
                    Some(k) if args[k].len() > work.tokens => {
                        work.stop(&mut out);
                        break;
                    }
                    Some(k) => {
                        work.tokens -= args[k].len();
                        out.extend_from_slice(&args[k]);
                    }
                    None => self.expand(v, at, &mut within, work, &mut out),
                },
                Item::Byte(c) => {
                    work.put(*c, &mut out);
                }
                // a macro with one is not called ([`Meaning::Opaque`])
                Item::Paste => {
                    work.stop(&mut out);
                    break;
                }
            }
        }
        Some(out)
    }
}

/// The `)` in `tokens` that close a group opened before them, and the `(`
/// left open after them.
fn parens(tokens: &[u8]) -> (usize, usize) {
    let (mut closes, mut opens) = (0usize, 0usize);
    for &t in tokens {
        match t {
            b'(' => opens += 1,
            b')' if opens > 0 => opens -= 1,
            b')' => closes += 1,
            _ => {}
        }
    }
    (closes, opens)
}

/// Take a group from a reversed token stack after its opening
/// parenthesis. A comma separates arguments only at the first level.
/// An unfinished call needs exactly the remaining raw closing depth.
fn raw_arguments(rest: &mut &[Item]) -> Result<Vec<Vec<Item>>, usize> {
    let mut args = Vec::new();
    let mut arg = Vec::new();
    let mut depth = 1usize;
    while let Some((token, more)) = rest.split_last() {
        *rest = more;
        match token {
            Item::Byte(b'(') => depth += 1,
            Item::Byte(b')') => {
                depth -= 1;
                if depth == 0 {
                    args.push(arg);
                    return Ok(args);
                }
            }
            Item::Byte(b',') if depth == 1 => {
                args.push(std::mem::take(&mut arg));
                continue;
            }
            _ => {}
        }
        arg.push(token.clone());
    }
    Err(depth)
}

/// An object-like macro's replacement with its pastes made: the words
/// either side of each `##` one word, as the compiler makes them before it
/// reads the replacement again (`unsigned ## long` is `unsignedlong`).
/// `None` where one is not between two words: a paste that makes a
/// punctuator (`<` `##` `%` is `<%`, a brace) is not read.
fn pasted(items: &[Item]) -> Option<std::borrow::Cow<'_, [Item]>> {
    if !items.contains(&Item::Paste) {
        return Some(std::borrow::Cow::Borrowed(items));
    }
    let mut out: Vec<Item> = Vec::with_capacity(items.len());
    let mut i = 0;
    while i < items.len() {
        if items[i] == Item::Paste {
            let (Some(Item::Word(a)), Some(Item::Word(b))) = (out.last_mut(), items.get(i + 1)) else { return None };
            a.extend_from_slice(b);
            i += 2;
        } else {
            out.push(items[i].clone());
            i += 1;
        }
    }
    Some(std::borrow::Cow::Owned(out))
}

/// Raw parentheses before macro substitution, including possible calls
/// whose definitions are uncertain. At a conditional group each arm starts
/// at the same depth. A close in one arm cannot close another arm's call.
#[derive(Default, Clone, Copy)]
struct Calls {
    depth: usize,
    possible_callee: bool,
}

impl Calls {
    fn union(self, other: Self) -> Self {
        Self { depth: self.depth.max(other.depth), possible_callee: self.possible_callee || other.possible_callee }
    }

    fn directive(&mut self, word: &[u8], stack: &mut Vec<(Self, Self, bool)>) -> Option<u8> {
        let inside = self.depth != 0;
        match word {
            b"if" | b"ifdef" | b"ifndef" => stack.push((*self, Self::default(), false)),
            b"else" | b"elif" | b"elifdef" | b"elifndef" => {
                let (before, prior, has_else) = stack.last_mut()?;
                *prior = prior.union(*self);
                *has_else |= word == b"else";
                *self = *before;
            }
            b"endif" => {
                let (before, prior, has_else) = stack.pop()?;
                *self = self.union(prior);
                if !has_else {
                    *self = self.union(before);
                }
            }
            name if INCLUDES.contains(&name) => return Some(word::INCLUDE),
            _ => return None,
        }
        match (inside, self.depth != 0) {
            (false, true) => Some(word::POSSIBLE_OPEN),
            (true, false) => Some(word::POSSIBLE_CLOSE),
            _ => None,
        }
    }

    /// Once an argument list has opened, only raw preprocessing tokens
    /// may balance it. Neither an END macro expanding to ')' nor a macro
    /// introducing '(' *in the argument* changes the raw nesting depth.
    fn generated(&mut self, depth: usize) -> Option<u8> {
        if self.depth != 0 || depth == 0 {
            return None;
        }
        self.depth = depth;
        Some(word::POSSIBLE_OPEN)
    }
}

fn line_view(text: &str, lines: &[String], starts: &[usize], lexed: &Lexed, macros: &mut Macros, also: &[(usize, usize)]) -> LineView {
    let b = text.as_bytes();
    let mut in_directive = vec![false; b.len()];
    // where each directive starts: its first line is no continuation
    let mut opens = vec![false; b.len() + 1];
    for &(s, e) in lexed.directives.iter().chain(also) {
        in_directive[s.min(b.len())..e.min(b.len())].fill(true);
        opens[s.min(b.len())] = true;
    }
    // Keep offsets in the physical file even for a token spanning lines.
    let is_code = |k: usize| lexed.code[k] && !lexed.literal[k] && !lexed.spliced[k] && !in_directive[k] && lexed.comment[k] == 0;
    // the invocation whose name ends before byte `j`: the byte of its `)`,
    // and each argument's bytes. `None` where no `(` follows the name over
    // white space, comments and line ends, or a directive or the file's end
    // comes before its `)`.
    let arguments = |mut j: usize| -> Option<(usize, Vec<(usize, usize)>)> {
        while j < b.len() && !in_directive[j] && (lexed.spliced[j] || lexed.comment[j] != 0 || b[j].is_ascii_whitespace()) {
            j += 1;
        }
        if j >= b.len() || !is_code(j) || b[j] != b'(' {
            return None;
        }
        let (mut depth, mut start, mut args) = (1usize, j + 1, Vec::new());
        for m in j + 1..b.len() {
            if in_directive[m] {
                return None;
            }
            if !is_code(m) {
                continue;
            }
            match b[m] {
                b'(' => depth += 1,
                b',' if depth == 1 => {
                    args.push((start, m));
                    start = m + 1;
                }
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        args.push((start, m));
                        return Some((m, args));
                    }
                }
                _ => {}
            }
        }
        None
    };
    // the tokens of bytes `a..z`, macros among them replaced
    let tokens_of = |a: usize, z: usize, macros: &mut Macros, work: &mut Work| {
        let mut out = Vec::new();
        let mut j = a;
        while j < z {
            if !is_code(j) || b[j].is_ascii_whitespace() {
                j += 1;
            } else if let Some((name, end)) = spelling(b, lexed, j, z) {
                macros.expand(&name, j, &mut Vec::new(), work, &mut out);
                j = end;
            } else {
                out.push(b[j]);
                j += 1;
            }
        }
        out
    };
    // an invocation's tokens, for a later line its `)` stands on; and the
    // byte the last invocation read ends before
    let mut later: HashMap<usize, Vec<(u32, u8)>> = HashMap::new();
    // Track the directive position even when the header supplies the
    // complete declarator. Do not consult a changed header on disk.
    let mut directives = lexed.directives.iter().filter_map(|&(s, e)| directive_word(b, lexed, s, e)).peekable();
    let mut read_to = 0usize;
    let mut calls = Calls::default();
    // Byte of a macro use's final token -> raw parentheses still open
    // after it. A replacement can consume further groups (FWD(OPEN)()).
    let mut exposed = HashMap::<usize, usize>::new();
    let mut branches = Vec::new();
    let mut v = LineView {
        code: Vec::with_capacity(lines.len()),
        directive: Vec::with_capacity(lines.len()),
        continues: Vec::with_capacity(lines.len()),
        braces: Vec::with_capacity(lines.len()),
        tokens: Vec::with_capacity(lines.len()),
        in_comment: Vec::with_capacity(lines.len()),
        macro_ends: Vec::new(),
    };
    for (n, (&s, line)) in starts.iter().zip(lines).enumerate() {
        let range = s..(s + line.len()).min(b.len());
        // its code and the white space between, a comment read as one space,
        // as a compiler reads it, and nothing of a splice
        let mut bytes: Vec<u8> = Vec::with_capacity(line.len());
        let mut in_comment = 0u32;
        for k in range.clone() {
            if lexed.spliced[k] {
                continue;
            }
            let c = lexed.comment[k];
            if c != 0 {
                if c != in_comment {
                    bytes.push(b' ');
                }
                in_comment = c;
                continue;
            }
            in_comment = 0;
            bytes.push(b[k]);
        }
        let code = String::from_utf8_lossy(&bytes);
        let code = code.trim();
        // a line of comments and white space only holds no code
        v.code.push(if range.clone().any(|k| lexed.code[k] && !lexed.spliced[k]) { code.to_string() } else { String::new() });
        v.directive.push(range.clone().any(|k| in_directive[k]));
        // in a directive from the line's start, and not one opening there
        v.continues.push(s < b.len() && in_directive[s] && !opens[s]);
        let mut braces = Vec::new();
        let mut tokens = later.remove(&n).unwrap_or_default();
        while let Some((hash, word, _)) = directives.next_if(|&(hash, _, _)| hash < range.end) {
            if let Some(token) = calls.directive(&word, &mut branches) {
                let col = u32::try_from(hash - s + 1).unwrap_or(u32::MAX);
                tokens.push((col, token));
            }
        }
        let mut k = range.start.max(read_to);
        while k < range.end {
            if !is_code(k) || b[k].is_ascii_whitespace() {
                k += 1;
                continue;
            }
            let col = u32::try_from(k - s + 1).unwrap_or(u32::MAX);
            if let Some((name, end)) = spelling(b, lexed, k, b.len()) {
                let from = k;
                k = end;
                read_to = k;
                // an invocation of a function-like macro the file defines,
                // as what it stands for there: each of its tokens at the
                // column of its `)`, so a tag before it stands before them
                // all, and one after it after them (the tag review of
                // f297895); with where its arguments open and close, so a
                // tag in them heads nothing (that of b2f48a8)
                // the column just after the name, on its line: where Clang
                // starts a function whose opening brace a macro there makes
                let name_end = {
                    let on = starts.partition_point(|&st| st < k).saturating_sub(1);
                    let start = if from >= starts[on] { u32::try_from(from - starts[on] + 1).unwrap_or(u32::MAX) } else { 1 };
                    ((u32::try_from(on + 1).unwrap_or(u32::MAX), u32::try_from(k - starts[on] + 1).unwrap_or(u32::MAX)), start)
                };
                if calls.depth != 0 {
                    // The preprocessor collects the outer call's arguments
                    // before expanding them. Read every '(' and ')' in
                    // source order, including those of nested invocations.
                    tokens.push((col, word::kind(&name)));
                    continue;
                }
                macros.exposed(&name, from, k, &mut exposed, |end| {
                    let (close, spans) = arguments(end)?;
                    let mut args = Vec::new();
                    for (a, z) in spans {
                        let mut items = Vec::new();
                        let mut j = a;
                        while j < z {
                            if !is_code(j) || b[j].is_ascii_whitespace() {
                                j += 1;
                            } else if let Some((w, end)) = spelling(b, lexed, j, z) {
                                items.push(Item::Word(w.into_owned()));
                                j = end;
                            } else {
                                items.push(Item::Byte(b[j]));
                                j += 1;
                            }
                        }
                        args.push(items);
                    }
                    Some((close + 1, args))
                });
                if macros.callable(&name, from) {
                    if let Some((close, args)) = arguments(k) {
                        // its `(`: the byte before its first argument's
                        let open = args[0].0 - 1;
                        let mut work = Work::new();
                        let args: Vec<Vec<u8>> = args.into_iter().map(|(a, z)| tokens_of(a, z, macros, &mut work)).collect();
                        if let Some(stands) = macros.invoke(&name, from, &args, &mut work) {
                            let mut put = |byte: usize, ts: &mut dyn Iterator<Item = u8>| {
                                let on = starts.partition_point(|&st| st <= byte).saturating_sub(1);
                                let at = u32::try_from(byte - starts[on] + 1).unwrap_or(u32::MAX);
                                let into = if on == n { &mut tokens } else { later.entry(on).or_default() };
                                into.extend(ts.map(|t| (at, t)));
                            };
                            let stands_unknown = work.truncated || stands.contains(&word::UNSEEN);
                            v.macro_ends.push(name_end);
                            put(open, &mut std::iter::once(word::ARGS));
                            let opens = exposed.remove(&(close + 1)).unwrap_or(0);
                            put(close, &mut std::iter::once(word::ARGS_END).chain(stands).chain(calls.generated(opens)));
                            calls.possible_callee = stands_unknown && opens == 0;
                            read_to = close + 1;
                            k = close + 1;
                            continue;
                        }
                    }
                }
                // a macro the file defines, as what it stands for there,
                // each of its tokens at the word's column
                let mut stands = Vec::new();
                let mut work = Work::new();
                macros.expand(&name, from, &mut Vec::new(), &mut work, &mut stands);
                if stands.as_slice() != [word::kind(&name)] {
                    v.macro_ends.push(name_end);
                }
                let opens = exposed.remove(&k).unwrap_or(0);
                calls.possible_callee = (work.truncated || stands.contains(&word::UNSEEN)) && opens == 0;
                tokens.extend(stands.into_iter().chain(calls.generated(opens)).map(|t| (col, t)));
            } else {
                // Only a punctuation token opens a body. An escape such
                // as `\u{C1}` in an identifier can contain a literal brace.
                if b[k] == b'{' {
                    braces.push(col);
                }
                let opens_call = b[k] == b'(' && (calls.possible_callee || calls.depth != 0);
                calls.possible_callee = false;
                if opens_call {
                    if calls.depth == 0 {
                        tokens.push((col, word::POSSIBLE_OPEN));
                    }
                    calls.depth += 1;
                } else if b[k] == b')' && calls.depth != 0 {
                    calls.depth -= 1;
                    if calls.depth == 0 {
                        tokens.push((col, word::POSSIBLE_CLOSE));
                        // The result may itself be a macro name, e.g.
                        // CAT(DE, CL)(...), even across physical lines.
                        calls.possible_callee = true;
                    }
                }
                tokens.push((col, b[k]));
                if let Some(mark) = exposed.remove(&(k + 1)).and_then(|depth| calls.generated(depth)) {
                    calls.possible_callee = false;
                    tokens.push((col, mark));
                }
                k += 1;
            }
        }
        v.braces.push(braces);
        v.tokens.push(tokens);
        // the line end before it is in a comment only where a block comment
        // runs on over it: a `//` comment ends before its line end
        v.in_comment.push(s > 0 && lexed.comment.get(s - 1).is_some_and(|&c| c != 0));
    }
    v
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Branch {
    If,
    Elif,
    Else,
    End,
}

/// The arms of the conditional groups a C or C++ reading sees, as
/// [`Read::arms`] holds them. A group still open at the end of the file
/// ends there; an `#else` or `#endif` with no group open is no arm's. A
/// comment is white space between a directive's tokens, as the compiler
/// reads it: `# /* c */ if 0` and `/* c */ #if 0` open a group as `#if 0`
/// does, a comment over several lines included. Each arm comes with its
/// span ([`Read::arm_spans`]).
fn arms_of(text: &str, starts: &[usize], lexed: &Lexed, n_lines: usize, flow: &mut BTreeMap<u32, Branch>) -> Vec<((u32, u32), (u32, u32))> {
    let b = text.as_bytes();
    let line_of = |byte: usize| u32::try_from(starts.partition_point(|&st| st <= byte).max(1)).unwrap_or(u32::MAX);
    // per group open: the first line of the arm it is in, and the first
    // line of the directive that opened that arm
    let mut open: Vec<(u32, u32)> = Vec::new();
    let mut arms = Vec::new();
    for &(s, e) in &lexed.directives {
        let e = e.min(b.len());
        let Some((hash, word, _)) = directive_word(b, lexed, s, e) else { continue };
        let (first, last) = (line_of(hash), line_of(e.saturating_sub(1).max(hash)));
        match word.as_slice() {
            b"if" | b"ifdef" | b"ifndef" => {
                flow.insert(first, Branch::If);
                open.push((last.saturating_add(1), first));
            }
            b"elif" | b"elifdef" | b"elifndef" | b"else" => {
                if let Some(top) = open.last_mut() {
                    flow.insert(first, if word == b"else" { Branch::Else } else { Branch::Elif });
                    arms.push(((top.0, first.saturating_sub(1)), (top.1, last)));
                    *top = (last.saturating_add(1), first);
                }
            }
            b"endif" => {
                if let Some((top, from)) = open.pop() {
                    flow.insert(first, Branch::End);
                    arms.push(((top, first.saturating_sub(1)), (from, last)));
                }
            }
            _ => {}
        }
    }
    let end = u32::try_from(n_lines).unwrap_or(u32::MAX);
    arms.extend(open.into_iter().map(|(top, from)| ((top, end), (from, end))));
    arms.retain(|&((a, z), _)| a <= z);
    arms
}

/// Normalize only brace tokens for this lexical reading. Leave the original
/// bytes for tag matching, preserve every byte offset, and apply the same
/// spelling to physical code, macro definitions and their arguments.
/// Trigraph translation precedes splicing. A digraph can cross a splice
/// but never whitespace, a literal or a comment.
fn brace_tokens<'a>(text: &'a str, lexed: &Lexed) -> std::borrow::Cow<'a, str> {
    let b = text.as_bytes();
    let mut mapped = None;
    let live = |i: usize| lexed.code[i] && !lexed.literal[i] && !lexed.spliced[i] && lexed.comment[i] == 0;
    let mut i = 0;
    while i < b.len() {
        if !matches!(b[i], b'<' | b'%' | b'?') || !live(i) {
            i += 1;
            continue;
        }
        let j = unspliced(lexed, i + 1, b.len());
        let pair = match (b[i], b.get(j)) {
            (b'<', Some(b'%')) => Some((b'{', j)),
            (b'%', Some(b'>')) => Some((b'}', j)),
            (b'?', Some(b'?')) if lexed.trigraphs && j == i + 1 => match b.get(j + 1) {
                Some(b'<') => Some((b'{', j + 1)),
                Some(b'>') => Some((b'}', j + 1)),
                _ => None,
            },
            _ => None,
        };
        if let Some((token, last)) = pair.filter(|&(_, last)| live(j) && live(last)) {
            let out = mapped.get_or_insert_with(|| b.to_vec());
            out[i] = token;
            out[j] = b' ';
            out[last] = b' ';
            i = last + 1;
        } else {
            i += 1;
        }
    }
    match mapped {
        None => std::borrow::Cow::Borrowed(text),
        Some(bytes) => std::borrow::Cow::Owned(String::from_utf8(bytes).expect("only ASCII punctuation replaced")),
    }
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
///
/// A byte order mark opening the file is no code: it is read as white space
/// of its own width, so the columns of what follows stand as written.
pub fn read(lines: &[String], patterns: &[Regex]) -> Read {
    let unmarked: Vec<String>;
    let lines = match lines.first().and_then(|l| l.strip_prefix('\u{FEFF}')) {
        Some(rest) => {
            unmarked = std::iter::once(format!("   {rest}")).chain(lines[1..].iter().cloned()).collect();
            unmarked.as_slice()
        }
        None => lines,
    };
    let text = lines.join("\n");
    let starts: Vec<usize> = lines
        .iter()
        .scan(0usize, |at, l| {
            let s = *at;
            *at += l.len() + 1;
            Some(s)
        })
        .collect();
    let mut views: Vec<LineView> = Vec::new();
    let mut branches: Vec<BTreeMap<u32, Branch>> = Vec::new();
    // each arm, and its span over every reading that sees it
    let mut arms: BTreeMap<(u32, u32), (u32, u32)> = BTreeMap::new();
    let all = readings(&text);
    // A Rust reading has no preprocessor, and a file with one has no Rust:
    // it reads the lines a C reading takes for a directive as none of its
    // code, and the macros that reading defines as it does (the first
    // reading is C's, as `readings` gives them).
    let (base, c_directives) = match all.first() {
        Some((Reading::C(_), lexed)) => {
            let b = text.as_bytes();
            let real = lexed.directives.iter().copied().filter(|&(s, e)| directive_word(b, lexed, s, e).is_some_and(|(_, w, _)| C_DIRECTIVES.contains(&w.as_slice()))).collect();
            (Macros::of(&brace_tokens(&text, lexed), lexed), real)
        }
        _ => (Macros::default(), Vec::new()),
    };
    let read: Vec<(Reading, HashSet<Tag>, Vec<bool>)> = all
        .into_iter()
        .map(|(r, lexed)| {
            let (tags, blocks) = outcome(&text, lines, &starts, &lexed, r == Reading::Rust, patterns);
            views.push(if r == Reading::Rust {
                line_view(&text, lines, &starts, &lexed, &mut base.clone(), &c_directives)
            } else {
                let code = brace_tokens(&text, &lexed);
                line_view(&code, lines, &starts, &lexed, &mut Macros::of(&code, &lexed), &[])
            });
            if r != Reading::Rust {
                let mut flow = BTreeMap::new();
                for (arm, (from, to)) in arms_of(&text, &starts, &lexed, lines.len(), &mut flow) {
                    let span = arms.entry(arm).or_insert((from, to));
                    *span = (span.0.min(from), span.1.max(to));
                }
                branches.push(flow);
            } else {
                // The Rust view omits the base C view's directive lines too.
                branches.push(branches.first().cloned().unwrap_or_default());
            }
            (r, tags, blocks)
        })
        .collect();
    // Index the complete raw call spans in each reading, before deciding
    // whether a tag is on a signature or in a body. A known invocation can
    // nest inside a possible one. Unterminated calls extend to end of file.
    let mut arguments = BTreeMap::new();
    for view in &views {
        let mut open = Vec::new();
        for (n, line) in view.tokens.iter().enumerate() {
            let row = u32::try_from(n + 1).unwrap_or(u32::MAX);
            for &(col, token) in line {
                match token {
                    word::ARGS | word::POSSIBLE_OPEN => open.push((row, col)),
                    word::ARGS_END | word::POSSIBLE_CLOSE => {
                        if let Some(start) = open.pop() {
                            let end = arguments.entry(start).or_default();
                            *end = (row, col).max(*end);
                        }
                    }
                    _ => {}
                }
            }
        }
        for start in open {
            arguments.insert(start, (u32::MAX, u32::MAX));
        }
    }
    let mut furthest = (0, 0);
    for end in arguments.values_mut() {
        furthest = furthest.max(*end);
        *end = furthest;
    }
    let mut found: BTreeMap<&Tag, usize> = BTreeMap::new();
    for (_, tags, _) in &read {
        for t in tags {
            *found.entry(t).or_default() += 1;
        }
    }
    let arm_spans = arms;
    let mut arms: Vec<(u32, u32)> = arm_spans.keys().copied().collect();
    arms.sort_by_key(|&(a, z)| (z - a, a));
    let mut out = Read {
        arguments,
        blocks: (0..lines.len()).map(|n| read.iter().any(|r| r.2[n])).collect(),
        directive: (0..lines.len()).map(|n| views.iter().any(|v| v.directive[n])).collect(),
        continues: (0..lines.len()).map(|n| views.iter().any(|v| v.continues[n])).collect(),
        blank: (0..lines.len()).map(|n| lines[n].trim().is_empty() && !views.iter().any(|v| v.in_comment[n])).collect(),
        code: (0..lines.len()).map(|n| views.iter().map(|v| v.code[n].clone()).collect()).collect(),
        braces: (0..lines.len()).map(|n| views.iter().map(|v| v.braces[n].clone()).collect()).collect(),
        tokens: (0..lines.len()).map(|n| views.iter().map(|v| v.tokens[n].clone()).collect()).collect(),
        arms,
        branches,
        arm_spans,
        macro_ends: views.iter().flat_map(|v| v.macro_ends.iter().copied()).collect(),
        ..Read::default()
    };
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

    #[test]
    fn generated_calls_collect_raw_arguments_through_their_matching_close() {
        for (defs, call) in [
            ("#define START DROP(", "START"),
            ("#define OPEN() DROP(\n#define START OPEN()", "START"),
            ("#define OPEN(x) x(\n#define START() OPEN(DROP)", "START()"),
            ("#define OPEN() DROP(\n#define ALIAS OPEN", "ALIAS()"),
            ("#define OPEN() DROP(\n#define FWD(x) x", "FWD(OPEN)()"),
            ("#define CAT(x,y) x##y\n#define DROPSTART DROP(", "CAT(DROP,START)"),
            ("#define CAT(x,y) x##y\n#define FWD(x,y) CAT(x,y)\n#define A DROP\n#define DROPSTART DROP(", "FWD(A,START)"),
            ("#define SELECT(a,b) b\n#define V(...) SELECT(__VA_ARGS__)\n#define OPEN() DROP(", "V(x,OPEN)()"),
            ("#define O (\n#define MAKE(x,y) x y\n#define START MAKE(DROP,O)", "START"),
            ("#define O() (\n#define MAKE(x,y) x y\n#define START MAKE(DROP,O())", "START"),
            ("#define FWD(a,b) CAT(a,b)\n#define A() DROP\n#define CAT(a,b) a##b\n#define DROPSTART DROP(", "FWD(A(),START)"),
            ("#define START(...) DROP(", "START()"),
            ("#if ON\n#define START() DROP(\n#else\n#define START() 7\n#endif", "START()"),
            ("#include \"config.h\"\n#define START FROM_HEADER(", "START"),
        ] {
            for inside in ["", "END", "POST", "END_FN()", "EMIT(END)", "(END)"] {
                let code = format!("return {call} {inside} /* inside */ fault()); /* after */");
                let src = format!("#define DROP(x) 7\n#define END )\n#define POST (\n#define END_FN() )\n#define EMIT(x) x\n{defs}\n{code}");
                let rows = lines(&src);
                let r = read(&rows, &[]);
                for (mark, expected) in [("/* inside", true), ("/* after", false)] {
                    let col = code.find(mark).unwrap() as u32 + 1;
                    assert_eq!(r.in_arguments(rows.len() as u32, col), expected, "{src} at {mark}");
                }
            }
        }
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

    /// The tag review of 5c91c6e: a directive's name may run on over a
    /// splice, as the compiler joins its lines before it reads one, and an
    /// arm's span holds every line of the directives around it: their
    /// continuations, and a comment one runs on over.
    #[test]
    fn a_directive_spliced_inside_its_name_still_bounds_its_arms() {
        let lines = |t: &str| t.split('\n').map(String::from).collect::<Vec<_>>();
        let base = "static inline int value(int x) {\n#if 0\n    x += 1000;\n#endif\n#if ON\n    x += 2;\n#else\n    x += 4;\n#endif\n    return x;\n}";
        let wide = vec![((3, 3), (2, 4)), ((8, 8), (5, 9)), ((10, 10), (9, 11))];
        for (t, want) in [
            (base.to_string(), vec![((3, 3), (2, 4)), ((6, 6), (5, 7)), ((8, 8), (7, 9))]),
            (base.replace("#else", "#el\\\ns\\\ne"), vec![((3, 3), (2, 4)), ((6, 6), (5, 9)), ((10, 10), (7, 11))]),
            (base.replace("#endif\n    return", "#en\\\ndi\\\nf\n    return"), vec![((3, 3), (2, 4)), ((6, 6), (5, 7)), ((8, 8), (7, 11))]),
            (base.replace("#if 0", "#i\\\nf 0"), vec![((4, 4), (2, 5)), ((7, 7), (6, 8)), ((9, 9), (8, 10))]),
            (base.replace("#if ON", "#if ON \\\n  && 1 \\\n  && 1"), wide.clone()),
            (base.replace("#if ON", "#if /* one\n      two\n      */ ON"), wide),
        ] {
            let r = read(&lines(&t), &[]);
            assert_eq!(r.arm_spans.iter().map(|(&a, &s)| (a, s)).collect::<Vec<_>>(), want, "{t}");
            assert_eq!(r.arms.len(), want.len(), "{t}");
        }
        // a word and a number read on over a splice: its bytes are none of
        // their code, and no directive's name is cut short at it
        let src = "int val\\\nue = 1\\\n0;";
        let lexed = Reader::new(src, Some(Dialect::BASE)).run();
        let spliced: Vec<usize> = (0..src.len()).filter(|&k| lexed.spliced[k]).collect();
        assert_eq!(spliced, [7, 8, 15, 16], "{src}");
    }
}

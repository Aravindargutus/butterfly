// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Where a requirement tag stands (§7.3): in a function's code, on its
//! line; or above a function, in its header, for the whole of it. One rule
//! for ingest and trace, so that the evidence's tags and the trace's links
//! never place one tag two ways.
//!
//! - **A tag in a function's code** is on its line. The function is the one
//!   whose code holds the tag's position, by the columns the evidence gives;
//!   where it gives none on a first or last line, the position may lie on
//!   either side of the function's start or end ([`Inside::Maybe`]). A tag
//!   after a statement on a function's first line is in its code, and a tag
//!   after its closing brace is in no function.
//! - **A header** is the comment block above a function, for the whole of
//!   it: from the line above its declaration up over lines holding only
//!   comments, white space, directives or attributes, at most `lookback`
//!   lines, to the first that holds code. The declaration is the code above
//!   the first line the coverage gives -- Clang starts a C function at its
//!   opening brace, GCC at its name -- up over lines that continue it (an
//!   Allman brace, a signature on several lines, a `template<...>` line) and
//!   the comment lines among them; a blank line, a directive, or a line
//!   ending a statement or a block (a prototype, the function above), ends
//!   it. A tag in the declaration is the function's too, and so is one on
//!   the function's first lines before its opening brace, where the coverage
//!   starts it at its name. A multi-line macro's body ends a header.
//! - **A declaration ends at a `;`**, wherever on a line it stands: a tag
//!   before one on the line a function begins on, or above it, is in
//!   another declaration (a prototype written beside the definition,
//!   `int g(int /* tag */ v); int f(void) {`), and is not the function's
//!   ([`owns`]). So is a tag in a block that closes, or still stands open,
//!   before the function's own declaration begins. What follows the last
//!   `;` on a line above is the function's when it continues a declaration
//!   (`int g(void); /* tag */ int` above `f(void) {`).
//! - **A macro may end a declaration too**, and nothing here expands one.
//!   A parenthesised group after a name -- a parameter list, or a macro's
//!   arguments -- that closes before anything that can follow a function's
//!   own parameter list (`{`, `:`, `->`, `const`, `noexcept`, ...) is
//!   another declaration's, or one a macro makes: `int g(int /* tag */ v)
//!   END int f(void) {` and `DECLARE(/* tag */ g)` above `int f(void) {`
//!   give the tag to no function, whatever `END` and `DECLARE` expand to.
//! - **A header is in the function's configuration**: a tag in an arm of a
//!   conditional group is no header of a function outside that arm
//!   ([`Read::arm_apart`]), which the build may compile without it -- in
//!   the group's other arm, or with the arm left out. Its callers say so
//!   ([`outside_arm`]).
//! - **So is a body**: a tag in an arm inside a function's lines is the
//!   function's only where the evidence shows it compiled with the arm
//!   ([`compiled_arms`]): one text compiled twice with opposite `#if`s is
//!   two functions, each holding only its own arms ([`arm_withholds`]).
//! - **A tag after the opening brace** is in the body, on its line, even on
//!   the signature's line: `int f(int x) { /* @satisfies R */` claims that
//!   line, which runs whenever the function does.
//! - **Several functions** may hold a position only where one lies within
//!   another, or where they are written at one place
//!   ([`nesting`](crate::nesting)); any others make the tag ambiguous, and
//!   it is on none of them.
//!
//! What is code and what is comment is the [`comments`](crate::comments)
//! reader's to say: nothing here reads text.

use crate::comments::{word, Branch, Read};
use crate::nesting::{colocated, within};
use crate::Function;

/// How a position stands to a function's code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inside {
    Yes,
    /// On a first or last line the evidence gives no column for: the
    /// position may lie on either side of where the function starts or ends.
    Maybe,
}

/// Is (`line`, `col`) in the code of `f`?
pub fn inside(f: &Function, line: u32, col: u32) -> Option<Inside> {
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

/// The most lines of a declaration skipped back over, comments among them,
/// to reach the header above it.
pub const DECLARATION_LINES: usize = 32;

/// The names a function's declaration may hold before its own that the
/// text does not say the meaning of, besides its type's: none after a type
/// keyword, and the type's own without one (`T f`). Any other may be a
/// macro that ends another declaration before the function's -- `int x
/// END f`, `END` being `; int`; `PREV int f`, `PREV` being `int x;` -- and
/// one name is enough to: the macro may hold the other declaration's name
/// too (the tag re-reviews of 6d2f071 and c6d2957). So a tag before such a
/// name is no function's. A macro the file itself defines is read as what
/// it stands for ([`crate::comments::Read::tokens`]): `#define API` leaves
/// `int API f` one declaration. The price: a tag above `int WINAPI f`,
/// `LIB_API int f` or `__STATIC_INLINE uint32_t f`, their macros defined in
/// a header or by the build, is no function's. This also applies to any
/// identifier after an include unless the file establishes its meaning
/// again on every path.
pub const SPECIFIER_NAMES: usize = 0;

/// Whether `code`, a line's code with its comments taken out, can be a line
/// of a declaration above a function's first line: not empty, not a
/// preprocessor line, holding no `;` (one ends a statement or a declaration,
/// wherever on the line it stands), not opening a block, and not an access
/// specifier, label or case (`public:`). A line ending in `}` is a
/// C++ member initialiser (`: value{x}`, `b{y}`) and still the
/// declaration's, unless it closes a block (`}`) or is a body on one line
/// (`int a(void) { return 1; }`, `void f() {}`).
pub fn continues_declaration(code: &str) -> bool {
    if code.is_empty() || code.starts_with('#') || code.contains(';') || code.ends_with('{') {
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
        return named && !code.starts_with("namespace") && !code.starts_with('}');
    }
    true
}

/// Line `n` holds code that continues a declaration under every reading
/// that sees code on it, and is no directive's under any: a macro's
/// continuation line is the macro's, whatever it holds. A reading that sees
/// only comment there (a C file's `/* /* */` read as Rust, where comments
/// nest) says nothing against it: a comment line is passed over either way.
fn declares(read: &Read, n: u32) -> bool {
    read.blocks(n) && !read.is_directive(n) && read.codes(n).iter().filter(|c| !c.is_empty()).all(|c| continues_declaration(c))
}

/// Line `n`'s code after the last `;`, `{` or `}` on it continues a
/// declaration, under every reading that sees code there: a definition
/// begins on it after another declaration ends (`int g(void); int` above
/// `f(void) {`). Nothing above that line is the definition's.
fn tail_declares(read: &Read, n: u32) -> bool {
    if !read.blocks(n) || read.is_directive(n) {
        return false;
    }
    let tails: Vec<bool> = read
        .tokens(n)
        .iter()
        .zip(read.codes(n))
        .filter(|(_, c)| !c.is_empty())
        .map(|(t, _)| {
            let Some(k) = t.iter().rposition(|&(_, m)| matches!(m, b';' | b'{' | b'}')) else { return false };
            // the tail as `continues_declaration` reads a line: a word as
            // `w`, which none of its tests looks for, and any other byte as
            // itself
            let tail: String = t[k + 1..].iter().map(|&(_, m)| if m.is_ascii_alphabetic() { 'w' } else { char::from(m) }).collect();
            continues_declaration(&tail)
        })
        .collect();
    !tails.is_empty() && tails.iter().all(|&t| t)
}

/// The lines above the function starting on line `start` that are its
/// header, its declaration with them: `(first, last)`, or `None` where
/// nothing above it is. Where the declaration begins after another ends on
/// a line above (`int g(void); int` above `f(void) {`), that line is the
/// first, and the part of it before is no header: [`owns`] says where the
/// function's own declaration starts on it.
pub fn header(read: &Read, start: u32, lookback: usize) -> Option<(u32, u32)> {
    // a function the export starts past the file's end is read from the end
    let last = u32::try_from(read.blocks.len()).unwrap_or(u32::MAX);
    let from = start.min(last.saturating_add(1));
    // the declaration: code continuing it, and the comment lines among it
    let mut top = from;
    let mut skipped = 0usize;
    // the declaration begins on a line another declaration ends on
    let mut begun = false;
    let mut n = from.saturating_sub(1);
    while n >= 1 && skipped < DECLARATION_LINES {
        if read.is_blank(n) {
            break;
        }
        if read.blocks(n) {
            if !declares(read, n) {
                if tail_declares(read, n) {
                    (top, begun) = (n, true);
                }
                break;
            }
            top = n;
            skipped += 1;
            n -= 1;
            continue;
        }
        // comment lines: the declaration's where the code above them
        // continues it, else the header's
        let mut k = n;
        while k >= 1 && !read.has_code(k) && !read.is_blank(k) {
            k -= 1;
        }
        let run = (n - k) as usize;
        if k == 0 || skipped + run + 1 > DECLARATION_LINES {
            break;
        }
        if !declares(read, k) {
            if tail_declares(read, k) {
                (top, begun) = (k, true);
            }
            break;
        }
        top = k;
        skipped += run + 1;
        n = k - 1;
    }
    // the header above it: comments, white space, attributes and one-line
    // directives, up to code or a macro's body; none above a line another
    // declaration ends on
    let mut lo = top;
    let mut l = top;
    let mut looked = 0;
    while !begun && l > 1 && looked < lookback {
        l -= 1;
        looked += 1;
        if read.blocks(l) || read.continues_directive(l) {
            break;
        }
        lo = l;
    }
    (lo < start).then(|| (lo, start - 1))
}

/// Where a tag in a function's code stands to its opening brace
/// ([`brace`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Brace {
    /// Before it, on the function's declaration: the coverage starts the
    /// function at its name (as GCC does), and nothing between that and the
    /// tag opens its body.
    Before,
    /// After it, in the body.
    After,
    /// The text does not say: no `{` the compiler surely reads stands
    /// before the tag, but a word whose meaning the file does not show, an
    /// `#include`, or a `{` in a possible macro call's arguments does, after
    /// the declaration's own parameter list, and the function's braces do
    /// not pair without one of them having opened its body.
    Unknown,
}

/// Where `f`'s body may open, as the coverage starts it: at its measured
/// start, or, where that is just after a macro's name (as Clang starts a
/// function whose opening brace a macro makes, `int f(int x) OPEN`), where
/// that name begins, so what the macro stands for is the body's.
pub fn opening(read: &Read, f: &Function) -> (u32, u32) {
    let c = f.col_start.unwrap_or(0);
    (f.line_start, read.macro_ends.get(&(f.line_start, c)).copied().unwrap_or(c))
}

/// Structural state of one source path. The range bounds the number of
/// unmatched opens before the tag. A group rejoins at its endif, never at
/// the end of the preceding alternative. Keep a bound on the remaining
/// closes too, so a path that has already closed the function cannot turn
/// a tag inside its measured span into a declaration tag.
#[derive(Clone, Copy, Default)]
struct BodyDepth {
    low: usize,
    high: usize,
    tail_min: isize,
    tail_max: isize,
    parens: usize,
    grouped: bool,
    possible: usize,
    unsure: bool,
    seen: bool,
}

impl BodyDepth {
    fn join(self, other: Self) -> Self {
        // Only paths through the tag can determine its scope. Whether the
        // function was compiled with that arm is checked separately.
        if self.seen != other.seen {
            return if self.seen { self } else { other };
        }
        Self {
            low: self.low.min(other.low),
            high: self.high.max(other.high),
            tail_min: self.tail_min.min(other.tail_min),
            tail_max: self.tail_max.max(other.tail_max),
            parens: self.parens.min(other.parens),
            grouped: self.grouped || other.grouped,
            possible: self.possible.max(other.possible),
            unsure: self.unsure || other.unsure,
            seen: self.seen,
        }
    }

    fn token(&mut self, t: u8, before: bool) {
        match t {
            word::POSSIBLE_OPEN => self.possible += 1,
            word::POSSIBLE_CLOSE => self.possible = self.possible.saturating_sub(1),
            b'{' | b'}' if self.possible == 0 => {
                if !before {
                    let delta = if t == b'{' { 1 } else { -1 };
                    self.tail_min += delta;
                    self.tail_max += delta;
                } else if t == b'{' {
                    self.low += 1;
                    self.high += 1;
                } else {
                    self.low = self.low.saturating_sub(1);
                    self.high = self.high.saturating_sub(1);
                }
            }
            b'{' => self.unsure |= before,
            word::UNSEEN | word::INCLUDE if self.parens == 0 && self.grouped => self.unsure |= before,
            b'(' => self.parens += 1,
            b')' => {
                self.parens = self.parens.saturating_sub(1);
                self.grouped |= self.parens == 0;
            }
            _ => {}
        }
    }

    fn scope(self) -> Brace {
        if self.low > 0 || (self.high > 0 && self.tail_max < 0) {
            Brace::After
        } else if self.high > 0 || (self.unsure && self.tail_min < 0) {
            Brace::Unknown
        } else {
            Brace::Before
        }
    }
}

/// The common prefix and the union of completed arms. With no else,
/// skipping the entire group is one more possible path.
struct Alternatives {
    prefix: BodyDepth,
    completed: Option<BodyDepth>,
    has_else: bool,
}

impl Alternatives {
    fn finish(&self, last: BodyDepth) -> BodyDepth {
        let all = self.completed.map_or(last, |a| a.join(last));
        if self.has_else {
            all
        } else {
            all.join(self.prefix)
        }
    }
}

/// Where the tag at (`line`, `col`), in `f`'s code, stands to `f`'s opening
/// brace, under every reading. One view of the braces for this and for
/// [`owns`]: a `{` a macro the file defines stands for is a brace, at the
/// macro's place, and one in a macro's arguments the macro drops is none.
///
/// - Where the coverage starts `f` just after a macro's name, Clang has
///   started it at the brace that macro makes: the tag is [`Brace::After`]
///   it (`int f(int x) ASIS({)`, `OPEN`, `OPEN()`).
/// - Otherwise a `{` of code between `f`'s start and the tag, outside a
///   possible macro call's arguments and still open at the tag, puts it
///   after (a whole function a macro use before it defines, `HELPERS()`,
///   opens and closes its own); with none, the tag is
///   [`Brace::Before`] the brace -- on `f`'s declaration, where GCC starts
///   `f` at its name -- unless something whose expansion the file does not
///   show stands between them after the declaration's own parameter list
///   and `f`'s braces do not pair without it: then [`Brace::Unknown`], and
///   the tag is not promoted to the whole of `f` (the tag re-review of
///   reader 11). A reading that does not know makes the tag unknown; one
///   that sees a brace before it makes it after.
pub fn brace(read: &Read, f: &Function, line: u32, col: u32) -> Brace {
    // A measured opening delimiter is stronger evidence than counting
    // nested blocks. A disabled close cannot undo that measurement.
    if f.col_start.is_some_and(|c| read.macro_ends.contains_key(&(f.line_start, c)) || read.opens(f.line_start).iter().any(|cols| cols.contains(&c))) {
        return Brace::After;
    }
    let from = (f.line_start, f.col_start.unwrap_or(0));
    let to = (f.line_end.max(f.line_start), f.col_end.unwrap_or(u32::MAX));
    let tag = (line, col);
    let mut out = Brace::Before;
    for (r, flow) in read.branches.iter().enumerate() {
        let mut state = BodyDepth::default();
        let mut groups = Vec::new();
        for l in f.line_start..=to.0 {
            match flow.get(&l) {
                Some(Branch::If) => groups.push(Alternatives { prefix: state, completed: None, has_else: false }),
                Some(branch @ (Branch::Elif | Branch::Else)) => {
                    if let Some(group) = groups.last_mut() {
                        group.completed = Some(group.completed.map_or(state, |previous| previous.join(state)));
                        group.has_else = matches!(branch, Branch::Else);
                        state = group.prefix;
                    }
                }
                Some(Branch::End) => {
                    if let Some(group) = groups.pop() {
                        state = group.finish(state);
                    }
                }
                None => {}
            }
            state.seen |= l == line;
            let Some(tokens) = read.tokens(l).get(r) else { continue };
            for &(c, t) in tokens {
                let at = (l, c);
                if from <= at && at <= to {
                    state.token(t, at < tag);
                }
            }
        }
        // A measured function can also end inside a conditional group.
        for group in groups.into_iter().rev() {
            state = group.finish(state);
        }
        let this = state.scope();
        out = match (out, this) {
            (Brace::Unknown, _) | (_, Brace::Unknown) => Brace::Unknown,
            (Brace::After, _) | (_, Brace::After) => Brace::After,
            _ => Brace::Before,
        };
    }
    out
}

/// Why a tag in a function's code counts for none of it where whether it is
/// in the body or on the declaration is [`Brace::Unknown`].
pub fn brace_unknown() -> String {
    "something whose expansion the file does not show (a word an included header or a pop_macro may define, an #include, or a brace in a possible macro call's arguments) stands between where the coverage starts the function and the tag, so whether the tag is in its body, on its line, or on its declaration, for the whole of it, is not established".to_string()
}

/// Why a tag in the arguments of a macro's invocation counts for none of
/// the functions around it ([`Read::in_arguments`]).
pub fn in_arguments() -> String {
    "it is in the arguments of an invocation of a macro, or of what may be one, which may drop them or move them elsewhere, so none of the code compiled there is shown to be what it was written for".to_string()
}

/// Does the tag at (`line`, `col`) stand in `f`'s own declaration? The
/// declaration is read from line `from` -- the first of `f`'s header, or
/// its first line -- to its opening brace. Use a measured column
/// when it points to a brace. Otherwise scan to the first opening
/// brace outside parentheses on or after the start. Under every reading,
/// the tag stands after the last place in it where another declaration
/// ends:
/// - a `;`; a `}` closing a block opened before `from`; or a `{` still open
///   at the brace, whose block `f` lies in;
/// - a parenthesised group after a name, outside every other group, that
///   closes before `f`'s own parameter list (a prototype's parameters, a
///   macro's arguments): what follows it is no qualifier or attribute that
///   only a declaration can continue with, and another group at the top
///   level opens after it, so it was not `f`'s own. The declaration ends
///   there, or a macro there may end it: a tag in the group, or between it
///   and what follows, is not `f`'s. Once `f`'s own parameter list is past
///   (a group followed by `{`, `:`, `->`, `&`, `[`, `const`, `noexcept`,
///   `try` and the like), the groups of its initialisers and qualifiers are
///   its own; and a group followed by words and then the brace was `f`'s,
///   a macro after it (`void f(void) NOTHROW {`).
///
/// - a second declaration's words where nothing in the text ends the first:
///   a type keyword (`int`, `unsigned`, `struct`) after a name the
///   statement's type keywords have already been followed by (`int x END
///   int f(void) {`), a name before the statement's type keyword (`PREV int
///   f(void) {`), or more names before `f`'s than its type accounts for
///   ([`SPECIFIER_NAMES`]: `T x END T f(void) {`, `int x END f(void) {`);
///   and a parameter list that opens after a group closed and a qualifier
///   or attribute followed it (`int g(int v) __attribute__((unused)) END
///   int f(void) {`). One declaration holds one type and one parameter
///   list of its own, and any name besides may be a macro that ends one:
///   the declaration ends at the last such name before `f`'s, and a tag
///   before it is not `f`'s. The tokens are the compiler's where the file
///   defines a macro among them: what it stands for, in its place.
/// - any identifier whose meaning could have changed in a header,
///   including a type word or the apparent function name. Even when
///   the compiled symbol matches, its expansion may have ended a
///   preceding declaration. A possible invocation extends to its
///   closing parenthesis because the macro may discard the arguments.
///
/// A tag within the arguments of an invocation that is read as what it
/// stands for ([`word::ARGS`] to
/// [`word::ARGS_END`]) is not `f`'s.
///
/// A macro's arguments that are `f`'s own (`EXPORT(int) f(void)`) read
/// as another's, and the tag above as no function's, where the file does
/// not define the macro; so does a name the text does not say the meaning
/// of among a declaration's specifiers. An invocation of a function-like
/// macro the file defines is read as what it stands for, at its `)`
/// ([`Read::tokens`]).
pub fn owns(read: &Read, f: &Function, from: u32, line: u32, col: u32) -> bool {
    cut(read, f, from, line, col).is_none()
}

/// What ends another declaration between a tag and a function's own
/// ([`cut`]), for a reader of why the tag counts for none of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cut {
    /// The tag is in a macro invocation's arguments.
    Arguments,
    /// A `;`.
    Semicolon,
    /// A `}` closing a block opened before the declaration was read from,
    /// or a `{` still open at `f`'s brace, whose block `f` lies in.
    Brace,
    /// A block of code that holds the tag and closes before `f`'s own
    /// declaration: another function's body, a namespace's, a linkage
    /// block's.
    Block,
    /// A parenthesised group closing before `f`'s own parameter list: a
    /// prototype's parameters, or a macro's arguments.
    Group,
    /// A second declaration's words, or a name a macro may stand for.
    Names,
    /// An `#include`, whose header may end one declaration and begin
    /// another.
    Include,
    /// A word after the tag, before `f`'s body, whose meaning the file
    /// does not show.
    Unseen,
    /// A possible invocation of a macro the file does not show, which may
    /// drop its arguments.
    Possible,
}

impl Cut {
    /// Why a tag before it counts for none of the function after it.
    pub fn why(self) -> String {
        match self {
            Cut::Arguments => in_arguments(),
            Cut::Semicolon => "a `;` between it and the function's own declaration ends another declaration, which it is in".into(),
            Cut::Brace => "it is in a block of code the function's declaration is not, or another block closes between it and that declaration".into(),
            Cut::Block => "it is in a block of code (another function's body, a namespace or a linkage block) that closes before the function's own declaration begins, even where the coverage records nothing for that block".into(),
            Cut::Group => "a parenthesised group between it and the function's own parameter list is another declaration's or a macro's arguments, and may end a declaration".into(),
            Cut::Names => "the words between it and the function's name hold a second declaration's, or a name a macro may stand for that may end one".into(),
            Cut::Include => "an #include stands between it and the function's own declaration, and the header may end one declaration and begin another there".into(),
            Cut::Unseen => "a word after it, before the function's body, may be a macro defined where the file does not show (in a header it includes, or restored by pop_macro), which may end one declaration and begin another".into(),
            Cut::Possible => "it stands before the end of what may be an invocation of a macro the file does not show, which may drop its arguments or end a declaration".into(),
        }
    }
}

/// Why the tag at (`line`, `col`) does not stand in `f`'s own declaration,
/// read from line `from` ([`owns`]): what ends another declaration last
/// before or around it, under the first reading that has one; `None` where
/// it does.
pub fn cut(read: &Read, f: &Function, from: u32, line: u32, col: u32) -> Option<Cut> {
    if read.in_arguments(line, col) {
        return Some(Cut::Arguments);
    }
    // Some producers start a function at its name. Only a recorded
    // brace can cut off the declaration scan at that column.
    let brace = f.col_start.filter(|c| read.opens(f.line_start).iter().all(|cols| cols.contains(c)));
    let last = match brace {
        Some(_) => f.line_start,
        None => f.line_end.max(f.line_start).min(f.line_start.saturating_add(DECLARATION_LINES as u32)),
    };
    let readings = (from..=last).map(|l| read.tokens(l).len()).max().unwrap_or(0);
    // where a `{` at the top level opens `f`'s body, where none is measured
    let open = opening(read, f);
    let tag = (line, col);
    (0..readings).find_map(|r| {
        // open `(` and `[`, each with whether it is a group after a name,
        // outside every other group and template argument list
        let mut groups: Vec<bool> = Vec::new();
        let mut angles = 0u32;
        // Opening positions and the enclosing template depth. Comparisons
        // and shifts inside a block must not change the next declaration.
        let mut braces = Vec::new();
        // A closed scope containing the tag. Look at what follows its
        // close to distinguish a previous body from a member initialiser.
        let mut closed_scope = None;
        let mut prev = 0u8;
        // a group after a name just closed: what follows says whose it was
        let mut closed = false;
        // `f`'s own parameter list is past
        let mut past = false;
        // where a group closed before words that may be a macro ending its
        // declaration: an end, once another group opens after it
        let mut pending: Option<(u32, u32)> = None;
        let mut ends: Option<((u32, u32), Cut)> = None;
        // `past` was set by a qualifier or an attribute (`const`,
        // `__attribute__`), after which a parameter list is another
        // declaration's -- not by `:` or `->`, after which groups are an
        // initialiser's or a return type's -- and where
        let mut suffixed: Option<(u32, u32)> = None;
        // the names at the top level since then
        let mut since: Vec<(u32, u32)> = Vec::new();
        // the statement's type keywords so far, and the names at the top
        // level since the last of them (or since it began, without one)
        let mut typed = false;
        let mut names: Vec<(u32, u32)> = Vec::new();
        // the name after `struct`, `union`, `enum` or `class` is the type's
        // own, and so is each part of a qualified one (`struct a::b`)
        let mut elaborated = false;
        let mut elaborated_last = false;
        let mut possible_call = false;
        'read: for l in from..=last {
            let Some(tokens) = read.tokens(l).get(r) else { continue };
            for &(c, t) in tokens {
                let at = (l, c);
                match brace {
                    Some(s) if at >= (f.line_start, s) => break 'read,
                    None if t == b'{' && groups.is_empty() && at >= open => break 'read,
                    _ => {}
                }
                // An earlier definition can have exactly the same suffix
                // as this one (noexcept, -> T, requires, ...). Its braces
                // delimit a separate scope regardless of any guesses about
                // qualifiers or template angles. For a braced constructor
                // initialiser the body starts immediately (the break above),
                // or a comma introduces the next member. A nested close is
                // decided at the enclosing brace.
                if let Some(end) = closed_scope.take().filter(|_| !matches!(t, b',' | b'}')) {
                    ends = ends.max(Some((end, Cut::Block)));
                }
                if t == word::INCLUDE {
                    ends = ends.max(Some((at, Cut::Include)));
                    continue;
                }
                if matches!(t, word::ARGS | word::ARGS_END) {
                    continue;
                }
                if t == word::POSSIBLE_OPEN {
                    possible_call = true;
                    continue;
                }
                if t == word::POSSIBLE_CLOSE {
                    possible_call = false;
                    ends = ends.max(Some((at, Cut::Possible)));
                    continue;
                }
                let t = if t == word::UNSEEN {
                    ends = ends.max(Some((at, Cut::Unseen)));
                    word::PLAIN
                } else {
                    t
                };
                let top = groups.is_empty() && angles == 0;
                if std::mem::take(&mut closed) && t != b')' {
                    if matches!(t, word::SUFFIX | word::BOTH | b':' | b'-' | b'&' | b'[') {
                        past = true;
                        suffixed = matches!(t, word::SUFFIX | word::BOTH | b'&' | b'[').then_some(at);
                        since.clear();
                    } else if !past {
                        pending = pending.max(Some(at));
                    }
                } else if past && top && matches!(t, b':' | b'-') {
                    // `noexcept : a(x)`, `try : a(x)`: an initialiser
                    suffixed = None;
                }
                match t {
                    b';' => {
                        ends = ends.max(Some((at, Cut::Semicolon)));
                        (past, pending, suffixed, typed, elaborated) = (false, None, None, false, false);
                        names.clear();
                    }
                    b'{' => {
                        braces.push((at, std::mem::take(&mut angles)));
                        (typed, elaborated) = (false, false);
                        names.clear();
                    }
                    b'}' => {
                        match braces.pop() {
                            None => {
                                ends = ends.max(Some((at, Cut::Brace)));
                                (past, pending, suffixed) = (false, None, None);
                                typed = false;
                            }
                            Some((o, enclosing_angles)) => {
                                angles = enclosing_angles;
                                // Braces inside a parameter list can still
                                // belong to this declaration (a default value).
                                if groups.is_empty() && o < tag && tag < at {
                                    closed_scope = Some(at);
                                }
                                typed = true;
                            }
                        }
                        names.clear();
                    }
                    word::TYPE | word::ELABORATED if top && !past => {
                        // a type after a name the statement's type has been
                        // followed by: a second declaration; and before the
                        // statement's type, a name the text does not say
                        // the meaning of, which may be a macro ending
                        // another (`PREV int f`)
                        if let Some(&n) = names.last() {
                            ends = ends.max(Some((n, Cut::Names)));
                        }
                        typed = true;
                        elaborated = t == word::ELABORATED;
                        names.clear();
                    }
                    word::PLAIN if top => {
                        elaborated_last = std::mem::take(&mut elaborated) && !past;
                        if elaborated_last {
                            // the type's own name
                        } else if past {
                            since.push(at);
                        } else {
                            names.push(at);
                        }
                    }
                    // `a::b`, `a<T>::b`: `a` qualifies the name after it
                    b':' if top && !past && matches!(prev, word::PLAIN | b'>') => {
                        if elaborated_last && prev == word::PLAIN {
                            elaborated = true;
                        } else {
                            names.pop();
                        }
                    }
                    b'(' | b'[' => {
                        // another group at the top level after the one that
                        // closed: that one was not `f`'s own
                        if t == b'(' && top && pending.is_some_and(|p| p != at) {
                            ends = ends.max(pending.take().map(|p| (p, Cut::Group)));
                        }
                        let named = t == b'(' && top && matches!(prev, word::PLAIN | b'>');
                        if named {
                            if let Some(s) = suffixed.take() {
                                // a parameter list after another's qualifier
                                // or attribute: that one was not `f`'s own,
                                // and a macro among the names between ended
                                // it -- at the last before this one's
                                let before = since.len().checked_sub(2).map(|k| since[k]);
                                ends = ends.max(Some((before.unwrap_or(s), Cut::Group)));
                                (past, pending) = (false, None);
                                since.clear();
                            } else if !past {
                                // more names before this one's than a
                                // declaration's specifiers hold
                                let more = names.len().saturating_sub(1);
                                if more > SPECIFIER_NAMES + usize::from(!typed) {
                                    ends = ends.max(names.len().checked_sub(2).map(|k| (names[k], Cut::Names)));
                                }
                            }
                        }
                        groups.push(named);
                    }
                    // a group opened before `from` closes as one after a
                    // name does: the tag may stand in it
                    b')' | b']' => {
                        // An opener outside the bounded lookback may
                        // belong to an invocation that discards this tag.
                        if groups.is_empty() {
                            ends = ends.max(Some((at, Cut::Group)));
                        }
                        closed = groups.pop().unwrap_or(true);
                    }
                    b'<' if groups.is_empty() => angles += 1,
                    b'>' if groups.is_empty() => angles = angles.saturating_sub(1),
                    _ => {}
                }
                prev = t;
            }
        }
        if let Some(&(b, _)) = braces.last() {
            ends = ends.max(Some((b, Cut::Brace)));
        }
        if possible_call {
            return Some(Cut::Possible);
        }
        ends.filter(|&(e, _)| tag <= e).map(|(_, why)| why)
    })
}

/// Why a tag in an arm of a conditional group on lines `a..=z` heads no
/// function that lies outside the arm ([`Read::arm_apart`]).
pub fn outside_arm(a: u32, z: u32) -> String {
    let lines = if a == z { format!("line {a}") } else { format!("lines {a}-{z}") };
    format!("it is in an arm of a conditional group ({lines}) that the function below it lies outside, so the build may compile that function without it: in another arm, or with the arm left out")
}

/// Why a tag in an arm of a conditional group inside a function's lines, on
/// lines `a..=z`, counts for nothing on it: the build compiled code from the
/// arm, but the evidence does not show the function compiled with it
/// ([`compiled_arms`]).
pub fn without_arm(a: u32, z: u32) -> String {
    let lines = if a == z { format!("line {a}") } else { format!("lines {a}-{z}") };
    format!(
        "it is in an arm of a conditional group ({lines}) that the build compiled code from, but not into this function: its own coverage records hold none of that code (another unit compiled the same text with the arm), or it has none to show that they do"
    )
}

/// The arms of conditional groups inside `f`'s lines: those an arm of its
/// body's, or the whole of it, may be.
pub fn body_arms<'r>(read: &'r Read, f: &Function) -> impl Iterator<Item = (u32, u32)> + 'r {
    let (first, last) = (f.line_start, f.line_end);
    read.arms.iter().copied().filter(move |&(a, z)| first <= a && z <= last)
}

/// The arms inside `fns[k]`'s lines ([`body_arms`]) that the evidence shows
/// it was compiled with ([`Function::compiled_arms`]): with `own`, the lines
/// its own coverage records hold code on -- every one of them -- those
/// holding one; without, those the file's lines hold code on (`compiled`)
/// that no other of `fns` spans, since the code there may be another's.
/// `None` where its lines hold no arm.
///
/// One text may be compiled twice with opposite `#if`s, into two functions
/// whose lines hold each other's arms (a header's body, compiled by two
/// units): the file's lines say only that some unit compiled an arm, and a
/// function's own records which arms it holds.
pub fn compiled_arms(read: &Read, fns: &[&Function], k: usize, compiled: &dyn Fn(u32) -> bool, own: Option<&dyn Fn(u32) -> bool>) -> Option<Vec<(u32, u32)>> {
    let f = fns[k];
    let arms: Vec<(u32, u32)> = body_arms(read, f).collect();
    if arms.is_empty() {
        return None;
    }
    let spanned = |a: u32, z: u32| fns.iter().enumerate().any(|(j, g)| j != k && g.line_start <= a && z <= g.line_end);
    Some(
        arms.into_iter()
            .filter(|&(a, z)| match own {
                Some(own) => (a..=z).any(own),
                None => (a..=z).any(compiled) && !spanned(a, z),
            })
            .collect(),
    )
}

/// Why the tag on line `line`, placed on `fns[k]` (on the whole of it with
/// `whole`), counts for nothing there for the conditional groups around it,
/// if it does: each arm holding it, smallest first,
/// - inside `fns[k]`'s lines, must be one it was compiled with (`arms[k]`,
///   each function's [`compiled_arms`]): an arm the build compiled code
///   from elsewhere -- by the file's lines (`compiled`), or another
///   function's arms -- it was compiled without ([`without_arm`]), and one
///   nothing shows compiled is compiled out ([`compiled_out`]);
/// - outside them, must hold code the build compiled ([`Read::dead_arm`]);
///
/// and a header's must not be apart from the function ([`outside_arm`]).
pub fn arm_withholds(read: &Read, fns: &[&Function], arms: &[Option<Vec<(u32, u32)>>], k: usize, line: u32, whole: bool, compiled: &dyn Fn(u32) -> bool) -> Option<String> {
    let f = fns[k];
    let with = |j: usize, arm: (u32, u32)| arms.get(j).and_then(Option::as_ref).is_some_and(|v| v.contains(&arm));
    for (a, z) in read.arms.iter().copied().filter(|&(a, z)| a <= line && line <= z) {
        if f.line_start <= a && z <= f.line_end {
            if with(k, (a, z)) {
                continue;
            }
            let elsewhere = (a..=z).any(compiled) || (0..fns.len()).any(|j| j != k && with(j, (a, z)));
            return Some(if elsewhere { without_arm(a, z) } else { compiled_out(a, z) });
        }
        if !(a..=z).any(compiled) {
            return Some(compiled_out(a, z));
        }
    }
    if whole {
        if let Some((a, z)) = read.arm_apart(line, f.line_start) {
            return Some(outside_arm(a, z));
        }
    }
    None
}

/// Why a tag in the arm of a conditional group on lines `a..=z` counts for
/// nothing ([`Read::dead_arm`]).
pub fn compiled_out(a: u32, z: u32) -> String {
    let lines = if a == z { format!("line {a}") } else { format!("lines {a}-{z}") };
    format!("it is in an arm of a conditional group ({lines}) that holds no code the build compiled, so it may be compiled out")
}

/// Why a tag an implements pattern and a verifies pattern both match, one
/// occurrence of text that both take, counts only as a verifies tag: it
/// may be a test citing the requirement, which implements nothing. Two
/// tags written apart, one of each role, are no such tag
/// ([`Tag::overlaps`](crate::comments::Tag::overlaps)).
pub fn both_roles(implements: &str, verifies: &str) -> String {
    format!(
        "the implements pattern `{implements}` and the verifies pattern `{verifies}` both match it, so it may be a test citing the requirement: it counts as a verifies tag only, which implements nothing"
    )
}

/// Where a tag stands among the functions of its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Placed {
    /// In no function, and above none: it names nothing.
    Nowhere,
    /// The functions it is on, by their index in the list asked about, each
    /// with whether it is on the whole of it (a header) or on its line: one
    /// function, or a function and those it lies within.
    In(Vec<(usize, bool)>),
    /// The functions it may be in, none of them within another.
    Ambiguous(Vec<usize>),
    /// The functions it stands in the code, the header or the declaration
    /// of, each with why it is not shown to be on it: in a macro's
    /// arguments, before another declaration ends, or where whether it is
    /// in the body is not known. It credits none of them, and is still a
    /// tag, whose ID is checked as any other's (the tag re-review of reader
    /// 11).
    Withheld(Vec<(usize, String)>),
}

/// On a first line with no start column, even a sole measured function
/// may have an unmeasured neighbour. Look for a completed scope after the
/// tag followed by a fresh declaration or body. A tag *between* the two
/// still heads the second. Consecutive braced initialisers (`a{1}, b{2}`)
/// and the body immediately after the last one form one declaration.
fn before_sibling(read: &Read, line: u32, col: u32) -> bool {
    read.tokens(line).iter().any(|tokens| {
        let mut depth = 0usize;
        let mut groups = 0usize;
        let mut closed = false;
        let mut declaration = false;
        for &(at, t) in tokens {
            match t {
                // Keep a default argument's braces in its parameter list.
                // A new parameter list can precede an Allman-style body.
                b'(' if depth == 0 && declaration => return true,
                b'(' | b'[' => groups += 1,
                b')' | b']' => groups = groups.saturating_sub(1),
                b'{' => {
                    if depth == 0 && declaration {
                        return true;
                    }
                    depth += 1;
                }
                b'}' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 && groups == 0 {
                        closed = col < at;
                        declaration = false;
                    }
                }
                b',' if !declaration => closed = false,
                _ if depth == 0 && closed => declaration = true,
                _ => {}
            }
        }
        false
    })
}

/// Where the tag at (`line`, `col`) stands among `fns`, the distinct
/// function places of one file read as `read`, whose headers are `headers`
/// ([`header`]).
///
/// - A tag in a macro invocation's arguments, or in what may be one, is on
///   none of the functions around it ([`Read::in_arguments`]): the macro may
///   drop it with them, wherever the coverage says code ran.
/// - A tag in `f`'s code is on `f`'s line where it stands after `f`'s
///   opening brace ([`brace`]); before it, on `f`'s declaration, and the
///   whole of it, as one on the first line before the column the evidence
///   starts `f` at is, where it stands in `f`'s own declaration ([`owns`]);
///   and on none of `f` where which the text does not say. It is `Maybe` in
///   `f` on a line whose column the evidence does not give, as on `f`'s
///   first line when it begins on `f`'s last line.
/// - A tag on `f`'s first line, or in its header, that stands before
///   another declaration ends there is not `f`'s ([`cut`]).
/// - Several functions may hold it when one lies within another (a tag in a
///   closure is in its function too). Then it is on each, except one it is
///   only `Maybe` in beside one it is surely in.
/// - Several that are not one within another (two functions on one line,
///   without columns to place it in one) make it ambiguous.
///
/// A tag no function holds that stands where one would have but for one of
/// these is [`Placed::Withheld`] from it, with why.
pub fn place_tag(read: &Read, fns: &[&Function], headers: &[Option<(u32, u32)>], line: u32, col: u32) -> Placed {
    // Apply this before using any coverage extent or opening brace. A
    // discarded argument can contain braces and share an executed line.
    let argued = read.in_arguments(line, col);
    let (mut body, mut above, mut maybe) = (Vec::new(), Vec::new(), Vec::new());
    let mut withheld: Vec<(usize, String)> = Vec::new();
    for (k, f) in fns.iter().enumerate() {
        // its declaration, read from its header's first line
        let header = headers.get(k).copied().flatten();
        let cut = || cut(read, f, header.map_or(f.line_start, |h| h.0), line, col);
        // on the first line, before the column the evidence starts it at
        let declared = line == f.line_start && f.col_start.is_some_and(|c| col <= c);
        // above it
        let headed = header.is_some_and(|(lo, hi)| lo <= line && line <= hi);
        let at = inside(f, line, col);
        if argued {
            if at.is_some() || declared || headed {
                withheld.push((k, in_arguments()));
            }
            continue;
        }
        match at {
            Some(i) => {
                let stand = match brace(read, f, line, col) {
                    Brace::After => Ok(()),
                    Brace::Before => cut().map_or(Ok(()), |c| Err(c.why())),
                    Brace::Unknown => Err(brace_unknown()),
                };
                match (stand, i) {
                    (Ok(()), Inside::Yes) => body.push(k),
                    (Ok(()), Inside::Maybe) => maybe.push(k),
                    (Err(why), _) => withheld.push((k, why)),
                }
            }
            None if declared || headed => match cut() {
                None => above.push(k),
                Some(c) => withheld.push((k, c.why())),
            },
            None => {}
        }
    }
    above.retain(|&h| body.iter().all(|&b| within(fns[h], fns[b])));
    let sure: Vec<(usize, bool)> = body.iter().map(|&k| (k, false)).chain(above.iter().map(|&k| (k, true))).collect();
    let all: Vec<usize> = sure.iter().map(|s| s.0).chain(maybe.iter().copied()).collect();
    if all.is_empty() {
        return if withheld.is_empty() { Placed::Nowhere } else { Placed::Withheld(withheld) };
    }
    let together = |a: usize, b: usize| within(fns[a], fns[b]) || within(fns[b], fns[a]) || colocated(fns[a], fns[b]);
    if !all.iter().enumerate().all(|(i, &a)| all[i + 1..].iter().all(|&b| together(a, b))) {
        return Placed::Ambiguous(all);
    }
    let members = match (sure.is_empty(), maybe.as_slice()) {
        (false, _) => sure,
        (true, &[only]) if line == fns[only].line_start && fns[only].col_start.is_none() && before_sibling(read, line, col) => {
            return Placed::Withheld(vec![(only, "the line also holds an earlier block and no start column shows whose code contains the tag".into())]);
        }
        (true, &[only]) => vec![(only, false)],
        (true, _) => return Placed::Ambiguous(all),
    };
    // in a function's code before its brace: on its declaration
    Placed::In(members.into_iter().map(|(k, whole)| (k, whole || brace(read, fns[k], line, col) == Brace::Before)).collect())
}

/// The line an in-body tag on line `l` is about: its own where it holds code
/// or a directive; on a comment line of its own, the next line with code up
/// to `end`, where the compiler emitted code for it (`has_code`) and, under
/// every reading, it neither closes a block nor is a directive; else its
/// own. One rule for the ingest's line tags and the trace view's (T3), so
/// the two never place one tag on two lines.
pub fn tag_line(read: &Read, l: u32, end: u32, has_code: impl Fn(u32) -> bool) -> u32 {
    if read.has_code(l) {
        return l;
    }
    let Some(next) = l.checked_add(1) else { return l };
    // the next line any reading sees code on; one reading may see it as
    // comment (a Rust string read as C), and says nothing of it
    match (next..=end.min(u32::try_from(read.blocks.len()).unwrap_or(u32::MAX))).find(|&n| read.has_code(n)) {
        Some(n) if has_code(n) && !read.is_directive(n) && read.codes(n).iter().filter(|c| !c.is_empty()).all(|c| !c.starts_with(['}', '#'])) => n,
        _ => l,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comments;

    fn read(src: &str) -> Read {
        comments::read(&src.split('\n').map(str::to_string).collect::<Vec<_>>(), &[])
    }

    fn func(name: &str, lines: (u32, u32), cols: Option<(u32, u32)>) -> Function {
        Function { name: name.into(), line_start: lines.0, line_end: lines.1, col_start: cols.map(|c| c.0), col_end: cols.map(|c| c.1), ..Default::default() }
    }

    /// Withheld from the one function there, with why: the tag counts for
    /// none of it and is still a tag, whose ID is checked (the tag
    /// re-review of reader 11; before it, such a tag was on no function).
    fn withheld_from_it(p: &Placed) -> bool {
        matches!(p, Placed::Withheld(ws) if ws.len() == 1 && ws[0].0 == 0 && !ws[0].1.is_empty())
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
        let r = read("int a;\n/* h */\n#define X 1\n\nint f(void) {\n}");
        assert_eq!(header(&r, 5, 30), Some((2, 4)));
        assert_eq!(header(&r, 5, 2), Some((3, 4)), "lookback bounds it");
        assert_eq!(header(&read("int a;\nint f(void) {\n}"), 2, 30), None);
    }

    #[test]
    fn a_header_is_found_above_the_declaration_however_it_is_laid_out() {
        // Allman: Clang starts the function at its brace
        let allman = read("/* h */\nint allman(int v)\n{\n    return v;\n}");
        assert_eq!(header(&allman, 3, 30), Some((1, 2)));
        // a signature on several lines: Clang at the brace, GCC at the name
        let multi = read("/* h */\nint\nmulti(\n    int x)\n{\n    return x;\n}");
        assert_eq!(header(&multi, 5, 30), Some((1, 4)));
        assert_eq!(header(&multi, 3, 30), Some((1, 2)));
        // a comment among the declaration's lines is the declaration's
        let among = read("/* h */\nint\n/* c */\nf(void)\n{\n}");
        assert_eq!(header(&among, 5, 30), Some((1, 4)));
        // a template line above the signature
        assert_eq!(header(&read("/* h */\ntemplate<class T>\nT id(T x) {\n  return x;\n}"), 3, 30), Some((1, 2)));
    }

    #[test]
    fn a_prototype_a_body_or_a_blank_line_ends_the_declaration() {
        // the prototype is no declaration of the function below it
        let proto = read("/* h */\nint proto(void);\nint f(void) { return 1; }");
        assert_eq!(header(&proto, 3, 30), None);
        // one-line bodies above are a previous function's, white space and
        // comments read as a compiler reads them
        assert_eq!(header(&read("/// h\nfn a() -> Point { Point{x: 0} }\nfn b()\n{\n}"), 4, 30), Some((3, 3)));
        assert_eq!(header(&read("/// h\nvoid a(void) /* stub */ {}\nvoid b(void)\n{\n}"), 4, 30), Some((3, 3)));
        // the one-line function above ends it
        let body = read("int g(void) { return 1; }\nint\nf(void)\n{\n}");
        assert_eq!(header(&body, 4, 30), Some((2, 3)), "the declaration, and nothing above it");
        // a blank line between the declaration and its brace ends it there
        // a macro's continuation line is the macro's, never a declaration's
        assert_eq!(header(&read("/* h */\n#define X(a) \\\n    do { a; } while (0)\nint f(void) {\n}"), 4, 30), None);
        let blank = read("/* h */\nint f(void)\n\n{\n}");
        assert_eq!(header(&blank, 4, 30), Some((3, 3)), "only the blank line: the declaration's code blocks the header");
    }

    #[test]
    fn a_byte_order_mark_hides_no_header_and_moves_no_column() {
        let mut src = String::from("\u{FEFF}/* @satisfies R */\n");
        for _ in 0..29 {
            src.push_str("// filler\n");
        }
        src.push_str("int near_bound(void) { return 1; }");
        let r = read(&src);
        assert_eq!(header(&r, 31, 30), Some((1, 30)));
        let tags = comments::read(&src.split('\n').map(str::to_string).collect::<Vec<_>>(), &[regex::Regex::new(r"@satisfies\s+(\S+)").unwrap()]).tags;
        assert_eq!(tags.iter().map(|t| (t.line, t.col)).collect::<Vec<_>>(), [(1, 7)], "the mark's three bytes stand before the comment");
        // a directive behind the mark is a directive, and opens its arm
        let r = read("\u{FEFF}#if 0\n/* @satisfies R */\n#endif\nint f(void) {}");
        assert!(r.is_directive(1));
        assert_eq!(r.arms, [(2, 2)]);
        assert_eq!(r.dead_arm(2, |l| l == 4), Some((2, 2)));
    }

    #[test]
    fn an_arm_is_dead_unless_the_build_shows_code_compiled_from_it() {
        let src = "int f(void) {\n#if 0\n  v += 2; /* t */\n#else\n  v += 3;\n#endif\n}\n#if 1\n/* t */\n#endif\nint g(void) {}";
        let r = read(src);
        assert_eq!(r.arms, [(3, 3), (5, 5), (9, 9)]);
        let compiled = |l: u32| matches!(l, 1 | 5 | 7 | 11);
        assert_eq!(r.dead_arm(3, compiled), Some((3, 3)), "the #if 0 arm holds nothing compiled");
        assert_eq!(r.dead_arm(5, compiled), None, "the #else arm does");
        assert_eq!(r.dead_arm(9, compiled), Some((9, 9)), "an arm of comments shows nothing either way");
        assert_eq!(r.dead_arm(1, compiled), None, "outside every arm");
        // nested: the outer arm is kept where the inner one is
        let nested = read("#ifdef A\n#ifdef B\nx();\n#endif\n#endif");
        assert_eq!(nested.arms, [(3, 3), (2, 4)]);
        assert_eq!(nested.dead_arm(3, |l| l == 3), None);
        // a directive in a comment or a string is none
        assert!(read("/*\n#if 0\n*/\nx();").arms.is_empty());
        // an unterminated group ends with the file; a stray #endif opens nothing
        assert_eq!(read("#endif\n#if X\na();").arms, [(3, 3)]);
    }

    #[test]
    fn a_tag_on_a_comment_line_is_about_the_next_code_it_was_written_for() {
        let r = read("int f(void) {\n  /* t */\n  x();\n  /* t */\n}\n");
        assert_eq!(tag_line(&r, 2, 5, |_| true), 3);
        assert_eq!(tag_line(&r, 2, 5, |l| l != 3), 2, "not to code the compiler emitted nothing for");
        assert_eq!(tag_line(&r, 4, 5, |_| true), 4, "not past a closing brace");
        let d = read("int f(void) {\n  /* t */\n#if X\n  x();\n#endif\n}");
        assert_eq!(tag_line(&d, 2, 6, |_| true), 2, "not onto a directive");
    }

    /// Tag audit re-review, finding 6: a comment is white space between a
    /// directive's tokens, as the compiler reads it.
    #[test]
    fn a_comment_between_a_directives_tokens_is_white_space() {
        for open in ["# /* c */ if 0", "/* c */ #if 0", "/* c */ # /* d */ if 0", "%: /* c */ if 0", "#/* a\n b */if 0"] {
            let r = read(&format!("{open}\n/* t */\n#endif\nint f(void) {{}}"));
            let t = open.lines().count() as u32 + 1;
            assert_eq!(r.arms, [(t, t)], "{open}");
            assert_eq!(r.dead_arm(t, |l| l == t + 2), Some((t, t)), "{open}");
        }
        // an #else and an #endif written so end their arms too
        let r = read("#ifdef A\nx();\n# /* e */ else /* f */\ny();\n/* g */ # endif");
        assert_eq!(r.arms, [(2, 2), (4, 4)]);
    }

    /// Tag audit re-review, finding 5: a declaration ends at its `;`, so a
    /// tag before one on a function's first line, or above that line, is
    /// another declaration's; a tag in the function's own declaration is
    /// its own. With the column the evidence starts it at (Clang's brace),
    /// and without (GCC).
    #[test]
    fn a_declaration_ending_before_a_function_cuts_off_what_stands_before_it() {
        let line = "int g(int /* t */ v); int f(void) { return 7; }";
        let r = read(line);
        let (tag, brace) = (line.find("/*").unwrap() as u32 + 1, line.find('{').unwrap() as u32 + 1);
        for f in [func("f", (1, 1), Some((brace, line.len() as u32 + 1))), func("f", (1, 1), None)] {
            assert!(!owns(&r, &f, 1, 1, tag), "the prototype's `;` stands between: {f:?}");
            let p = place_tag(&r, &[&f], &[None], 1, tag);

            assert!(withheld_from_it(&p), "{p:?}\n{f:?}");
        }
        let own = "int g(int v); int f(int /* t */ v) { return v; }";
        let r = read(own);
        let (tag, brace) = (own.find("/*").unwrap() as u32 + 1, own.find('{').unwrap() as u32 + 1);
        for f in [func("f", (1, 1), Some((brace, own.len() as u32 + 1))), func("f", (1, 1), None)] {
            assert!(owns(&r, &f, 1, 1, tag), "{f:?}");
            assert_eq!(place_tag(&r, &[&f], &[None], 1, tag), Placed::In(vec![(0, true)]), "{f:?}");
        }
        // an initialiser's braces and groups are the declaration's; a block
        // still open is one the function lies in
        let init = "S::S() : a(1), b{2} {";
        assert!(owns(&read(init), &func("S::S", (1, 1), Some((init.rfind('{').unwrap() as u32 + 1, 30))), 1, 1, 0));
        let ns = "namespace n { int f(void) {";
        assert!(!owns(&read(ns), &func("n::f", (1, 1), Some((ns.rfind('{').unwrap() as u32 + 1, 40))), 1, 1, 0));
        // a line holding a `;` ends the declaration there: what follows it is
        // the definition's, and nothing above that line is
        assert_eq!(header(&read("/* h */\nint g(int\n    v); int\nf(void)\n{\n}"), 5, 30), Some((3, 4)));
    }

    /// `innocent` in `src`, as Clang places it (at its brace, by column) and
    /// as GCC does (at its name's line, with no column), and where the first
    /// comment in `src` starts: the tag the reviewer wrote.
    fn innocent(src: &str) -> (Read, [Function; 2], (u32, u32)) {
        let lines: Vec<&str> = src.split('\n').collect();
        let at = |pat: &str| lines.iter().enumerate().find_map(|(i, l)| l.find(pat).map(|c| (i as u32 + 1, c as u32 + 1))).unwrap();
        let name = at("innocent(");
        // its body's brace: the last `{` on the first line from its name's on
        // that holds one
        let brace = lines.iter().enumerate().skip(name.0 as usize - 1).find_map(|(i, l)| l.rfind('{').map(|c| (i as u32 + 1, c as u32 + 1))).unwrap();
        let end = lines.len() as u32;
        (read(src), [func("innocent", (brace.0, end), Some((brace.1, 200))), func("innocent", (name.0, end), None)], at("/*"))
    }

    /// Tag audit re-review of 9ebce70, P1 and P2 on declarations: a macro
    /// may end a declaration, and nothing here can expand one; a group
    /// after a name that closes before the function's own declaration is
    /// another's. A tag after a prototype's `;` is the definition's on one
    /// line or two; one in the definition's own parameters is its own.
    #[test]
    fn a_group_that_closes_before_the_functions_own_declaration_is_anothers() {
        let nowhere = [
            // the reviewer's cases: a macro's `;`, a literal one, a macro
            // that declares
            "#define END_DECL ;\nint never_defined(int /* t */ v) END_DECL int innocent(void) { return 7; }",
            "int never_defined(int /* t */ v); int innocent(void) { return 7; }",
            "#define DECLARE(fn) int fn(void);\nDECLARE(/* t */ never_defined)\nint innocent(void) { return 7; }",
            // the same class: a tag before another declaration, or between
            // its parameters and the macro that may end it; a header above a
            // macro's arguments
            "/* t */ int g(void) END_DECL int innocent(void) { return 7; }",
            "int g(void) /* t */ END_DECL int innocent(void) { return 7; }",
            "/* t */\nDECLARE(g)\nint innocent(void) { return 7; }",
            // the price of the rule: a macro's arguments that are the
            // function's own read as another's
            "/* t */\nEXPORT(int) innocent(void) { return 7; }",
        ];
        for src in nowhere {
            let (r, fs, (line, col)) = innocent(src);
            for f in &fs {
                let h = header(&r, f.line_start, 30);
                let p = place_tag(&r, &[f], &[h], line, col);

                assert!(withheld_from_it(&p), "{p:?}\n{src}\n{f:?}");
            }
        }
        let its = [
            // the reviewer's controls: its own parameter list, and after a
            // prototype's `;`, on the line and over two
            "int innocent(/* t */ void) { return 7; }",
            "int never_defined(void); /* t */ int\ninnocent(void) { return 7; }",
            "int never_defined(void); /* t */ int innocent(void) { return 7; }",
            // after the macro that ends the declaration before it
            "int g(void) END_DECL /* t */ int innocent(void) { return 7; }",
            // an attribute's groups, an initialiser's, and Rust's `pub(crate)`
            "/* t */\n__attribute__((noinline)) int innocent(void) { return 7; }",
            "innocent::innocent(int /* t */ v) : a(v), b{2} { }",
            "/* t */\npub(crate) fn innocent() -> i32 { 7 }",
            // a macro after its own parameter list, and groups around its
            // name: no group opens after them before the brace
            "/* t */\nvoid innocent(void) NOTHROW { }",
            "/* t */\nint (*innocent(void))(int) { return 0; }",
        ];
        for src in its {
            let (r, fs, (line, col)) = innocent(src);
            for f in &fs {
                let h = header(&r, f.line_start, 30);
                assert_eq!(place_tag(&r, &[f], &[h], line, col), Placed::In(vec![(0, true)]), "{src}\n{f:?}");
            }
        }
    }

    /// Tag audit re-review of b32b892, P1 on declarations: a macro that
    /// ends a declaration with no group before it (a variable), or after
    /// another's parameter list and an attribute, is seen by what follows
    /// it -- a second type, more names than a declaration's specifiers
    /// hold, a second parameter list -- on one line or over two, as the
    /// literal `;` is: the tag before it is no function's. After it, or in
    /// the function's own specifiers and parameters, it is the function's.
    #[test]
    fn a_second_declaration_after_a_macro_takes_the_tag_before_it() {
        let nowhere = [
            // the reviewer's cases, each with the macro and the literal
            "#define END_DECL ;\nint unrelated /* t */ END_DECL int innocent(void) { return 7; }",
            "int unrelated /* t */ ; int innocent(void) { return 7; }",
            "#define END_DECL ;\nint unrelated(int /* t */ arg) __attribute__((unused)) END_DECL int innocent(void) { return 7; }",
            "int unrelated(int /* t */ arg) __attribute__((unused)); int innocent(void) { return 7; }",
            // the same class: a header above the variable, a typedef's name
            // for the second type, a struct's, a qualifier for the attribute
            "/* t */\nint unrelated END_DECL\nint innocent(void) { return 7; }",
            "int unrelated /* t */ END_DECL uint32_t innocent(void) { return 7; }",
            "/* t */\nuint32_t unrelated END_DECL uint32_t innocent(void) { return 7; }",
            "/* t */\nstruct s v END_DECL int innocent(void) { return 7; }",
            "int unrelated(void) const /* t */ END_DECL int innocent(void) { return 7; }",
            // the price: more names before the function's than its
            // specifiers are read to hold
            "/* t */\nint FAR PASCAL WINAPI innocent(void) { return 7; }",
            "/* t */\nint FAR PASCAL innocent(void) { return 7; }",
            "/* t */\nLIB_API INLINE uint32_t innocent(void) { return 7; }",
            // the re-review of 6d2f071: a macro that ends the variable and
            // takes the function's type with it, the tag in the variable's
            // declaration or above it (its literal expansion is the second
            // case above)
            "#define NEXT_FN ; int\nint unrelated /* t */ NEXT_FN innocent(void) { return 7; }",
            "#define NEXT_FN ; int\n/* t */\nint unrelated NEXT_FN innocent(void) { return 7; }",
            "/* t */\nuint32_t unrelated NEXT_FN innocent(void) { return 7; }",
            "int *unrelated /* t */ NEXT_FN innocent(void) { return 7; }",
            // the re-review of c6d2957: one macro holding the variable's
            // name, its end and the next type, and one holding a whole
            // declaration before the function's type, each defined in the
            // file; and the same where the text does not say what the name
            // is, defined elsewhere or maybe elsewhere -- one name before the
            // type, or after it, is enough to end a declaration
            "#define DECLS unrelated; int\nint /* t */ DECLS innocent(void) { return 7; }",
            "#define API_TEMP int unrelated;\n/* t */\nAPI_TEMP int innocent(void) { return 7; }",
            // and its control, a typedef's name split by a `;` the file defines
            "#define END_DECL ;\ntypedef int Word;\nWord unrelated /* t */ END_DECL Word innocent(void) { return 7; }",
            "/* t */\nAPI_TEMP int innocent(void) { return 7; }",
            "int /* t */ DECLS innocent(void) { return 7; }",
            "#ifndef API\n#define API\n#endif\n/* t */\nAPI int innocent(void) { return 7; }",
            "#ifdef ON\n#define API static\n#endif\nint /* t */ API innocent(void) { return 7; }",
            "#define API static\n#undef API\n/* t */\nAPI int innocent(void) { return 7; }",
            "#define WRAP(x) x\n/* t */\nWRAP int innocent(void) { return 7; }",
            // the price: a macro beside the type that the file does not define
            "/* t */\nint WINAPI innocent(void) { return 7; }",
            "/* t */\nLRESULT CALLBACK innocent(void) { return 7; }",
            "/* t */\nstatic inline uint32_t RAMFUNC innocent(void) { return 7; }",
            "/* t */\nWEAK void innocent(void) { }",
            // the tag review of 5c91c6e: a definition the file makes, then
            // changes out of its sight -- a header it includes may redefine
            // the name, and `pop_macro` restores one pushed before -- or a
            // `;` outside the literal beside it
            "#define API\n#include \"decl_attr.h\"\nint /* t */ API innocent(void) { return 7; }",
            "#define API\n#import \"decl_attr.h\"\nint /* t */ API innocent(void) { return 7; }",
            "#define API unrelated; int\n#pragma push_macro(\"API\")\n#undef API\n#define API\n#pragma pop_macro(\"API\")\nint /* t */ API innocent(void) { return 7; }",
            "#define API unrelated; int\n#pragma push_macro(\"API\")\n#undef API\n#define API\n# /* c */ pragma /* d */ pop_macro ( \"API\" )\nint /* t */ API innocent(void) { return 7; }",
            "#define API unrelated; int\n#pragma push_macro(\"API\")\n#undef API\n#define API\n#pragma pop_macro(NAME)\nint /* t */ API innocent(void) { return 7; }",
            "#define API unrelated; int\n#pragma push_macro(\"API\")\n#undef API\n#define API\n_Pragma(\"pop_macro(\\\"API\\\")\")\nint /* t */ API innocent(void) { return 7; }",
            "#define RESTORE _Pragma(\"pop_macro(\\\"API\\\")\")\n#define API unrelated; int\n#pragma push_macro(\"API\")\n#undef API\n#define API\nRESTORE\nint /* t */ API innocent(void) { return 7; }",
            "#define API __attribute__((annotate(\"x{\"))) ; int\nint unrelated /* t */ API innocent(void) { return 7; }",
        ];
        for src in nowhere {
            let (r, fs, (line, col)) = innocent(src);
            for f in &fs {
                let h = header(&r, f.line_start, 30);
                let p = place_tag(&r, &[f], &[h], line, col);

                assert!(withheld_from_it(&p), "{p:?}\n{src}\n{f:?}");
            }
        }
        let its = [
            // after the macro that must have ended the declaration before
            "int unrelated END_DECL /* t */ int innocent(void) { return 7; }",
            "int unrelated(int arg) __attribute__((unused)) END_DECL /* t */ int innocent(void) { return 7; }",
            // its own specifiers, a type of several keywords, macros beside
            // its type, a pointer to a struct, a qualified name, a template,
            // a trailing return type, an initialiser after `noexcept`, Rust
            "static /* t */ int innocent(void) { return 7; }",
            "unsigned long /* t */ innocent(void) { return 7; }",
            // the reviewer's controls: a macro the file defines, before the
            // type or after it, empty or a specifier; one every arm of a
            // group defines; one defined in the arm the function is in;
            // one the file defines in terms of another it defines
            "#define API static\n/* t */\nAPI int innocent(void) { return 7; }",
            "#define API\nint /* t */ API innocent(void) { return 7; }",
            "#ifdef _WIN32\n#define API __declspec(dllexport)\n#else\n#define API\n#endif\n/* t */\nAPI int innocent(void) { return 7; }",
            "#ifdef ON\n#define API static\n/* t */\nAPI int innocent(void) { return 7; }\n#endif",
            "#define LOCAL static\n#define API LOCAL inline\n/* t */\nAPI int innocent(void) { return 7; }",
            "#define U32 uint32_t\n/* t */\nstatic U32 innocent(void) { return 7; }",
            // calling conventions, which are the compiler's own words; and
            // a struct's name, a qualified one, a template's
            "/* t */\nint __stdcall innocent(void) { return 7; }",
            "/* t */\nstruct ns::state *innocent(void) { return 0; }",
            "/* t */\nenum class Mode innocent(void) { return Mode::A; }",
            "/* t */\nstd::vector<int> innocent(void) { return std::vector<int>(); }",
            "/* t */\ntemplate<class T> T Box<T>::innocent(T v) { return v; }",
            // after the name a hidden end would need: the function's own
            "#define NEXT_FN ; int\nint unrelated NEXT_FN /* t */ innocent(void) { return 7; }",
            "/* t */\nconst struct ops *innocent(void) { return 0; }",
            "/* t */\nns::Type ns::Class::innocent(int v) { return v; }",
            "/* t */\ntemplate<class T> static inline T innocent(T v) { return v; }",
            "/* t */\nauto innocent(int v) -> int { return v; }",
            "innocent::innocent(int /* t */ v) noexcept : a(v) { }",
            "/* t */\npub(crate) unsafe extern \"C\" fn innocent(v: i32) -> impl Fn(u32) -> u32 { move |x| x }",
            // the tag review of 5c91c6e's controls: a literal in a macro is no
            // token, whatever punctuation or escaped quote it holds; a
            // definition made after an include, or kept across a push alone
            // or another name's pop
            "#define API __attribute__((annotate(\"remark;end\")))\n/* t */\nAPI int innocent(void) { return 7; }",
            "#define API __attribute__((annotate(\"remark end\")))\n/* t */\nAPI int innocent(void) { return 7; }",
            "#define API __attribute__((annotate(\"a\\\";{b}\")))\n/* t */\nAPI int innocent(void) { return 7; }",
            "#define API __attribute__((aligned(sizeof(';'))))\n/* t */\nAPI int innocent(void) { return 7; }",
            "/* t */\n__attribute__((annotate(\"remark;end\"))) int innocent(void) { return 7; }",
            "#include \"decl_attr.h\"\n#define API\n#undef innocent\n#undef void\nint /* t */ API innocent(void) { return 7; }",
            "#define API\n#pragma push_macro(\"API\")\nint /* t */ API innocent(void) { return 7; }",
            "#define API\n#pragma pop_macro(\"OTHER\")\nint /* t */ API innocent(void) { return 7; }",
            "#define API\n#pragma once\n/* pop_macro */\nint /* t */ API innocent(void) { return 7; }",
        ];
        for src in its {
            let (r, fs, (line, col)) = innocent(src);
            for f in &fs {
                let h = header(&r, f.line_start, 30);
                assert_eq!(place_tag(&r, &[f], &[h], line, col), Placed::In(vec![(0, true)]), "{src}\n{f:?}");
            }
        }
        // macros that nest, each standing for two of the one before and the
        // first for nothing. `M11` is 4095 macros' uses, within the 4096 one
        // use is read to: nothing, and the tag the function's. `M12` is
        // 8191, past them: an end, and the tag before it heads nothing
        for (top, owned) in [(11, true), (12, false)] {
            let mut src: String = "#define M0\n".into();
            for k in 1..=top {
                src += &format!("#define M{k} M{p} M{p}\n", p = k - 1);
            }
            src += &format!("int /* t */ M{top} innocent(void) {{ return 7; }}");
            let (r, fs, (line, col)) = innocent(&src);
            for f in &fs {
                let h = header(&r, f.line_start, 30);
                let p = place_tag(&r, &[f], &[h], line, col);
                assert!(if owned { p == Placed::In(vec![(0, true)]) } else { withheld_from_it(&p) }, "M{top}: {p:?}\n{f:?}");
            }
        }
    }

    /// The tag review of f297895. A macro the file defines is replaced
    /// before its name is read as a word, as the compiler does: a keyword
    /// or calling convention spelling one (`#define inline unrelated;
    /// int`) is what the file defines it as (P1). Past the depth one use is
    /// read to, a use stands for an end, never for a name that could pass
    /// for a type (P1). And an invocation of a function-like macro the file
    /// defines, one way on every path, is what it stands for, read where
    /// its `)` is: a tag after one that ends a declaration is the next
    /// function's, a tag in it or before it is not (P2).
    #[test]
    fn a_macro_the_file_defines_is_read_before_its_spelling_to_its_depth_and_through_its_arguments() {
        // `TYPE0` through `TYPE{n}`, each the next, the last `last`
        let chain = |n: usize, last: &str| {
            let mut src = String::new();
            for k in 0..n {
                src += &format!("#define TYPE{k} TYPE{}\n", k + 1);
            }
            src + &format!("#define TYPE{n} {last}\n/* t */\nTYPE0 innocent(void) {{ return 7; }}")
        };
        // `Q0` `const` and each `Q{k}` the one before it twice: shallow,
        // and `2^(k+1) - 1` uses in `Q{k}`, so the uses one use is read to
        // run out long before the depth does
        let fans = |n: usize| (1..=n).fold("#define Q0 const\n".to_string(), |s, k| s + &format!("#define Q{k} Q{} Q{}\n", k - 1, k - 1));
        // `T0` 32 of `const` and each `T{k}` 32 of the one before: `T2` is
        // 32768 tokens from 1057 uses, so the tokens one use is read to run
        // out long before its uses do
        let wide = |n: usize| (1..=n).fold(format!("#define T0{}\n", " const".repeat(32)), |s, k| s + &format!("#define T{k}{}\n", format!(" T{}", k - 1).repeat(32)));
        let mut nowhere: Vec<String> = [
            // P1: the reviewer's spellings, and one of each other kind of
            // word, a function-like one among them
            "#define inline unrelated; int\nint /* t */ inline innocent(void) { return 7; }",
            "#define __stdcall unrelated; int\nint /* t */ __stdcall innocent(void) { return 7; }",
            "#define static unrelated; int\nint /* t */ static innocent(void) { return 7; }",
            "#define volatile unrelated; int\nint /* t */ volatile innocent(void) { return 7; }",
            "#define unsigned unrelated; int\nint /* t */ unsigned innocent(void) { return 7; }",
            "#define struct unrelated; int\nint /* t */ struct innocent(void) { return 7; }",
            "#define explicit unrelated; int\nint /* t */ explicit innocent(void) { return 7; }",
            "#define __attribute__(x) unrelated; int\nint /* t */ __attribute__((unused)) innocent(void) { return 7; }",
            // defined so through another macro, or in one arm of a group
            "#define END unrelated; int\n#define inline END\nint /* t */ inline innocent(void) { return 7; }",
            "#ifdef ON\n#define inline unrelated; int\n#endif\nint /* t */ inline innocent(void) { return 7; }",
            // P2's controls: the tag before the invocation, in its
            // arguments, or after one the file does not say all of --
            // defined elsewhere, in one arm, before an include or a
            // `pop_macro` read nowhere else, with `...`, or `##` -- which may
            // end the declaration the tag is in
            "#define HELPERS() int aux(void) { return 1; }\n/* t */\nHELPERS()\nint innocent(void) { return 7; }",
            "#define DEF(v) int aux(void) { return v; }\nDEF(/* t */ 1)\nint innocent(void) { return 7; }",
            "#define DEF(v) int aux(void) { return v; }\nint unrelated /* t */ DEF(1)\nint innocent(void) { return 7; }",
            "HELPERS()\n/* t */\nint innocent(void) { return 7; }",
            "#ifdef ON\n#define HELPERS() int aux(void) { return 1; }\n#endif\nHELPERS()\n/* t */\nint innocent(void) { return 7; }",
            "#define HELPERS() int aux(void) { return 1; }\n#include \"h.h\"\nHELPERS()\n/* t */\nint innocent(void) { return 7; }",
            "#define HELPERS() int aux(void) { return 1; }\n_Pragma(\"pop_macro(\\\"HELPERS\\\")\")\nHELPERS()\n/* t */\nint innocent(void) { return 7; }",
            "#define HELPERS(...) int aux(void) { return 1; }\nHELPERS()\n/* t */\nint innocent(void) { return 7; }",
            "#define HELPERS(n) int n##_aux(void) { return 1; }\nHELPERS(a)\n/* t */\nint innocent(void) { return 7; }",
            "#define HELPERS(n) int aux(void) { return 1; }\nHELPERS(a, b)\n/* t */\nint innocent(void) { return 7; }",
            // an invocation whose expansion ends the declaration before the
            // tag's: the tag in it is no function's
            "#define PREFIX(s) s unrelated; int\nint /* t */ PREFIX(static) innocent(void) { return 7; }",
        ]
        .map(String::from)
        .to_vec();
        // P1 on depth: an alias chain ending a declaration at 16 links,
        // which was refused, and at 17, 18 and 22, which were credited;
        // and the documented price past the depth: a type alias 256 links
        // deep heads nothing
        for n in [16, 17, 18, 22, 255] {
            nowhere.push(chain(n, "int unrelated; int"));
        }
        nowhere.push(chain(256, "int"));
        // P1 on the work one use is read to, apart from its depth, its uses
        // and its tokens apart from each other: a use that ends a
        // declaration where its uses run out, and where they do not; one
        // holding 2^40 others, read to the bound and no further; the same
        // where its tokens run out; an argument named more times than the
        // tokens allow; and the documented price of each, a type of more
        // uses (`Q12`, 8191) or more tokens (65568) than one use is read to
        nowhere.push(fans(12) + "#define BIG Q12 unrelated; int\nint /* t */ BIG innocent(void) { return 7; }");
        nowhere.push(fans(8) + "#define BIG Q8 unrelated; int\nint /* t */ BIG innocent(void) { return 7; }");
        nowhere.push(fans(40) + "int /* t */ Q40 innocent(void) { return 7; }");
        nowhere.push(fans(12) + "int /* t */ Q12 innocent(void) { return 7; }");
        nowhere.push(wide(2) + "#define BIG T2 T2 T0 unrelated; int\nint /* t */ BIG innocent(void) { return 7; }");
        nowhere.push(wide(2) + "#define BIG T2 T2 T0\nint /* t */ BIG innocent(void) { return 7; }");
        nowhere.push(wide(2) + "#define D4(x) x x x x\nint /* t */ D4(T2) innocent(void) { return 7; }");
        for src in &nowhere {
            let (r, fs, (line, col)) = innocent(src);
            for f in &fs {
                let h = header(&r, f.line_start, 30);
                let p = place_tag(&r, &[f], &[h], line, col);

                assert!(withheld_from_it(&p), "{p:?}\n{src}\n{f:?}");
            }
        }
        let mut its: Vec<String> = [
            // P1's controls: the spellings empty, the keyword again after
            // `#undef`, a definition naming the keyword itself
            "#define inline\nint /* t */ inline innocent(void) { return 7; }",
            "#define __stdcall\nint /* t */ __stdcall innocent(void) { return 7; }",
            "#define inline\n#undef inline\nint /* t */ inline innocent(void) { return 7; }",
            "#define inline static inline\nint /* t */ inline innocent(void) { return 7; }",
            "#define __attribute__(x)\nint /* t */ __attribute__((unused)) innocent(void) { return 7; }",
            // P2: the reviewer's cases -- a macro defining a whole function,
            // a macro defined empty -- with the tag after the invocation on
            // the next line, after a blank one, on the same line, after an
            // invocation over two lines, with `;` after it
            "#define HELPERS() int aux(void) { return 1; }\nHELPERS()\n/* t */\nint innocent(void) { return 7; }",
            "#define HELPERS() int aux(void) { return 1; }\nHELPERS()\n\n/* t */\nint innocent(void) { return 7; }",
            "#define END_EXTERN()\nEND_EXTERN()\n/* t */\nint innocent(void) { return 7; }",
            "#define HELPERS() int aux(void) { return 1; }\nHELPERS() /* t */ int innocent(void) { return 7; }",
            "#define DEF(n, v) int n(void) { return v; }\nDEF(aux,\n    1)\n/* t */\nint innocent(void) { return 7; }",
            "#define HELPERS() int aux(void) { return 1; }\nHELPERS();\n/* t */\nint innocent(void) { return 7; }",
            // its own specifiers or type through a macro the file defines,
            // with its arguments
            "#define DECLSPEC(x) static\n/* t */\nDECLSPEC(a) int innocent(void) { return 7; }",
            "#define RET(t) t\n/* t */\nRET(int) innocent(void) { return 7; }",
            "#define INNOCENT(t) t innocent(void)\n/* t */\nINNOCENT(int) { return 7; }",
        ]
        .map(String::from)
        .to_vec();
        // P1 on depth: the controls, a type alias 16 to 22 links deep, and
        // 255, the deepest one use is read to
        for n in [16, 17, 18, 22, 255] {
            its.push(chain(n, "int"));
        }
        // and on the work: 4095 uses, 65536 tokens, an argument named eight
        // times, each as many as one use is read to or fewer
        its.push(fans(11) + "int /* t */ Q11 innocent(void) { return 7; }");
        its.push(fans(10) + "int /* t */ Q10 innocent(void) { return 7; }");
        its.push(wide(2) + "#define FITS T2 T2\nint /* t */ FITS innocent(void) { return 7; }");
        its.push(fans(9) + "#define D8(x) x x x x x x x x\nint /* t */ D8(Q9) innocent(void) { return 7; }");
        its.push(wide(1) + "#define D2(x) x x\nint /* t */ D2(T1) innocent(void) { return 7; }");
        for src in &its {
            let (r, fs, (line, col)) = innocent(src);
            for f in &fs {
                let h = header(&r, f.line_start, 30);
                assert_eq!(place_tag(&r, &[f], &[h], line, col), Placed::In(vec![(0, true)]), "{src}\n{f:?}");
            }
        }
    }

    /// Regressions from b2f48a8 and 9e45106. Check the ownership of
    /// declarations with and without measured columns.
    #[test]
    fn a_word_an_include_may_have_defined_and_a_pasted_one_are_read_as_the_compiler_may_read_them() {
        // the function at its brace, whatever its name is spelt as
        let at = |src: &str| {
            let lines: Vec<&str> = src.split('\n').collect();
            let find = |pat: &str| lines.iter().enumerate().find_map(|(i, l)| l.find(pat).map(|c| (i as u32 + 1, c as u32 + 1))).unwrap();
            let brace = find("{ return");
            let end = lines.len() as u32;
            (read(src), [func("innocent", (brace.0, end), Some((brace.1, 200))), func("innocent", (brace.0, end), None)], find("/*"))
        };
        let nowhere = [
            // Reader 9 allowed the function name and type words to
            // cross the tag even though any could be a macro.
            "#include \"x.h\"\nint /* t */ ENTRY(void) { return 7; }",
            "#include \"x.h\"\nint /* t */ innocent(void) { return 7; }",
            "#include \"x.h\"\nint /* t */ QUAL::innocent() { return 7; }",
            "#include \"x.h\"\n#undef innocent\nint /* t */ const innocent() { return 7; }",
            "#include \"x.h\"\nint /* t */ innocent<int>(int x) { return x; }",
            "#define DECL(...) int unrelated; int innocent(void)\nDECL(/* t */ whatever) { return 7; }",
            "#define DECL(...) int unrelated; int innocent(void)\nDECL(\n nested(/* t */ one, two), three\n) { return 7; }",
            "#define unsignedlong int unrelated; int\n#define SPEC unsigned ??=??= long\n/* t */\nSPEC innocent(void) { return 7; }",
            "#define END )\n#define DECL(...) int unrelated; int innocent(void)\nDECL(END /* t */ ignored) { return 7; }",
            "#define DECL(x) int unrelated; int innocent(void)\n#define CALL DECL\nCALL(/* t */ whatever) { return 7; }",
            "#ifdef ON\n#define DECL(x) int unrelated; int innocent(void)\n#else\n#define DECL(x) int innocent(void)\n#endif\nDECL(/* t */ whatever) { return 7; }",
            // Establishing just the specifier still leaves the name or
            // its arguments unknown. These were all reader-9 positives.
            "#include \"decl_attr.h\"\n#undef inline\n#define inline\nint /* t */ inline innocent(void) { return 7; }",
            "#include \"decl_attr.h\"\n#undef RET\n#define RET int\n/* t */\nRET innocent(void) { return 7; }",
            "#define RET int\n#include \"decl_attr.h\"\n#undef RET\ntypedef int RET;\n/* t */\nRET innocent(void) { return 7; }",
            "#include \"decl_attr.h\"\n#undef static\n/* t */\nstatic int innocent(void) { return 7; }",
            "#include <stdint.h>\n/* t */\nconst unsigned long innocent(void) { return 7; }",
            "#include <stdint.h>\n/* t */\nint innocent(uint32_t v) NOTHROW { return (int)v; }",
            "#include <stdint.h>\nuint32_t /* t */ innocent(void) { return 7; }",
            "#include <stdint.h>\nstatic inline uint32_t /* t */ innocent(void) { return 7; }",
            "#include \"x.h\"\n/* t */\nSensor::Sensor(int v) { return; }",
            "#include \"x.h\"\n/* t */\nint ns::Sensor::innocent(void) { return 7; }",
            "#include \"x.h\"\n/* t */\nint Box<uint32_t>::innocent(void) { return 7; }",
            "#include \"x.h\"\n/* t */\nSensor::~Sensor() { return; }",
            "#include \"x.h\"\nuint32_t /* t */ Sensor::innocent(void) { return 7; }",
            "#include \"x.h\"\nVec2 /* t */ operator+(Vec2 a, const Vec2 &b) { return a; }",
            "#include \"x.h\"\nint32_t & /* t */ Channel::operator[](int32_t i) { return v[i]; }",
            "#include \"x.h\"\nbool /* t */ Vec2::operator==(const Vec2 &o) const { return true; }",
            "#include \"x.h\"\n/* t */\nint Functor::operator()(int32_t x) { return x; }",
            "#include \"x.h\"\n/* t */\nSensor::operator int() const { return 7; }",
            "#include \"x.h\"\n/* t */\nint operator(void) { return 7; }",
            // P1: the reviewer's cases -- a keyword or calling convention
            // the file defines, then includes a header that may redefine;
            // one only the header may define; a return type's macro
            "#define inline\n#include \"decl_attr.h\"\nint /* t */ inline innocent(void) { return 7; }",
            "#include \"decl_attr.h\"\nint /* t */ inline innocent(void) { return 7; }",
            "#define __stdcall\n#include \"decl_attr.h\"\nint /* t */ __stdcall innocent(void) { return 7; }",
            "#define RET int\n#include \"decl_attr.h\"\n/* t */\nRET innocent(void) { return 7; }",
            // the class: each directive that includes; one in an arm; one
            // the file restores in one arm only; and a `pop_macro` named
            // where it is not read, of a keyword the file defines
            "#import \"decl_attr.h\"\nint /* t */ inline innocent(void) { return 7; }",
            "#include_next <decl_attr.h>\nint /* t */ inline innocent(void) { return 7; }",
            "#ifdef ON\n#include \"decl_attr.h\"\n#endif\nint /* t */ inline innocent(void) { return 7; }",
            "#include \"decl_attr.h\"\n#ifdef ON\n#undef inline\n#define inline\n#endif\nint /* t */ inline innocent(void) { return 7; }",
            "#define inline\n_Pragma(\"pop_macro(\\\"inline\\\")\")\nint /* t */ inline innocent(void) { return 7; }",
            // and every other word before the name: the strict price -- a
            // typedef's name, a specifier, an attribute, a struct's name, a
            // macro's in a group, a type keyword the file itself defines
            "#include <stdint.h>\n/* t */\nuint32_t innocent(void) { return 7; }",
            "#include <stdint.h>\n/* t */\nstatic int innocent(void) { return 7; }",
            "#include <stdint.h>\n/* t */\n__attribute__((unused)) int innocent(void) { return 7; }",
            "#include <stdint.h>\n/* t */\nint __attribute__((visibility(HIDDEN))) innocent(void) { return 7; }",
            "#include <stdint.h>\n/* t */\nconst struct ops *innocent(void) { return 0; }",
            "#define int long\n#include <stdint.h>\n/* t */\nint innocent(void) { return 7; }",
            // a macro the file defines after the include whose replacement
            // holds such a word, in one arm or the other
            "#include <stdint.h>\n#define RET uint32_t\n/* t */\nRET innocent(void) { return 7; }",
            "#include <stdint.h>\n#ifdef ON\n#define RET uint32_t\n#else\n#define RET int\n#endif\n/* t */\nRET innocent(void) { return 7; }",
            "#include <stdint.h>\n#ifdef ON\n#define RET int\n#else\n#define RET uint32_t\n#endif\n/* t */\nRET innocent(void) { return 7; }",
            // P1: pastes the file defines the result of as an end, of the
            // reviewer's three spellings; their digraph, with a splice in
            // it; a paste of three; one whose words are pasted again
            "#define unsignedlong int unrelated; int\n#define SPEC unsigned ## long\n/* t */\nSPEC innocent(void) { return 7; }",
            "#define inlineint int unrelated; int\n#define SPEC inline ## int\n/* t */\nSPEC innocent(void) { return 7; }",
            "#define inline_t int unrelated; int\n#define SPEC inline ## _t\n/* t */\nSPEC innocent(void) { return 7; }",
            "#define BEGINFN int unrelated; int\n#define TYPE BEGIN ## FN\n/* t */\nTYPE innocent(void) { return 7; }",
            "#define unsignedlong int unrelated; int\n#define SPEC unsigned %:%: long\n/* t */\nSPEC innocent(void) { return 7; }",
            "#define unsignedlong int unrelated; int\n#define SPEC unsigned %:%\\\n: long\n/* t */\nSPEC innocent(void) { return 7; }",
            "#define unsignedlong int unrelated; int\n#define SPEC unsigned #\\\n# long\n/* t */\nSPEC innocent(void) { return 7; }",
            "#define abc int unrelated; int\n#define SPEC a ## b ## c\n/* t */\nSPEC innocent(void) { return 7; }",
            "#define VOIDTYPE int unrelated; int\n#define TYPE VOID ## TYPE\n#define SPEC TYPE\n/* t */\nSPEC innocent(void) { return 7; }",
            // a paste that makes no word, not read: the price of reading
            // only those that do
            "#define ARROW - ## >\n/* t */\nauto innocent(void) ARROW int { return 7; }",
            // a function-like macro not read, before the name or making
            // it: an invocation of one may end a declaration anywhere
            "#define VA(...) int unrelated; int __VA_ARGS__\n/* t */\nint VA(innocent)(void) { return 7; }",
            "#define CAT(a, b) int unrelated; int a ## b\n/* t */\nCAT(inno, cent)(void) { return 7; }",
            "#define DECL(t) #t\n/* t */\nint DECL(x) innocent(void) { return 7; }",
            // a tag in the arguments of an invocation read, which the
            // compiler takes out with them: the reviewer's, where they are
            // dropped, and where they are the type, on a line or two
            "#define TYPE(x) int\nTYPE( /* t */ ignored ) innocent(void) { return 7; }",
            "#define TYPE(x) x\nTYPE( /* t */ int ) innocent(void) { return 7; }",
            "#define TYPE(x) x\nTYPE(\n/* t */ int\n) innocent(void) { return 7; }",
            // a word before a qualified name, as before any other
            "#include \"x.h\"\n/* t */\nuint32_t Sensor::innocent(void) { return 7; }",
            "#include \"x.h\"\n/* t */\nint API ns::Sensor::innocent(void) { return 7; }",
            // an operator function: a word before its name; `operator`
            // before a name, a C type so named or `operator new`, a word
            "#include \"x.h\"\n/* t */\nVec2 operator+(Vec2 a, const Vec2 &b) { return a; }",
            "#include \"x.h\"\n/* t */\nint32_t &Channel::operator[](int32_t i) { return v[i]; }",
            "#include \"x.h\"\n/* t */\nint operator innocent(void) { return 7; }",
            "#include \"x.h\"\nvoid * /* t */ operator new(size_t n) { return 0; }",
        ];
        for src in nowhere {
            let (r, fs, (line, col)) = at(src);
            for f in &fs {
                let h = header(&r, f.line_start, 30);
                let p = place_tag(&r, &[f], &[h], line, col);

                assert!(withheld_from_it(&p), "{p:?}\n{src}\n{f:?}");
            }
        }
        let its = [
            // Known spellings after an include and the safe position
            // immediately before the body, even for unknown spellings.
            "#include \"x.h\"\n#undef innocent\n#undef void\nint /* t */ innocent(void) { return 7; }",
            "#include \"x.h\"\n#undef int\n#undef innocent\n#undef x\ntemplate<> int /* t */ innocent<int>(int x) { return x; }",
            "#include \"x.h\"\n#undef int\n#undef innocent\n#undef x\ntemplate<> int /* t */ innocent(int x) { return x; }",
            "#include \"x.h\"\ntemplate<> int innocent<int>(int x) /* t */ { return x; }",
            "#include \"x.h\"\ntemplate<> int innocent(int x) /* t */ { return x; }",
            "#include \"x.h\"\nint ns::innocent(int x) /* t */ { return x; }",
            "#include \"x.h\"\nint ns::operator+(int x) /* t */ { return x; }",
            "#include \"x.h\"\nint innocent(void) /* t */ { return 7; }",
            "#define unsignedlong int\n#define SPEC unsigned ??=??= long\n/* t */\nSPEC innocent(void) { return 7; }",
            "/* t */\nstatic int innocent(void) { return 7; }\n#include \"decl_attr.h\"",
            "#ifdef ON\n#include \"decl_attr.h\"\n#else\n/* t */\nstatic int innocent(void) { return 7; }\n#endif",
            // a tag just before an invocation read, or just after it
            "#define TYPE(x) x\n/* t */TYPE(int) innocent(void) { return 7; }",
            "#define TYPE(x) x\nTYPE(int)/* t */ innocent(void) { return 7; }",
            // pastes the file defines the result of as a type, or that
            // make a keyword; three words; a word and a number
            "#define unsignedlong int\n#define SPEC unsigned ## long\n/* t */\nSPEC innocent(void) { return 7; }",
            "#define inlineint int\n#define SPEC inline ## int\n/* t */\nSPEC innocent(void) { return 7; }",
            "#define inline_t int\n#define SPEC inline ## _t\n/* t */\nSPEC innocent(void) { return 7; }",
            "#define VOIDTYPE int\n#define SPEC VOID ## TYPE\n/* t */\nSPEC innocent(void) { return 7; }",
            "#define BEGINFN int\n#define TYPE BEGIN ## FN\n/* t */\nTYPE innocent(void) { return 7; }",
            "#define unsignedlong int\n#define SPEC unsigned %:%: long\n/* t */\nSPEC innocent(void) { return 7; }",
            "#define SPEC in ## t\n/* t */\nSPEC innocent(void) { return 7; }",
            "#define SPEC un ## sig ## ned\n/* t */\nSPEC innocent(void) { return 7; }",
            "#define T1 int\n#define SPEC T ## 1\n/* t */\nSPEC innocent(void) { return 7; }",
            // `#` `#` apart is no paste, and `%:` alone is a `#`: read in a
            // macro no declaration uses
            "#define HASHES # #\n#define DIGRAPH %:\n/* t */\nint innocent(void) { return 7; }",
            "/* t */\nVec2 operator+(Vec2 a, const Vec2 &b) { return a; }",
        ];
        for src in its {
            let (r, fs, (line, col)) = at(src);
            for f in &fs {
                let h = header(&r, f.line_start, 30);
                assert_eq!(place_tag(&r, &[f], &[h], line, col), Placed::In(vec![(0, true)]), "{src}\n{f:?}");
            }
        }
    }

    /// Tag audit re-review of b32b892, P1 on conditional bodies: one text
    /// compiled twice with opposite `#if`s is two functions whose lines
    /// hold each other's arms. Each is shown compiled with its own by its
    /// own records -- the file's lines may show neither, where one copy's
    /// skipped region lies over the other's code -- and a tag in an arm is
    /// only the copy's compiled with it. Without records, an arm another
    /// function spans is shown compiled into neither.
    #[test]
    fn a_tag_in_an_arm_of_a_body_is_only_the_copys_compiled_with_it() {
        let r = read("#if ENABLED\nstatic inline int on(int x) {\n#else\nstatic inline int off(int x) {\n#endif\n#if ENABLED\n    x += 2; /* t */\n#else\n    x += 4;\n#endif\n    return x;\n}");
        let (on, off) = (func("on", (2, 12), None), func("off", (4, 12), None));
        let fns = [&on, &off];
        let file = |l: u32| matches!(l, 2 | 4 | 9 | 11);
        let own_on = |l: u32| matches!(l, 2 | 7 | 11);
        let own_off = |l: u32| matches!(l, 4 | 9 | 11);
        let mut arms = [compiled_arms(&r, &fns, 0, &file, Some(&own_on as &dyn Fn(u32) -> bool)), compiled_arms(&r, &fns, 1, &file, Some(&own_off as &dyn Fn(u32) -> bool))];
        for a in arms.iter_mut().flatten() {
            a.sort();
        }
        assert_eq!(arms, [Some(vec![(2, 2), (7, 7)]), Some(vec![(4, 4), (9, 9)])]);
        assert_eq!(arm_withholds(&r, &fns, &arms, 0, 7, false, &file), None, "on was compiled with it");
        assert_eq!(arm_withholds(&r, &fns, &arms, 1, 7, false, &file), Some(without_arm(7, 7)), "off without it");
        assert_eq!(arm_withholds(&r, &fns, &arms, 1, 9, false, &file), None, "and with its own");
        // without records: the arm both span is shown compiled into neither
        let unknown = [compiled_arms(&r, &fns, 0, &file, None), compiled_arms(&r, &fns, 1, &file, None)];
        for k in 0..2 {
            assert!(arm_withholds(&r, &fns, &unknown, k, 9, false, &file).is_some(), "{k}");
        }
        // one function alone: the file's lines are its own
        let one = read("int f(void) {\n#ifdef X\n    x(); /* t */\n#endif\n}");
        let f = func("f", (1, 5), None);
        for (compiled, why) in [(&(|l: u32| matches!(l, 1 | 3 | 5)) as &dyn Fn(u32) -> bool, None), (&|l: u32| matches!(l, 1 | 5), Some(compiled_out(3, 3)))] {
            let alone = [compiled_arms(&one, &[&f], 0, compiled, None)];
            assert_eq!(arm_withholds(&one, &[&f], &alone, 0, 3, false, compiled), why);
        }
        assert_eq!(compiled_arms(&one, &[&func("g", (5, 9), None)], 0, &|_| true, None), None, "no arm in its lines");
    }

    /// Tag audit re-review of 9ebce70, P1 on conditional groups: a header
    /// in an arm the function lies outside is apart from it, whether the
    /// function is in the group's other arm or outside the group.
    #[test]
    fn a_header_in_an_arm_the_function_lies_outside_is_apart_from_it() {
        let opposite = read("#if ENABLED\nstatic inline int anchor_on(void) { return 1; }\n/* t */\n#else\nstatic inline int shared_target(void) { return 7; }\n#endif");
        assert_eq!(opposite.arms, [(5, 5), (2, 3)]);
        assert_eq!(header(&opposite, 5, 30), Some((3, 4)), "the header runs up over the #else");
        assert_eq!(opposite.arm_apart(3, 5), Some((2, 3)), "the other arm");
        let after = read("#if ENABLED\nstatic inline int anchor_on(void) { return 1; }\n/* t */\n#endif\nstatic inline int shared_target(void) { return 7; }");
        assert_eq!(after.arm_apart(3, 5), Some((2, 3)), "outside the group: compiled with the arm left out too");
        assert_eq!(read("#ifdef A\n/* t */\nint f(void) { return 1; }\n#endif").arm_apart(2, 3), None, "one arm holds both");
        assert_eq!(read("/* t */\n#ifdef A\nint f(void) { return 1; }\n#endif").arm_apart(1, 3), None, "the tag is in no arm");
        assert_eq!(read("#ifdef A\n#ifdef B\n/* t */\n#endif\nint f(void) { return 1; }\n#endif").arm_apart(3, 5), Some((3, 3)), "the inner arm");
    }

    /// Tag audit re-review, finding 7: a tag ends where its match does, so
    /// two patterns' tags share text only where one occurrence is both.
    #[test]
    fn two_tags_overlap_only_where_they_share_text() {
        let res = [regex::Regex::new(r"(LLR-[0-9]+)").unwrap(), regex::Regex::new(r"@verifies\s+(\S+)").unwrap()];
        let tags = |src: &str| comments::read(&[src.to_string()], &res).tags;
        let t = tags("x(); /* @verifies LLR-1 */");
        assert_eq!(t.iter().map(|t| (t.pattern, t.col, t.end)).collect::<Vec<_>>(), [(1, 9, (1, 24)), (0, 19, (1, 24))]);
        assert!(t[0].overlaps(&t[1]) && t[1].overlaps(&t[0]));
        let t = tags("x(); /* LLR-1 */ /* @verifies LLR-2 */");
        assert_eq!(t.iter().map(|t| (t.pattern, t.id.as_str())).collect::<Vec<_>>(), [(0, "LLR-1"), (1, "LLR-2"), (0, "LLR-2")]);
        assert!(!t[0].overlaps(&t[1]), "written apart");
        assert!(t[2].overlaps(&t[1]), "the ID inside the verifies tag");
    }

    /// The column `pat` starts at on line `line` (both from 1) of `src`.
    fn col(src: &str, pat: &str, line: usize) -> u32 {
        src.split('\n').nth(line - 1).and_then(|l| l.find(pat)).unwrap_or_else(|| panic!("{pat} not on line {line} of {src}")) as u32 + 1
    }

    #[test]
    fn branch_alternatives_do_not_close_the_measured_body_twice() {
        for arms in [
            "#if A\nreturn 7; }\n#else\nreturn 8; }\n#endif",
            "#if A\nreturn 7; }\n#elif B\nreturn 8; }\n#else\nreturn 6; }\n#endif",
            "#if A\n#if B\nreturn 7; }\n#else\nreturn 8; }\n#endif\n#else\nreturn 6; }\n#endif",
            "return 7; }\n#if 0\n}\n#endif",
        ] {
            let src = format!("int innocent(int x) {{\nif(x >= 0) {{\n{arms}\nreturn 9; /* t */\n}}");
            let r = read(&src);
            let end = src.lines().count() as u32;
            let tag = col(&src, "/*", end as usize - 1);
            for start in [Some(col(&src, "{", 1)), Some(col(&src, "innocent", 1)), None] {
                let f = func("innocent", (1, end), start.map(|c| (c, 2)));
                assert_eq!(place_tag(&r, &[&f], &[header(&r, 1, 30)], end - 1, tag), Placed::In(vec![(0, false)]), "{src}, start {start:?}");
            }
        }
    }

    #[test]
    fn alternative_braces_preserve_physical_lines_and_byte_columns() {
        for (open, close) in [("<%", "%>"), ("??<", "??>"), ("<\\\n%", "%>"), ("{", "}")] {
            let src = format!("int innocent(int x) {open}\nif (x) return 7;\nreturn 9; /* t */\n{close}");
            let r = read(&src);
            let end = src.lines().count() as u32;
            for start in [Some(21), Some(5), None] {
                let f = func("innocent", (1, end), start.map(|c| (c, 3)));
                assert_eq!(place_tag(&r, &[&f], &[header(&r, 1, 30)], end - 1, 11), Placed::In(vec![(0, false)]), "{src}, start {start:?}");
            }
        }
        // Literal and commented punctuation cannot change the declaration.
        let src = "int innocent(int x) /* <% ??< t */\n{ return x; }";
        let r = read(src);
        let f = func("innocent", (1, 2), Some((5, 14)));
        assert_eq!(place_tag(&r, &[&f], &[header(&r, 1, 30)], 1, 21), Placed::In(vec![(0, true)]));
    }

    /// The tag re-review of reader 11, A. Clang starts a function whose
    /// opening brace a macro makes just after that macro's name (`int
    /// innocent(int x) OPEN` at the column after `OPEN`); GCC starts it at
    /// its name. Either way a tag in the body is its line's, never the
    /// whole function's: the macro object-like, function-like, or passing
    /// the brace through its argument. Where the file does not show what a
    /// word after the parameter list stands for, GCC's start leaves the
    /// body's start unknown, and the tag counts for none; Clang's, just
    /// after the word, shows the word opened it. The controls: a brace the
    /// text shows after such a word, and a tag before it, on the
    /// declaration.
    #[test]
    fn a_tag_in_a_body_whose_brace_a_macro_makes_is_its_lines() {
        let body = "\n if(x < 0)\n   return 9; /* t */\n return 7;\n}";
        for (def, open) in [("#define OPEN {", "OPEN"), ("#define OPEN() {", "OPEN()"), ("#define ASIS(x) x", "ASIS({)"), ("#define ASIS(a) a", "ASIS({)")] {
            let src = format!("{def}\nint innocent(int x) {open}{body}");
            let r = read(&src);
            let name = open.split('(').next().unwrap();
            let clang = func("innocent", (2, 6), Some((col(&src, name, 2) + name.len() as u32, 2)));
            assert_eq!(opening(&r, &clang), (2, col(&src, name, 2)), "{src}");
            for f in [&clang, &func("innocent", (2, 6), None), &func("innocent", (2, 6), Some((col(&src, "innocent", 2), 2)))] {
                let h = header(&r, f.line_start, 30);
                assert_eq!(brace(&r, f, 4, col(&src, "/*", 4)), Brace::After, "{src}\n{f:?}");
                assert_eq!(place_tag(&r, &[f], &[h], 4, col(&src, "/*", 4)), Placed::In(vec![(0, false)]), "{src}\n{f:?}");
            }
        }
        // a word the file does not show
        let src = format!("#include \"x.h\"\nint innocent(int x) OPEN{body}");
        let r = read(&src);
        let tag = col(&src, "/*", 4);
        for gcc in [func("innocent", (2, 6), None), func("innocent", (2, 6), Some((col(&src, "innocent", 2), 2)))] {
            assert_eq!(brace(&r, &gcc, 4, tag), Brace::Unknown, "{gcc:?}");
            assert_eq!(place_tag(&r, &[&gcc], &[header(&r, 2, 30)], 4, tag), Placed::Withheld(vec![(0, brace_unknown())]), "{gcc:?}");
        }
        let clang = func("innocent", (2, 6), Some((col(&src, "OPEN", 2) + 4, 2)));
        assert_eq!(place_tag(&r, &[&clang], &[header(&r, 2, 30)], 4, tag), Placed::In(vec![(0, false)]));
        // the controls
        let src = "#include \"x.h\"\nint innocent(int x) NOTHROW {\n return 9; /* t */\n}";
        let r = read(src);
        let gcc = func("innocent", (2, 4), None);
        assert_eq!(place_tag(&r, &[&gcc], &[header(&r, 2, 30)], 3, col(src, "/*", 3)), Placed::In(vec![(0, false)]));
        let src = "#include \"x.h\"\nint innocent(int x) /* t */\n{\n return 7;\n}";
        let r = read(src);
        for f in [func("innocent", (2, 5), None), func("innocent", (3, 5), Some((1, 2)))] {
            assert_eq!(place_tag(&r, &[&f], &[header(&r, f.line_start, 30)], 2, col(src, "/*", 2)), Placed::In(vec![(0, true)]), "{f:?}");
        }
        // a whole function a macro use defines before the tag opens and
        // closes its own brace: the tag after it heads the next
        let src = "#define HELPERS() int aux(void) { return 1; }\nHELPERS() /* t */ int innocent(void) { return 7; }";
        let r = read(src);
        assert_eq!(place_tag(&r, &[&func("innocent", (2, 2), None)], &[header(&r, 2, 30)], 2, col(src, "/*", 2)), Placed::In(vec![(0, true)]));
    }

    /// The tag re-review of reader 11, B. A macro whose replacement leaves a
    /// `(` open opens an argument list where it is used, which the macro
    /// that `(` belongs to may drop with the tag: `START`, `START()` and
    /// `APPLY(DROP, x)` each standing for `DROP(`. The controls: the list
    /// written out, and a tag after it closes.
    #[test]
    fn a_tag_after_a_macro_that_leaves_a_parenthesis_open_is_in_an_argument_list() {
        for (def, use_) in [
            ("#define START DROP(", "START /* t */ fault())"),
            ("#define START() DROP(", "START() /* t */ fault())"),
            ("#define APPLY(x,t) x(", "APPLY(DROP,ignored) /* t */ fault())"),
            ("", "DROP( /* t */ fault())"),
        ] {
            let src = format!("#define DROP(x) 7\n{def}\nint fault(void) {{ return 10; }}\nint innocent(void) {{ return {use_}; }}");
            let r = read(&src);
            let tag = col(&src, "/*", 4);
            assert!(r.in_arguments(4, tag), "{src}");
            let f = func("innocent", (4, 4), Some((col(&src, "{", 4), 200)));
            assert_eq!(place_tag(&r, &[&f], &[header(&r, 4, 30)], 4, tag), Placed::Withheld(vec![(0, in_arguments())]), "{src}");
        }
        let src = "#define DROP(x) 7\n#define START DROP(\nint fault(void) { return 10; }\nint innocent(void) { return START fault()); /* t */ }";
        let r = read(src);
        let tag = col(src, "/*", 4);
        assert!(!r.in_arguments(4, tag));
        let f = func("innocent", (4, 4), Some((col(src, "{", 4), 200)));
        assert_eq!(place_tag(&r, &[&f], &[header(&r, 4, 30)], 4, tag), Placed::In(vec![(0, false)]));
        // A replacement inside a raw argument cannot supply its close.
        // This invocation is incomplete, so the argument extends to EOF.
        let src = "#define DROP(x) 7\n#define END )\nint innocent(void) { return DROP(0 END; /* t */ }";
        let r = read(src);
        assert!(r.in_arguments(3, col(src, "/*", 3)), "{src}");
        // Ordinary grouping outside a macro call still ends at END.
        let src = "#define OPEN (\n#define END )\nint innocent(void) { return OPEN 7 END; /* t */ }";
        assert!(!read(src).in_arguments(3, col(src, "/*", 3)), "{src}");
    }

    /// The tag re-review of reader 11, C. A tag in a block of code that
    /// closes before a function's own declaration begins on its line -- the
    /// body of a template or `static inline` function the coverage records
    /// nothing for, a namespace's, a linkage block's -- is that block's, with
    /// the column Clang starts the function at (its brace) or GCC (its
    /// name). After the block closes, it heads the function.
    #[test]
    fn a_tag_in_a_block_closed_before_a_function_on_its_line_is_not_its() {
        for pre in [
            "template<class T> int unrelated() { return 123; /* t */ }",
            "template<class T> int unrelated() noexcept { return 123; /* t */ }",
            "template<class T> auto unrelated() noexcept(true) -> int { return 123; /* t */ }",
            "template<class T> auto unrelated() requires (sizeof(T) > 0) { return 123; /* t */ }",
            "template<class T> int a(int x) { return x < 4; } template<class T> int b() { return 1; /* t */ }",
            "template<class T> int a(int x) { return x << 4; } template<class T> int b() { return 1; /* t */ }",
            "static inline int unrelated(void) { return 123; /* t */ }",
            "namespace N { int flag; /* t */ }",
            "extern \"C\" { int flag; /* t */ }",
            "struct S { int get() { return 1; /* t */ } };",
        ] {
            let src = format!("{pre} int innocent(void) {{ return 7; }}");
            let r = read(&src);
            let tag = col(&src, "/*", 1);
            for f in [func("innocent", (1, 1), Some((col(&src, "{ return 7", 1), 200))), func("innocent", (1, 1), Some((col(&src, "innocent", 1), 200)))] {
                let p = place_tag(&r, &[&f], &[header(&r, 1, 30)], 1, tag);
                assert!(withheld_from_it(&p), "{src}: {p:?}\n{f:?}");
            }
        }
        for pre in [
            "template<class T> int unrelated() { return 123; } /* t */",
            "template<class T> auto unrelated() noexcept -> int { return 123; } /* t */",
            "static inline int unrelated(void) { return 123; } /* t */",
        ] {
            let src = format!("{pre} int innocent(void) {{ return 7; }}");
            let r = read(&src);
            let tag = col(&src, "/*", 1);
            for f in [func("innocent", (1, 1), Some((col(&src, "{ return 7", 1), 200))), func("innocent", (1, 1), Some((col(&src, "innocent", 1), 200)))] {
                assert_eq!(place_tag(&r, &[&f], &[header(&r, 1, 30)], 1, tag), Placed::In(vec![(0, true)]), "{src}\n{f:?}");
            }
        }
    }

    #[test]
    fn one_missing_start_column_does_not_erase_a_previous_body() {
        let f = func("innocent", (1, 1), None);
        let placed = |src| place_tag(&read(src), &[&f], &[None], 1, col(src, "/*", 1));
        assert!(withheld_from_it(&placed("inline int other() { return 3; /* t */ } int innocent() { return 7; }")));
        assert_eq!(placed("inline int other() { return 3; } /* t */ int innocent() { return 7; }"), Placed::In(vec![(0, true)]));
        assert_eq!(placed("int innocent() { if (a) { /* t */ } else { b(); } return 7; }"), Placed::In(vec![(0, false)]));
        let src = "void innocent(A a = A{ /* t */ 2}) { }";
        assert!(!before_sibling(&read(src), 1, col(src, "/*", 1)));
        let src = "inline int other() { return 3; /* t */ } int innocent()\n{ return 7; }";
        let f = func("innocent", (1, 2), None);
        assert!(withheld_from_it(&place_tag(&read(src), &[&f], &[None], 1, col(src, "/*", 1))));
    }

    #[test]
    fn a_disabled_rust_item_cannot_lend_a_tag_to_its_neighbour() {
        for (before, expected) in [("2 /* t */ }", false), ("2 } /* t */", true)] {
            let src = format!("#[cfg(any())] fn unused() -> i32 {{ {before} fn innocent() -> i32 {{ 7 }}");
            let r = read(&src);
            let f = func("innocent", (1, 1), Some((col(&src, "fn innocent", 1), 200)));
            let p = place_tag(&r, &[&f], &[None], 1, col(&src, "/*", 1));
            if expected {
                assert_eq!(p, Placed::In(vec![(0, true)]), "{src}");
            } else {
                assert!(withheld_from_it(&p), "{src}: {p:?}");
            }
        }
    }

    #[test]
    fn a_closed_initialiser_can_still_be_part_of_the_current_declaration() {
        for src in ["S::S() noexcept : a{ /* t */ 2}, b{4} { }", "S::S() : a{1}, b{ /* t */ 2} { }", "void innocent(A a = A{ /* t */ 2}) { }"] {
            let f = func("f", (1, 1), Some((col(src, "{ }", 1), 200)));
            assert_eq!(cut(&read(src), &f, 1, 1, col(src, "/*", 1)), None, "{src}");
        }
    }
}

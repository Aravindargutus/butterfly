// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! A source file's lines, numbered as its compiler numbers them.
//!
//! Coverage, the DWARF line table and the stack-usage file all give line
//! numbers from the compiler's own count, and every consumer of
//! `SourceFile::text` indexes it by those numbers. So the text has to be
//! split where the compiler ends a line, not where `str::lines` does.
//!
//! The two disagree at a lone carriage return, one not followed by `\n`:
//!
//! * clang and GCC end a line at `\n`, at `\r\n`, and at a lone `\r`. Each
//!   `\r` or `\n` ends one line, except that `\r\n` together end one; `\n\r`
//!   is two. Measured with Apple clang 21 through `llvm-cov export` and its
//!   line table, and it is the rule `LineOffsetMapping::get` in clang's
//!   `SourceManager.cpp` codes, unchanged from LLVM 12 to today. GCC's
//!   libcpp does the same in `_cpp_clean_line`.
//! * rustc ends a line at `\n` alone; a lone `\r` stays inside its line.
//!   Measured with rustc 1.97 through `llvm-cov export`.
//!
//! `str::lines` follows rustc, so before this every coverage count in a C or
//! C++ file after its first lone `\r` landed on the wrong line, and a
//! function past the file's `\n` count stopped the ingest.

use crate::constructs::Lang;

/// A file's text split as its compiler splits it.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SourceLines {
    /// One entry per line as the compiler numbers them, without its line end.
    pub text: Vec<String>,
    /// See `SourceFile::newline_lines`: where each line counted at `\n` alone
    /// starts in `text`. Empty when the two numberings agree.
    pub newline_lines: Vec<u32>,
}

/// Split `src`, the text of a file in `lang`, into the compiler's lines.
pub fn split(src: &str, lang: Lang) -> SourceLines {
    match lang {
        Lang::Rust => SourceLines { text: src.lines().map(str::to_string).collect(), newline_lines: Vec::new() },
        Lang::C | Lang::Cpp => split_c(src),
    }
}

/// clang's and GCC's lines: a line ends at `\r\n`, or else at each `\n` and
/// each `\r`.
fn split_c(src: &str) -> SourceLines {
    let mut text = Vec::new();
    // where each `\n` line starts, as an index into `text`
    let mut starts = vec![0usize];
    let mut cur = String::new();
    let mut chars = src.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' if chars.peek() == Some(&'\n') => {
                chars.next();
                text.push(std::mem::take(&mut cur));
                starts.push(text.len());
            }
            '\n' => {
                text.push(std::mem::take(&mut cur));
                starts.push(text.len());
            }
            '\r' => text.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    // like `str::lines`: a last line without a line end is a line, and the
    // empty one after a final line end is not
    if !cur.is_empty() {
        text.push(cur);
    }
    // the start recorded after the final line end names no line
    starts.retain(|&s| s < text.len());
    // one `\n` line per line: the numberings agree, as they do without a
    // lone `\r` and where the only ones end the file's last line
    if starts.len() == text.len() {
        return SourceLines { text, newline_lines: Vec::new() };
    }
    let newline_lines = starts.into_iter().map(|s| u32::try_from(s + 1).unwrap_or(u32::MAX)).collect();
    SourceLines { text, newline_lines }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(src: &str) -> (Vec<String>, Vec<u32>) {
        let s = split(src, Lang::C);
        (s.text, s.newline_lines)
    }

    fn check(src: &str, text: &[&str], map: &[u32]) {
        let (t, m) = c(src);
        assert_eq!(t, text, "{src:?}");
        assert_eq!(m, map, "{src:?}");
    }

    /// Without a lone `\r` the split is `str::lines`, `\r\n` included, and
    /// no map is kept: every file that was right stays exactly as it was.
    #[test]
    fn without_a_lone_carriage_return_it_is_str_lines() {
        for src in ["", "a", "a\n", "a\nb", "a\r\nb\r\n", "a\n\nb\n", "\n", "a\r\n\r\n", "x\ty\n"] {
            let s = split(src, Lang::C);
            assert_eq!(s.text, src.lines().collect::<Vec<_>>(), "{src:?}");
            assert!(s.newline_lines.is_empty(), "{src:?}");
            assert_eq!(split(src, Lang::Cpp), s, "{src:?}");
        }
    }

    /// The file the finding was measured on: seven lone `\r`s on its first
    /// `\n` line put `f` at line 4 and `main` at 9 in llvm-cov's export.
    #[test]
    fn a_lone_carriage_return_ends_a_line_as_clang_ends_it() {
        let src = "/* a\rb\rc */ int g;\rint f(int x) {\r  if (x > 0)\r    return 1;\r  return 0;\r}\nint main(void) {\n  return f(1);\n}\n";
        let (text, map) = c(src);
        assert_eq!(text.len(), 11);
        assert_eq!(text[3], "int f(int x) {");
        assert_eq!(text[8], "int main(void) {");
        assert_eq!(text[10], "}");
        // the first `\n` line holds lines 1-8, then one each
        assert_eq!(map, vec![1, 9, 10, 11]);
    }

    /// `\n\r` is two line ends and `\r\r\n` two, as clang's export numbers
    /// them (`f` at 3, `main` at 8 of `int a;\n\rint f...`).
    #[test]
    fn each_cr_and_lf_ends_a_line_except_cr_lf_together() {
        // `\n` lines: "int a;", "\rint f(void) {", "\r  return 0;", "\r}",
        // "int main(void) {\r\r  return f();", "}"
        check(
            "int a;\n\rint f(void) {\n\r  return 0;\n\r}\nint main(void) {\r\r  return f();\r\n}\n",
            &["int a;", "", "int f(void) {", "", "  return 0;", "", "}", "int main(void) {", "", "  return f();", "}"],
            &[1, 2, 4, 6, 8, 11],
        );
    }

    /// The ends of a file: a lone `\r` last ends the last line like a final
    /// `\n`; one first makes an empty first line.
    #[test]
    fn a_lone_carriage_return_at_either_end_of_the_file() {
        check("\ra\n", &["", "a"], &[1]);
        check("a\rb", &["a", "b"], &[1]);
        // where the only lone `\r`s end the file's last line, git counts the
        // same lines: no map, and so no caveat
        check("a\r", &["a"], &[]);
        check("a\n\r", &["a", ""], &[]);
        check("\r", &[""], &[]);
        check("int f(void){}\r\r", &["int f(void){}", ""], &[1]);
    }

    /// rustc ends a line at `\n` alone, so a Rust file keeps its lone `\r`
    /// inside the line and its `\n` numbering (`main` at line 2 of
    /// `fn a(..) {\r..\r}\nfn main`, in rustc's export).
    #[test]
    fn a_rust_file_keeps_its_lone_carriage_return_inside_the_line() {
        let s = split("fn a() {\r    1\r}\nfn main() {}\n", Lang::Rust);
        assert_eq!(s.text, vec!["fn a() {\r    1\r}", "fn main() {}"]);
        assert!(s.newline_lines.is_empty());
    }

    /// The map agrees with what git and ctags count: as many entries as
    /// `str::lines` gives, each the line of `text` its `\n` line starts on.
    #[test]
    fn the_map_has_one_entry_per_newline_line_starting_where_it_starts() {
        for src in ["a\rb\nc\rd\re\n", "\r\r\n\r", "x\ry\r\n\nz", "a\n\rb\r\n\r\nc\r", "a\r", "a\n\r"] {
            let s = split(src, Lang::C);
            let phys: Vec<&str> = src.lines().collect();
            if s.newline_lines.is_empty() {
                assert_eq!(s.text.len(), phys.len(), "{src:?}: no map only where the numberings agree");
                continue;
            }
            assert_eq!(s.newline_lines.len(), phys.len(), "{src:?}");
            for (p, &start) in phys.iter().zip(&s.newline_lines) {
                // the `\n` line's text, split at its own `\r`s, is the run of
                // `text` lines starting at `start`
                let first = p.split('\r').next().unwrap_or_default();
                assert_eq!(s.text[start as usize - 1], first, "{src:?}: {p:?}");
            }
        }
    }
}

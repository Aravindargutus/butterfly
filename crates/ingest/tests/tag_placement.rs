// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Where a requirement tag is read around a function (BF-TAGS-001, 002;
//! Aravindargutus/butterfly#12 and #13), through the tag finder ingest uses.

use butterfly_ingest::config::{Config, Requirements, SourceCode};

fn lines(src: &str) -> Vec<String> {
    src.lines().map(str::to_string).collect()
}

fn finder() -> butterfly_ingest::config::TagFinder {
    Config::default().finder().unwrap()
}

/// BF-TAGS-001: #12's reproduction, K&R and Allman, by the per-file path
/// ingest takes.
#[test]
fn a_header_tag_is_read_whichever_line_the_brace_is_on() {
    let text = lines("/* @satisfies REQ-1 */\nint knr(int x) {\n    return x > 0 ? x : -x;\n}\n\n/* @satisfies REQ-2 */\nint allman(int x)\n{\n    return x > 0 ? x : -x;\n}\n\nint main(void)\n{\n    return knr(-1) + allman(-2) - 3;\n}\n");
    let code = SourceCode::of(&text);
    let f = finder();
    assert_eq!(f.find_in(&text, &code, 2, 4), ["REQ-1"]);
    assert_eq!(f.find_in(&text, &code, 8, 10), ["REQ-2"], "the coverage region starts at the brace on line 8");
    assert!(f.find_in(&text, &code, 13, 15).is_empty(), "main takes nothing from allman");
}

/// BF-TAGS-001: #13's signature line, and the declaration of an Allman
/// function, are the function's.
#[test]
fn a_tag_on_the_declaration_is_the_functions() {
    let f = finder();
    let text = lines("int limit(int x, int lo, int hi) {   /* @satisfies REQ-A */\n    /* @satisfies REQ-B */\n    if (x < lo) return lo;\n    if (x > hi) return hi;   /* @satisfies REQ-C */\n    return x;\n}\n");
    assert_eq!(f.find(&text, 1, 6), ["REQ-A"]);
    let text = lines("// @satisfies REQ-1\nstatic int\nwide(int a, // @satisfies REQ-2\n     int b)\n/* @satisfies REQ-3 */\n{\n    return a + b;\n}\n");
    assert_eq!(f.find(&text, 6, 8), ["REQ-1", "REQ-2", "REQ-3"]);
    // lookback counts comment lines only, not the declaration's, and a tag
    // further up than lookback comment lines is not read
    let narrow = Config { requirements: Requirements { lookback: 1, ..Config::default().requirements }, ..Config::default() }.finder().unwrap();
    assert_eq!(narrow.find(&text, 6, 8), ["REQ-1", "REQ-2", "REQ-3"]);
    let far = lines("// @satisfies REQ-FAR\n// more\nstatic int\nwide(int a,\n     int b)\n{\n    return a + b;\n}\n");
    assert!(narrow.find(&far, 6, 8).is_empty());
    assert_eq!(f.find(&far, 6, 8), ["REQ-FAR"]);
}

/// BF-TAGS-001: what ends the declaration ends the search, whatever comment
/// the line carries.
#[test]
fn what_ends_a_declaration_ends_the_search() {
    let f = finder();
    for above in [
        "int proto(void);   /* forward declaration */",
        "/* forward decl */ int proto(void);",
        "int a(void) { return 1; }",
        "void a() const {}",
        "} /* end a */",
        "public:",
        "#define LIMIT(x) \\\n    ((x) > 10 ? 10 : (x))",
    ] {
        let src = format!("/* @satisfies REQ-1 */\n{above}\nint c(void)\n{{\n    return 3;\n}}\n");
        let brace = src.lines().position(|l| l == "{").unwrap() as u32 + 1;
        assert!(f.find(&lines(&src), brace, brace + 2).is_empty(), "{above}");
    }
    // attribute and preprocessor lines are read through, as before, whatever
    // comment they carry
    for between in ["#[inline]", "#ifdef FAST", "/* cfg */ #ifdef FAST"] {
        let src = format!("/* @satisfies REQ-1 */\n{between}\nint c(void)\n{{\n    return 3;\n}}\n");
        assert_eq!(f.find(&lines(&src), 4, 6), ["REQ-1"], "{between}");
    }
    // a preprocessor line ends an Allman declaration: read by the header
    // scan, it uses up the one comment line lookback allows, where taken
    // into the declaration it would not
    let narrow = Config { requirements: Requirements { lookback: 1, ..Config::default().requirements }, ..Config::default() }.finder().unwrap();
    assert!(narrow.find(&lines("/* @satisfies REQ-1 */\n#ifdef FAST\nint c(void)\n{\n    return 3;\n}\n"), 4, 6).is_empty());
    assert!(f.find(&lines("/* @satisfies REQ-1 */\nint a(int x)\n#ifdef FAST\n#endif\n{\n    return x;\n}\n"), 5, 7).is_empty());
    // a macro's continuation line is the macro's, even starting with `#`
    for brace in ["\n{", " {"] {
        let src = format!("/* @satisfies REQ-1 */\n#define STR(x) \\\n    #x\nint c(void){brace}\n    return 3;\n}}\n");
        let start = if brace == " {" { 4 } else { 5 };
        assert!(f.find(&lines(&src), start, start + 2).is_empty(), "{brace:?}");
    }
    // a comment ending in `\` continues no macro
    assert_eq!(f.find(&lines("/// @satisfies REQ-1\n/// First line of doc\\\n#[inline]\nfn f() {\n}\n"), 4, 5), ["REQ-1"]);
    assert_eq!(f.find(&lines("/* @satisfies REQ-1 */\nint allman(int x)\n/*\n * diagram: / \\\n */\n{\n    return x;\n}\n"), 6, 8), ["REQ-1"]);
    // the brace line is judged by its code, and a blank line inside a block
    // comment between the signature and the brace is comment
    assert_eq!(f.find(&lines("/* @satisfies REQ-1 */\nint allman(int x)\n/* body */ {\n    return x;\n}\n"), 3, 5), ["REQ-1"]);
    assert_eq!(f.find(&lines("/* @satisfies REQ-1 */\nint allman(int x)\n/*\n * first\n\n * second\n */\n{\n    return x;\n}\n"), 8, 10), ["REQ-1"]);
    // a C++ member initialiser is the declaration's
    assert_eq!(f.find(&lines("// @satisfies REQ-1\nWidget::Widget(int x)\n    : value{x}\n{\n}\n"), 4, 5), ["REQ-1"]);
}

/// BF-TAGS-002: #13's comment line inside the body, through the per-file
/// path, with the line counts llvm-cov gave for the reproduction.
#[test]
fn a_comment_lines_tag_is_the_next_code_lines() {
    let text = lines("int limit(int x, int lo, int hi) {   /* @satisfies REQ-A */\n    /* @satisfies REQ-B */\n    if (x < lo) return lo;\n    if (x > hi) return hi;   /* @satisfies REQ-C */\n    return x;\n}\n");
    let code = SourceCode::of(&text);
    let m = finder().find_lines_in(&text, &code, 1, 6, |l| l != 2);
    assert_eq!(m.into_iter().collect::<Vec<_>>(), [(3, vec!["REQ-B".to_string()]), (4, vec!["REQ-C".to_string()])]);
}

/// BF-TAGS-002: the tag stays where it is rather than reach code it was not
/// written for, and strings are not comments.
#[test]
fn a_comment_lines_tag_does_not_reach_other_code() {
    let f = finder();
    let at = |src: &str, end: u32, code: &dyn Fn(u32) -> bool| f.find_lines(&lines(src), 1, end, code).into_keys().collect::<Vec<_>>();
    // compiled out under an #if: not the live line's
    assert_eq!(at("void step(int x) {\n#ifdef LIMIT\n    /* @satisfies REQ-LIM */\n    apply_limit(x);\n#endif\n    send(x);\n}\n", 7, &|l| l == 1 || l >= 6), [3]);
    // a closing brace, and the end of the function
    assert_eq!(at("void g(int x) {\n    if (x) {\n        // @satisfies REQ-1\n    }\n    return;\n}\n", 6, &|_| true), [3]);
    assert_eq!(at("void k(void) {\n    work();\n    // @satisfies REQ-9\n}\n", 4, &|l| l <= 2), [3]);
    // a preprocessor line next
    assert_eq!(at("void g(void) {\n    // @satisfies REQ-1\n#if X\n    y = h();\n#endif\n}\n", 6, &|_| true), [2]);
    // over blank and comment lines, to the next source line
    assert_eq!(at("void g(void) {\n    // @satisfies REQ-1\n\n    /* more */\n    /*\n     * still\n     */\n    y = h();\n}\n", 9, &|_| true), [8]);
    // raw and multi-line strings holding `/*` open no comment
    for s in ["let s = r#\"quote \" /* not a comment\"#;", "let s = \"two\n    lines /* not a comment\";"] {
        let src = format!("fn a() {{\n    {s}\n}}\nfn b() {{\n    // @satisfies REQ-1\n    work();\n}}\n");
        let n = src.lines().count() as u32;
        assert_eq!(f.find_lines(&lines(&src), n - 3, n, |_| true).into_keys().collect::<Vec<_>>(), [n - 1], "{s}");
    }
    // a raw string holding `/*` opens no comment
    let text = lines("void a(void) {\n    const char *s = R\"(quote \" /* not a comment)\";\n}\nvoid b(void) {\n    // @satisfies REQ-1\n    work();\n}\n");
    assert_eq!(f.find_lines(&text, 4, 7, |_| true).into_keys().collect::<Vec<_>>(), [6]);
}

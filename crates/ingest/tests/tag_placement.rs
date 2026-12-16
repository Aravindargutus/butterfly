// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Where a requirement tag is read around a function (BF-TAGS-001, 002;
//! Aravindargutus/butterfly#12 and #13), through the tag finder ingest uses.

use butterfly_ingest::config::{Config, Requirements};
use butterfly_model::Function;

fn lines(src: &str) -> Vec<String> {
    src.lines().map(str::to_string).collect()
}

fn finder() -> butterfly_ingest::config::TagFinder {
    Config::default().finder().unwrap()
}

/// The whole-function tags each of the functions at `spans` takes, read
/// together from `text` as ingest reads a file, every line compiled.
fn per_file(text: &[String], spans: &[(u32, u32)]) -> Vec<Vec<String>> {
    let fns: Vec<Function> = spans.iter().enumerate().map(|(id, &(a, b))| Function { id, line_start: a, line_end: b, ..Default::default() }).collect();
    let refs: Vec<&Function> = fns.iter().collect();
    finder().read_file(text, &|_| true, &refs).functions.into_iter().map(|t| t.requirements).collect()
}

#[test]
fn a_header_without_a_function_keeps_its_unowned_tag() {
    let text = lines("/* @satisfies LLR-TYPO */\n#define SEVEN() 7");
    let tags = finder().read_file(&text, &|_| true, &[]);
    assert!(tags.functions.is_empty());
    assert_eq!(tags.notes.len(), 1);
    let note = &tags.notes[0];
    assert_eq!((note.line, note.column, note.requirement.as_str()), (1, 4, "LLR-TYPO"));
    assert!(note.functions.is_empty());
    assert!(!note.disputed);
}

/// BF-TAGS-001: #12's reproduction, K&R and Allman, by the per-file path
/// ingest takes.
#[test]
fn a_header_tag_is_read_whichever_line_the_brace_is_on() {
    let text = lines("/* @satisfies REQ-1 */\nint knr(int x) {\n    return x > 0 ? x : -x;\n}\n\n/* @satisfies REQ-2 */\nint allman(int x)\n{\n    return x > 0 ? x : -x;\n}\n\nint main(void)\n{\n    return knr(-1) + allman(-2) - 3;\n}\n");
    // the coverage region starts at the brace on line 8, and main takes
    // nothing from allman
    assert_eq!(per_file(&text, &[(2, 4), (8, 10), (13, 15)]), [vec!["REQ-1".to_string()], vec!["REQ-2".to_string()], vec![]]);
}

/// BF-TAGS-001: the declaration of an Allman function is the function's;
/// #13's signature line, after the opening brace, is in its body, on that
/// line, which runs whenever the function does.
#[test]
fn a_tag_on_the_declaration_is_the_functions() {
    let f = finder();
    let text = lines("int limit(int x, int lo, int hi) {   /* @satisfies REQ-A */\n    /* @satisfies REQ-B */\n    if (x < lo) return lo;\n    if (x > hi) return hi;   /* @satisfies REQ-C */\n    return x;\n}\n");
    assert!(f.find(&text, 1, 6).is_empty());
    assert_eq!(f.find_lines(&text, 1, 6, |l| l != 2).get(&1), Some(&vec!["REQ-A".to_string()]));
    // before the brace, it is the declaration's, wherever the coverage
    // starts the function: at its brace (Clang) or at its name (GCC)
    let knr = lines("int limit(int x) /* @satisfies REQ-A */ {\n    return x;\n}\n");
    assert_eq!(f.find(&knr, 1, 3), ["REQ-A"]);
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

/// BF-TAGS-001, the tag re-review of c6d2957, P1 on macros: a macro beside
/// the function's type that holds another declaration whole, its name and
/// its `;`, takes a tag written before it, whether the file defines it so
/// or does not say. One the file defines as nothing, or as a specifier,
/// leaves the declaration the function's.
#[test]
fn a_macro_holding_another_declaration_takes_the_tag_before_it() {
    let one = |src: &str| {
        let text = lines(src);
        let n = text.len() as u32;
        per_file(&text, &[(n, n)]).remove(0)
    };
    for src in [
        "#define DECLS unrelated; int\nint /* @satisfies REQ-1 */ DECLS innocent(void) { return 1; }",
        "#define API_TEMP int unrelated;\n/* @satisfies REQ-1 */\nAPI_TEMP int innocent(void) { return 1; }",
        "int /* @satisfies REQ-1 */ DECLS innocent(void) { return 1; }",
        "/* @satisfies REQ-1 */\nAPI_TEMP int innocent(void) { return 1; }",
    ] {
        assert!(one(src).is_empty(), "{src}");
    }
    for src in ["#define API\nint /* @satisfies REQ-1 */ API innocent(void) { return 1; }", "#define API static\n/* @satisfies REQ-1 */\nAPI int innocent(void) { return 1; }"] {
        assert_eq!(one(src), ["REQ-1"], "{src}");
    }
}

/// BF-TAGS-002: #13's comment line inside the body, through the per-file
/// path, with the line counts llvm-cov gave for the reproduction.
#[test]
fn a_comment_lines_tag_is_the_next_code_lines() {
    let text = lines("int limit(int x, int lo, int hi) {   /* @satisfies REQ-A */\n    /* @satisfies REQ-B */\n    if (x < lo) return lo;\n    if (x > hi) return hi;   /* @satisfies REQ-C */\n    return x;\n}\n");
    let m = finder().find_lines(&text, 1, 6, |l| l != 2);
    assert_eq!(m.into_iter().collect::<Vec<_>>(), [(1, vec!["REQ-A".to_string()]), (3, vec!["REQ-B".to_string()]), (4, vec!["REQ-C".to_string()])]);
}

/// BF-TAGS-002: the tag stays where it is rather than reach code it was not
/// written for, and strings are not comments.
#[test]
fn a_comment_lines_tag_does_not_reach_other_code() {
    let f = finder();
    let at = |src: &str, end: u32, code: &dyn Fn(u32) -> bool| f.find_lines(&lines(src), 1, end, code).into_keys().collect::<Vec<_>>();
    // compiled out under an #if: not the live line's, and not counted at all
    // (the arm shows no code the build compiled)
    assert!(at("void step(int x) {\n#ifdef LIMIT\n    /* @satisfies REQ-LIM */\n    apply_limit(x);\n#endif\n    send(x);\n}\n", 7, &|l| l == 1 || l >= 6).is_empty());
    // compiled in, it is the line it was written for
    assert_eq!(at("void step(int x) {\n#ifdef LIMIT\n    /* @satisfies REQ-LIM */\n    apply_limit(x);\n#endif\n    send(x);\n}\n", 7, &|l| l == 1 || l == 4 || l >= 6), [4]);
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

/// BF-TAGS-001/002. Exercise both scopes and both roles through the same
/// per-file path that reads the measured source lines.
#[test]
fn invocation_arguments_are_neither_signatures_nor_executed_lines() {
    let f = finder();
    let mut deep = String::from("#define C0(x) int f(void)\n");
    for n in 1..270 {
        deep.push_str(&format!("#define C{n} C{}\n", n - 1));
    }
    deep.push_str("C269(/* @satisfies REQ-1 */ ignored) { return 7; }");
    for src in [
        deep.as_str(),
        "#define DROP(x) 7\nint f(void) { return DROP(\n#if 0\n )\n#endif\n /* @satisfies REQ-1 */ fault()); }",
        "#define DROP(x) 7\nint f(void) { return DROP(\n#if 0\n 1);\n#else\n /* @verifies REQ-1 */ fault());\n#endif\n }",
        "#define MÁCRO(x) int f(void)\nM\\N{LATIN CAPITAL LETTER A WITH ACUTE}CRO(/* @satisfies REQ-1 */ ignored) { return 7; }",
        "#define M\\N{LATIN CAPITAL LETTER A WITH ACUTE}CRO(x) int f(void)\nMÁCRO(/* @satisfies REQ-1 */ ignored) { return 7; }",
        "#define DROP(x) 7\nint f(void) { return DROP(/* @satisfies REQ-1 */ fault()); }",
        "#define DROP(x) x\nint f(void) { return DROP(/* @verifies REQ-1 */ fault()); }",
        "#define DROP(...) 7\nint f(void) { return DROP((1), /* @satisfies REQ-1 */ fault()); }",
        "#define DECL(x) int f(void)\nDECL({} /* @satisfies REQ-1 */ ignored) { return 7; }",
        "#define DECL(x) int f(void)\nDECL(/* @verifies REQ-1 */ never_closed",
        "#define DECL(x) int f(void)\nDE\\\nCL(/* @satisfies REQ-1 */ unused) { return 7; }",
        "#define DECL(x) int f(void)\nDE??/\nCL(/* @satisfies REQ-1 */ unused) { return 7; }",
        "%\\\n:define DECL(x) int f(void)\nDECL(/* @satisfies REQ-1 */ unused) { return 7; }",
        "#define MÁCRO(x) int f(void)\nM\\u00C1CRO(/* @satisfies REQ-1 */ unused) { return 7; }",
        "#define M\\U000000C1CRO(x) int f(void)\nMÁCRO(/* @satisfies REQ-1 */ unused) { return 7; }",
        "#define MÁCRO(x) int f(void)\nM??/u00C1CRO(/* @satisfies REQ-1 */ unused) { return 7; }",
        "#define MÁCRO(x) int f(void)\nM\\u{C1}CRO(/* @satisfies REQ-1 */ unused) { return 7; }",
        "#define MÁCRO(x) int f(void)\nM\\u00\\\nC1CRO(/* @satisfies REQ-1 */ unused) { return 7; }",
        "#define MÁCRO int x; int f\n/* @satisfies REQ-1 */ M\\u00C1CRO(void) { return 7; }",
        "#if 1\n#define CALL(x) int f(void)\n#else\n#define CALL int x; int g\n#endif\nCALL(/* @satisfies REQ-1 */ ignored) { return 7; }",
        "#define CAT(a,b) a##b\n#define CALL(x) CAT(DE,CL)\n#define DECL(x) int f(void)\nCALL(x)(/* @satisfies REQ-1 */ ignored) { return 7; }",
        &format!("#define DECL(x) int f(void)\nDECL(/* @satisfies REQ-1 */{}ignored) {{ return 7; }}", "\n".repeat(35)),
    ] {
        let text = lines(src);
        let start = text.iter().position(|l| !l.starts_with('#') && !l.starts_with('%') && !l.starts_with(':')).unwrap() as u32 + 1;
        let func = Function { line_start: start, line_end: text.len() as u32, name: "f".into(), ..Default::default() };
        let got = f.read_file(&text, &|_| true, &[&func]);
        let t = &got.functions[0];
        assert!(t.requirements.is_empty() && t.line_requirements.is_empty() && t.verifies.is_empty() && t.line_verifies.is_empty(), "{src}: {t:?}");
    }
    // A close in every arm, or after the group, still ends the span.
    for group in ["#if A\n 1)\n#else\n 2)\n#endif", "#if A\n 1\n#else\n 2\n#endif\n)"] {
        let text = lines(&format!("#define DROP(x) 7\nint f(void) {{ return DROP(\n{group}\n; /* @satisfies REQ-L */\n}}"));
        let n = text.len() as u32;
        assert_eq!(f.find_lines(&text, 2, n, |_| true)[&(n - 1)], ["REQ-L"], "{group}");
    }
    // Both tags after the invocations survive at their physical positions.
    let text = lines("#define DECL(x) int f(void)\n#define DROP(x) 7\nDECL({}) /* @satisfies REQ-H */ {\n return DROP(fault()); /* @verifies REQ-L */\n}");
    let func = Function { line_start: 3, line_end: 5, name: "f".into(), ..Default::default() };
    let got = f.read_file(&text, &|_| true, &[&func]);
    let t = &got.functions[0];
    assert_eq!(t.requirements, ["REQ-H"]);
    assert_eq!(t.line_verifies[&4], ["REQ-L"]);
    assert!(t.line_requirements.is_empty() && t.verifies.is_empty());
}

/// BF-TAGS-001. The header may supply every token up to the opening brace.
#[test]
fn an_include_can_separate_the_tag_from_the_declaration() {
    for marker in ["#include", "#include_next", "#import", "%:include", "%\\\n:include", "#inc\\\nlude", "??=include"] {
        let mut text = lines(&format!("int unrelated(void)\n/* @satisfies REQ-1 */\n{marker} \"decl.h\"\n{{ return 7; }}"));
        let n = text.len() as u32;
        assert!(finder().find(&text, n, n).is_empty(), "{marker:?}");
        text.insert(text.len() - 1, "/* @satisfies REQ-2 */".into());
        assert_eq!(finder().find(&text, n + 1, n + 1), ["REQ-2"], "{marker:?}");
    }
}

//! Rust pattern decisions: the DLR paper's rules (Zaeske et al. 2024, §4)
//! checked on every pattern kind and on the eight checklist cases in
//! examples/object-mcdc/patterns/cases.rs, then against the object code
//! rustc 1.97.1 emits for those cases.
//!
//! Pattern decisions are v2 scope (design §3.2): v1 inventories them as "not
//! analysed". These tests fix the counts v2 must reach, and record which
//! object-code shapes v2 will meet.

use butterfly_omcdc::decision::parse;
use butterfly_omcdc::patterns::{arm_conditions, Pat, PathKind};
use std::process::Command;

fn lit() -> Pat {
    Pat::Literal
}
fn variant(of: usize) -> Pat {
    Pat::Path(PathKind::EnumVariant { variants: of })
}
fn some(inner: Pat) -> Pat {
    // Option has two variants: Some(_) is one discriminant condition + inner.
    Pat::Composite { variants: 2, fields: vec![inner] }
}
fn range() -> Pat {
    Pat::Range { covers_type: false }
}

#[test]
fn every_pattern_kind_follows_the_paper() {
    // (pattern, conditions, why)
    let rows: Vec<(Pat, usize, &str)> = vec![
        (lit(), 1, "1 literal: val == literal"),
        (Pat::Ident, 0, "2 identifier binds, irrefutable"),
        (Pat::Wildcard, 0, "3 wildcard, irrefutable"),
        (Pat::Rest, 0, "4 rest by itself, irrefutable"),
        (range(), 1, "5 range: lower <= val <= upper"),
        (Pat::Range { covers_type: true }, 0, "5 a range covering the type (0..=255 on u8) is irrefutable"),
        (Pat::Path(PathKind::Const), 1, "6 const: val == MAX (runtime comparison of a variable)"),
        (variant(4), 1, "6 enum variant of a multi-variant enum: discriminant =="),
        (variant(1), 0, "6 variant of a single-variant enum: irrefutable"),
        (Pat::Path(PathKind::UnitStruct), 0, "6 unit struct: irrefutable"),
        (Pat::Composite { variants: 1, fields: vec![Pat::Ident, Pat::Ident] }, 0, "7 tuple (a, b): 0"),
        (some(Pat::Ident), 1, "7 Some(x): the discriminant"),
        (Pat::Composite { variants: 1, fields: vec![Pat::Ident, Pat::Ident] }, 0, "7 Packet(hdr, crc), single variant: 0"),
        (Pat::Composite { variants: 1, fields: vec![lit(), Pat::Ident, Pat::Rest] }, 1, "8 Header { version: 2, flags, .. }: the field"),
        (Pat::Ref(Box::new(some(Pat::Ident))), 1, "9 &Some(x): delegates"),
        (Pat::Slice { fixed: true, elems: vec![Pat::Ident, Pat::Ident] }, 0, "10 [a, b] on [T; 2]: no length condition"),
        (Pat::Slice { fixed: false, elems: vec![lit(), Pat::Ident, Pat::Rest, lit()] }, 3, "10 [0x01, len, .., crc] on &[T]: len >= 3, two literals"),
        (Pat::Slice { fixed: false, elems: vec![Pat::Ident, Pat::Ident] }, 1, "10 [a, b] on &[T]: len == 2"),
        (Pat::Slice { fixed: false, elems: vec![Pat::Rest] }, 0, "10 [..] on &[T]: irrefutable"),
        (Pat::Or { alts: vec![variant(3), variant(3)], exhaustive: false }, 2, "11 Ok | Degraded: one per alternative"),
        (Pat::Or { alts: vec![variant(2), variant(2)], exhaustive: true }, 0, "11 A | B covering a two-variant enum: irrefutable"),
        (Pat::Bind(Box::new(range())), 1, "12 val @ 10..=20: inherits"),
        (Pat::Bind(Box::new(Pat::Ident)), 0, "12 x @ y: irrefutable"),
    ];
    for (p, n, why) in rows {
        assert_eq!(p.conditions(), n, "{why}");
        assert_eq!(p.refutable(), n > 0, "{why}");
    }
    // 13 match guard: pattern conditions AND guard conditions.
    let guard = parse("a && b").unwrap();
    assert_eq!(arm_conditions(&some(Pat::Ident), Some(&guard)), 3, "13 Some(x) if x > 10 && armed");
}

/// The eight checklist cases, by the paper's rules.
fn case_counts() -> Vec<(&'static str, usize)> {
    let case1 = parse("a && (b || c)").unwrap().conditions; // armed && (contains || override_ok)
    let link = || variant(4); // LinkState has four variants
    let case2 = arm_conditions(
        &Pat::Composite { variants: 1, fields: vec![link(), range()] },
        Some(&parse("a").unwrap()), // if sensor_ok
    );
    let case3 = Pat::Composite { variants: 1, fields: vec![lit(), Pat::Bind(Box::new(range())), Pat::Rest] }.conditions();
    let case4 = Pat::Slice { fixed: false, elems: vec![lit(), Pat::Ident, Pat::Rest, lit()] }.conditions();
    let case5 = Pat::Slice { fixed: true, elems: vec![lit(), Pat::Ident] }.conditions();
    // [Some(first), None, Some(1..)] on &[Option<u8>]: len == 3; [0] is Some;
    // [1] is None; [2] is Some; [2]'s value >= 1. Five, not four: Some(1..)
    // is the discriminant AND the range (1..=255 does not cover u8). The
    // paper's own description of this listing names these five checks.
    let case6 = Pat::Slice { fixed: false, elems: vec![some(Pat::Ident), variant(2), some(range())] }.conditions();
    let case7 = Pat::Or { alts: vec![link(), link()], exhaustive: false }.conditions();
    let some_y = some(Pat::Ident); // `a?` and `let Some(y) = b else`
    vec![
        ("case1_bool", case1),
        ("case2_tuple_guard", case2),
        ("case3_struct_at", case3),
        ("case4_slice_rest", case4),
        ("case5_fixed_array", case5),
        ("case6_dlr_nested", case6),
        ("case7_or_pattern", case7),
        ("case8 decision 1 (a?)", some_y.conditions()),
        ("case8 decision 2 (let-else)", some_y.conditions()),
    ]
}

#[test]
fn checklist_cases_have_the_papers_condition_counts() {
    let expect = [
        ("case1_bool", 3),
        ("case2_tuple_guard", 3),
        ("case3_struct_at", 2),
        ("case4_slice_rest", 3),
        ("case5_fixed_array", 1),
        ("case6_dlr_nested", 5),
        ("case7_or_pattern", 2),
        ("case8 decision 1 (a?)", 1),
        ("case8 decision 2 (let-else)", 1),
    ];
    assert_eq!(case_counts(), expect.to_vec());
}

/// Conditional consumers in one function's disassembly: the places a
/// condition's value can be observed (§5.3.1 point kinds).
fn consumers(asm: &str) -> Vec<String> {
    asm.lines()
        .filter_map(|l| l.split_once(':').map(|(_, r)| r.trim().to_string()))
        .filter(|r| {
            let m = r.split_whitespace().next().unwrap_or("");
            m.starts_with("b.") || matches!(m, "cbz" | "cbnz" | "tbz" | "tbnz" | "cset" | "csetm" | "csel" | "csinc" | "csinv" | "csneg" | "ccmp" | "ccmn")
        })
        .collect()
}

/// Whether any instruction in `asm` names register `reg` (`x1`, `w1`) as an
/// operand: whole tokens only, so the `x1` in an address like `0x14` does not
/// count.
fn uses_reg(asm: &str, reg: &str) -> bool {
    asm.lines().filter_map(|l| l.split_once(':').map(|(_, r)| r)).any(|ops| ops.split(|c: char| !c.is_ascii_alphanumeric()).any(|t| t == reg))
}

fn disassemble(opt: u32) -> Option<std::collections::BTreeMap<String, String>> {
    let sysroot = String::from_utf8(Command::new("rustc").args(["--print", "sysroot"]).output().ok()?.stdout).ok()?;
    let sysroot = std::path::PathBuf::from(sysroot.trim());
    if !sysroot.join("lib/rustlib/aarch64-unknown-none-softfloat/lib").is_dir() {
        return None;
    }
    let vv = String::from_utf8(Command::new("rustc").arg("-vV").output().ok()?.stdout).ok()?;
    let host = vv.lines().find_map(|l| l.strip_prefix("host: "))?.to_string();
    let objdump = sysroot.join("lib/rustlib").join(host).join("bin/llvm-objdump");
    let src = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/object-mcdc/patterns/cases.rs");
    let obj = std::env::temp_dir().join(format!("omcdc-cases-{}-{opt}.o", std::process::id()));
    let ok = Command::new("rustc")
        .args(["--edition", "2021", "--crate-type", "lib", "--target", "aarch64-unknown-none-softfloat", "--emit", "obj", "-C", "panic=abort"])
        .arg(format!("-Copt-level={opt}"))
        .arg(&src)
        .arg("-o")
        .arg(&obj)
        .status()
        .ok()?
        .success();
    assert!(ok, "cases.rs did not compile");
    let text = String::from_utf8(Command::new(objdump).args(["-d", "--no-show-raw-insn"]).arg(&obj).output().ok()?.stdout).ok()?;
    let _ = std::fs::remove_file(&obj);
    let mut out = std::collections::BTreeMap::new();
    let mut cur: Option<String> = None;
    for l in text.lines() {
        if let Some(name) = l.strip_suffix(">:").and_then(|x| x.split_once(" <")).map(|(_, n)| n.to_string()) {
            cur = Some(name);
            continue;
        }
        if let Some(c) = &cur {
            out.entry(c.clone()).or_insert_with(String::new).push_str(&format!("{l}\n"));
        }
    }
    Some(out)
}

#[test]
fn object_code_shows_what_the_checklist_predicts() {
    let Some(o2) = disassemble(2) else {
        eprintln!("SKIPPED: object_code_shows_what_the_checklist_predicts: target aarch64-unknown-none-softfloat not installed");
        return;
    };
    // Case 4 vs case 5: the slice has a runtime length condition, the array none.
    assert!(o2["case4_slice_rest"].contains("cmp\tx1, #0x3"), "case 4 compares the slice length:\n{}", o2["case4_slice_rest"]);
    assert!(!uses_reg(&o2["case5_fixed_array"], "x1"), "case 5 never touches a length:\n{}", o2["case5_fixed_array"]);
    assert!(uses_reg(&o2["case4_slice_rest"], "x1"), "the token check sees case 4's length register");
    // Where every condition keeps its own consumer, the counts match the paper.
    let counts: std::collections::BTreeMap<_, _> = case_counts().into_iter().collect();
    for f in ["case4_slice_rest", "case5_fixed_array", "case6_dlr_nested"] {
        let c = consumers(&o2[f]);
        assert_eq!(c.len(), counts[f], "{f}: one consumer per condition, got {c:?}");
    }
    // Inclusive ranges lower to one subtract and one compare (unsigned):
    // 100..=5000 as (alt - 100) < 4901, and 1..=1024 as (len - 1) < 0x400.
    let c2 = &o2["case2_tuple_guard"];
    assert!(c2.contains("sub\tw9, w1, #0x64") && c2.contains("#0x1325"), "case 2's range:\n{c2}");
    assert!(o2["case3_struct_at"].contains("cmp\tw9, #0x400"), "case 3's range:\n{}", o2["case3_struct_at"]);
    // Case 7: the or-pattern's two conditions are merged into ONE compare at
    // O2 (`sub #3; cmn #-2; cset lo`): fewer consumers than conditions. A v2
    // measurement must refuse this as merged-condition (H12), never credit it.
    let c7 = consumers(&o2["case7_or_pattern"]);
    assert!(c7.len() < counts["case7_or_pattern"], "case 7 merged: {c7:?}");
    // Cases 2 and 3 use conditional-compare chains: refused by default in v1
    // (BF-OMCDC-063), the shape v2 will meet.
    assert!(o2["case2_tuple_guard"].contains("ccmp") && o2["case3_struct_at"].contains("ccmp"));

    // At O0 the slice length check is a branch of its own, too.
    let o0 = disassemble(0).unwrap();
    assert!(!consumers(&o0["case4_slice_rest"]).is_empty());
    assert!(!uses_reg(&o0["case5_fixed_array"], "x1"), "no length at O0 either:\n{}", o0["case5_fixed_array"]);
}

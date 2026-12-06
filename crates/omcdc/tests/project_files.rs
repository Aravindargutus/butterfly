// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The project's object-code MC/DC files (object-mcdc-cli-and-viewer.md §3):
//! what is read, and what is refused by name before any mapping.

use butterfly_omcdc::cc::{IntTy, Rel};
use butterfly_omcdc::pairs::Form;
use butterfly_omcdc::project::{exclusion_identity, read_approvals, read_config, read_decisions, read_exclusions, Source};

const TWO: &str = r#"
[[decision]]
id = "in_range#if"
file = "src/main.rs"
text = "a && b"
[[decision.condition]]
line = 28
cols = [8, 12]
type = "i32"
rel = ">"
k = 0
[[decision.condition]]
line = 28
cols = [17, 22]
type = "i32"
rel = "<"
k = 10

[[decision]]
id = "big#if"
file = "src/main.rs"
text = "a || b"
[[decision.condition]]
line = 40
cols = [8, 30]
type = "u64"
rel = "=="
k = "18446744073709551615"
[[decision.condition]]
line = 40
cols = [35, 40]
type = "i32"
rel = ">="
k = -1
"#;

#[test]
fn a_decision_file_is_read_into_mapper_descriptions() {
    let d = read_decisions(TWO).unwrap();
    assert_eq!(d.len(), 2);
    assert_eq!((d[0].file.as_str(), d[0].spec.copy.as_str(), d[0].spec.text.as_str()), ("src/main.rs", "in_range#if", "a && b"));
    let c = &d[0].spec.conds;
    assert_eq!((c[0].line, c[0].cols, c[0].ty, c[0].rel, c[0].k), (28, (8, 12), IntTy::I32, Rel::Gt, 0));
    assert_eq!((c[1].cols, c[1].rel, c[1].k), ((17, 22), Rel::Lt, 10));
    // A u64 above i64::MAX is a decimal string; a negative constant is its
    // bit pattern in its type.
    assert_eq!(d[1].spec.conds[0].k, u64::MAX);
    assert_eq!(d[1].spec.conds[1].k, 0xffff_ffff);
}

fn without(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "{from}");
    text.replacen(from, to, 1)
}

#[test]
fn a_decision_file_is_refused_by_name() {
    let refused = |text: &str| read_decisions(text).unwrap_err();
    let cases = [
        (without(TWO, "id = \"big#if\"", "id = \"in_range#if\""), "decision-duplicate", "declared twice"),
        (without(TWO, "text = \"a && b\"", "text = \"a && b && c\""), "decision-leaf-count", "3 leaves and 2 conditions"),
        (without(TWO, "text = \"a && b\"", "text = \"b && a\""), "decision-invalid", "in order of appearance"),
        (without(TWO, "cols = [17, 22]", "cols = [10, 22]"), "decision-overlap", "overlap on line 28"),
        (without(TWO, "cols = [8, 12]", "cols = [0, 12]"), "decision-invalid", "1-based inclusive"),
        (without(TWO, "cols = [8, 12]", "cols = [12, 8]"), "decision-invalid", "1-based inclusive"),
        // review of 0440d16: no line has a column at u32::MAX
        (without(TWO, "cols = [8, 12]", "cols = [8, 4294967295]"), "decision-invalid", "1-based inclusive"),
        (without(TWO, "type = \"i32\"", "type = \"int\""), "decision-invalid", "type \"int\""),
        (without(TWO, "rel = \">\"", "rel = \"=>\""), "decision-invalid", "rel \"=>\""),
        (without(TWO, "k = -1", "k = 2147483648"), "decision-invalid", "outside"),
        (without(TWO, "k = \"18446744073709551615\"", "k = \"18446744073709551616\""), "decision-invalid", "not a decimal unsigned integer"),
        (without(TWO, "k = \"18446744073709551615\"", "k = 1.5"), "decision-invalid", "an integer"),
        (without(TWO, "type = \"i32\"\nrel = \">\"", "type = \"bool\"\nrel = \">\""), "decision-invalid", "== or !="),
        (without(TWO, "line = 28\ncols = [8, 12]", "line = 28\ncolumns = [8, 12]"), "decision-invalid", "unknown field"),
    ];
    for (text, code, says) in cases {
        let e = refused(&text);
        assert_eq!(e.code, code, "{e}");
        assert!(e.detail.contains(says), "{code}: {e}");
    }
}

#[test]
fn the_policy_is_llvm_unless_the_project_says_otherwise() {
    let none = read_config("[requirements]\nscope = \"header\"\n").unwrap();
    assert_eq!((none.policy.source, none.object_mcdc.is_none()), (Source::Llvm, true));
    let base = "[object_mcdc]\ndecisions = \"d.toml\"\nopt_level = \"0\"\napprovals = \"a.toml\"\n\n[mcdc]\nsource = \"object-trace\"\nform = \"unique-cause\"\nscope = \"declared\"\nthreshold = 90\n";
    let s = read_config(base).unwrap();
    assert_eq!((s.policy.source, s.policy.form, s.policy.threshold), (Source::ObjectTrace, Form::UniqueCause, Some(90.0)));
    assert_eq!(s.object_mcdc.unwrap().exclusions, None);
    let refused = |text: String| read_config(&text).unwrap_err();
    let cases = [
        (base.replace("scope = \"declared\"", "scope = \"build\""), "config-unsupported", "BF-OMCDC-008"),
        (base.replace("threshold = 90", "justifications = [\"defensive\"]"), "config-unsupported", "justification"),
        (base.replace("threshold = 90", "test_image_equivalence = true"), "config-unsupported", "test-image"),
        (base.replace("threshold = 90", "threshold = 120"), "config-invalid", "0 to 100"),
        (base.replace("opt_level = \"0\"", "opt_level = \"2\""), "config-unsupported", "only \"0\""),
        (base.replace("source = \"object-trace\"", "source = \"both\""), "config-invalid", "\"llvm\" or \"object-trace\""),
        (base.replace("form = \"unique-cause\"", "form = \"multiple\""), "config-invalid", "\"masking\" or \"unique-cause\""),
        (base.replace("threshold = 90", "gate = 90"), "config-invalid", "unknown field"),
        (base.replace("[object_mcdc]\ndecisions = \"d.toml\"\nopt_level = \"0\"\napprovals = \"a.toml\"\n\n", ""), "config-invalid", "needs an [object_mcdc] section"),
    ];
    for (text, code, says) in cases {
        let e = refused(text);
        assert_eq!(e.code, code, "{e}");
        assert!(e.detail.contains(says), "{code}: {e}");
    }
}

#[test]
fn exclusions_and_approvals_are_read_with_their_identities() {
    let one = "[[exclusion]]\naddr = \"0x40080000\"\nlen = 16\nsha256 = \"ab\"\nreason = \"r\"\nevidence = \"REVIEW-1\"\nauthor = \"a\"\nreviewer = \"b\"\ndate = \"2026-12-03\"\n";
    let x = read_exclusions(one).unwrap();
    assert_eq!((x[0].1.addr, x[0].1.len), (0x4008_0000, 16));
    assert_eq!(x[0].0, exclusion_identity(&x[0].1), "the identity is the canonical form's digest");
    let changed = read_exclusions(&one.replace("REVIEW-1", "REVIEW-2")).unwrap();
    assert_ne!(changed[0].0, x[0].0, "any field changes the identity");
    assert_eq!(read_exclusions(&format!("{one}{one}")).unwrap_err().code, "exclusion-invalid");
    assert_eq!(read_exclusions(&one.replace("0x40080000", "zz")).unwrap_err().code, "exclusion-invalid");
    assert!(read_approvals("").unwrap().is_empty(), "an empty approvals file approves nothing");
    let (d1, d2) = ("1".repeat(64), "2".repeat(64));
    let q = format!("[[qualified]]\nname = \"q\"\nqemu_version = \"11.0.3\"\nqemu_sha256 = \"{d1}\"\nmachine = \"virt\"\ncpu = \"cortex-a57\"\noptions = \"M;cpu\"\nplugin_api = 6\nplugin_sha256 = \"{d2}\"\n");
    // An entry missing a digest is refused when the file is read.
    assert!(read_approvals(&q.replace(&d1, "x")).unwrap_err().detail.contains("incomplete"));
    assert_eq!(read_approvals(&q).unwrap()[0].name, "q");
    assert!(read_approvals(&format!("{q}{q}")).unwrap_err().detail.contains("listed twice"));
}

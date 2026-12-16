// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The tag audit's cases, end to end: examples/c-tags compiled by clang, run
//! once per test, its exports ingested by `butterfly ingest` and its claims
//! checked by `butterfly claims` -- the producer's own output, not a model of
//! it. The numbers are the audit's findings (TAG-AUDIT.md).
//!
//! Runs only when examples/c-tags has been built; skipped otherwise.

use serde_json::Value;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

fn root() -> Option<PathBuf> {
    let r = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/c-tags").canonicalize().ok()?;
    if r.join("build/coverage.json").exists() && r.join("build/limit-on/coverage.json").exists() {
        Some(r)
    } else {
        butterfly_testsupport::fixture_missing("run examples/c-tags/build.sh first");
        None
    }
}

fn bf(args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_butterfly")).env_remove("BUTTERFLY_TOKEN").args(args).output().expect("run butterfly");
    (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

/// `butterfly ingest` of `build` (`examples/c-tags/build` or a directory
/// under it), with the per-test exports where `tests`.
fn ingest(r: &Path, build: &str, tests: bool, extra: &[&str], out: &Path) -> (Option<i32>, String) {
    let b = r.join(build);
    let t = r.join("build/tests");
    let mut args = vec!["ingest", b.to_str().unwrap(), "--source-root", r.to_str().unwrap(), "-o", out.to_str().unwrap()];
    if tests {
        args.extend(["--tests", t.to_str().unwrap()]);
    }
    args.extend(extra);
    let (c, _, e) = bf(&args);
    (c, e)
}

fn load(p: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn func<'a>(ev: &'a Value, name: &str) -> &'a Value {
    ev["functions"].as_array().unwrap().iter().find(|f| f["name"] == name).unwrap_or_else(|| panic!("{name} is not in the evidence"))
}

/// The tags `name` carries: whole-function implements, implements by line,
/// verifies.
fn tags(ev: &Value, name: &str) -> (Vec<String>, Vec<(u32, String)>, Vec<String>) {
    let f = func(ev, name);
    let list = |v: &Value| v.as_array().map(|a| a.iter().map(|s| s.as_str().unwrap().to_string()).collect()).unwrap_or_default();
    let mut by_line = Vec::new();
    for (l, rs) in f["lineRequirements"].as_object().into_iter().flatten() {
        for r in rs.as_array().unwrap() {
            by_line.push((l.parse().unwrap(), r.as_str().unwrap().to_string()));
        }
    }
    (list(&f["requirements"]), by_line, list(&f["verifies"]))
}

/// The 1-based line of tags.c holding `needle`.
fn line_of(r: &Path, needle: &str) -> u32 {
    let text = std::fs::read_to_string(r.join("src/tags.c")).unwrap();
    (text.lines().position(|l| l.contains(needle)).unwrap_or_else(|| panic!("`{needle}` is not in tags.c")) + 1) as u32
}

/// Every requirement ID anywhere in the evidence's tags or notes.
fn every_id(ev: &Value) -> Vec<String> {
    let mut ids = Vec::new();
    for f in ev["functions"].as_array().unwrap() {
        for k in ["requirements", "verifies"] {
            ids.extend(f[k].as_array().into_iter().flatten().map(|s| s.as_str().unwrap().to_string()));
        }
        for k in ["lineRequirements", "lineVerifies"] {
            ids.extend(f[k].as_object().into_iter().flatten().flat_map(|(_, rs)| rs.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string())));
        }
    }
    ids
}

#[test]
fn each_tag_is_read_and_placed_as_the_audit_asks() {
    let Some(r) = root() else { return };
    let d = butterfly_testsupport::scratch_dir("tag-audit-ingest");
    let ev_path = d.join("evidence.json");
    let (c, e) = ingest(&r, "build", true, &[], &ev_path);
    assert_eq!(c, Some(0), "{e}");
    let ev = load(&ev_path);
    assert_eq!(ev["provenance"]["tagReader"], butterfly_model::TAG_READER, "the evidence names the reader that read its tags");
    // a reader after every one the tag audit's re-reviews held: 2a0027f and
    // 9ebce70 wrote 2, b32b892 3, 6d2f071 4, c6d2957 5, 5c91c6e 6
    const { assert!(butterfly_model::TAG_READER > 12) };
    // the tags that count for nothing are said where ingest is run, too:
    // how many, the first of them, and where the rest are; a tag on no
    // function among them, with why (the tag re-review of reader 11)
    assert!(e.contains("requirement tag(s) count for no function:") && e.contains("tagNotes in the evidence"), "{e}");
    assert!(e.contains("far.c:1:4 implements LLR-FAR — it stands in no function's code, header or declaration"), "{e}");
    let none = (vec![], vec![], vec![]);

    // 1, 5: of two functions on one line, the tag is the one whose body
    // holds it, and claims its line
    let shared = line_of(&r, "int called(int x)");
    assert_eq!(tags(&ev, "never_called"), (vec![], vec![(shared, "LLR-NEVER".into())], vec![]));
    assert_eq!(tags(&ev, "called"), none);
    // 5: after a statement on the opening line, the line's, not the whole's
    assert_eq!(tags(&ev, "sensor"), (vec![], vec![(line_of(&r, "int sensor(int x)"), "LLR-OPEN".into())], vec![]));
    // 5: after a closing brace, no earlier function's (nor the next's)
    assert_eq!(tags(&ev, "before"), none);
    assert_eq!(tags(&ev, "after"), none);

    // 4: a string is no comment, and the comment beside it is read
    assert_eq!(tags(&ev, "decoy"), (vec![], vec![(line_of(&r, "LLR-STRING"), "LLR-REAL".into())], vec![]));
    assert_eq!(tags(&ev, "macro_user"), none);
    let ids = every_id(&ev);
    for decoy in ["LLR-STRING", "LLR-MACROSTRING", "LLR-SPL", "LLR-SPLIT"] {
        assert!(!ids.iter().any(|i| i == decoy), "{decoy} credited: {ids:?}");
    }
    // the splice: C reads LLR-SPLIT, Rust LLR-SPL; neither every way, so
    // each is kept as a note, and neither credited
    let notes = ev["tagNotes"].as_array().unwrap();
    let note = |id: &str| notes.iter().find(|n| n["requirement"] == id);
    for id in ["LLR-SPL", "LLR-SPLIT"] {
        let n = note(id).unwrap_or_else(|| panic!("{id} not noted: {notes:?}"));
        assert!(n["why"].as_str().unwrap().contains("only some of the ways the file may be compiled"), "{n}");
    }

    // 6: compiled out (an arm the build shows nothing compiled from): kept,
    // said, and on no function -- the live function below included
    for (id, near) in [("LLR-DEAD", "innocent"), ("LLR-ELSE-DEAD", "active_arm"), ("LLR-LIMIT", "step")] {
        let n = note(id).unwrap_or_else(|| panic!("{id} not noted: {notes:?}"));
        assert!(n["why"].as_str().unwrap().contains("holds no code the build compiled"), "{n}");
        assert_eq!(n["role"], "implements");
        assert_eq!(tags(&ev, near), none, "{near}");
    }
    // the live control: an arm the build compiled
    assert_eq!(tags(&ev, "live_arm").0, ["LLR-LIVE"]);
    // re-review 6: a comment between a directive's tokens is white space,
    // so `# /* switch */ if 0` is `#if 0`; and the #else written so is an
    // arm, whose compiled code keeps its tag
    for id in ["LLR-DEAD-COMMENT", "LLR-ELSE-COMMENT"] {
        let n = note(id).unwrap_or_else(|| panic!("{id} not noted: {notes:?}"));
        assert!(n["why"].as_str().unwrap().contains("holds no code the build compiled"), "{n}");
    }
    assert_eq!(tags(&ev, "after_dead"), none);
    assert_eq!(tags(&ev, "else_live"), (vec!["LLR-ELSE-LIVE".into()], vec![], vec![]));

    // re-review 5: a declaration ends at its `;`. A tag in a prototype
    // beside a definition, on one line or over two, is the prototype's; one
    // in the definition's own parameters is its own
    assert_eq!(tags(&ev, "beside"), none);
    assert_eq!(tags(&ev, "beside_split"), none);
    assert_eq!(tags(&ev, "own_param"), (vec!["LLR-OWN-PARAM".into()], vec![], vec![]));
    for id in ["LLR-PROTO-SAME", "LLR-PROTO-SPLIT"] {
        assert!(!ids.iter().any(|i| i == id), "{id} credited: {ids:?}");
    }
    // the re-review of 9ebce70: one header two units compile, one with its
    // arms and one without, so every arm shows compiled code. A tag in an
    // arm heads no function outside it -- in the other arm, or after the
    // group -- whichever unit's copy; one in the function's own arm does
    for id in ["LLR-ARM-CROSS", "LLR-ARM-AFTER"] {
        assert!(!ids.iter().any(|i| i == id), "{id} credited: {ids:?}");
        let n = note(id).unwrap_or_else(|| panic!("{id} not noted: {notes:?}"));
        assert!(n["why"].as_str().unwrap().contains("that the function below it lies outside"), "{n}");
    }
    for name in ["arm_target", "arm_shared", "arm_own"] {
        assert!(ev["functions"].as_array().unwrap().iter().any(|f| f["name"].as_str().unwrap().ends_with(name)), "{name} is not in the evidence");
    }
    assert!(ids.iter().any(|i| i == "LLR-ARM-OWN"), "{ids:?}");
    // the re-review of b32b892: a tag in an arm of a body is the copy's
    // whose own coverage records show it compiled with the arm, and only
    // that copy's; the other's is noted, and why
    let arms_h = std::fs::read_to_string(r.join("inc/arms.h")).unwrap();
    let arms_line = |needle: &str| (arms_h.lines().position(|l| l.contains(needle)).unwrap_or_else(|| panic!("`{needle}` is not in arms.h")) + 1) as u32;
    let copy = |name: &str| -> &Value {
        let suffix = format!(":{name}");
        ev["functions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["name"] == name || f["name"].as_str().unwrap().ends_with(&suffix))
            .unwrap_or_else(|| panic!("{name} is not in the evidence"))
    };
    let by_line = |f: &Value| tags(&ev, f["name"].as_str().unwrap()).1;
    let (body, shared) = (arms_line("LLR-ARM-BODY"), arms_line("LLR-ARM-SHARED"));
    assert_eq!(by_line(copy("arm_body_on")), [(body, "LLR-ARM-BODY".to_string())]);
    assert!(by_line(copy("arm_body_off")).is_empty(), "{}", copy("arm_body_off"));
    let copies: Vec<&Value> = ev["functions"].as_array().unwrap().iter().filter(|f| f["name"].as_str().unwrap().ends_with("arm_body_shared")).collect();
    assert_eq!(copies.len(), 2, "one copy from each unit: {copies:?}");
    let mut credited: Vec<Vec<(u32, String)>> = copies.iter().map(|f| by_line(f)).collect();
    credited.sort();
    assert_eq!(credited, [vec![], vec![(shared, "LLR-ARM-SHARED".to_string())]]);
    for id in ["LLR-ARM-BODY", "LLR-ARM-SHARED"] {
        let n = note(id).unwrap_or_else(|| panic!("{id} not noted: {notes:?}"));
        assert!(n["why"].as_str().unwrap().contains("that the build compiled code from, but not into this function"), "{n}");
    }
    assert!(copy("arm_body_on")["compiledArms"].as_array().is_some_and(|a| a.iter().any(|x| x[0] == body - 1)), "{}", copy("arm_body_on"));
    // and a macro's `;`, and a macro's arguments, end a declaration as a
    // literal `;` does; a tag after a prototype's `;` is
    // the definition's, its name on the next line
    assert_eq!(tags(&ev, "after_macro_end"), none);
    assert_eq!(tags(&ev, "after_macro_decl"), none);
    assert_eq!(tags(&ev, "after_proto"), (vec!["LLR-AFTER-PROTO".into()], vec![], vec![]));
    // the re-review of b32b892: after a variable, and after a prototype's
    // attribute, too
    assert_eq!(tags(&ev, "after_macro_var"), none);
    assert_eq!(tags(&ev, "after_macro_attr"), none);
    // the re-review of 6d2f071: after a variable a macro ends, the macro
    // taking the function's type with it
    assert_eq!(tags(&ev, "after_macro_type"), none);
    for id in ["LLR-MACRO-END", "LLR-MACRO-DECL", "LLR-MACRO-VAR", "LLR-MACRO-ATTR", "LLR-MACRO-TYPE"] {
        assert!(!ids.iter().any(|i| i == id), "{id} credited: {ids:?}");
    }

    // 7: a verifies tag keeps its role
    assert_eq!(tags(&ev, "checker"), (vec![], vec![], vec!["LLR-VERIFY".into()]));

    // 8: Allman, and a signature over two lines, headed alike; a prototype
    // ends the search
    assert_eq!(tags(&ev, "allman").0, ["LLR-ALLMAN"]);
    assert_eq!(tags(&ev, "multi").0, ["LLR-MULTI"]);
    assert_eq!(tags(&ev, "proto"), none);

    // 9: a byte-order mark, CRLF and no final newline change nothing; the
    // 31st line above is out of reach either way
    assert_eq!(tags(&ev, "bom_fn").0, ["LLR-BOM"]);
    assert_eq!(tags(&ev, "far_fn"), none);

    // 6, the other way: the same source with LIMIT defined
    let on_path = d.join("limit-on.json");
    let (c, e) = ingest(&r, "build/limit-on", false, &[], &on_path);
    assert_eq!(c, Some(0), "{e}");
    let on = load(&on_path);
    assert_eq!(tags(&on, "step").1, [(line_of(&r, "LLR-LIMIT"), "LLR-LIMIT".to_string())]);
    assert!(!on["tagNotes"].as_array().unwrap().iter().any(|n| n["requirement"] == "LLR-LIMIT"));
}

/// The document as the audit's: each requirement, and what the claims
/// check must make of it.
fn document(dir: &Path, name: &str, reqs: &[(&str, &[&str], &[&str])]) -> PathBuf {
    let mut y = String::from("requirements:\n");
    for (id, code, tests) in reqs {
        y.push_str(&format!("  - id: {id}\n    text: A statement.\n    type: low-level\n    status: implemented\n    traceability:\n"));
        let list = |v: &[&str]| v.iter().map(|c| format!("\n        - \"{c}\"")).collect::<String>();
        if !code.is_empty() {
            y.push_str(&format!("      code:{}\n", list(code)));
        }
        if !tests.is_empty() {
            y.push_str(&format!("      tests:{}\n", list(tests)));
        }
    }
    // named apart from any evidence a test writes beside it, which a
    // document of the same name would overwrite (the re-review of 9ebce70)
    let yaml = dir.join(format!("{name}.requirements.yaml"));
    std::fs::write(&yaml, y).unwrap();
    let out = dir.join(format!("{name}.requirements.json"));
    let (c, _, e) = bf(&["requirements", yaml.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    assert_eq!(c, Some(0), "{e}");
    out
}

fn claims(ev: &Path, doc: &Path) -> (Option<i32>, Value, String) {
    let (c, out, err) = bf(&["claims", ev.to_str().unwrap(), "--requirements", doc.to_str().unwrap(), "--json"]);
    (c, serde_json::from_str(&out).unwrap_or_else(|e| panic!("claims wrote no report ({e}), exit {c:?}: {out}\nstderr: {err}")), err)
}

/// The kinds of finding the report gives `id`, disagreements then claims
/// not checked.
fn findings(rep: &Value, id: &str) -> (Vec<String>, Vec<String>) {
    let of = |k: &str| rep[k].as_array().unwrap().iter().filter(|d| d["requirement"] == id).map(|d| d["kind"].as_str().unwrap().to_string()).collect();
    (of("disagreements"), of("notChecked"))
}

fn said(rep: &Value, id: &str, kind: &str) -> String {
    rep["disagreements"].as_array().unwrap().iter().find(|d| d["requirement"] == id && d["kind"] == kind).map(|d| d["measured"].as_str().unwrap().to_string()).unwrap_or_default()
}

fn agreed(rep: &Value) -> Vec<String> {
    rep["agreed"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect()
}

#[test]
fn claims_on_the_compiled_cases_give_no_false_agreement() {
    let Some(r) = root() else { return };
    let d = butterfly_testsupport::scratch_dir("tag-audit-claims");
    let ev_path = d.join("evidence.json");
    let (c, e) = ingest(&r, "build", true, &[], &ev_path);
    assert_eq!(c, Some(0), "{e}");
    let ev = load(&ev_path);
    let recorded = |suffix: &str| ev["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap()).find(|p| p.ends_with(suffix)).unwrap().to_string();
    let exact = format!("{}::multi", recorded("src/tags.c"));

    let doc = document(
        &d,
        "audit",
        &[
            ("LLR-NEVER", &["src/tags.c::never_called"], &["t_called"]),
            ("LLR-REAL", &["src/tags.c::decoy"], &["t_decoy"]),
            ("LLR-STRING", &["src/tags.c::decoy"], &[]),
            ("LLR-MACROSTRING", &["src/tags.c::macro_user"], &[]),
            ("LLR-DEAD", &["src/tags.c::innocent"], &[]),
            ("LLR-VERIFY", &["src/tags.c::checker"], &[]),
            ("LLR-GUARD", &["guard.c::guard"], &[]),
            ("LLR-ALLMAN", &["/src/tags.c::allman"], &[]),
            ("LLR-MULTI", &[exact.as_str()], &[]),
            ("LLR-OPEN", &["src/tags.c::sensor"], &["t_sensor_normal"]),
            ("LLR-PROTO-SAME", &["src/tags.c::beside"], &[]),
            ("LLR-DEAD-COMMENT", &["src/tags.c::after_dead"], &[]),
            ("LLR-OWN-PARAM", &["src/tags.c::own_param"], &[]),
            ("LLR-ELSE-LIVE", &["src/tags.c::else_live"], &[]),
            ("LLR-MACRO-END", &["src/tags.c::after_macro_end"], &[]),
            ("LLR-MACRO-DECL", &["src/tags.c::after_macro_decl"], &[]),
            ("LLR-AFTER-PROTO", &["src/tags.c::after_proto"], &[]),
            ("LLR-MACRO-VAR", &["src/tags.c::after_macro_var"], &[]),
            ("LLR-MACRO-ATTR", &["src/tags.c::after_macro_attr"], &[]),
            ("LLR-MACRO-TYPE", &["src/tags.c::after_macro_type"], &[]),
            ("LLR-ARM-BODY", &["inc/arms.h::arm_body_on"], &[]),
            ("LLR-ARM-SHARED", &["inc/arms.h::arm_body_shared"], &[]),
        ],
    );
    let (code, rep, err) = claims(&ev_path, &doc);
    assert_eq!(code, Some(3), "the disagreements fail the gate: {err}");

    // 1: the test entered `called`, never `never_called`: the line they
    // share is no reach of LLR-NEVER
    assert_eq!(findings(&rep, "LLR-NEVER").0, ["test-does-not-reach"]);
    assert!(said(&rep, "LLR-NEVER", "test-does-not-reach").contains("never entered the function"), "{rep:#}");
    // 4: the string's tag is none, the comment's is one
    assert_eq!(findings(&rep, "LLR-STRING").0, ["claimed-not-tagged"]);
    assert_eq!(findings(&rep, "LLR-MACROSTRING").0, ["claimed-not-tagged"]);
    // 6: the compiled-out tag is said, and credits nothing
    assert_eq!(findings(&rep, "LLR-DEAD").0, ["claimed-not-tagged"]);
    assert!(said(&rep, "LLR-DEAD", "claimed-not-tagged").contains("counts for nothing: it is in an arm of a conditional group"), "{rep:#}");
    // 7: a verifies tag corroborates no implementation
    assert_eq!(findings(&rep, "LLR-VERIFY").0, ["claimed-not-tagged"]);
    assert!(said(&rep, "LLR-VERIFY", "claimed-not-tagged").contains("cites it in a verifies tag, which implements nothing"), "{rep:#}");
    // 3: `guard.c` ends two files' paths: ambiguous, both named -- though
    // LLVM's export may hold only one `guard` (the audit's LLVM note)
    assert_eq!(findings(&rep, "LLR-GUARD").0[0], "code-ambiguous");
    let amb = said(&rep, "LLR-GUARD", "code-ambiguous");
    assert!(amb.contains("left/guard.c") && amb.contains("right/guard.c"), "{amb}");
    // 2: an absolute path names one file, exactly; the recorded one agrees
    assert_eq!(findings(&rep, "LLR-ALLMAN").0[0], "code-not-found");
    assert!(said(&rep, "LLR-ALLMAN", "code-not-found").contains(&recorded("src/tags.c")), "{rep:#}");
    // re-review 5 and 6: the prototype's tag and the compiled-out one are
    // no implementation of the function beside or below them
    assert_eq!(findings(&rep, "LLR-PROTO-SAME").0, ["claimed-not-tagged"]);
    assert_eq!(findings(&rep, "LLR-DEAD-COMMENT").0, ["claimed-not-tagged"]);
    assert!(said(&rep, "LLR-DEAD-COMMENT", "claimed-not-tagged").contains("counts for nothing: it is in an arm of a conditional group"), "{rep:#}");

    let ok = agreed(&rep);
    for id in ["LLR-REAL", "LLR-MULTI", "LLR-OPEN", "LLR-OWN-PARAM", "LLR-ELSE-LIVE", "LLR-AFTER-PROTO", "LLR-ARM-BODY"] {
        assert!(ok.iter().any(|a| a == id), "{id} not agreed: {rep:#}");
    }
    // LLR-OPEN agrees on line reach: the tag claims the opening line, which
    // the normal path runs too. That a test reached a line is not that it
    // took the branch on it; the branch is the branch coverage's to show.
    for id in [
        "LLR-NEVER",
        "LLR-STRING",
        "LLR-MACROSTRING",
        "LLR-DEAD",
        "LLR-VERIFY",
        "LLR-GUARD",
        "LLR-ALLMAN",
        "LLR-PROTO-SAME",
        "LLR-DEAD-COMMENT",
        "LLR-MACRO-END",
        "LLR-MACRO-DECL",
        "LLR-MACRO-VAR",
        "LLR-MACRO-ATTR",
        "LLR-MACRO-TYPE",
        "LLR-ARM-SHARED",
    ] {
        assert!(!ok.iter().any(|a| a == id), "{id} agreed: {rep:#}");
    }

    // the re-review of b32b892: of the two copies the claim names, one was
    // compiled without the tag's arm
    assert_eq!(findings(&rep, "LLR-ARM-SHARED").0, ["claimed-not-tagged"], "{rep:#}");

    // 7, of the past: the same evidence as an older ingest wrote it, naming
    // no reader. What rests on its tags is not checked, and never agreed;
    // the report says why
    let mut old = ev.clone();
    old["provenance"].as_object_mut().unwrap().remove("tagReader");
    let old_path = d.join("older.json");
    std::fs::write(&old_path, serde_json::to_string(&old).unwrap()).unwrap();
    let (_, rep, err) = claims(&old_path, &doc);
    for id in ["LLR-REAL", "LLR-MULTI", "LLR-OPEN"] {
        assert!(!agreed(&rep).iter().any(|a| a == id), "{id} agreed on an older ingest's tags: {rep:#}");
        assert!(findings(&rep, id).1.iter().any(|k| k == "tags-from-older-ingest"), "{id}: {rep:#}");
    }
    // the evidence as an earlier version of this reader wrote it (2a0027f
    // and 9ebce70 both wrote 2), and as a reader newer than this build
    // would: neither's tags are agreed with until ingest runs again
    for (reader, kind) in [(2, "tags-from-older-ingest"), (butterfly_model::TAG_READER - 1, "tags-from-older-ingest"), (butterfly_model::TAG_READER + 1, "tags-from-newer-ingest")]
    {
        let mut other = ev.clone();
        other["provenance"]["tagReader"] = serde_json::json!(reader);
        let path = d.join(format!("reader-{reader}.json"));
        std::fs::write(&path, serde_json::to_string(&other).unwrap()).unwrap();
        let (_, rep, _) = claims(&path, &doc);
        for id in ["LLR-REAL", "LLR-MULTI", "LLR-OPEN"] {
            assert!(!agreed(&rep).iter().any(|a| a == id), "{id} agreed on reader {reader}'s tags: {rep:#}");
            assert!(findings(&rep, id).1.iter().any(|k| k == kind), "{id}, reader {reader}: {rep:#}");
        }
    }
    assert!(err.contains("note       code claims, and whether a test reached the code a requirement claims, were not checked"), "{err}");
    let html = d.join("older.html");
    let (c, _, e) = bf(&["report", old_path.to_str().unwrap(), "-o", html.to_str().unwrap()]);
    assert_eq!(c, Some(0), "{e}");
    let page = std::fs::read_to_string(&html).unwrap();
    assert!(page.contains("read by an older ingest, which kept no tag&#39;s role"), "the report says it");
    // and its function table says a verifies tag for what it is
    assert!(page.contains("<td class=mono>verifies LLR-VERIFY</td>"), "the report names the verifies tag");

    // the re-review of b32b892: the copy compiled without the body's arm
    // implements nothing by its tag
    let off = document(&d, "off", &[("LLR-ARM-BODY", &["inc/arms.h::arm_body_off"], &[])]);
    let (code, rep, _) = claims(&ev_path, &off);
    assert_eq!(code, Some(3), "{rep:#}");
    let kinds = findings(&rep, "LLR-ARM-BODY").0;
    assert!(kinds.iter().any(|k| k == "claimed-not-tagged") && !agreed(&rep).iter().any(|a| a == "LLR-ARM-BODY"), "{rep:#}");

    // 3, resolved: each file named in full
    let left_only = document(&d, "left", &[("LLR-GUARD", &["src/left/guard.c::guard"], &[])]);
    let (_, rep, _) = claims(&ev_path, &left_only);
    assert_eq!(findings(&rep, "LLR-GUARD"), (vec![], vec![]));
    assert_eq!(agreed(&rep), ["LLR-GUARD"]);
    let right_has_guard =
        ev["functions"].as_array().unwrap().iter().any(|f| {
            f["name"].as_str().unwrap().ends_with("guard") && recorded("src/right/guard.c") == ev["files"][f["fileId"].as_u64().unwrap() as usize]["path"].as_str().unwrap()
        });
    let both = document(&d, "both", &[("LLR-GUARD", &["src/left/guard.c::guard", "src/right/guard.c::guard"], &[])]);
    let (_, rep, _) = claims(&ev_path, &both);
    if right_has_guard {
        assert_eq!(agreed(&rep), ["LLR-GUARD"], "{rep:#}");
    } else {
        // LLVM gave the two statics one profile name and kept one: the
        // export has no `guard` in right/guard.c to resolve to
        assert_eq!(findings(&rep, "LLR-GUARD").0, ["code-not-found"], "{rep:#}");
    }
}

/// The tag review of 5c91c6e: once tag attribution changed again, a saved
/// reader-6 false credit is one of the compatibility checks. Evidence reader
/// 6 wrote (tests/fixtures/tag-reader-6) credits `innocent` with a tag the
/// preprocessor gives to `unrelated`, through a macro the file defined empty
/// and a header it includes defined again. It agrees with nothing; ingest run
/// again on the same export gives the tag to no function, and the claim on
/// `innocent` disagrees. Paths in it are POSIX.
#[cfg(unix)]
#[test]
fn a_saved_reader_6_false_credit_agrees_with_nothing() {
    let fx = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tag-reader-6");
    let d = butterfly_testsupport::scratch_dir("tag-reader-6");
    std::fs::create_dir_all(d.join("src")).unwrap();
    for f in ["src/sensor.c", "src/decl_attr.h"] {
        std::fs::copy(fx.join(f), d.join(f)).unwrap();
    }
    let root = d.to_str().unwrap();
    for f in ["reader-6-evidence.json", "coverage.json"] {
        std::fs::write(d.join(f), std::fs::read_to_string(fx.join(f)).unwrap().replace("@ROOT@", root)).unwrap();
    }
    let saved = d.join("reader-6-evidence.json");
    let ev = load(&saved);
    assert_eq!(ev["provenance"]["tagReader"], 6);
    assert_eq!(tags(&ev, "innocent").0, ["LLR-CHECK"], "the false credit reader 6 saved");
    let doc = document(&d, "reader-6", &[("LLR-CHECK", &["src/sensor.c::innocent"], &[])]);
    let (_, rep, _) = claims(&saved, &doc);
    assert!(agreed(&rep).is_empty(), "{rep:#}");
    assert!(findings(&rep, "LLR-CHECK").1.iter().any(|k| k == "tags-from-older-ingest"), "{rep:#}");

    // the same export, read by this reader
    let fresh = d.join("fresh.json");
    let (c, _, e) = bf(&["ingest", "--coverage", d.join("coverage.json").to_str().unwrap(), "--source-root", root, "-o", fresh.to_str().unwrap()]);
    assert_eq!(c, Some(0), "{e}");
    let ev = load(&fresh);
    assert_eq!(ev["provenance"]["tagReader"], butterfly_model::TAG_READER);
    assert!(!every_id(&ev).iter().any(|i| i == "LLR-CHECK"), "{ev:#}");
    let (c, rep, _) = claims(&fresh, &doc);
    assert_eq!(c, Some(3), "{rep:#}");
    assert!(agreed(&rep).is_empty() && findings(&rep, "LLR-CHECK").0.iter().any(|k| k == "claimed-not-tagged"), "{rep:#}");
}

/// The tag reviews of f297895 and b2f48a8: a saved false credit from each
/// of their P1 cases, by the reader each review found it in
/// (tests/fixtures/tag-reader-7 through tag-reader-10), is a compatibility check.
/// In reader 7's `inline/` the file defines the keyword `inline` to end the
/// declaration before the function's, and in `depth/` a macro 18 aliases
/// deep does; in reader 8's `include/` a header the file includes redefines
/// `inline` so, and in `paste/` `unsigned ## long` pastes a macro that
/// does. Reader 9 missed a macro spelling the compiled name, a discarded
/// variadic argument and a paste using trigraphs. Reader 10 missed
/// the arguments of a macro produced by a call. Reader 11's `block/`
/// (GCC 16) has the tag in the body of an unused `static inline` function
/// on `innocent`'s line, which GCC records nothing for. Each reader gave
/// innocent the tag. The saved evidence agrees with nothing, and the
/// report says its tags are an
/// earlier reader's; trace, which reads the tags again from the text the
/// evidence holds, credits no function with it; and ingest run again on
/// the same export gives the tag to none. Paths in it are POSIX.
#[cfg(unix)]
#[test]
fn a_saved_earlier_reader_false_credit_agrees_with_nothing_and_trace_credits_nothing() {
    for (reader, name) in [(7, "inline"), (7, "depth"), (8, "include"), (8, "paste"), (9, "name"), (9, "discard"), (9, "trigraph"), (10, "chain"), (11, "block")] {
        let case = format!("reader {reader} {name}");
        let fx = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/tag-reader-{reader}/{name}"));
        let d = butterfly_testsupport::scratch_dir(&format!("tag-reader-{reader}-{name}"));
        std::fs::create_dir_all(d.join("src")).unwrap();
        for f in std::fs::read_dir(fx.join("src")).unwrap() {
            let f = f.unwrap().path();
            std::fs::copy(&f, d.join("src").join(f.file_name().unwrap())).unwrap();
        }
        let root = d.to_str().unwrap();
        let evidence = format!("reader-{reader}-evidence.json");
        for f in [evidence.as_str(), "coverage.json"] {
            std::fs::write(d.join(f), std::fs::read_to_string(fx.join(f)).unwrap().replace("@ROOT@", root)).unwrap();
        }
        let saved = d.join(&evidence);
        let ev = load(&saved);
        assert_eq!(ev["provenance"]["tagReader"], reader, "{case}");
        assert_eq!(tags(&ev, "innocent").0, ["LLR-CHECK"], "{case}: the false credit the reader saved");
        let doc = document(&d, &format!("reader-{reader}"), &[("LLR-CHECK", &["src/sensor.c::innocent"], &[])]);
        // not agreed: the claim is not checked, which claims says, exiting 0
        // with no disagreement to report (#233)
        let (c, rep, err) = claims(&saved, &doc);
        assert!(agreed(&rep).is_empty(), "{case}: {rep:#}");
        assert!(findings(&rep, "LLR-CHECK").1.iter().any(|k| k == "tags-from-older-ingest"), "{case}: {rep:#}");
        assert_eq!(c, Some(0), "{case}: {rep:#}");
        assert!(err.contains("claim(s) went unchecked, so this is not agreement everywhere the document speaks"), "{case}: {err}");
        let html = d.join("saved.html");
        let (c, _, e) = bf(&["report", saved.to_str().unwrap(), "-o", html.to_str().unwrap()]);
        assert_eq!(c, Some(0), "{case}: {e}");
        assert!(std::fs::read_to_string(&html).unwrap().contains("read by an earlier version of ingest&#39;s tag reader"), "{case}: the report says it");

        // trace, over the saved evidence: no function is credited
        std::fs::write(d.join("records.yaml"), "requirements:\n  - id: LLR-CHECK\n    type: low-level\n    status: implemented\n    text: A statement.\n").unwrap();
        let cfg = d.join("butterfly.toml");
        std::fs::write(&cfg, "[trace]\nlevel = \"C\"\nsource_root = \".\"\n[trace.files]\nrequirements = [\"records.yaml\"]\n").unwrap();
        let (c, out, err) = bf(&["trace", "check", "--config", cfg.to_str().unwrap(), "--evidence", saved.to_str().unwrap(), "--json"]);
        assert!(matches!(c, Some(0) | Some(3)), "{case}: trace check: {c:?}\n{err}");
        let t: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{case}: {e}: {out}\n{err}"));
        // no edge at all where no tag is placed
        let edges = t["edges"].as_array().cloned().unwrap_or_default();
        let credited: Vec<&Value> = edges.iter().filter(|e| e["source"]["kind"] == "tag" && e["requirement"] == "LLR-CHECK" && e.get("no_credit").is_none()).collect();
        assert!(credited.is_empty(), "{case}: trace credits the saved tag: {credited:#?}");
        let said: Vec<&str> = t["findings"].as_array().unwrap().iter().filter(|f| f["code"] == "TR-U-03").filter_map(|f| f["message"].as_str()).collect();
        assert!(said.iter().any(|m| m.contains("2 of 2 analysed functions implement no requirement")), "{case}: {said:?}");

        // the same export, read by this reader
        let fresh = d.join("fresh.json");
        let (c, _, e) = bf(&["ingest", "--coverage", d.join("coverage.json").to_str().unwrap(), "--source-root", root, "-o", fresh.to_str().unwrap()]);
        assert_eq!(c, Some(0), "{case}: {e}");
        let ev = load(&fresh);
        assert_eq!(ev["provenance"]["tagReader"], butterfly_model::TAG_READER);
        assert!(!every_id(&ev).iter().any(|i| i == "LLR-CHECK"), "{case}: {ev:#}");
        let (c, rep, _) = claims(&fresh, &doc);
        assert_eq!(c, Some(3), "{case}: {rep:#}");
        assert!(agreed(&rep).is_empty() && findings(&rep, "LLR-CHECK").0.iter().any(|k| k == "claimed-not-tagged"), "{case}: {rep:#}");
    }
}

/// The tag re-review of reader 11: `int innocent(int x) OPEN`, `OPEN` being
/// `{`, is a body Clang starts just after the macro's name. Reader 11 gave
/// the tag on the fault return inside it the whole of `innocent`, so a test
/// that never took that return agreed (tests/fixtures/tag-reader-11/brace,
/// an llvm-cov export that is also the one test `normal`'s, running
/// `innocent(42)`). The saved
/// evidence agrees with nothing; read again, the tag is that line's alone,
/// which the test did not reach.
#[cfg(unix)]
#[test]
fn a_saved_reader_11_body_tag_widened_by_a_macro_brace_is_its_line_when_read_again() {
    check_saved_body_tag(11, "brace", 4);
}

#[cfg(unix)]
#[test]
fn a_saved_reader_12_tag_after_alternative_closes_is_its_line_when_read_again() {
    check_saved_body_tag(12, "conditional", 8);
}

#[cfg(unix)]
fn check_saved_body_tag(reader: u32, case: &str, line: u32) {
    let fx = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/tag-reader-{reader}/{case}"));
    let label = format!("tag-reader-{reader}-{case}");
    let d = butterfly_testsupport::scratch_dir(&label);
    std::fs::create_dir_all(d.join("src")).unwrap();
    std::fs::create_dir_all(d.join("tests")).unwrap();
    std::fs::copy(fx.join("src/sensor.c"), d.join("src/sensor.c")).unwrap();
    let root = d.to_str().unwrap();
    let filename = format!("reader-{reader}-evidence.json");
    for f in [filename.as_str(), "coverage.json"] {
        std::fs::write(d.join(f), std::fs::read_to_string(fx.join(f)).unwrap().replace("@ROOT@", root)).unwrap();
    }
    // the export is the run of the one test
    std::fs::copy(d.join("coverage.json"), d.join("tests/normal.json")).unwrap();
    let saved = d.join(filename);
    let ev = load(&saved);
    assert_eq!(ev["provenance"]["tagReader"], reader);
    assert_eq!(tags(&ev, "innocent").0, ["LLR-CHECK"], "the widened credit reader {reader} saved");
    let doc = document(&d, &label, &[("LLR-CHECK", &["src/sensor.c::innocent"], &["normal"])]);
    let (c, rep, _) = claims(&saved, &doc);
    assert!(agreed(&rep).is_empty(), "{rep:#}");
    assert!(findings(&rep, "LLR-CHECK").1.iter().any(|k| k == "tags-from-older-ingest"), "{rep:#}");
    assert_eq!(c, Some(0), "{rep:#}");

    // Re-ingest the fault return, which `normal` never ran
    let fresh = d.join("fresh.json");
    let (c, _, e) = bf(&[
        "ingest",
        "--coverage",
        d.join("coverage.json").to_str().unwrap(),
        "--source-root",
        root,
        "--tests",
        d.join("tests").to_str().unwrap(),
        "-o",
        fresh.to_str().unwrap(),
    ]);
    assert_eq!(c, Some(0), "{e}");
    let ev = load(&fresh);
    assert_eq!(ev["provenance"]["tagReader"], butterfly_model::TAG_READER);
    assert_eq!(tags(&ev, "innocent"), (vec![], vec![(line, "LLR-CHECK".into())], vec![]));
    let (c, rep, _) = claims(&fresh, &doc);
    assert_eq!(c, Some(3), "{rep:#}");
    assert!(agreed(&rep).is_empty() && findings(&rep, "LLR-CHECK").0 == ["test-does-not-reach"], "{rep:#}");
}

/// Re-review 7: an implements pattern that takes the text of a verifies tag
/// credits nothing with it, on the coverage clang really writes: ingest
/// notes the tag with both patterns and keeps it as a verifies tag, and
/// `claims` agrees with no claim it would have borne out.
#[test]
fn an_implements_pattern_taking_a_verifies_tag_credits_nothing() {
    let Some(r) = root() else { return };
    let d = butterfly_testsupport::scratch_dir("tag-audit-roles");
    let cfg = d.join("roles.toml");
    std::fs::write(&cfg, "[requirements]\npatterns = ['@verifies\\s+(LLR-[A-Z]+)']\n").unwrap();
    let out = d.join("roles.json");
    let (c, e) = ingest(&r, "build", true, &["--config", cfg.to_str().unwrap()], &out);
    assert_eq!(c, Some(0), "{e}");
    let ev = load(&out);
    assert_eq!(tags(&ev, "checker"), (vec![], vec![], vec!["LLR-VERIFY".into()]));
    let notes = ev["tagNotes"].as_array().unwrap();
    let n = notes.iter().find(|n| n["requirement"] == "LLR-VERIFY").unwrap_or_else(|| panic!("not noted: {notes:?}"));
    assert_eq!(n["role"], "implements");
    assert!(n["why"].as_str().unwrap().contains(r"the implements pattern `@verifies\s+(LLR-[A-Z]+)` and the verifies pattern"), "{n}");
    let doc = document(&d, "roles", &[("LLR-VERIFY", &["src/tags.c::checker"], &[])]);
    let (code, rep, err) = claims(&out, &doc);
    assert_eq!(code, Some(3), "{err}");
    assert_eq!(findings(&rep, "LLR-VERIFY").0, ["claimed-not-tagged"]);
    assert!(said(&rep, "LLR-VERIFY", "claimed-not-tagged").contains("both match it"), "{rep:#}");
    assert!(agreed(&rep).is_empty(), "{rep:#}");
}

/// 10: a misspelt scope is refused before evidence is written; each valid
/// one is read, and one that widens a tag says so in the evidence and in
/// the claims it decides.
#[test]
fn the_scope_is_checked_and_a_widening_one_is_said() {
    let Some(r) = root() else { return };
    let d = butterfly_testsupport::scratch_dir("tag-audit-scope");
    let doc = document(&d, "open", &[("LLR-OPEN", &["src/tags.c::sensor"], &["t_sensor_normal"])]);
    for scope in ["hedaer", "header", "body", "both"] {
        let cfg = d.join(format!("{scope}.toml"));
        std::fs::write(&cfg, format!("[requirements]\nscope = \"{scope}\"\n")).unwrap();
        let out = d.join(format!("{scope}.json"));
        let (c, e) = ingest(&r, "build", true, &["--config", cfg.to_str().unwrap()], &out);
        if scope == "hedaer" {
            assert_ne!(c, Some(0));
            assert!(e.contains("[requirements] scope \"hedaer\" is none of"), "{e}");
            assert!(!out.exists(), "no evidence is written");
            continue;
        }
        assert_eq!(c, Some(0), "{scope}: {e}");
        let ev = load(&out);
        let caveat = ev["provenance"]["caveats"].as_array().unwrap().iter().any(|c| c.as_str().unwrap().contains(&format!("scope = \"{scope}\"")));
        assert_eq!(caveat, scope != "header", "{scope}");
        let (whole, by_line, _) = tags(&ev, "sensor");
        assert_eq!(whole.contains(&"LLR-OPEN".to_string()), scope != "header", "{scope}: {whole:?}");
        assert_eq!(by_line.len(), 1, "{scope}: the line is kept");
        // a header tag is read under header and both, not body
        assert_eq!(tags(&ev, "allman").0.len(), usize::from(scope != "body"), "{scope}");
        let (_, rep, err) = claims(&out, &doc);
        let noted = rep["notes"].as_array().into_iter().flatten().any(|n| n.as_str().unwrap().contains("does not show it reached the tagged line"));
        assert_eq!(noted, scope != "header", "{scope}: {rep:#}");
        assert_eq!(err.contains(&format!("note       the tags were read with [requirements] scope = \"{scope}\"")), scope != "header", "{scope}: {err}");
    }
}

/// The tag re-review of 6d2f071, P2: the evidence of one header two units
/// compile with opposite arms is written and opened again, by `claims` and
/// by `trace`. Its copies' own lines hold the arm each was compiled with,
/// the file's lines neither (llvm-cov shows no code on a line any copy
/// skipped), which the evidence's reader takes for what it is, not for a
/// count exceeding the file's. The copy compiled with the arm keeps its
/// tag, the copy without has none, and a claim naming both disagrees in
/// claims; trace, which reads the two copies as one place, credits the tag
/// to neither, saying why.
#[test]
fn a_shared_headers_copies_are_written_and_opened_again() {
    let Some(r) = root() else { return };
    let d = butterfly_testsupport::scratch_dir("tag-audit-reopen").canonicalize().unwrap();
    let ev_path = d.join("evidence.json");
    let (c, e) = ingest(&r, "build", true, &[], &ev_path);
    assert_eq!(c, Some(0), "{e}");
    // read back by the evidence's own reader, as every command opens it
    let text = std::fs::read_to_string(&ev_path).unwrap();
    let ev: butterfly_model::Evidence = serde_json::from_str(&text).unwrap();
    ev.validate().unwrap_or_else(|e| panic!("the evidence ingest wrote does not load again: {e}"));
    ev.check_summary_derivation().unwrap_or_else(|e| panic!("the evidence ingest wrote does not load again: {e}"));
    let copies: Vec<&butterfly_model::Function> = ev.functions.iter().filter(|f| f.name.ends_with("arm_body_shared")).collect();
    assert_eq!(copies.len(), 2, "{copies:?}");
    let mut tagged: Vec<usize> = copies.iter().map(|f| f.line_requirements.values().flatten().filter(|r| *r == "LLR-ARM-SHARED").count()).collect();
    tagged.sort();
    assert_eq!(tagged, [0, 1], "the copy compiled with the arm keeps its tag, the other has none");

    let doc = document(&d, "shared", &[("LLR-ARM-SHARED", &["inc/arms.h::arm_body_shared"], &[]), ("LLR-ARM-BODY", &["inc/arms.h::arm_body_on"], &[])]);
    let (code, rep, err) = claims(&ev_path, &doc);
    assert_eq!(code, Some(3), "{rep:#}\n{err}");
    assert_eq!(findings(&rep, "LLR-ARM-SHARED").0, ["claimed-not-tagged"], "{rep:#}");
    assert_eq!(agreed(&rep), ["LLR-ARM-BODY"], "{rep:#}");

    // trace, its records and configuration in the scratch directory, its
    // source root the example's: written relative, as [trace] asks
    let names = |p: &Path| -> Vec<String> { p.components().filter(|c| matches!(c, Component::Normal(_))).map(|c| c.as_os_str().to_str().unwrap().to_string()).collect() };
    let (up, rel) = ("../".repeat(names(&d).len()), names(&r).join("/"));
    std::fs::write(
        d.join("records.yaml"),
        "requirements:\n  - id: LLR-ARM-SHARED\n    type: low-level\n    status: implemented\n    text: A statement.\n  - id: LLR-ARM-BODY\n    type: low-level\n    status: implemented\n    text: A statement.\n",
    )
    .unwrap();
    let cfg = d.join("butterfly.toml");
    std::fs::write(&cfg, format!("[trace]\nlevel = \"C\"\nsource_root = \"{up}{rel}\"\n[trace.files]\nrequirements = [\"records.yaml\"]\n")).unwrap();
    let (c, out, err) = bf(&["trace", "check", "--config", cfg.to_str().unwrap(), "--evidence", ev_path.to_str().unwrap(), "--json"]);
    assert!(matches!(c, Some(0) | Some(3)), "trace check: {c:?}\n{err}");
    let t: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}\n{err}"));
    let edges = |id: &str| -> Vec<Value> { t["edges"].as_array().unwrap().iter().filter(|e| e["source"]["kind"] == "tag" && e["requirement"] == id).cloned().collect() };
    // the places each tag credits, and why each other place it is on is not
    let split = |id: &str| -> (Vec<String>, Vec<String>) {
        let all = edges(id);
        assert!(!all.is_empty(), "{id} has no tag edge: {t:#}");
        let named = |e: &Value| e["resolution"]["place"]["function"].as_str().unwrap_or_else(|| panic!("{id}: {e:#}")).to_string();
        let credited = all.iter().filter(|e| e.get("no_credit").is_none()).map(named).collect();
        let withheld = all.iter().filter_map(|e| e.get("no_credit")).map(|w| w.as_str().unwrap().to_string()).collect();
        (credited, withheld)
    };
    let (credited, withheld) = split("LLR-ARM-BODY");
    assert!(credited.len() == 1 && credited[0].ends_with("arm_body_on"), "the copy compiled with the arm keeps its tag: {credited:?} {withheld:?}");
    let (credited, withheld) = split("LLR-ARM-SHARED");
    assert!(credited.is_empty(), "credited though one copy was compiled without the arm: {credited:?}");
    assert!(withheld.iter().any(|w| w.contains("that the build compiled code from, but not into this function")), "{withheld:?}");
}

// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `butterfly trace build`, `trace export` and `check --trace` from the
//! command line (trace design draft 3, §9), over the complete trace fixture
//! checked against examples/c-per-test's evidence.
//!
//! Runs only when that example has been built.

use std::path::{Path, PathBuf};
use std::process::Command;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn bf(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_butterfly")).current_dir(dir).args(args).output().expect("run");
    (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

fn relative_to(from: &Path, to: &Path) -> String {
    let (from, to) = (from.canonicalize().unwrap(), to.canonicalize().unwrap());
    let up = from.components().count() - 1;
    format!("{}{}", "../".repeat(up), to.strip_prefix("/").unwrap().display())
}

/// A project that passes under development: the complete fixture's records,
/// copied so a test may edit them, checked against the example's evidence
/// (claims only; its tags cite IDs this record set does not hold).
fn passing_project() -> Option<PathBuf> {
    let ex = repo().join("examples/c-per-test");
    if !ex.join("build/coverage.json").exists() {
        butterfly_testsupport::fixture_missing("run examples/c-per-test/build.sh first");
        return None;
    }
    let d = butterfly_testsupport::scratch_dir("trace-sidecar");
    for f in ["requirements.yaml", "cases.yaml", "procedures.yaml"] {
        std::fs::copy(repo().join("crates/trace/tests/fixtures/trace-complete").join(f), d.join(f)).unwrap();
    }
    let (c, _, e) = bf(&d, &["ingest", ex.join("build").to_str().unwrap(), "--source-root", ex.to_str().unwrap(), "-o", "evidence.json"]);
    assert_eq!(c, Some(0), "{e}");
    std::fs::write(
        d.join("butterfly.toml"),
        format!(
            "[trace]\nlevel = \"C\"\nsource_root = \"{}\"\nexclude = [\"src/tests.c\"]\n\n[trace.tags]\nimplements = []\nverifies = []\n\n\
             [trace.files]\nrequirements = [\"requirements.yaml\"]\ncases = [\"cases.yaml\"]\nprocedures = [\"procedures.yaml\"]\n",
            relative_to(&d, &ex)
        ),
    )
    .unwrap();
    Some(d)
}

fn edit(path: &Path) {
    let s = std::fs::read_to_string(path).unwrap();
    std::fs::write(path, s.replacen("pass_criteria: the result equals the expected value exactly", "pass_criteria: the result equals the expected value", 1)).unwrap();
}

#[test]
fn a_sidecar_is_built_exported_and_refused_once_an_input_changes() {
    let Some(d) = passing_project() else { return };
    let (c, _, e) = bf(&d, &["trace", "build", "--evidence", "evidence.json"]);
    assert_eq!(c, Some(0), "{e}");
    assert!(e.contains("wrote trace.json") && e.contains("the check passes under development"), "{e}");
    let side: serde_json::Value = serde_json::from_slice(&std::fs::read(d.join("trace.json")).unwrap()).unwrap();
    assert_eq!(side["schema"], "butterfly-trace/1");
    assert_eq!(side["profile"], "development");
    assert!(side["tool"].as_str().unwrap().starts_with("butterfly "), "{}", side["tool"]);

    // current: every format is written
    for (format, out) in [("csv", "trace.csv"), ("json", "export.json"), ("html", "trace.html")] {
        let (c, _, e) = bf(&d, &["trace", "export", "--trace", "trace.json", "--evidence", "evidence.json", "--format", format, "-o", out]);
        assert_eq!(c, Some(0), "{format}: {e}");
    }
    let csv = std::fs::read_to_string(d.join("trace.csv")).unwrap();
    assert!(csv.contains("implements,LLR-LIM-001,LLR,src/limits.c::clamp_alt,code,claim src/limits.c::clamp_alt,resolved,"), "{csv}");
    let export: serde_json::Value = serde_json::from_slice(&std::fs::read(d.join("export.json")).unwrap()).unwrap();
    assert_eq!(export["schema"], "butterfly-trace-export/1");
    assert_eq!(export["verdict"]["exit"], 0);
    let html = std::fs::read_to_string(d.join("trace.html")).unwrap();
    assert!(html.starts_with("<!doctype html>") && html.contains("LLR-LIM-001") && !html.contains("<script"));

    // one changed case: the sidecar is stale, and nothing is exported
    edit(&d.join("cases.yaml"));
    let (c, _, e) = bf(&d, &["trace", "export", "--trace", "trace.json", "--evidence", "evidence.json", "--format", "csv", "-o", "stale.csv"]);
    assert_eq!(c, Some(3), "{e}");
    assert!(e.contains("is stale, so it is not exported") && e.contains("cases.yaml changed since the trace was built"), "{e}");
    assert!(!d.join("stale.csv").exists(), "a stale sidecar writes nothing");
}

#[test]
fn check_gates_on_a_sidecar_only_when_given_one() {
    let Some(d) = passing_project() else { return };
    let (c, _, e) = bf(&d, &["trace", "build", "--evidence", "evidence.json"]);
    assert_eq!(c, Some(0), "{e}");

    // current and passing
    let (c, _, e) = bf(&d, &["check", "evidence.json", "--trace", "trace.json"]);
    assert_eq!(c, Some(0), "{e}");
    assert!(e.contains("trace    current; passes under development"), "{e}");
    assert!(!e.contains("nothing is gated"), "--trace is a gate: {e}");

    // stale: a breach under development too -- this is a gate, and a stale
    // trace has no verdict to pass on
    edit(&d.join("cases.yaml"));
    let (c, out, e) = bf(&d, &["check", "evidence.json", "--trace", "trace.json", "--json"]);
    assert_eq!(c, Some(3), "{e}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["passed"], false, "{out}");
    assert!(v["breaches"][0]["message"].as_str().unwrap().contains("is stale: cases.yaml changed"), "{out}");

    // under release: the same sidecar, rebuilt, is current and fails (no
    // results yet), and once stale it is a breach
    let (c, _, e) = bf(&d, &["trace", "build", "--evidence", "evidence.json", "--profile", "release"]);
    assert_eq!(c, Some(0), "{e}");
    let (c, out, e) = bf(&d, &["check", "evidence.json", "--trace", "trace.json", "--trace-profile", "release", "--json"]);
    assert_eq!(c, Some(3), "{e}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["breaches"][0]["kind"], "trace");
    assert!(v["breaches"][0]["message"].as_str().unwrap().starts_with("the trace fails under release"), "{out}");
    // a comment is still a change to the file the trace was built from
    std::fs::write(d.join("procedures.yaml"), std::fs::read_to_string(d.join("procedures.yaml")).unwrap() + "\n# edited\n").unwrap();
    let (c, _, e) = bf(&d, &["check", "evidence.json", "--trace", "trace.json", "--trace-profile", "release"]);
    assert_eq!(c, Some(3), "{e}");
    assert!(e.contains("BREACH  trace") && e.contains("is stale: procedures.yaml changed"), "{e}");
}

#[test]
fn a_sidecar_built_for_one_variant_is_stale_beside_another() {
    let Some(d) = passing_project() else { return };
    let (c, _, e) = bf(&d, &["trace", "build", "--evidence", "evidence.json", "--variant", "O0"]);
    assert_eq!(c, Some(0), "{e}");
    let (c, _, e) = bf(&d, &["check", "evidence.json", "--trace", "trace.json", "--trace-variant", "O0"]);
    assert_eq!(c, Some(0), "{e}");
    let (_, _, e) = bf(&d, &["check", "evidence.json", "--trace", "trace.json", "--trace-variant", "O2"]);
    assert!(e.contains("built for variant \"O0\", and is used with variant \"O2\""), "{e}");
    let (c, _, e) = bf(&d, &["trace", "export", "--trace", "trace.json", "--evidence", "evidence.json", "--format", "csv"]);
    assert_eq!(c, Some(3), "no variant given is not variant O0: {e}");
}

#[test]
fn what_is_not_a_sidecar_is_refused_and_nothing_finds_one_by_itself() {
    let d = butterfly_testsupport::scratch_dir("trace-sidecar");
    std::fs::write(d.join("trace.json"), "{\"schema\": \"something-else/1\"}").unwrap();
    std::fs::write(d.join("evidence.json"), "{}").unwrap();
    let (c, _, e) = bf(&d, &["trace", "export", "--trace", "trace.json", "--evidence", "evidence.json", "--format", "json"]);
    assert_eq!(c, Some(1), "{e}");
    assert!(e.contains("not a trace sidecar") && e.contains("something-else/1"), "{e}");
    // --trace-variant means nothing without --trace
    let (c, _, e) = bf(&d, &["check", "evidence.json", "--trace-variant", "O0"]);
    assert_eq!(c, Some(2), "{e}");
    assert!(e.contains("--trace"), "{e}");
}

/// The sidecar at `d/trace.json`, edited by `f`.
fn edit_sidecar(d: &Path, f: impl Fn(&mut serde_json::Value)) {
    let mut side: serde_json::Value = serde_json::from_slice(&std::fs::read(d.join("trace.json")).unwrap()).unwrap();
    f(&mut side);
    std::fs::write(d.join("trace.json"), serde_json::to_string(&side).unwrap()).unwrap();
}

#[test]
fn nothing_a_sidecar_records_chooses_what_it_is_checked_against() {
    // the review of T2, (a): a failing release sidecar, its profile edited
    let Some(d) = passing_project() else { return };
    let (c, _, e) = bf(&d, &["trace", "build", "--evidence", "evidence.json", "--profile", "release"]);
    assert_eq!(c, Some(0), "{e}");
    edit_sidecar(&d, |s| s["profile"] = serde_json::json!("development"));
    let (c, out, e) = bf(&d, &["check", "evidence.json", "--trace", "trace.json", "--json"]);
    assert_eq!(c, Some(3), "{e}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["passed"], false);
    assert!(v["breaches"][0]["message"].as_str().unwrap().contains("is stale"), "{out}");

    // the configuration path it records is never read: pointed elsewhere, a
    // current sidecar is still checked against ./butterfly.toml
    let (c, _, e) = bf(&d, &["trace", "build", "--evidence", "evidence.json"]);
    assert_eq!(c, Some(0), "{e}");
    edit_sidecar(&d, |s| s["binding"]["config"]["path"] = serde_json::json!("/nonexistent/butterfly.toml"));
    let (c, _, e) = bf(&d, &["check", "evidence.json", "--trace", "trace.json"]);
    assert_eq!(c, Some(0), "{e}");
    assert!(e.contains("trace    current; passes under development"), "{e}");
}

#[test]
fn a_sidecar_written_by_hand_never_passes() {
    // the review of T2, (b): schema and profile, nothing else
    let Some(d) = passing_project() else { return };
    std::fs::write(
        d.join("trace.json"),
        r#"{"schema": "butterfly-trace/1", "tool": "x", "profile": "development",
            "binding": {"evidence": {"path": "", "sha256": "", "objects": [], "revision": null, "variant": null},
                        "config": {"path": "", "sha256": ""}, "inputs": []},
            "report": {}}"#,
    )
    .unwrap();
    let (c, out, e) = bf(&d, &["check", "evidence.json", "--trace", "trace.json", "--json"]);
    assert_eq!(c, Some(3), "{e}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["passed"], false, "{out}");
}

#[test]
fn a_copied_project_is_checked_against_its_own_records() {
    // the review of T2, (c): the copy's cases emptied, its trace.json the
    // original's
    let Some(d) = passing_project() else { return };
    let (c, _, e) = bf(&d, &["trace", "build", "--evidence", "evidence.json"]);
    assert_eq!(c, Some(0), "{e}");
    let copy = butterfly_testsupport::scratch_dir("trace-copy");
    for f in ["requirements.yaml", "cases.yaml", "procedures.yaml", "evidence.json", "trace.json"] {
        std::fs::copy(d.join(f), copy.join(f)).unwrap();
    }
    // the copy sits elsewhere: its source_root is written relative to it
    let toml = std::fs::read_to_string(d.join("butterfly.toml")).unwrap();
    let ex = repo().join("examples/c-per-test");
    let toml = toml.replace(&relative_to(&d, &ex), &relative_to(&copy, &ex));
    std::fs::write(copy.join("butterfly.toml"), toml).unwrap();
    std::fs::write(copy.join("cases.yaml"), "test_cases: []\n").unwrap();
    let (c, _, e) = bf(&copy, &["check", "evidence.json", "--trace", "trace.json"]);
    assert_eq!(c, Some(3), "{e}");
    assert!(e.contains("is stale") && e.contains("cases.yaml changed"), "{e}");
    let (c, _, e) = bf(&copy, &["trace", "export", "--trace", "trace.json", "--evidence", "evidence.json", "--format", "csv"]);
    assert_eq!(c, Some(3), "{e}");
}

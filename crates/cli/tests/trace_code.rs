// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `butterfly trace check --evidence` over a real build: examples/c-per-test,
//! whose llr.yaml claims code by `path::symbol`, whose source tags functions
//! with `@satisfies`, and two of whose tags deliberately cite IDs the YAML
//! does not define (trace design draft 3, §7).
//!
//! Runs only when that example has been built.

use std::path::{Path, PathBuf};
use std::process::Command;

fn example() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/c-per-test")
}

fn bf(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_butterfly")).current_dir(dir).args(args).output().expect("run");
    (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

/// `to` written relative to `from`: the configuration may not hold an
/// absolute path, and the example lives outside the scratch directory.
fn relative_to(from: &Path, to: &Path) -> String {
    let (from, to) = (from.canonicalize().unwrap(), to.canonicalize().unwrap());
    let up = from.components().count() - 1;
    format!("{}{}", "../".repeat(up), to.strip_prefix("/").unwrap().display())
}

#[test]
fn the_examples_claims_and_tags_decide_its_code_obligations() {
    let ex = example();
    if !ex.join("build/coverage.json").exists() {
        butterfly_testsupport::fixture_missing("run examples/c-per-test/build.sh first");
        return;
    }
    let d = butterfly_testsupport::scratch_dir("trace-code");
    let ev = d.join("evidence.json");
    let (c, _, e) = bf(&d, &["ingest", ex.join("build").to_str().unwrap(), "--source-root", ex.to_str().unwrap(), "-o", ev.to_str().unwrap()]);
    assert_eq!(c, Some(0), "{e}");
    let rel = relative_to(&d, &ex);
    std::fs::write(
        d.join("butterfly.toml"),
        format!("[trace]\nlevel = \"C\"\nsource_root = \"{rel}\"\nexclude = [\"src/tests.c\"]\n\n[trace.files]\nrequirements = [\"{rel}/llr.yaml\"]\n"),
    )
    .unwrap();

    let (code, out, err) = bf(&d, &["trace", "check", "--evidence", ev.to_str().unwrap(), "--json"]);
    // the shipped llr.yaml still has its §5.4 record findings, so it fails
    assert_eq!(code, Some(3), "{err}");
    let v: serde_json::Value = serde_json::from_str(&out).expect("json");
    let row = |ob: &str, item: &str| -> (String, String) {
        let r = v["obligations"].as_array().unwrap().iter().find(|r| r["obligation"] == ob && r["item"] == item).unwrap_or_else(|| panic!("{ob} {item}"));
        (r["outcome"].as_str().unwrap().to_string(), r["reason"].as_str().unwrap().to_string())
    };
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    // each claim resolves exactly, and its tag agrees with it
    assert_eq!(row("O-LLR-CODE", "LLR-LIM-001"), pair("satisfied", "by claim src/limits.c::clamp_alt"));
    assert_eq!(row("O-LLR-CODE", "LLR-LIM-002"), pair("satisfied", "by claim src/limits.c::rate_ok"));
    assert_eq!(row("O-LLR-CODE", "LLR-LIM-003"), pair("satisfied", "by claim src/limits.c::fault_name"));
    assert_eq!(row("O-LLR-CODE", "LLR-LIM-004"), pair("notApplicable", "planned: not expected yet"));
    // band_of's tags cite IDs no record defines; bank_angle_ok has none
    assert_eq!(row("O-CODE-REQ", "src/limits.c::band_of").0, "gap");
    assert_eq!(row("O-CODE-REQ", "src/limits.c::bank_angle_ok"), pair("gap", "implements no requirement"));
    assert_eq!(row("O-CODE-REQ", "src/limits.c::clamp_alt"), pair("satisfied", "implements LLR-LIM-001"));
    assert_eq!(row("O-CODE-REQ", "src/tests.c::t_clamp"), pair("notApplicable", "excluded by [trace] exclude"));
    let found = |code: &str| -> Vec<(String, u64)> {
        v["findings"].as_array().unwrap().iter().filter(|f| f["code"] == code).map(|f| (f["file"].as_str().unwrap_or("").to_string(), f["line"].as_u64().unwrap_or(0))).collect()
    };
    assert_eq!(found("TR-K-05"), vec![("src/limits.c".to_string(), 24), ("src/limits.c".to_string(), 25)]);
    assert!(found("TR-K-01").is_empty() && found("TR-K-02").is_empty() && found("TR-K-03").is_empty(), "{out}");
    let u03: Vec<&str> = v["findings"].as_array().unwrap().iter().filter(|f| f["code"] == "TR-U-03").map(|f| f["message"].as_str().unwrap()).collect();
    assert_eq!(u03, vec!["2 of 5 analysed functions implement no requirement"]);
    // every link is in the report, with its source and resolution
    assert_eq!(v["edges"].as_array().unwrap().len(), 8, "{}", v["edges"]);

    // without --evidence, nothing about code is decided
    let (_, out, _) = bf(&d, &["trace", "check", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let r = v["obligations"].as_array().unwrap().iter().find(|r| r["obligation"] == "O-LLR-CODE" && r["item"] == "LLR-LIM-001").unwrap();
    assert_eq!(r["outcome"], "notChecked");
    assert!(v.get("edges").is_none());
}

#[test]
fn evidence_that_will_not_load_is_refused_with_its_name() {
    let d = butterfly_testsupport::scratch_dir("trace-code");
    std::fs::write(d.join("butterfly.toml"), "[trace]\nlevel = \"C\"\n[trace.files]\nrequirements = [\"r.yaml\"]\n").unwrap();
    std::fs::write(d.join("r.yaml"), "requirements:\n  - id: SYS-1\n    type: system\n    status: approved\n    text: The system shall work.\n").unwrap();
    std::fs::write(d.join("bad.json"), "{\"schema\": \"not-evidence\"}").unwrap();
    let (code, _, err) = bf(&d, &["trace", "check", "--evidence", "bad.json"]);
    assert_eq!(code, Some(1), "{err}");
    assert!(err.contains("bad.json"), "{err}");
}

// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `butterfly trace check` from the command line: opt-in, profiles, exit
//! status and the JSON report (trace design draft 3, §6.3 and §9.1).

use std::path::{Path, PathBuf};
use std::process::Command;

fn bf_in(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_butterfly")).current_dir(dir).args(args).output().expect("run");
    (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

fn complete() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../trace/tests/fixtures/trace-complete")
}

#[test]
fn the_complete_set_passes_development_and_fails_release_without_evidence() {
    let cfg = complete().join("butterfly.toml");
    let cfg = cfg.to_str().unwrap();
    let here = std::env::temp_dir();
    let (code, out, err) = bf_in(&here, &["trace", "check", "--config", cfg]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(out.contains("0 gaps"), "{out}");
    assert!(out.contains("not checked (no evidence given; no results given)"), "the limits of a YAML-only check are visible: {out}");
    assert!(out.contains("pass (exit 0)"), "{out}");

    let (code, out, _) = bf_in(&here, &["trace", "check", "--config", cfg, "--profile", "release"]);
    assert_eq!(code, Some(3), "{out}");
    assert!(out.contains("FAIL O-LLR-CODE"), "{out}");
}

#[test]
fn json_carries_the_whole_report() {
    let cfg = complete().join("butterfly.toml");
    let (code, out, err) = bf_in(&std::env::temp_dir(), &["trace", "check", "--config", cfg.to_str().unwrap(), "--json"]);
    assert_eq!(code, Some(0), "{err}");
    let v: serde_json::Value = serde_json::from_str(&out).expect("json on stdout");
    assert_eq!(v["schema"], "butterfly-trace-check/1");
    assert_eq!(v["settings"]["level"], "C");
    assert_eq!(v["settings"]["profile"], "development");
    assert_eq!(v["settings"]["codeLink"], "either");
    assert_eq!(v["settings"]["retries"], "all");
    assert_eq!(v["exit"], 0);
    assert_eq!(v["records"].as_array().unwrap().len(), 25);
    assert_eq!(v["findings"].as_array().unwrap().len(), 0);
    let rows = v["obligations"].as_array().unwrap();
    let o = rows.iter().find(|r| r["obligation"] == "O-LLR-CODE" && r["item"] == "LLR-LIM-001").unwrap();
    assert_eq!(o["outcome"], "notChecked");
    assert_eq!(o["reason"], "no evidence given");
    assert_eq!(o["fails"], false);
    assert_eq!(v["counts"]["gap"], 0);
}

#[test]
fn the_configuration_defaults_to_butterfly_toml_here_and_its_default_profile_applies() {
    let d = butterfly_testsupport::scratch_dir("trace-cli");
    for f in ["requirements.yaml", "cases.yaml", "procedures.yaml"] {
        std::fs::copy(complete().join(f), d.join(f)).unwrap();
    }
    let toml = std::fs::read_to_string(complete().join("butterfly.toml")).unwrap().replace("level = \"C\"", "level = \"C\"\ndefault_profile = \"release\"");
    std::fs::write(d.join("butterfly.toml"), toml).unwrap();
    let (code, out, err) = bf_in(&d, &["trace", "check"]);
    assert_eq!(code, Some(3), "release is the configured default: {out}{err}");
    assert!(out.contains("profile release"), "{out}");
    let (code, out, _) = bf_in(&d, &["trace", "check", "--profile", "development"]);
    assert_eq!(code, Some(0), "--profile overrides it: {out}");
}

#[test]
fn without_a_trace_section_nothing_is_guessed() {
    let d = butterfly_testsupport::scratch_dir("trace-cli");
    std::fs::write(d.join("butterfly.toml"), "[requirements]\nscope = \"header\"\n").unwrap();
    std::fs::write(d.join("trace.json"), "{\"schema\":\"butterfly-trace/1\"}").unwrap();
    let (code, out, err) = bf_in(&d, &["trace", "check"]);
    assert_eq!(code, Some(1), "{out}{err}");
    assert!(err.contains("no [trace] section") && err.contains("opt-in"), "{err}");
    assert!(out.is_empty(), "{out}");
}

#[test]
fn configuration_errors_name_what_is_wrong() {
    let d = butterfly_testsupport::scratch_dir("trace-cli");
    std::fs::write(d.join("butterfly.toml"), "[trace]\n[trace.files]\nr = [\"*.yaml\"]\n").unwrap();
    let (code, _, err) = bf_in(&d, &["trace", "check"]);
    assert_eq!(code, Some(1));
    assert!(err.contains("level is required"), "{err}");

    std::fs::write(d.join("butterfly.toml"), "[trace]\nlevel = \"C\"\n[trace.files]\nr = [\"*.yaml\"]\n").unwrap();
    let (code, _, err) = bf_in(&d, &["trace", "check", "--profile", "ci"]);
    assert_eq!(code, Some(1));
    assert!(err.contains("\"ci\" is not a profile"), "{err}");

    let (code, _, err) = bf_in(&d, &["trace", "check", "--config", "missing.toml"]);
    assert_eq!(code, Some(1));
    assert!(err.contains("missing.toml"), "{err}");
}

#[test]
fn a_finding_fails_with_status_3_and_is_printed_with_its_place() {
    let d = butterfly_testsupport::scratch_dir("trace-cli");
    std::fs::write(d.join("butterfly.toml"), "[trace]\nlevel = \"C\"\n[trace.files]\nrequirements = [\"r.yaml\"]\n").unwrap();
    std::fs::write(d.join("r.yaml"), "requirements:\n  - id: SYS-1\n    type: sytem\n    status: approved\n    text: The system shall work.\n").unwrap();
    let (code, out, _) = bf_in(&d, &["trace", "check"]);
    assert_eq!(code, Some(3), "{out}");
    assert!(out.contains("error   TR-I-11 (r.yaml:3): SYS-1: unknown `type: sytem`"), "{out}");
}

#[cfg(unix)]
#[test]
fn an_unreadable_directory_fails_the_check_from_the_command_line() {
    use std::os::unix::fs::PermissionsExt;
    let d = butterfly_testsupport::scratch_dir("trace-cli");
    std::fs::write(d.join("butterfly.toml"), "[trace]\nlevel = \"D\"\n[trace.files]\nrequirements = [\"req/**/*.yaml\"]\n").unwrap();
    std::fs::create_dir_all(d.join("req/locked")).unwrap();
    std::fs::write(d.join("req/a.yaml"), "requirements:\n  - id: SYS-1\n    type: system\n    status: approved\n    text: The system shall work.\n").unwrap();
    let locked = d.join("req/locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read_dir(&locked).is_ok() {
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        butterfly_testsupport::not_applicable("a directory with mode 000 is still readable here (running as root?)");
        return;
    }
    let (code, out, _) = bf_in(&d, &["trace", "check"]);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(code, Some(3), "{out}");
    assert!(out.contains("TR-I-09") && out.contains("cannot read directory"), "{out}");
}

#[cfg(unix)]
#[test]
fn a_literal_name_after_a_wildcard_in_an_unreadable_directory_fails_the_check() {
    use std::os::unix::fs::PermissionsExt;
    let d = butterfly_testsupport::scratch_dir("trace-cli");
    std::fs::write(d.join("butterfly.toml"), "[trace]\nlevel = \"D\"\n[trace.files]\nrequirements = [\"req/*/requirements.yaml\"]\n").unwrap();
    for sub in ["a", "locked"] {
        std::fs::create_dir_all(d.join("req").join(sub)).unwrap();
        std::fs::write(
            d.join("req").join(sub).join("requirements.yaml"),
            "requirements:\n  - id: SYS-1\n    type: system\n    status: approved\n    text: The system shall work.\n",
        )
        .unwrap();
    }
    let locked = d.join("req/locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read_dir(&locked).is_ok() {
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        butterfly_testsupport::not_applicable("a directory with mode 000 is still readable here (running as root?)");
        return;
    }
    let (code, out, _) = bf_in(&d, &["trace", "check"]);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(code, Some(3), "{out}");
    assert!(out.contains("TR-I-09") && out.contains("cannot read directory") && out.contains("req/locked"), "{out}");
}

#[test]
fn a_verified_by_with_no_version_fails_the_check_and_a_whole_one_passes() {
    let d = butterfly_testsupport::scratch_dir("trace-cli");
    std::fs::write(d.join("butterfly.toml"), "[trace]\nlevel = \"D\"\n[trace.files]\nrequirements = [\"r.yaml\"]\n").unwrap();
    let write = |vb: &str| {
        std::fs::write(
            d.join("r.yaml"),
            format!(
                "requirements:\n  - id: SYS-1\n    type: system\n    status: approved\n    text: The system shall work.\n\
                 \x20 - id: HLR-1\n    type: high-level\n    status: approved\n    parents: [SYS-1]\n    text: The software shall work.\n\
                 \x20   verification_method: [analysis]\n    verified_by: {vb}\n"
            ),
        )
        .unwrap()
    };
    write("SVR-12");
    let (code, out, _) = bf_in(&d, &["trace", "check"]);
    assert_eq!(code, Some(3), "{out}");
    assert!(out.contains("TR-I-13") && out.contains("O-REQ-OTHER"), "{out}");
    write("SVR-12 rev C");
    let (code, out, _) = bf_in(&d, &["trace", "check", "--json"]);
    assert_eq!(code, Some(0), "{out}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let hlr = v["records"].as_array().unwrap().iter().find(|r| r["id"] == "HLR-1").unwrap();
    assert_eq!(hlr["verifiedBy"], serde_json::json!({ "doc": "SVR-12", "version": "C" }));
    let o = v["obligations"].as_array().unwrap().iter().find(|o| o["obligation"] == "O-REQ-OTHER").unwrap();
    assert_eq!(o["outcome"], "declared");
    // the review of 80d033e: an escaped line is the line it decodes to, and
    // a continued value is not one line whatever it folds to
    write("\"SVR-12 rev \\u0043\"");
    let (code, out, _) = bf_in(&d, &["trace", "check"]);
    assert_eq!(code, Some(0), "{out}");
    write("{ doc: SVR-12 rev C, version: SVR-12\n        rev C }");
    let (code, out, _) = bf_in(&d, &["trace", "check"]);
    assert_eq!(code, Some(3), "{out}");
    assert!(out.contains("TR-I-13") && out.contains("`version` is spread over more than one line"), "{out}");
}

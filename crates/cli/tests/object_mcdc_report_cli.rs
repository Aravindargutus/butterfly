// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `butterfly report` judges the deciding MC/DC fraction against the saved
//! threshold, or against `--min-mcdc` and says so
//! (object-mcdc-cli-and-viewer.md §5). The evidence is the report's
//! committed fixture: LLVM 2/2, object trace 1/2, policy object-trace at 90%.

use std::path::PathBuf;
use std::process::Command;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../view/tests/fixtures/object-mcdc-mixed.json")
}

fn report(dir: &std::path::Path, extra: &[&str]) -> (String, String) {
    let ev = dir.join("evidence.json");
    std::fs::copy(fixture(), &ev).unwrap();
    let out = dir.join("report.html");
    let o = Command::new(env!("CARGO_BIN_EXE_butterfly")).arg("report").arg(&ev).arg("--out").arg(&out).args(extra).current_dir(dir).output().unwrap();
    let err = String::from_utf8_lossy(&o.stderr).to_string();
    assert!(o.status.success(), "{err}");
    (std::fs::read_to_string(&out).unwrap(), err)
}

#[test]
fn report_judges_the_deciding_fraction_against_the_threshold_it_names() {
    let dir = tempfile::tempdir().unwrap();
    let (html, err) = report(dir.path(), &[]);
    assert!(err.contains("1/2 (50%), failed against 90% (butterfly.toml) · object-trace MC/DC (masking)"), "{err}");
    assert!(html.contains("1/2 (50%), failed against 90% (butterfly.toml)"));
    let (html, err) = report(dir.path(), &["--min-mcdc", "50"]);
    assert!(err.contains("1/2 (50%), passed against 50% (--min-mcdc)"), "{err}");
    assert!(html.contains("1/2 (50%), passed against 50% (--min-mcdc)") && !html.contains("failed against 90%"));
    // The same evidence through check: the CLI agrees with the report.
    let ev = dir.path().join("evidence.json");
    let c = Command::new(env!("CARGO_BIN_EXE_butterfly")).arg("check").arg(&ev).current_dir(dir.path()).output().unwrap();
    assert_eq!(c.status.code(), Some(3), "{}", String::from_utf8_lossy(&c.stderr));
    let c = Command::new(env!("CARGO_BIN_EXE_butterfly")).arg("check").arg(&ev).args(["--min-mcdc", "50"]).current_dir(dir.path()).output().unwrap();
    assert_eq!(c.status.code(), Some(0), "{}", String::from_utf8_lossy(&c.stderr));
}

// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The Gates panel judges MC/DC against the threshold `check` would use and
//! prints a command that reaches the same verdict (object-mcdc-cli-and-viewer
//! §5, BF-OMCDC-086; review of d437262). The evidence is the report's
//! committed mixed fixture: object trace 1/2, saved floor 90%.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../view/tests/fixtures/object-mcdc-{name}.json"))
}

/// The gates' answer for `query`, from `butterfly serve <ev> <extra>`.
fn gates(ev: &Path, extra: &[&str], query: &str) -> serde_json::Value {
    let mut srv = common::serve(Command::new(env!("CARGO_BIN_EXE_butterfly")).arg("serve").arg(ev).args(["--read-only"]).args(extra));
    let (st, body) = common::request(&mut srv, "GET", &format!("/api/gates{query}"), &[], "");
    assert_eq!(st, 200, "{body}");
    serde_json::from_str(&body).unwrap()
}

/// The displayed command, run through a shell in `dir`.
fn run(cmd: &str, dir: &Path) -> Output {
    let bindir = Path::new(env!("CARGO_BIN_EXE_butterfly")).parent().unwrap();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(std::iter::once(bindir.to_owned()).chain(std::env::split_paths(&path))).unwrap();
    Command::new("sh").arg("-c").arg(cmd).env("PATH", path).current_dir(dir).output().unwrap()
}

#[test]
fn gates_use_the_effective_mcdc_floor_and_print_a_command_that_agrees() {
    let dir = tempfile::tempdir().unwrap();
    let ev = dir.path().join("evidence.json");
    std::fs::copy(fixture("mixed"), &ev).unwrap();
    // (serve flags, panel query, expected exit, floor the command must carry)
    let cases: [(&[&str], &str, i32, Option<&str>); 6] = [
        (&[], "", 3, None),                                                // the saved 90%
        (&[], "?min_lines=0", 3, None),                                    // a line floor alone does not drop it
        (&["--min-mcdc", "50"], "", 0, Some("--min-mcdc 50")),             // serve override passes
        (&["--min-mcdc", "51"], "", 3, Some("--min-mcdc 51")),             // and fails just above
        (&[], "?min_mcdc=50", 0, Some("--min-mcdc 50")),                   // a floor typed in the panel
        (&["--min-mcdc", "51"], "?min_mcdc=50", 0, Some("--min-mcdc 50")), // the panel wins over serve
    ];
    for (flags, query, exit, flag) in cases {
        let g = gates(&ev, flags, query);
        let why = format!("serve {flags:?} gates{query}: {g}");
        assert_eq!(g["thresholdsGiven"], true, "{why}");
        assert_eq!(g["wouldExit"], exit, "{why}");
        let cmd = g["command"].as_str().unwrap();
        match flag {
            Some(f) => assert!(cmd.contains(f), "{why}"),
            None => assert!(!cmd.contains("--min-mcdc"), "the saved floor is check's own default: {why}"),
        }
        assert_eq!(run(cmd, dir.path()).status.code(), Some(exit), "the shown command exits as predicted: {cmd}");
        assert!(g["mcdcThreshold"]["from"].as_str().is_some(), "{why}");
    }
}

#[test]
fn gates_without_a_saved_or_given_floor_judge_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(fixture("mixed")).unwrap()).unwrap();
    v["mcdcPolicy"]["threshold"] = serde_json::Value::Null;
    v["objectMcdc"]["policy"]["threshold"] = serde_json::Value::Null;
    let ev = dir.path().join("evidence.json");
    std::fs::write(&ev, v.to_string()).unwrap();
    let g = gates(&ev, &[], "");
    assert_eq!(g["thresholdsGiven"], false, "{g}");
    assert!(g["mcdcThreshold"].is_null(), "{g}");
}

/// Both sources prove exactly one condition of sixteen. Start from the
/// validated states fixture so the real CLI and server load the same evidence.
fn one_of_sixteen() -> butterfly_model::Evidence {
    let mut ev: butterfly_model::Evidence = serde_json::from_slice(&std::fs::read(fixture("states")).unwrap()).unwrap();
    let object = ev.object_mcdc.as_mut().unwrap();
    let refused = object.decisions.iter().find(|d| d.refused.is_some()).unwrap().clone();
    for i in 0..13 {
        let mut d = refused.clone();
        d.id = format!("refused-{i}");
        object.decisions.push(d);
    }
    object.deciding = object.deciding_of();

    let llvm = &mut ev.functions[0].decisions[0];
    let template = llvm.conditions[1].clone();
    llvm.conditions.truncate(1);
    for index in 1..16 {
        llvm.conditions.push(butterfly_model::Condition { index, independence_covered: false, ..template.clone() });
    }
    llvm.mcdc_covered = false;
    ev.summary.decisions_mcdc_covered = 0;
    ev.summary.conditions_total = 16;
    ev.summary.conditions_independence_covered = 1;
    ev
}

#[test]
fn gates_and_check_use_the_reports_rounding_and_the_exact_floor() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("evidence.json");
    let mut ev = one_of_sixteen();
    for source in ["object-trace", "llvm"] {
        let policy = ev.mcdc_policy.as_mut().unwrap();
        policy.source = source.into();
        policy.threshold = Some(6.3);
        ev.object_mcdc.as_mut().unwrap().policy = policy.clone();
        std::fs::write(&file, serde_json::to_vec(&ev).unwrap()).unwrap();

        let report = butterfly_view::report::render(&ev, &Default::default(), None, None);
        assert!(report.contains("1/16 (6.3%), failed against 6.3%"), "{source}: report fraction or verdict");
        let g = gates(&file, &[], "");
        let message = g["breaches"][0]["message"].as_str().unwrap();
        assert!(message.contains("is 6.3% (1/16"), "{source}: {message}");
        let cli = run(g["command"].as_str().unwrap(), dir.path());
        assert_eq!(g["wouldExit"], 3);
        assert_eq!(cli.status.code(), Some(3));
        assert!(String::from_utf8_lossy(&cli.stderr).contains(message), "{source}: CLI disagrees with Gates");

        let exact = gates(&file, &[], "?min_mcdc=6.25");
        assert_eq!(exact["wouldExit"], 0);
        assert_eq!(run(exact["command"].as_str().unwrap(), dir.path()).status.code(), Some(0));
    }
}

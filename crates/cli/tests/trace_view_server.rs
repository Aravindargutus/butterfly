// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `serve --trace` and `/api/trace` (T3): the trace page's data, a sidecar
//! checked for currency each time the page asks, as `trace export` checks
//! it, and shown only while current.
//!
//! Over the complete trace fixture checked against examples/c-per-test's
//! evidence, with the default tags. Runs only when that example has been
//! built.

mod common;

use common::Server;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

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

/// The complete fixture's records over the example's evidence, with its
/// sidecar built under development (`variant` given to `trace build` when
/// named). Two of its functions implement no requirement, so the check
/// itself fails: the page shows a failing check as faithfully as a passing
/// one.
fn project(variant: Option<&str>) -> Option<PathBuf> {
    let ex = repo().join("examples/c-per-test");
    if !ex.join("build/coverage.json").exists() {
        butterfly_testsupport::fixture_missing("run examples/c-per-test/build.sh first");
        return None;
    }
    let d = butterfly_testsupport::scratch_dir("trace-view-server");
    for f in ["requirements.yaml", "cases.yaml", "procedures.yaml"] {
        std::fs::copy(repo().join("crates/trace/tests/fixtures/trace-complete").join(f), d.join(f)).unwrap();
    }
    let (c, _, e) = bf(&d, &["ingest", ex.join("build").to_str().unwrap(), "--source-root", ex.to_str().unwrap(), "-o", "evidence.json"]);
    assert_eq!(c, Some(0), "{e}");
    std::fs::write(
        d.join("butterfly.toml"),
        format!(
            "[trace]\nlevel = \"C\"\nsource_root = \"{}\"\nexclude = [\"src/tests.c\"]\n\n\
             [trace.files]\nrequirements = [\"requirements.yaml\"]\ncases = [\"cases.yaml\"]\nprocedures = [\"procedures.yaml\"]\n",
            relative_to(&d, &ex)
        ),
    )
    .unwrap();
    let mut args = vec!["trace", "build", "--evidence", "evidence.json"];
    if let Some(v) = variant {
        args.extend(["--variant", v]);
    }
    let (c, _, e) = bf(&d, &args);
    assert_eq!(c, Some(0), "{e}");
    Some(d)
}

/// `serve`, with the example the evidence measures as its source root: the
/// viewer reads sources only inside it, and a source it may not read makes
/// the project changed.
fn serve(dir: &Path, args: &[&str]) -> Server {
    common::serve(Command::new(env!("CARGO_BIN_EXE_butterfly")).current_dir(dir).arg("serve").args(args).arg("--source-root").arg(repo().join("examples/c-per-test")))
}

fn json(srv: &mut Server, path: &str) -> serde_json::Value {
    let (code, body) = common::get(srv, path);
    assert_eq!(code, 200, "{path}: {body}");
    serde_json::from_str(&body).unwrap_or_else(|e| panic!("{path}: {e}: {body}"))
}

/// What `serve` said when it refused to start: it must exit, never listen.
fn refused(dir: &Path, args: &[&str]) -> String {
    let log = common::log_path("serve-refused");
    let mut child = Command::new(env!("CARGO_BIN_EXE_butterfly"))
        .current_dir(dir)
        .arg("serve")
        .args(args)
        .args(["--listen", "127.0.0.1:0"])
        .stdout(Stdio::null())
        .stderr(Stdio::from(std::fs::File::create(&log).unwrap()))
        .spawn()
        .unwrap();
    let started = common::wait_for_listener(&mut child, &log, Duration::from_secs(30));
    let said = std::fs::read_to_string(&log).unwrap_or_default();
    match started {
        Some(common::Started::Exited(st)) => assert!(!st.success(), "{args:?}: exited 0\n{said}"),
        other => {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{args:?}: started instead of refusing ({})\n{said}", if other.is_some() { "listening" } else { "no answer" });
        }
    }
    said
}

#[test]
fn a_current_sidecar_gives_the_check_run_afresh_and_its_view() {
    let Some(d) = project(None) else { return };
    let mut srv = serve(&d, &["evidence.json", "--trace", "trace.json"]);
    assert!(srv.stderr().contains("trace page: trace.json against variant `evidence`"), "{}", srv.stderr());

    let boot = json(&mut srv, "/api/variants");
    assert_eq!(boot["trace"]["variant"], "evidence", "{boot}");

    let (code, body) = common::get(&mut srv, "/api/trace");
    assert_eq!(code, 200, "{body}");
    let t: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(t["state"], "current", "{t}");
    assert_eq!((t["profile"].as_str(), t["level"].as_str()), (Some("development"), Some("C")));
    assert_eq!(t["recordedBy"], t["checkedBy"]);
    // the page and the command line never disagree: the same check
    let (_, out, _) = bf(&d, &["trace", "check", "--evidence", "evidence.json", "--json"]);
    let cli: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(t["report"]["counts"], cli["counts"]);
    assert_eq!(t["report"]["obligations"], cli["obligations"]);
    assert_eq!(t["report"]["exit"], 3, "two functions implement no requirement");
    // the view: seven requirements, the hierarchy first
    let rows: Vec<&str> = t["view"]["rows"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect();
    assert_eq!(rows, ["SYS-LIM-001", "HLR-LIM-001", "LLR-LIM-001", "LLR-LIM-002", "HLR-LIM-002", "LLR-LIM-004", "LLR-LIM-003"]);
    let rate = t["view"]["functions"].as_array().unwrap().iter().find(|f| f["item"] == "src/limits.c::rate_ok").expect("rate_ok");
    assert_eq!(rate["requirements"], serde_json::json!(["LLR-LIM-002"]));
    // the paths as the operator gave them: nothing of this machine's layout
    assert_eq!((t["sidecar"].as_str(), t["config"].as_str(), t["report"]["config"].as_str()), (Some("trace.json"), Some("butterfly.toml"), Some("butterfly.toml")));
    assert_eq!(t["binding"]["evidence"]["path"], "evidence.json");
    let home = d.canonicalize().unwrap().display().to_string();
    assert!(!body.contains(&home), "no absolute path of the project: {home}");
}

#[test]
fn a_sidecar_that_goes_stale_while_served_gives_its_reasons_and_no_result() {
    let Some(d) = project(None) else { return };
    let mut srv = serve(&d, &["evidence.json", "--trace", "trace.json"]);
    assert_eq!(json(&mut srv, "/api/trace")["state"], "current");

    let cases = d.join("cases.yaml");
    let s = std::fs::read_to_string(&cases).unwrap();
    std::fs::write(&cases, s.replacen("pass_criteria: the result equals the expected value exactly", "pass_criteria: the result equals the expected value", 1)).unwrap();
    // an answer is kept as long as a freshness answer (5 s), then checked again
    std::thread::sleep(Duration::from_millis(5600));
    let t = json(&mut srv, "/api/trace");
    assert_eq!(t["state"], "stale", "{t}");
    assert_eq!(t["reasons"], serde_json::json!(["cases.yaml changed since the trace was built"]));
    for key in ["report", "view", "binding", "level"] {
        assert!(t.get(key).is_none(), "a stale sidecar shows no {key}: {t}");
    }
}

#[test]
fn the_profile_is_the_operators_and_a_sidecar_built_under_another_is_stale() {
    let Some(d) = project(None) else { return };
    let mut srv = serve(&d, &["evidence.json", "--trace", "trace.json", "--trace-profile", "release"]);
    let t = json(&mut srv, "/api/trace");
    assert_eq!((t["state"].as_str(), t["profile"].as_str()), (Some("stale"), Some("release")), "{t}");
    assert!(t["reasons"][0].as_str().unwrap().contains("built under the development profile, and is used under release"), "{t}");
    // the command that builds it again is the one it is checked as
    assert_eq!(t["rebuild"], "butterfly trace build --evidence evidence.json --profile release", "{t}");
}

/// A configuration given by its absolute path in the working directory is
/// shown as the file the working directory holds, and its directory, which
/// is the working directory, is never served (#35 review).
#[test]
fn a_configuration_given_absolute_in_the_working_directory_is_never_served_by_its_path() {
    let Some(d) = project(None) else { return };
    let d = d.canonicalize().unwrap();
    let cfg = d.join("butterfly.toml");
    let mut srv = serve(&d, &["evidence.json", "--trace", "trace.json", "--trace-config", cfg.to_str().unwrap()]);
    assert_eq!(json(&mut srv, "/api/trace")["state"], "current");
    let toml = std::fs::read_to_string(&cfg).unwrap();
    std::fs::write(&cfg, toml.replacen("level = \"C\"", "level = \"Z\"", 1)).unwrap();
    std::thread::sleep(Duration::from_millis(5600));
    let (_, body) = common::get(&mut srv, "/api/trace");
    let t: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(t["state"], "unreadable", "{t}");
    assert!(t["reasons"][0].as_str().unwrap().starts_with("butterfly.toml: "), "{t}");
    assert!(!body.contains(&d.display().to_string()), "no absolute path of the project: {body}");
}

/// A sidecar or configuration given by its absolute path in the working
/// directory and deleted while served is named as its path is shown, never
/// by the path that was given (#35 review).
#[test]
fn a_sidecar_or_configuration_deleted_while_served_is_never_named_by_its_absolute_path() {
    let Some(d) = project(None) else { return };
    let d = d.canonicalize().unwrap();
    let (side, cfg) = (d.join("trace.json"), d.join("butterfly.toml"));
    let mut srv = serve(&d, &["evidence.json", "--trace", side.to_str().unwrap(), "--trace-config", cfg.to_str().unwrap()]);
    assert_eq!(json(&mut srv, "/api/trace")["state"], "current");
    for gone in [&side, &cfg] {
        let kept = std::fs::read(gone).unwrap();
        std::fs::remove_file(gone).unwrap();
        std::thread::sleep(Duration::from_millis(5600));
        let (_, body) = common::get(&mut srv, "/api/trace");
        let t: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(t["state"], "unreadable", "{t}");
        assert!(!body.contains(&d.display().to_string()), "no absolute path of the project: {body}");
        std::fs::write(gone, kept).unwrap();
    }
}

#[test]
fn without_trace_there_is_no_page_and_its_companions_need_it() {
    let Some(d) = project(None) else { return };
    let mut srv = serve(&d, &["evidence.json"]);
    assert!(json(&mut srv, "/api/variants")["trace"].is_null());
    assert_eq!(json(&mut srv, "/api/trace"), serde_json::json!({ "state": "off" }));
    drop(srv);
    for flag in [["--trace-profile", "release"], ["--trace-config", "butterfly.toml"], ["--trace-variant", "x"]] {
        let (c, _, e) = bf(&d, &["serve", "evidence.json", flag[0], flag[1], "--listen", "127.0.0.1:0"]);
        assert_eq!(c, Some(2), "{flag:?} without --trace is a usage error: {e}");
        assert!(e.contains("--trace"), "{e}");
    }
}

#[test]
fn what_cannot_be_checked_is_refused_before_anything_is_served() {
    let Some(d) = project(None) else { return };
    let said = refused(&d, &["evidence.json", "--trace", "trace.json", "--trace-profile", "ci"]);
    assert!(said.contains("\"ci\" is not a profile"), "{said}");

    std::fs::write(d.join("other.json"), "{\"schema\": \"butterfly-trace/0\"}").unwrap();
    let said = refused(&d, &["evidence.json", "--trace", "other.json"]);
    assert!(said.contains("not a trace sidecar"), "{said}");

    std::fs::write(d.join("plain.toml"), "[mcdc]\n").unwrap();
    let said = refused(&d, &["evidence.json", "--trace", "trace.json", "--trace-config", "plain.toml"]);
    assert!(said.contains("no [trace] section"), "{said}");
}

#[test]
fn with_several_evidence_files_the_trace_names_its_variant_and_the_others_say_so() {
    let Some(d) = project(Some("evidence")) else { return };
    std::fs::copy(d.join("evidence.json"), d.join("other.json")).unwrap();
    let said = refused(&d, &["evidence.json", "other.json", "--trace", "trace.json"]);
    assert!(said.contains("name the one the trace is about with --trace-variant") && said.contains("`other`"), "{said}");
    let said = refused(&d, &["evidence.json", "other.json", "--trace", "trace.json", "--trace-variant", "third"]);
    assert!(said.contains("\"third\" is not a variant being served"), "{said}");

    let mut srv = serve(&d, &["evidence.json", "other.json", "--trace", "trace.json", "--trace-variant", "evidence"]);
    assert_eq!(json(&mut srv, "/api/trace?v=evidence")["state"], "current");
    assert_eq!(json(&mut srv, "/api/trace?v=other"), serde_json::json!({ "state": "other-variant", "variant": "evidence" }));
}

#[test]
fn a_configuration_broken_while_served_is_named_as_it_was_given() {
    let Some(d) = project(None) else { return };
    let mut srv = serve(&d, &["evidence.json", "--trace", "trace.json"]);
    assert_eq!(json(&mut srv, "/api/trace")["state"], "current");
    let toml = std::fs::read_to_string(d.join("butterfly.toml")).unwrap();
    std::fs::write(d.join("butterfly.toml"), toml.replacen("level = \"C\"", "level = \"Z\"", 1)).unwrap();
    std::thread::sleep(Duration::from_millis(5600));
    let (_, body) = common::get(&mut srv, "/api/trace");
    let t: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(t["state"], "unreadable", "{t}");
    let why = t["reasons"][0].as_str().unwrap();
    assert!(why.starts_with("butterfly.toml: "), "the configuration as it was given: {why}");
    for home in [d.display().to_string(), d.canonicalize().unwrap().display().to_string()] {
        assert!(!body.contains(&home), "no absolute path of the project ({home}): {body}");
    }
    assert!(t.get("report").is_none() && t.get("view").is_none());
}

/// The configuration's own directory is never served, not even where the
/// check names it by itself in a sentence: with no `source_root` the source
/// root is that directory, and evidence of other sources is refused, naming
/// both. `trace build` refuses it before anything is written, so the setting
/// goes after the build. The project is reached through a link as well, so
/// that the directory as it resolves is not the one given.
#[cfg(unix)]
#[test]
fn the_configurations_own_directory_is_never_served_even_where_a_finding_names_it_alone() {
    let Some(d) = project(None) else { return };
    let toml: String = std::fs::read_to_string(d.join("butterfly.toml")).unwrap().lines().filter(|l| !l.starts_with("source_root")).map(|l| format!("{l}\n")).collect();
    std::fs::write(d.join("butterfly.toml"), toml).unwrap();
    let (c, _, e) = bf(&d, &["trace", "build", "--evidence", "evidence.json", "-o", "again.json"]);
    assert_eq!(c, Some(2), "{e}");
    assert!(e.contains("identifies the source root") && !d.join("again.json").exists(), "{e}");
    // named so that its path does not hold the project's: where the
    // temporary directory resolves as it is given (Linux's /tmp), a link
    // named `<project>-link` begins with the project's path, and the given
    // path the server is meant to show would read as the one it must not
    let link = d.with_file_name(format!("link-{}", d.file_name().unwrap().to_str().unwrap()));
    std::os::unix::fs::symlink(&d, &link).unwrap();
    let home = d.canonicalize().unwrap().display().to_string();
    let shown = link.display().to_string();
    let sources = repo().join("examples/c-per-test").canonicalize().unwrap().display().to_string();
    for (cwd, given) in [(d.clone(), "".to_string()), (repo(), format!("{shown}/"))] {
        let (ev, side, cfg) = (format!("{given}evidence.json"), format!("{given}trace.json"), format!("{given}butterfly.toml"));
        let mut srv = serve(&cwd, &[&ev, "--trace", &side, "--trace-config", &cfg]);
        let (_, body) = common::get(&mut srv, "/api/trace");
        let t: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert!(t["state"] != "current" && t.get("report").is_none(), "{t}");
        assert!(!body.contains(&home), "no absolute path of the project ({home}): {body}");
        assert!(!body.contains(&sources), "no absolute path of the sources ({sources}): {body}");
    }
}

/// With one evidence file, `--trace-variant` says which variant that file
/// stands for, as `trace export --variant` does: a sidecar built for it is
/// current, and the server names both the viewer's name for the evidence
/// and the variant it is checked as, so the two never pass for one.
#[test]
fn with_one_evidence_file_the_variant_it_is_checked_as_is_named_beside_its_name() {
    let Some(d) = project(Some("O0")) else { return };
    let mut srv = serve(&d, &["evidence.json", "--trace", "trace.json", "--trace-variant", "O0"]);
    assert!(srv.stderr().contains("against variant `evidence`, checked as variant `O0`"), "{}", srv.stderr());
    assert_eq!(json(&mut srv, "/api/variants")["trace"], serde_json::json!({ "variant": "evidence", "checkedAs": "O0" }));
    let t = json(&mut srv, "/api/trace");
    assert_eq!((t["state"].as_str(), t["variant"].as_str()), (Some("current"), Some("O0")), "{t}");
    // checked as another, it is stale and says why
    let mut other = serve(&d, &["evidence.json", "--trace", "trace.json", "--trace-variant", "O2"]);
    let t = json(&mut other, "/api/trace");
    assert_eq!(t["state"], "stale", "{t}");
    assert!(t["reasons"].to_string().contains("built for variant \\\"O0\\\", and is used with variant \\\"O2\\\""), "{t}");
}

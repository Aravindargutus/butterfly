// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Coverage from a Monarch run's per-test profiles, end to end (#20).
//!
//! examples/c-per-test runs each test in its own process and keeps each
//! one's raw profile, as Monarch does with `--coverage-profiles`. Each case
//! lays those profiles out as Monarch's coverage directory
//! (`<sha256 of the test's identity>/<pid>.profraw`), writes the
//! `monarch-result/1` file Monarch would, and ingests the build with
//! `--monarch-profiles`. Butterfly shares no code with Monarch.
//!
//! Runs only when examples/c-per-test has been built, from a clean working
//! copy (the results are bound to its commit); skipped otherwise.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_butterfly");

fn sha_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The example, built, and its commit when the working copy is clean.
fn root() -> Option<(PathBuf, String)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/c-per-test");
    if !root.join("build/tests-instr").exists() || !root.join("build/prof").is_dir() {
        butterfly_testsupport::fixture_missing("run examples/c-per-test/build.sh first");
        return None;
    }
    let git = |args: &[&str]| {
        Command::new("git").current_dir(&root).args(args).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    let (Some(commit), Some(dirty)) = (git(&["rev-parse", "HEAD"]), git(&["status", "--porcelain", "--", "."])) else {
        butterfly_testsupport::fixture_missing("examples/c-per-test is not in a git working copy");
        return None;
    };
    if !dirty.is_empty() {
        butterfly_testsupport::fixture_missing("examples/c-per-test has uncommitted changes, so a run cannot be bound to its commit");
        return None;
    }
    Some((root, commit))
}

/// The example's test names, from its build-info.
fn test_names(root: &Path) -> Vec<String> {
    let info = std::fs::read_to_string(root.join("build/build-info.txt")).unwrap();
    info.lines().find_map(|l| l.strip_prefix("tests=")).expect("build-info lists the tests").split(',').map(str::to_string).collect()
}

fn copy_tree(from: &Path, to: &Path) {
    if from.is_dir() {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap() {
            let e = e.unwrap();
            copy_tree(&e.path(), &to.join(e.file_name()));
        }
    } else {
        std::fs::copy(from, to).unwrap();
    }
}

/// A Monarch run of the example: a build directory without a coverage
/// export, the coverage directory, and the results file.
struct Run {
    build: PathBuf,
    cov: PathBuf,
    results: PathBuf,
    ids: Vec<String>,
}

/// One test record of `id`, its profile collected, exited and fork-free.
fn test_record(id: &str, file: &str, bytes: &[u8], status: &str) -> Value {
    json!({
        "record": "test", "id": id, "file": "src/tests.c", "line": 1, "requirements": [],
        "test_type": "normal", "method": "low_level", "coupling": [], "test_cases": [], "tags": [],
        "expect_crash": false, "timeout_ms": 60000, "status": status, "duration_ms": 2,
        "checks": [], "captures": [], "stdout": {"text": "", "truncated": false}, "stderr": {"text": "", "truncated": false},
        "coverage_profile": {"file": file, "state": "collected", "exited": true, "other_files": 0, "fork_free": true,
            "bytes": bytes.len(), "sha256": sha_hex(bytes)}
    })
}

/// Lays the example's profiles out as Monarch's coverage directory and
/// writes the results; `edit` changes the test records before the summary
/// is computed from them.
fn monarch_run(root: &Path, commit: &str, dir: &Path, edit: impl FnOnce(&mut Vec<Value>, &Path)) -> Run {
    let build = dir.join("build");
    std::fs::create_dir_all(&build).unwrap();
    for e in std::fs::read_dir(root.join("build")).unwrap() {
        let name = e.unwrap().file_name().into_string().unwrap();
        let keep = ["app", "app.dSYM", "tests-instr", "tests-instr.dSYM", "build-info.txt"].contains(&name.as_str()) || name.ends_with(".su");
        if keep {
            copy_tree(&root.join("build").join(&name), &build.join(&name));
        }
    }
    let cov = dir.join("cov");
    let ids = test_names(root);
    let mut tests = Vec::new();
    for (i, id) in ids.iter().enumerate() {
        let bytes = std::fs::read(root.join("build/prof").join(format!("{id}.profraw"))).unwrap();
        let file = format!("{}/{}.profraw", sha_hex(id.as_bytes()), 1000 + i);
        std::fs::create_dir_all(cov.join(&file).parent().unwrap()).unwrap();
        std::fs::write(cov.join(&file), &bytes).unwrap();
        tests.push(test_record(id, &file, &bytes, "pass"));
    }
    edit(&mut tests, &cov);
    let state = |s: &str| tests.iter().filter(|t| t["coverage_profile"]["state"] == s).count();
    let status = |s: &str| tests.iter().filter(|t| t["status"] == s).count();
    let exe = std::fs::read(build.join("tests-instr")).unwrap();
    let mut lines = vec![json!({
        "record": "header", "schema": "monarch-result/1", "monarch_version": "0.1.0",
        "rustc_version": "rustc 1.97.1", "target": "aarch64-apple-darwin", "host_os": "macos", "mode": "development",
        "started_utc": "2026-11-28T10:00:00Z", "registered_tests": tests.len(),
        "executable": {"path": "/work/tests-instr", "sha256": sha_hex(&exe)},
        "inputs": [], "operator": {"name": "engineer", "source": "option"},
        "revision": {"available": true, "commit": commit, "modified": false},
        "execution": {"kind": "host"},
        "coverage_profiles": {"directory": "/work/cov"}
    })];
    lines.extend(tests.iter().cloned());
    lines.push(json!({
        "record": "summary", "executed": tests.len(),
        "counts": {"pass": status("pass"), "fail": status("fail"), "panic": 0, "timeout": 0, "crash": 0},
        "not_executed": [], "complete": true, "unexplained": status("fail"), "unused_dispositions": [],
        "verdict": if status("fail") == 0 { "pass" } else { "fail" }, "finished_utc": "2026-11-28T10:00:05Z",
        "coverage_profiles": {"collected": state("collected"), "absent": state("absent"), "unreadable": state("unreadable")}
    }));
    let results = dir.join("monarch.jsonl");
    std::fs::write(&results, lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
    Run { build, cov, results, ids }
}

/// The LLVM tools of the compiler that wrote the example's profiles, as its
/// build-info records them. Butterfly never runs a build's recorded tools
/// itself; the operator (here, the test) names them with --llvm-bin.
fn llvm_bin(root: &Path) -> String {
    let info = std::fs::read_to_string(root.join("build/build-info.txt")).unwrap();
    info.lines().find_map(|l| l.strip_prefix("llvm_bin=")).expect("build-info records llvm_bin").trim().to_string()
}

fn ingest(root: &Path, run: &Run, dir: &Path, extra: &[&str]) -> (Output, PathBuf) {
    let ev = dir.join("evidence.json");
    let o = Command::new(BIN)
        .args(["ingest", run.build.to_str().unwrap(), "--source-root", root.to_str().unwrap()])
        .args(["--llvm-bin", &llvm_bin(root)])
        .args(["--monarch-results", run.results.to_str().unwrap(), "--monarch-profiles", run.cov.to_str().unwrap()])
        .args(extra)
        .args(["-o", ev.to_str().unwrap()])
        .output()
        .expect("ingest");
    (o, ev)
}

/// The static report of `ev`, as HTML.
fn report(dir: &Path, ev: &Path) -> String {
    let out = dir.join("report.html");
    let o = Command::new(BIN).args(["report", ev.to_str().unwrap(), "-o", out.to_str().unwrap()]).output().unwrap();
    assert!(o.status.success(), "{}", err(&o));
    std::fs::read_to_string(out).unwrap()
}

fn evidence(ev: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(ev).unwrap()).unwrap()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

/// Per function name, its execution count.
fn counts(ev: &Value) -> std::collections::BTreeMap<String, u64> {
    ev["functions"].as_array().unwrap().iter().map(|f| (f["name"].as_str().unwrap().to_string(), f["count"].as_u64().unwrap())).collect()
}

/// The coverage decision of test `id`.
fn coverage(ev: &Value, id: &str) -> Value {
    ev["testResults"]["tests"].as_array().unwrap().iter().find(|t| t["id"] == id).unwrap()["coverage"].clone()
}

// --- normal --------------------------------------------------------------------

#[test]
fn every_eligible_profile_is_attributed_and_the_aggregate_is_their_merge() {
    let Some((root, commit)) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-cov-normal");
    let run = monarch_run(&root, &commit, &dir, |tests, _| tests[0]["requirements"] = json!(["LLR-LIM-001"]));
    let (o, ev) = ingest(&root, &run, &dir, &[]);
    assert!(o.status.success(), "{}", err(&o));
    let v = evidence(&ev);
    // one test run per Monarch test, named by its identity
    let names: Vec<&str> = v["tests"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, run.ids.iter().map(String::as_str).collect::<Vec<_>>());
    for (i, id) in run.ids.iter().enumerate() {
        let c = coverage(&v, id);
        assert_eq!(c, json!({"inAggregate": true, "eligible": true, "testRun": i}), "{id}");
    }
    assert_eq!(v["testResults"]["binding"]["executable"]["state"], "matches");
    assert_eq!(v["testResults"]["binding"]["revision"]["state"], "matches");
    // the aggregate is the merge of exactly those profiles, as build.sh made
    let plain = dir.join("plain.json");
    let o = Command::new(BIN).args(["ingest", root.join("build").to_str().unwrap(), "--source-root", root.to_str().unwrap(), "-o", plain.to_str().unwrap()]).output().unwrap();
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(counts(&v), counts(&evidence(&plain)));
    // provenance: the coverage binary, every profile, and the tools
    let inputs = v["provenance"]["inputs"].as_array().unwrap();
    let role = |r: &str| inputs.iter().filter(|i| i["role"] == r).count();
    assert_eq!(role("coverage-binary"), 1);
    assert_eq!(role("monarch-profile"), run.ids.len());
    assert_eq!(role("coverage-per-test"), run.ids.len());
    for name in ["llvm-profdata", "llvm-cov"] {
        let t = v["provenance"]["externalTools"].as_array().unwrap().iter().find(|t| t["name"] == name).unwrap_or_else(|| panic!("{name} recorded"));
        let path = t["path"].as_str().unwrap();
        assert_eq!(t["sha256"], sha_hex(&std::fs::read(path).unwrap()), "{name}: the executable run, by digest");
    }
    let html = report(&dir, &ev);
    assert!(html.contains("<h3>Coverage from the run's profiles</h3>"), "the report says where the coverage came from");
    assert!(html.contains(&format!("merge of {n} of the run's {n} profile(s)", n = run.ids.len())));
    assert!(html.contains("its coverage reached "), "each cited test's reach is shown");
}

// --- ineligible profiles ----------------------------------------------------------

/// One test per reason, in one run; the rest stay eligible.
#[test]
fn each_ineligible_profile_is_listed_with_its_reason() {
    let Some((root, commit)) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-cov-reasons");
    let run = monarch_run(&root, &commit, &dir, |tests, cov| {
        let file = |t: &Value| t["coverage_profile"]["file"].as_str().unwrap().to_string();
        // absent: the runtime wrote nothing
        let p = &mut tests[0]["coverage_profile"];
        p["state"] = json!("absent");
        p.as_object_mut().unwrap().remove("bytes");
        p.as_object_mut().unwrap().remove("sha256");
        // not-exited
        tests[1]["coverage_profile"]["exited"] = json!(false);
        // fork-free-not-established: in the aggregate, not attributed
        tests[2]["coverage_profile"]["fork_free"] = json!(false);
        // digest-mismatch
        tests[3]["coverage_profile"]["sha256"] = json!("0".repeat(64));
        // missing-file
        std::fs::remove_file(cov.join(file(&tests[4]))).unwrap();
        // wrong-path: the file is in another test's directory
        let other = format!("{}/9999.profraw", sha_hex(b"someone else"));
        std::fs::create_dir_all(cov.join(&other).parent().unwrap()).unwrap();
        std::fs::rename(cov.join(file(&tests[5])), cov.join(&other)).unwrap();
        tests[5]["coverage_profile"]["file"] = json!(other);
    });
    let (o, ev) = ingest(&root, &run, &dir, &[]);
    assert!(o.status.success(), "{}", err(&o));
    let v = evidence(&ev);
    let expect = [("absent", false), ("not-exited", false), ("fork-free-not-established", true), ("digest-mismatch", false), ("missing-file", false), ("wrong-path", false)];
    for (i, (reason, in_aggregate)) in expect.iter().enumerate() {
        let c = coverage(&v, &run.ids[i]);
        assert_eq!(c, json!({"inAggregate": in_aggregate, "eligible": false, "reason": reason}), "{}", run.ids[i]);
    }
    for id in &run.ids[expect.len()..] {
        assert_eq!(coverage(&v, id)["eligible"], true, "{id}");
    }
    let names: Vec<&str> = v["tests"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, run.ids[expect.len()..].iter().map(String::as_str).collect::<Vec<_>>(), "only the eligible are attributed");
    // The report lists each, and says what fork_free false establishes,
    // not that a fork happened.
    let html = report(&dir, &ev);
    for (i, _) in expect.iter().enumerate() {
        assert!(html.contains(&format!("<tr><td><code>{}</code></td>", run.ids[i])), "{}", run.ids[i]);
    }
    assert!(html.contains("Monarch did not establish that no fork occurred"));
    assert!(!html.contains("forked"), "never claims a fork happened");
}

/// The reviewer's case: two tests' paths and digests swapped. Each digest
/// matches the file it names, so only the path rule can see it.
#[test]
fn swapped_paths_and_digests_are_refused_as_wrong_path() {
    let Some((root, commit)) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-cov-swap");
    let run = monarch_run(&root, &commit, &dir, |tests, _| {
        let (a, b) = (tests[0]["coverage_profile"].clone(), tests[1]["coverage_profile"].clone());
        tests[0]["coverage_profile"] = b;
        tests[1]["coverage_profile"] = a;
    });
    let (o, ev) = ingest(&root, &run, &dir, &[]);
    assert!(o.status.success(), "{}", err(&o));
    let v = evidence(&ev);
    for id in &run.ids[..2] {
        assert_eq!(coverage(&v, id)["reason"], "wrong-path", "{id}");
    }
}

// --- refused ------------------------------------------------------------------------

#[test]
fn a_run_with_no_usable_profile_is_refused_with_every_reason() {
    let Some((root, commit)) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-cov-none");
    let run = monarch_run(&root, &commit, &dir, |tests, _| {
        for t in tests.iter_mut() {
            let p = t["coverage_profile"].as_object_mut().unwrap();
            p.insert("state".into(), json!("absent"));
            p.remove("bytes");
            p.remove("sha256");
        }
    });
    let (o, ev) = ingest(&root, &run, &dir, &[]);
    assert!(!o.status.success());
    let e = err(&o);
    assert!(e.contains("coverage is unavailable"), "{e}");
    for id in &run.ids {
        assert!(e.contains(&format!("{id}: absent")), "{e}");
    }
    assert!(!ev.exists(), "no evidence is written");
}

#[test]
fn refused_combinations() {
    let Some((root, commit)) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-cov-refused");
    let run = monarch_run(&root, &commit, &dir, |_, _| {});
    // with --tests: two sources of per-test coverage
    let (o, _) = ingest(&root, &run, &dir, &["--tests", root.join("build/tests").to_str().unwrap()]);
    assert!(!o.status.success() && err(&o).contains("two sources of per-test coverage"), "{}", err(&o));
    // with a coverage export in the build directory: a second aggregate
    std::fs::copy(root.join("build/coverage.json"), run.build.join("coverage.json")).unwrap();
    let (o, _) = ingest(&root, &run, &dir, &[]);
    assert!(!o.status.success() && err(&o).contains("a coverage export is also given"), "{}", err(&o));
    std::fs::remove_file(run.build.join("coverage.json")).unwrap();
    // without --monarch-results
    let o = Command::new(BIN).args(["ingest", run.build.to_str().unwrap(), "--monarch-profiles", run.cov.to_str().unwrap()]).output().unwrap();
    assert!(!o.status.success() && err(&o).contains("--monarch-results"), "{}", err(&o));
}

#[test]
fn a_run_without_coverage_profiles_is_refused() {
    let Some((root, commit)) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-cov-noheader");
    let run = monarch_run(&root, &commit, &dir, |_, _| {});
    // the same run without the option: no coverage_profiles anywhere
    let text = std::fs::read_to_string(&run.results).unwrap();
    let lines: Vec<String> = text
        .lines()
        .map(|l| {
            let mut v: Value = serde_json::from_str(l).unwrap();
            v.as_object_mut().unwrap().remove("coverage_profiles");
            v.as_object_mut().unwrap().remove("coverage_profile");
            v.to_string()
        })
        .collect();
    std::fs::write(&run.results, lines.join("\n") + "\n").unwrap();
    let (o, _) = ingest(&root, &run, &dir, &[]);
    assert!(!o.status.success() && err(&o).contains("recorded no coverage profiles"), "{}", err(&o));
}

#[test]
fn a_run_of_another_build_is_refused() {
    let Some((root, commit)) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-cov-unbound");
    let run = monarch_run(&root, &commit, &dir, |_, _| {});
    // Monarch ran a different executable
    let text = std::fs::read_to_string(&run.results).unwrap();
    let exe = sha_hex(&std::fs::read(run.build.join("tests-instr")).unwrap());
    std::fs::write(&run.results, text.replacen(&exe, &"b".repeat(64), 1)).unwrap();
    let (o, _) = ingest(&root, &run, &dir, &[]);
    assert!(!o.status.success() && err(&o).contains("not bound to this build"), "{}", err(&o));
    // Monarch ran another commit
    let run = monarch_run(&root, &commit, &dir.join("rev"), |_, _| {});
    let text = std::fs::read_to_string(&run.results).unwrap();
    std::fs::write(&run.results, text.replacen(&commit, "1aa22502ed607cf46f2c8007c374c3c1b6da43a5", 1)).unwrap();
    let (o, _) = ingest(&root, &run, &dir.join("rev"), &[]);
    assert!(!o.status.success() && err(&o).contains("not bound to this build"), "{}", err(&o));
}

#[test]
fn records_that_disagree_with_each_other_are_refused() {
    let Some((root, commit)) = root() else { return };
    for (case, why) in [("summary", "the summary counts"), ("test", "carries no coverage profile")] {
        let dir = butterfly_testsupport::scratch_dir(&format!("monarch-cov-disagree-{case}"));
        let run = monarch_run(&root, &commit, &dir, |_, _| {});
        let text = std::fs::read_to_string(&run.results).unwrap();
        let lines: Vec<String> = text
            .lines()
            .enumerate()
            .map(|(n, l)| {
                let mut v: Value = serde_json::from_str(l).unwrap();
                match case {
                    "summary" if v["record"] == "summary" => v["coverage_profiles"]["collected"] = json!(0),
                    "test" if n == 1 => {
                        v.as_object_mut().unwrap().remove("coverage_profile");
                    }
                    _ => {}
                }
                v.to_string()
            })
            .collect();
        std::fs::write(&run.results, lines.join("\n") + "\n").unwrap();
        let (o, _) = ingest(&root, &run, &dir, &[]);
        assert!(!o.status.success() && err(&o).contains(why), "{case}: {}", err(&o));
    }
}

// --- credit and load ------------------------------------------------------------------

/// Every eligible test is credited, whatever its verdict (#20 decision).
#[test]
fn a_failing_tests_coverage_is_credited() {
    let Some((root, commit)) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-cov-fail");
    let run = monarch_run(&root, &commit, &dir, |tests, _| tests[0]["status"] = json!("fail"));
    let (o, ev) = ingest(&root, &run, &dir, &[]);
    assert!(o.status.success(), "{}", err(&o));
    let v = evidence(&ev);
    assert_eq!(coverage(&v, &run.ids[0])["eligible"], true);
    assert_eq!(v["tests"][0]["name"], run.ids[0]);
    // credited, and shown as the coverage of a failing test
    let html = report(&dir, &ev);
    assert!(html.contains(&format!("{} <span class=bad>(fail)</span>", run.ids[0])), "the matrix shows the verdict beside the test");
}

#[test]
fn tampered_coverage_decisions_are_refused_on_load() {
    let Some((root, commit)) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-cov-tamper");
    let run = monarch_run(&root, &commit, &dir, |_, _| {});
    let (o, ev) = ingest(&root, &run, &dir, &[]);
    assert!(o.status.success(), "{}", err(&o));
    let original = evidence(&ev);
    let tampers: [(&str, &str); 11] = [
        ("testRun", "is attributed as test run"),
        ("sha256", "no monarch-profile input is its file"),
        // the reviewer's #20 probes
        ("another-tests-digest", "no monarch-profile input is its file"),
        ("decision-removed", "carries no coverage decision"),
        ("binding-removed", "not recorded as bound"),
        ("run-unclaimed", "is attributed to no test"),
        // the reviewer's second #20 probe: two whole profile records swapped;
        // each decision now names a profile outside its own test's directory,
        // which the decision check (#21 review) refuses first
        ("profiles-swapped", "is not the one its profile gives"),
        // #21 review: a decision that contradicts its profile, a blank
        // reason on a collected profile, no profile in the aggregate, and
        // profile inputs with nothing else
        ("decision-contradicts-profile", "is not the one its profile gives"),
        ("blank-profile-reason", "has a reason exactly when it is unreadable"),
        ("none-in-aggregate", "no test's profile is in the aggregate"),
        ("orphaned-profile-inputs", "monarch-profile inputs, but no testResults"),
    ];
    for (what, why) in tampers {
        let mut v = original.clone();
        let other = v["testResults"]["tests"][1]["coverageProfile"].clone();
        let t = &mut v["testResults"]["tests"][0];
        match what {
            "testRun" => t["coverage"]["testRun"] = json!(1),
            "sha256" => t["coverageProfile"]["sha256"] = json!("f".repeat(64)),
            "another-tests-digest" => {
                t["coverageProfile"]["sha256"] = other["sha256"].clone();
                t["coverageProfile"]["bytes"] = other["bytes"].clone();
            }
            "decision-removed" => {
                t.as_object_mut().unwrap().remove("coverage");
            }
            "binding-removed" => {
                v["testResults"].as_object_mut().unwrap().remove("binding");
            }
            "run-unclaimed" => {
                t["coverage"].as_object_mut().unwrap().remove("testRun");
            }
            "decision-contradicts-profile" => {
                t["coverage"] = json!({"inAggregate": true, "eligible": false, "reason": "fork-free-not-established"});
                v["tests"] = json!([]);
                for t in v["testResults"]["tests"].as_array_mut().unwrap() {
                    t["coverage"].as_object_mut().unwrap().remove("testRun");
                }
            }
            "blank-profile-reason" => t["coverageProfile"]["reason"] = json!("   "),
            "none-in-aggregate" => {
                v["tests"] = json!([]);
                for t in v["testResults"]["tests"].as_array_mut().unwrap() {
                    t["coverage"] = json!({"inAggregate": false, "eligible": false, "reason": "wrong-path"});
                }
                v["provenance"]["inputs"].as_array_mut().unwrap().retain(|i| i["role"] != "monarch-profile");
            }
            "orphaned-profile-inputs" => {
                v.as_object_mut().unwrap().remove("testResults");
                v["tests"] = json!([]);
                v["provenance"]["inputs"].as_array_mut().unwrap().retain(|i| i["role"] != "coverage-binary" && i["role"] != "monarch-results");
            }
            _ => {
                let mine = t["coverageProfile"].clone();
                t["coverageProfile"] = other.clone();
                v["testResults"]["tests"][1]["coverageProfile"] = mine;
            }
        }
        let bad = dir.join(format!("bad-{what}.json"));
        std::fs::write(&bad, serde_json::to_vec(&v).unwrap()).unwrap();
        let o = Command::new(BIN).args(["summary", bad.to_str().unwrap()]).output().unwrap();
        assert!(!o.status.success() && err(&o).contains(why), "{what}: {}", err(&o));
    }
}

/// The reviewer's #20 probe: the build's own build-info names a tools
/// directory. It is data from the build under analysis, so nothing in it is
/// run, with or without --llvm-bin.
#[test]
fn the_builds_recorded_tools_are_never_run() {
    let Some((root, commit)) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-cov-tools");
    let run = monarch_run(&root, &commit, &dir, |_, _| {});
    let trap = dir.join("trap");
    std::fs::create_dir_all(&trap).unwrap();
    let marker = dir.join("ran");
    for tool in ["llvm-profdata", "llvm-cov"] {
        let p = trap.join(tool);
        std::fs::write(&p, format!("#!/bin/sh\ntouch '{}'\nexit 1\n", marker.display())).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let info = std::fs::read_to_string(run.build.join("build-info.txt")).unwrap();
    let info: String = info.lines().map(|l| if l.starts_with("llvm_bin=") { format!("llvm_bin={}\n", trap.display()) } else { format!("{l}\n") }).collect();
    std::fs::write(run.build.join("build-info.txt"), info).unwrap();
    // with the operator's tools: it works, and says the build named others
    let (o, ev) = ingest(&root, &run, &dir, &[]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(!marker.exists(), "the build's recorded tools were run");
    let caveats = evidence(&ev)["provenance"]["caveats"].to_string();
    assert!(caveats.contains("build-info records the build's LLVM tools in"), "{caveats}");
    // without them: discovery, never the build's directory
    let o = Command::new(BIN)
        .env_remove("BUTTERFLY_LLVM_BIN")
        .env_remove("LLVM_BIN")
        .args(["ingest", run.build.to_str().unwrap(), "--source-root", root.to_str().unwrap()])
        .args(["--monarch-results", run.results.to_str().unwrap(), "--monarch-profiles", run.cov.to_str().unwrap(), "-o", dir.join("ev2.json").to_str().unwrap()])
        .output()
        .unwrap();
    let _ = o;
    assert!(!marker.exists(), "the build's recorded tools were run");
}

/// The reviewer's #20 probe: the test's hash-named directory is a link to
/// a directory outside the coverage directory, holding the right file with
/// the right digest. The read is anchored to the coverage directory and
/// follows no link, so the profile is not used.
#[test]
fn a_profile_outside_the_coverage_directory_is_not_read() {
    let Some((root, commit)) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-cov-escape");
    let run = monarch_run(&root, &commit, &dir, |tests, cov| {
        let file = tests[0]["coverage_profile"]["file"].as_str().unwrap().to_string();
        let hashed = cov.join(file.split('/').next().unwrap());
        let outside = cov.parent().unwrap().join("outside");
        std::fs::rename(&hashed, &outside).unwrap();
        std::os::unix::fs::symlink(&outside, &hashed).unwrap();
    });
    let (o, ev) = ingest(&root, &run, &dir, &[]);
    assert!(o.status.success(), "{}", err(&o));
    let v = evidence(&ev);
    assert_eq!(coverage(&v, &run.ids[0]), json!({"inAggregate": false, "eligible": false, "reason": "wrong-path"}));
    let read: Vec<&str> = v["provenance"]["inputs"].as_array().unwrap().iter().filter(|i| i["role"] == "monarch-profile").map(|i| i["path"].as_str().unwrap()).collect();
    assert_eq!(read.len(), run.ids.len() - 1, "{read:?}");
}

/// The reviewer's #20 probe: t_clamp's own coverage reaches none of
/// LLR-LIM-002's lines and some of LLR-LIM-001's. The report says how much
/// each test reached of each requirement it cites, in the matrix's scope,
/// and says none as none rather than "attributed".
#[test]
fn the_report_shows_each_tests_reach_of_each_requirement() {
    let Some((root, commit)) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-cov-reach");
    let run = monarch_run(&root, &commit, &dir, |tests, _| tests[0]["requirements"] = json!(["LLR-LIM-001", "LLR-LIM-002"]));
    assert_eq!(run.ids[0], "t_clamp");
    let (o, ev) = ingest(&root, &run, &dir, &[]);
    assert!(o.status.success(), "{}", err(&o));
    let html = report(&dir, &ev);
    let row = |req: &str| -> String {
        let start = html.find(&format!("<tr><td><code>{req}</code></td><td><code>t_clamp</code>")).unwrap_or_else(|| panic!("{req}'s Monarch row"));
        html[start..start + html[start..].find("</tr>").unwrap()].to_string()
    };
    assert!(row("LLR-LIM-002").contains("its coverage reached 0 of"), "{}", row("LLR-LIM-002"));
    assert!(!row("LLR-LIM-002").contains("coverage attributed"));
    let one = row("LLR-LIM-001");
    let reached: usize = one.split("its coverage reached ").nth(1).and_then(|r| r.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or(0);
    assert!(reached > 0, "{one}");
}

/// The documented operator override order (#20 review): with no
/// --llvm-bin and no BUTTERFLY_LLVM_BIN, LLVM_BIN names the tools run.
#[test]
fn llvm_bin_in_the_environment_chooses_the_tools() {
    let Some((root, commit)) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-cov-llvm-bin");
    let run = monarch_run(&root, &commit, &dir, |_, _| {});
    let ev = dir.join("evidence.json");
    let o = Command::new(BIN)
        .env_remove("BUTTERFLY_LLVM_BIN")
        .env("LLVM_BIN", llvm_bin(&root))
        .args(["ingest", run.build.to_str().unwrap(), "--source-root", root.to_str().unwrap()])
        .args(["--monarch-results", run.results.to_str().unwrap(), "--monarch-profiles", run.cov.to_str().unwrap(), "-o", ev.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", err(&o));
    let v = evidence(&ev);
    let t = v["provenance"]["externalTools"].as_array().unwrap().iter().find(|t| t["name"] == "llvm-profdata").unwrap().clone();
    assert_eq!(Path::new(t["path"].as_str().unwrap()).parent().unwrap(), Path::new(&llvm_bin(&root)));
}

/// The reviewer's #20 P2: an ingest that fails after the private directory
/// is made, here on a missing profiles directory, leaves nothing in it.
#[test]
fn a_failed_ingest_leaves_no_private_copy() {
    let Some((root, commit)) = root() else { return };
    let dir = butterfly_testsupport::scratch_dir("monarch-cov-cleanup");
    let run = monarch_run(&root, &commit, &dir, |_, _| {});
    let tmp = dir.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let o = Command::new(BIN)
        .env("TMPDIR", &tmp)
        .args(["ingest", run.build.to_str().unwrap(), "--source-root", root.to_str().unwrap(), "--llvm-bin", &llvm_bin(&root)])
        .args(["--monarch-results", run.results.to_str().unwrap(), "--monarch-profiles", dir.join("no-such-dir").to_str().unwrap()])
        .args(["-o", dir.join("ev.json").to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!o.status.success() && err(&o).contains("cannot open the coverage directory"), "{}", err(&o));
    let left: Vec<_> = std::fs::read_dir(&tmp).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert!(left.is_empty(), "left behind: {left:?}");
}

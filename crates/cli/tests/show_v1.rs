// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Module 06, show the evidence: the V1 matrix, draft 1.1
//! (`module06-v1-freeze/BOUNDARY-AND-MATRIX-draft1.1.md`), with the freeze
//! review of c56de32 (P2-01 gate pairings, P2-02 read-only brackets), the nine
//! A · Mandatory rows only (mandatory first; B and C later).
//!
//! One clean sensor run is collected and ingested, and every row reads it:
//! requirement-line reach (RT61.01), claims agreement under the two
//! documents (RT62.01, RT62.01-AFTER, V10.1, V10.2), and the trace -- built,
//! gated and checked under both profiles (RT57.01, RT57.01-GATE,
//! S-development, S-release). Claims and the trace are kept apart: claims
//! agreeing says nothing about trace completeness, and the reverse.
//!
//! Every row is TEST (the behaviour exists, this pins it) except
//! RT57.01-GATE, which is RED: the gate names the failed obligations only
//! once feature G1 of the matrix exists. Its stale control pins what G1
//! must not change.
//!
//! Needs cmake, an LLVM clang and its llvm-profdata/llvm-cov (LLVM_BIN, or
//! Homebrew's llvm on macOS), and git.

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::Command;

// ------------------------------------------------------------ scoring

type R = Result<(), String>;

fn ensure(ok: bool, why: impl FnOnce() -> String) -> R {
    if ok {
        Ok(())
    } else {
        Err(why())
    }
}

/// Every row scored on its own, then all reported together.
struct Score {
    rows: Vec<(String, String)>,
}

impl Score {
    fn row(&mut self, name: &str, f: impl FnOnce() -> R) {
        let verdict = match catch_unwind(AssertUnwindSafe(f)) {
            Ok(Ok(())) => "ok".to_string(),
            Ok(Err(m)) => format!("FAIL: {m}"),
            Err(p) => format!("FAIL (panic): {}", p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()),
        };
        self.rows.push((name.to_string(), verdict));
    }

    fn finish(self) {
        let mut table = String::from("\nshow_v1\n");
        for (name, verdict) in &self.rows {
            let v: String = verdict.chars().take(1500).collect();
            table.push_str(&format!("  [{}] {name}: {v}\n", if verdict == "ok" { "ok" } else { "--" }));
        }
        eprintln!("{table}");
        let bad = self.rows.iter().filter(|(_, v)| v != "ok").count();
        assert_eq!(bad, 0, "{bad} of {} rows not ok:{table}", self.rows.len());
    }
}

// ------------------------------------------------------------ harness

fn bf(cwd: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_butterfly")).current_dir(cwd).args(args).output().expect("run butterfly");
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

fn sh(cwd: &Path, prog: &str, args: &[&str]) -> String {
    let out = Command::new(prog).current_dir(cwd).args(args).output().unwrap_or_else(|e| panic!("{prog}: {e}"));
    assert!(out.status.success(), "{prog} {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn llvm() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("LLVM_BIN").map(PathBuf::from).into_iter().collect();
    dirs.extend(["/opt/homebrew/opt/llvm/bin", "/usr/local/opt/llvm/bin", "/usr/lib/llvm-18/bin", "/usr/lib/llvm-19/bin", "/usr/lib/llvm-20/bin"].map(PathBuf::from));
    dirs.into_iter().find(|d| ["clang", "llvm-profdata", "llvm-cov"].iter().all(|t| d.join(t).is_file()))
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let p = e.path();
        if p.is_dir() {
            copy_dir(&p, &to.join(e.file_name()));
        } else {
            std::fs::copy(&p, to.join(e.file_name())).unwrap();
        }
    }
}

fn json(p: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))).unwrap()
}

/// Every file under `dir`, by its path inside it, with its SHA-256: what a
/// read-only command must leave as it was.
fn inventory(dir: &Path) -> BTreeMap<PathBuf, String> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.insert(p.strip_prefix(dir).unwrap().to_path_buf(), format!("{:x}", Sha256::digest(std::fs::read(&p).unwrap())));
            }
        }
    }
    out
}

/// examples/sensor in a repository of its own, configured, built with
/// coverage, collected and ingested: the clean, bound run every row reads.
struct S {
    p: PathBuf,
    collect: (i32, String),
    ingest: (i32, String),
}

fn fixture() -> Option<S> {
    let Some(llvm) = llvm() else {
        butterfly_testsupport::fixture_missing("an LLVM clang with llvm-profdata and llvm-cov (set LLVM_BIN)");
        return None;
    };
    if Command::new("cmake").arg("--version").output().map(|o| !o.status.success()).unwrap_or(true) {
        butterfly_testsupport::fixture_missing("cmake 3.21 or later");
        return None;
    }
    let d = butterfly_testsupport::scratch_dir("show-v1");
    let p = d.join("sensor");
    copy_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/sensor"), &p);
    std::fs::write(p.join(".gitignore"), "build/\nout/\n*.json\n*.txt\n").unwrap();
    let git = |args: &[&str]| {
        let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"];
        all.extend(args);
        sh(&p, "git", &all);
    };
    git(&["init", "-q"]);
    git(&["add", "-A"]);
    git(&["commit", "-qm", "sensor"]);
    let cc = format!("-DCMAKE_C_COMPILER={}", llvm.join("clang").display());
    let flags = "-DCMAKE_C_FLAGS=-fprofile-instr-generate -fcoverage-mapping -O0 -g".to_string();
    let mut args = vec!["-S", ".", "-B", "build", cc.as_str(), flags.as_str(), "-DCMAKE_BUILD_TYPE=Debug", "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON"];
    let sysroot;
    if cfg!(target_os = "macos") {
        sysroot = format!("-DCMAKE_OSX_SYSROOT={}", sh(&p, "xcrun", &["--show-sdk-path"]));
        args.push(&sysroot);
    }
    sh(&p, "cmake", &args);
    sh(&p, "cmake", &["--build", "build"]);
    let (c, o, e) = bf(&p, &["collect", "--build", "build", "--out", "out", "--config", "butterfly.toml", "--llvm-bin", llvm.to_str().unwrap()]);
    let collect = (c, o + &e);
    let (c, o, e) = bf(&p, &["ingest", "build", "--run", "out", "--config", "butterfly.toml", "-o", "ev.json"]);
    let ingest = (c, o + &e);
    Some(S { p, collect, ingest })
}

// ------------------------------------------------------------ reading

const NOMINAL: &str = "accepts_valid_reading";
const FAULT: &str = "rejects_invalid_reading";

/// The controller.c lines a test's own bound execution reached.
fn reached(ev: &Value, test: &str) -> Option<Vec<u64>> {
    let file = ev["files"].as_array()?.iter().find(|f| f["path"].as_str().is_some_and(|p| p.ends_with("src/controller.c")))?["id"].as_u64()?;
    let run = ev["tests"].as_array()?.iter().find(|t| t["name"] == test)?;
    let mut lines = Vec::new();
    for range in run["lines"][file.to_string()].as_array()? {
        let (a, b) = (range[0].as_u64()?, range[1].as_u64()?);
        lines.extend(a..=b);
    }
    Some(lines)
}

/// process_reading's tagged lines: line → requirements.
fn tagged(ev: &Value) -> Option<BTreeMap<u64, Vec<String>>> {
    let f = ev["functions"].as_array()?.iter().find(|f| f["name"] == "process_reading")?;
    Some(f["lineRequirements"].as_object()?.iter().map(|(l, r)| (l.parse().unwrap(), r.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect())).collect())
}

/// The failed obligations of a `trace check --json` report, as
/// `obligation item`.
fn failed(rep: &Value) -> Vec<String> {
    let mut v: Vec<String> = rep["obligations"]
        .as_array()
        .map(|a| a.iter().filter(|o| o["fails"] == true).map(|o| format!("{} {}", o["obligation"].as_str().unwrap_or(""), o["item"].as_str().unwrap_or(""))).collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// Both tests passed, each credited through its own execution of `run`.
fn both_credited(rep: &Value, run: &str) -> R {
    let x = rep["executions"].as_array().ok_or("no executions in the report")?;
    let mut tests: Vec<&str> = x.iter().map(|e| e["test"].as_str().unwrap_or("")).collect();
    tests.sort();
    ensure(tests == [NOMINAL, FAULT], || format!("executions {tests:?}"))?;
    ensure(x.iter().all(|e| e["ended"] == "pass" && e["credit"] == "credited" && e["run"] == run), || format!("{x:?}"))
}

const COUNTS: &str = "18 satisfied · 0 declared · 4 gaps · 0 not checked · 0 not applicable";

#[test]
fn module06_mandatory_rows() {
    let Some(s) = fixture() else { return };
    let p = &s.p;
    let mut score = Score { rows: Vec::new() };
    // the precondition of every row: a clean run, both tests passed, bound
    assert_eq!(s.collect.0, 0, "collect: {}", s.collect.1);
    assert!(s.collect.1.contains("2 pass, 0 fail"), "{}", s.collect.1);
    assert_eq!(s.ingest.0, 0, "ingest: {}", s.ingest.1);
    let ev = json(&p.join("ev.json"));
    let run = json(&p.join("out/run-record.json"))["run_id"].as_str().unwrap().to_string();
    let revision = sh(p, "git", &["rev-parse", "HEAD"]);
    for t in ev["tests"].as_array().unwrap() {
        assert_eq!(t["execution"]["run"], run.as_str(), "{t}");
    }
    for doc in ["before", "after"] {
        let (c, _, e) = bf(p, &["requirements", &format!("claims/{doc}.yaml"), "-o", &format!("req-{doc}.json")]);
        assert_eq!(c, 0, "requirements {doc}: {e}");
    }
    // Read-only (review P2-02): every command a row runs is bracketed by a
    // full path-to-digest inventory of the project -- run, build, evidence,
    // trace inputs, config, both documents, their converted forms and every
    // sidecar -- and only the command's own destination may change.
    let ro = |args: &[&str], allow: &[&str]| -> Result<(i32, String, String), String> {
        let a = inventory(p);
        let r = bf(p, args);
        let b = inventory(p);
        let changed: BTreeSet<&PathBuf> = a.keys().chain(b.keys()).filter(|f| a.get(*f) != b.get(*f) && !allow.iter().any(|x| Path::new(x) == f.as_path())).collect();
        ensure(changed.is_empty(), || format!("{args:?} changed {changed:?}"))?;
        Ok(r)
    };
    // the sidecars the rows read, each built before any row, writing only
    // itself: trace.json for the claims rows to leave alone (RT62.01: no
    // change to trace execution history), trace-57.json for RT57.01 and its
    // gate, trace-rel.json (release) for the gate's release and stale pairs
    let build = |out: &str, profile: &str| ro(&["trace", "build", "--evidence", "ev.json", "--profile", profile, "-o", out], &[out]).unwrap();
    let (c, _, e) = build("trace.json", "development");
    assert_eq!(c, 0, "trace build: {e}");
    let (c57, out57, e57) = build("trace-57.json", "development");
    let (c, _, e) = build("trace-rel.json", "release");
    assert_eq!(c, 0, "trace build --profile release: {e}");
    // after a claims run the sidecar is still current: claims changed no
    // trace input
    let current = || -> R {
        let (c, out, e) = ro(&["check", "ev.json", "--trace", "trace.json", "--no-resolutions"], &[])?;
        ensure(c == 3 && !(out.clone() + &e).contains("stale"), || format!("the sidecar is no longer current: exit {c}: {out}{e}"))
    };
    let credited = || -> R {
        let (_, out, _) = ro(&["trace", "check", "--evidence", "ev.json", "--json"], &[])?;
        both_credited(&serde_json::from_str(&out).map_err(|e| format!("{e}: {out}"))?, &run)
    };

    score.row(
        "RT61.01: line reach: only line 11 is LLR-SENSOR-01's tag; the nominal test reaches 0/1 of it and the fault test 1/1; line 13 is LLR-SENSOR-02's, reached inversely",
        || {
            let tags = tagged(&ev).ok_or("process_reading has no line requirements")?;
            let want: BTreeMap<u64, Vec<String>> = [(11, vec!["LLR-SENSOR-01".to_string()]), (13, vec!["LLR-SENSOR-02".to_string()])].into();
            ensure(tags == want, || format!("tagged lines {tags:?}"))?;
            let (n, f) = (reached(&ev, NOMINAL).ok_or("no nominal reach")?, reached(&ev, FAULT).ok_or("no fault reach")?);
            ensure(!n.contains(&11) && f.contains(&11), || format!("line 11: nominal {n:?}, fault {f:?}"))?;
            ensure(n.contains(&13) && !f.contains(&13), || format!("line 13: nominal {n:?}, fault {f:?}"))?;
            // the reach is each test's own bound execution: the export it
            // was read from is that execution's, by digest, and the run
            // record maps that execution to this test
            let record = json(&p.join("out/run-record.json"));
            for t in ev["tests"].as_array().unwrap() {
                let x = &t["execution"];
                let id = x["execution"].as_str().ok_or_else(|| format!("no execution: {t}"))?;
                ensure(x["run"] == run.as_str() && x["test"] == t["name"], || format!("{t}"))?;
                let mapped = record["executions"].as_array().unwrap().iter().any(|e| e["id"] == id && e["test"] == t["name"]);
                let export = format!("out/executions/{id}/coverage.json");
                let digest = format!("{:x}", Sha256::digest(std::fs::read(p.join(&export)).unwrap_or_default()));
                ensure(mapped && t["path"] == export.as_str() && x["exportSha256"] == digest.as_str(), || format!("{} is not bound to its own execution {id}: {t}", t["name"]))?;
            }
            credited()
        },
    );

    let claims = |doc: &str| -> Result<(i32, Value, String), String> {
        let (c, out, e) = ro(&["claims", "ev.json", "--requirements", &format!("req-{doc}.json"), "--json"], &[])?;
        Ok((c, serde_json::from_str(&out).unwrap_or(Value::Null), e))
    };
    let empty = |v: &Value, k: &str| v[k].as_array().is_some_and(Vec::is_empty);

    score.row(
        "RT62.01: the before document alone on the bound measurement: test-does-not-reach on LLR-SENSOR-01 (exit 3); nothing in the project changed, the sidecar still current",
        || {
            let (c, v, e) = claims("before")?;
            ensure(c == 3, || format!("exit {c}: {e}"))?;
            let d = v["disagreements"].as_array().ok_or("no disagreements")?;
            ensure(d.len() == 1 && d[0]["kind"] == "test-does-not-reach" && d[0]["requirement"] == "LLR-SENSOR-01" && d[0]["claimed"] == NOMINAL, || format!("{v}"))?;
            ensure(v["agreed"] == serde_json::json!(["LLR-SENSOR-02"]), || format!("{v}"))?;
            current()
        },
    );
    score.row("RT62.01-AFTER: only the document substituted: two agreed, none unchecked, exit 0; nothing in the project changed", || {
        let (c, v, e) = claims("after")?;
        ensure(c == 0, || format!("exit {c}: {e}"))?;
        let mut agreed: Vec<&str> = v["agreed"].as_array().ok_or("no agreed")?.iter().filter_map(Value::as_str).collect();
        agreed.sort();
        ensure(agreed == ["LLR-SENSOR-01", "LLR-SENSOR-02"], || format!("{v}"))?;
        ensure(empty(&v, "disagreements") && empty(&v, "notChecked") && empty(&v, "unclaimed"), || format!("{v}"))?;
        current()
    });
    // V10.1/V10.2: the claims exit, captured apart from the test and import
    // exits, on the identical measurement of one clean revision
    let identities = || -> R {
        ensure(s.collect.0 == 0 && s.ingest.0 == 0, || "collect or ingest failed".into())?;
        let src = &ev["provenance"]["sourceRevision"];
        ensure(src["id"]["revision"] == revision.as_str() && src["state"] == "clean", || format!("the evidence is not of clean revision {revision}: {src}"))?;
        credited()
    };
    score.row("V10.1: approved before.yaml against the identical C measurement: test-does-not-reach on LLR-SENSOR-01, the nominal test passed but did not reach line 11; claims exit 3 while collect and ingest exited 0", || {
        let (c, _, e) = ro(&["claims", "ev.json", "--requirements", "req-before.json"], &[])?;
        ensure(c == 3 && e.contains("[test-does-not-reach] LLR-SENSOR-01"), || format!("exit {c}: {e}"))?;
        let (_, v, _) = claims("before")?;
        ensure(v["disagreements"][0]["claimed"] == NOMINAL, || format!("{v}"))?;
        ensure(!reached(&ev, NOMINAL).unwrap_or_default().contains(&11), || "the nominal test reached line 11".into())?;
        identities()
    });
    score.row("V10.2: approved after.yaml against the identical measurement: two agreements, none disagreeing or unchecked; the fault test reached line 11, the nominal line 13; claims exit 0", || {
        let (c, v, e) = claims("after")?;
        ensure(c == 0 && v["agreed"].as_array().is_some_and(|a| a.len() == 2) && empty(&v, "disagreements") && empty(&v, "notChecked"), || format!("exit {c}: {v} {e}"))?;
        let (n, f) = (reached(&ev, NOMINAL).unwrap_or_default(), reached(&ev, FAULT).unwrap_or_default());
        ensure(f.contains(&11) && n.contains(&13), || format!("nominal {n:?}, fault {f:?}"))?;
        identities()
    });

    // the trace: built from valid evidence whose check fails, gated, and
    // checked under both profiles
    score.row(
        "RT57.01: a current butterfly-trace/1 is published from valid evidence and a failing check (exit 0); it records the failing verdict, and nothing says the gate passed",
        || {
            ensure(c57 == 0, || format!("exit {c57}: {e57}"))?;
            let said = out57.clone() + &e57;
            ensure(said.contains(COUNTS) && said.contains("the check fails under development") && !said.to_lowercase().contains("pass"), || said.clone())?;
            let t = json(&p.join("trace-57.json"));
            ensure(t["schema"] == "butterfly-trace/1" && t["profile"] == "development", || format!("schema {}, profile {}", t["schema"], t["profile"]))?;
            let failed = failed(&t["report"]);
            ensure(failed == ["O-REQ-NORMAL LLR-SENSOR-01"] && t["report"]["exit"] == 3, || format!("recorded {failed:?}, exit {}", t["report"]["exit"]))?;
            // current: an export against the same inputs is not refused
            let (c, _, e) =
                ro(&["trace", "export", "--trace", "trace-57.json", "--evidence", "ev.json", "--format", "json", "-o", "trace-57-export.json"], &["trace-57-export.json"])?;
            ensure(c == 0, || format!("the sidecar is not current: {e}"))
        },
    );
    // RT57.01-GATE (review P2-01): the gate in all three pairings of
    // sidecar and profile, text and JSON, each read-only. The text's detail
    // lines are the indented lines under the one trace BREACH line; they
    // and the JSON `failed` objects are compared whole, as multisets (order
    // free, duplicates kept); the closing FAIL line is checked apart.
    let gate = |sidecar: &str, profile: &str| -> Result<(String, Vec<String>, Value, String), String> {
        let args = ["check", "ev.json", "--trace", sidecar, "--trace-profile", profile, "--no-resolutions"];
        let (c, out, e) = ro(&args, &[])?;
        let mut with_json = args.to_vec();
        with_json.push("--json");
        let (cj, js, ej) = ro(&with_json, &[])?;
        let said = out + &e;
        ensure(c == 3 && cj == 3, || format!("exit {c} (text), {cj} (json): {said}"))?;
        let v: Value = serde_json::from_str(&js).map_err(|x| format!("{x}: {js}{ej}"))?;
        let traces: Vec<&Value> = v["breaches"].as_array().map(|b| b.iter().filter(|x| x["kind"] == "trace").collect()).unwrap_or_default();
        ensure(v["passed"] == false && traces.len() == 1, || format!("json: {v}"))?;
        let lines: Vec<&str> = said.lines().collect();
        let at: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| l.starts_with("BREACH  trace")).map(|(i, _)| i).collect();
        ensure(at.len() == 1, || format!("not exactly one trace BREACH line: {said}"))?;
        let details: Vec<String> = lines[at[0] + 1..].iter().take_while(|l| l.starts_with(' ')).map(|l| l.trim().to_string()).collect();
        let rest = &lines[at[0] + 1 + details.len()..];
        ensure(rest.first().is_some_and(|l| l.starts_with("FAIL     1 breach(es) in ev.json")), || format!("the FAIL line does not follow the details: {said}"))?;
        Ok((lines[at[0]].to_string(), details, traces[0].clone(), said.clone()))
    };
    let multiset = |mut v: Vec<String>| {
        v.sort();
        v
    };
    let entries = |b: &Value| -> Vec<String> { multiset(b["failed"].as_array().map(|a| a.iter().map(Value::to_string).collect()).unwrap_or_default()) };
    let release_four = [
        ("O-REQ-NORMAL", "LLR-SENSOR-01", "no active normal-range test case"),
        ("O-REQ-ROB", "LLR-SENSOR-02", "no active robustness test case"),
        ("O-CODE-REQ", "driver.c::main", "implements no requirement"),
        ("O-CODE-REQ", "src/controller.c::enter_safe_state", "implements no requirement"),
    ];
    let want = |rows: &[(&str, &str, &str)]| -> (Vec<String>, Vec<String>) {
        (
            multiset(rows.iter().map(|(o, i, r)| format!("{o} {i}: {r}")).collect()),
            multiset(rows.iter().map(|(o, i, r)| serde_json::json!({"obligation": o, "item": i, "outcome": "gap", "reason": r}).to_string()).collect()),
        )
    };
    score.row("RT57.01-GATE (RED, G1) development sidecar, development gate: not stale; the summary line, then exactly one detail, O-REQ-NORMAL LLR-SENSOR-01 with its reason, in text and JSON", || {
        let (summary, details, b, _) = gate("trace-57.json", "development")?;
        ensure(summary.ends_with("the trace fails under development: 0 errors, 1 failed obligations"), || summary.clone())?;
        let (text, js) = want(&release_four[..1]);
        ensure(multiset(details.clone()) == text, || format!("details {details:?}"))?;
        ensure(entries(&b) == js, || format!("{b}"))
    });
    score.row("RT57.01-GATE (RED, G1) release sidecar, release gate: not stale; the summary line, then the four failed obligations, each once, in text and JSON", || {
        let (summary, details, b, _) = gate("trace-rel.json", "release")?;
        ensure(summary.ends_with("the trace fails under release: 0 errors, 4 failed obligations"), || summary.clone())?;
        let (text, js) = want(&release_four);
        ensure(multiset(details.clone()) == text, || format!("details {details:?}"))?;
        ensure(entries(&b) == js, || format!("{b}"))
    });
    score.row("RT57.01-GATE (stale control, G1) release sidecar, development gate: stale for the profile in text and JSON, no detail line, no failed key", || {
        let (summary, details, b, said) = gate("trace-rel.json", "development")?;
        let stale = "trace-rel.json is stale: the trace was built under the release profile, and is used under development";
        ensure(summary.ends_with(stale) && b["message"] == stale, || format!("{summary} / {b}"))?;
        ensure(details.is_empty() && b.get("failed").is_none(), || format!("details {details:?}, {b}"))?;
        // nowhere in the output, not only under the breach
        ensure(release_four.iter().all(|(o, i, _)| !said.contains(&format!("{o} {i}"))), || format!("a stale sidecar's obligation is shown: {said}"))
    });
    let check = |profile: &str| -> Result<(i32, String, Value), String> {
        let (c, out, e) = ro(&["trace", "check", "--evidence", "ev.json", "--profile", profile], &[])?;
        let (cj, js, _) = ro(&["trace", "check", "--evidence", "ev.json", "--profile", profile, "--json"], &[])?;
        ensure(cj == c, || format!("--json exits {cj}, text {c}"))?;
        Ok((c, out + &e, serde_json::from_str(&js).unwrap_or(Value::Null)))
    };
    score.row("S-development: 18 satisfied and four gaps, one failed obligation (O-REQ-NORMAL on LLR-SENSOR-01), exit 3; both tests passed and credited", || {
        let (c, said, rep) = check("development")?;
        ensure(c == 3 && said.contains(COUNTS) && said.contains("· 1 failed obligations"), || format!("exit {c}: {said}"))?;
        ensure(failed(&rep) == ["O-REQ-NORMAL LLR-SENSOR-01"], || format!("{:?}", failed(&rep)))?;
        both_credited(&rep, &run)
    });
    score.row("S-release: the same 18 satisfied and four gaps, four failed obligations, exit 3; both tests passed and credited", || {
        let (c, said, rep) = check("release")?;
        ensure(c == 3 && said.contains(COUNTS) && said.contains("· 4 failed obligations"), || format!("exit {c}: {said}"))?;
        let want = ["O-CODE-REQ driver.c::main", "O-CODE-REQ src/controller.c::enter_safe_state", "O-REQ-NORMAL LLR-SENSOR-01", "O-REQ-ROB LLR-SENSOR-02"];
        ensure(failed(&rep) == want, || format!("{:?}", failed(&rep)))?;
        both_credited(&rep, &run)
    });
    score.finish();
}

// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The Phase 1 slice end to end on examples/sensor (setup plan r6.1 §4.1):
//! `butterfly collect` runs each CTest test on its own and closes the run;
//! `ingest --run` binds each test's coverage to its own execution; claims
//! and the trace read only that; and a run whose links are broken after it
//! closed -- profiles or exports exchanged, the record edited -- is refused
//! whole (exit 3), with nothing written. An export that only carries a
//! test's name (`--tests`) gives no per-test reach at all: exchanged, it
//! once made a wrong claim agree (BF-SETUP-069, -070; review finding A2).
//!
//! Needs cmake, an LLVM clang and its llvm-profdata/llvm-cov (LLVM_BIN, or
//! Homebrew's llvm on macOS), and git.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

fn bf(cwd: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_butterfly")).current_dir(cwd).args(args).output().expect("run butterfly");
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

fn sh(cwd: &Path, prog: &str, args: &[&str]) {
    let out = Command::new(prog).current_dir(cwd).args(args).output().unwrap_or_else(|e| panic!("{prog}: {e}"));
    assert!(out.status.success(), "{prog} {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

/// The LLVM tools and the clang beside them.
fn llvm() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("LLVM_BIN").map(PathBuf::from).into_iter().collect();
    dirs.extend(["/opt/homebrew/opt/llvm/bin", "/usr/local/opt/llvm/bin", "/usr/lib/llvm-18/bin", "/usr/lib/llvm-19/bin", "/usr/lib/llvm-20/bin"].map(PathBuf::from));
    dirs.into_iter().find(|d| ["clang", "llvm-profdata", "llvm-cov"].iter().all(|t| d.join(t).is_file()))
}

fn exchange(dir: &Path, a: &Path, b: &Path) {
    let t = dir.join("exchange.tmp");
    std::fs::rename(a, &t).unwrap();
    std::fs::rename(b, a).unwrap();
    std::fs::rename(&t, b).unwrap();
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

/// examples/sensor, committed in a repository of its own, configured and
/// built with coverage; `None` where the tools are missing.
fn project(tag: &str) -> Option<(PathBuf, PathBuf)> {
    project_with(tag, "")
}

/// [`project`], with `extra` added to the C flags.
fn project_with(tag: &str, extra: &str) -> Option<(PathBuf, PathBuf)> {
    let Some(llvm) = llvm() else {
        butterfly_testsupport::fixture_missing("an LLVM clang with llvm-profdata and llvm-cov (set LLVM_BIN)");
        return None;
    };
    if Command::new("cmake").arg("--version").output().map(|o| !o.status.success()).unwrap_or(true) {
        butterfly_testsupport::fixture_missing("cmake 3.21 or later");
        return None;
    }
    let d = butterfly_testsupport::scratch_dir(&format!("collect-{tag}"));
    let p = d.join("sensor");
    copy_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/sensor"), &p);
    std::fs::write(p.join(".gitignore"), "build/\nout/\n").unwrap();
    sh(&p, "git", &["init", "-q"]);
    sh(&p, "git", &["add", "-A"]);
    sh(&p, "git", &["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false", "commit", "-qm", "sensor"]);
    let cc = format!("-DCMAKE_C_COMPILER={}", llvm.join("clang").display());
    let flags = format!("-DCMAKE_C_FLAGS=-fprofile-instr-generate -fcoverage-mapping -O0 -g {extra}");
    let mut args = vec!["-S", ".", "-B", "build", cc.as_str(), flags.as_str(), "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON"];
    let sysroot;
    if cfg!(target_os = "macos") {
        let out = Command::new("xcrun").arg("--show-sdk-path").output().unwrap();
        sysroot = format!("-DCMAKE_OSX_SYSROOT={}", String::from_utf8_lossy(&out.stdout).trim());
        args.push(&sysroot);
    }
    sh(&p, "cmake", &args);
    sh(&p, "cmake", &["--build", "build"]);
    Some((p, llvm))
}

fn collect(p: &Path, llvm: &Path, out: &str) -> (i32, String, String) {
    bf(p, &["collect", "--build", "build", "--out", out, "--config", "butterfly.toml", "--llvm-bin", llvm.to_str().unwrap()])
}

fn json(p: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

/// The lines of controller.c a test run of the evidence reached.
fn reached(ev: &Value, test: &str) -> Vec<u64> {
    let file = ev["files"].as_array().unwrap().iter().position(|f| f["path"].as_str().is_some_and(|p| p.ends_with("controller.c"))).unwrap();
    let run = ev["tests"].as_array().unwrap().iter().find(|t| t["name"] == test).unwrap_or_else(|| panic!("no run of {test}"));
    let mut lines = Vec::new();
    for r in run["lines"][file.to_string()].as_array().map(Vec::as_slice).unwrap_or_default() {
        let (a, b) = (r[0].as_u64().unwrap(), r[1].as_u64().unwrap());
        lines.extend(a..=b);
    }
    lines
}

#[test]
fn a_collected_run_binds_each_tests_reach_and_the_trace_and_claims_read_it() {
    let Some((p, llvm)) = project("bind") else { return };
    let (code, _, err) = collect(&p, &llvm, "out");
    assert_eq!(code, 0, "collect: {err}");
    let record = json(&p.join("out/run-record.json"));
    assert_eq!(record["schema"], "butterfly-collection/1");
    let run_id = record["run_id"].as_str().unwrap().to_string();
    let tests: Vec<&str> = record["executions"].as_array().unwrap().iter().map(|x| x["test"].as_str().unwrap()).collect();
    assert_eq!(tests, ["accepts_valid_reading", "rejects_invalid_reading"]);
    for x in record["executions"].as_array().unwrap() {
        assert_eq!(x["outcome"], "pass");
        assert_eq!(x["profiles"].as_array().unwrap().len(), 1, "one process, one profile, in its own folder");
    }
    // T01 and COL-01: two uniquely selected invocations, each with its exact
    // CTest selection, CTest's own exit, a JUnit report of that test alone
    // and its own profile inventory, in a folder of its own
    let exe = record["build"]["executable"].as_str().unwrap().to_string();
    let mut folders = std::collections::BTreeSet::new();
    for (k, (x, test)) in record["executions"].as_array().unwrap().iter().zip(["accepts_valid_reading", "rejects_invalid_reading"]).enumerate() {
        let id = format!("e{}", k + 1);
        assert_eq!(x["id"], id.as_str());
        assert_eq!(x["ctest"]["args"], serde_json::json!(["--no-tests=error", "-R", format!("^{test}$"), "--output-junit", format!("executions/{id}/junit.xml")]), "{x}");
        assert_eq!(x["ctest"]["exit"], 0, "{x}");
        let xml = std::fs::read_to_string(p.join("out").join(x["junit"]["path"].as_str().unwrap())).unwrap();
        assert_eq!(xml.matches("<testcase ").count(), 1, "{xml}");
        assert!(xml.contains(&format!("<testcase name=\"{test}\"")), "{xml}");
        assert!(x["profiles"][0]["path"].as_str().unwrap().starts_with(&format!("executions/{id}/")), "{x}");
        folders.insert(x["profiles"][0]["path"].as_str().unwrap().rsplit_once('/').unwrap().0.to_string());
        // the identity map: the inventory lists each test as CTest registers
        // it, one per execution, running the executable the run hashed
        let listed = &record["inventory"][k];
        assert_eq!((&listed["test"], &listed["command"][0]), (&Value::from(test), &Value::from(exe.as_str())), "{listed}");
    }
    assert_eq!(folders.len(), 2, "one fresh folder per test");
    assert_eq!(record["inventory"].as_array().unwrap().len(), 2);
    // the generic results: their header carries the run and the trace's
    // versions, then one line per execution; no manual producer
    let results = std::fs::read_to_string(p.join("out/results.jsonl")).unwrap();
    let header: Value = serde_json::from_str(results.lines().next().unwrap()).unwrap();
    assert_eq!(header["run_id"], record["run_id"]);
    assert!(header["case_versions"].as_object().is_some_and(|v| !v.is_empty()) && header["procedure_versions"].as_object().is_some_and(|v| !v.is_empty()), "{header}");
    assert_eq!(results.lines().count(), 3, "{results}");

    let (code, _, err) = bf(&p, &["ingest", "build", "--run", "out", "--config", "butterfly.toml", "-o", "ev.json"]);
    assert_eq!(code, 0, "ingest --run: {err}");
    let ev = json(&p.join("ev.json"));
    for t in ev["tests"].as_array().unwrap() {
        let link = &t["execution"];
        assert_eq!(link["adapter"], "generic");
        assert_eq!(link["run"], run_id.as_str());
        assert_eq!(link["test"], t["name"]);
    }
    // line 11 is LLR-SENSOR-01's (the safe state), line 13 LLR-SENSOR-02's
    assert!(reached(&ev, "rejects_invalid_reading").contains(&11) && !reached(&ev, "rejects_invalid_reading").contains(&13));
    assert!(reached(&ev, "accepts_valid_reading").contains(&13) && !reached(&ev, "accepts_valid_reading").contains(&11));

    // the document's wrong claim disagrees; corrected, it agrees
    for (doc, want) in [("before", 3), ("after", 0)] {
        let req = format!("req-{doc}.json");
        let (c, _, e) = bf(&p, &["requirements", &format!("claims/{doc}.yaml"), "-o", &req]);
        assert_eq!(c, 0, "{e}");
        let (c, _, e) = bf(&p, &["claims", "ev.json", "--requirements", &req]);
        assert_eq!(c, want, "claims {doc}: {e}");
    }
    let (_, _, e) = bf(&p, &["claims", "ev.json", "--requirements", "req-before.json"]);
    assert!(e.contains("[test-does-not-reach] LLR-SENSOR-01"), "{e}");

    // the trace binds the results to this build and credits both tests
    let (c, out, e) = bf(&p, &["trace", "check", "--evidence", "ev.json"]);
    assert_eq!(c, 3, "{out}{e}");
    assert!(out.contains(&format!("run {run_id} · 2 tests · no retries allowed · bound to the analysed build")), "{out}");
    assert!(out.contains("18 satisfied · 0 declared · 4 gaps · 0 not checked"), "{out}");
    let (_, out, _) = bf(&p, &["trace", "check", "--evidence", "ev.json", "--json"]);
    let rep: Value = serde_json::from_str(&out).unwrap();
    for x in rep["executions"].as_array().unwrap() {
        assert_eq!(x["run"], run_id.as_str());
        assert_eq!(x["credit"], "credited", "{x}");
    }
}

#[test]
fn a_run_whose_links_were_broken_after_it_closed_is_refused_whole() {
    let Some((p, llvm)) = project("broken") else { return };
    let (code, _, err) = collect(&p, &llvm, "out");
    assert_eq!(code, 0, "collect: {err}");
    let (code, _, err) = bf(&p, &["ingest", "build", "--run", "out", "-o", "ev.json"]);
    assert_eq!(code, 0, "{err}");
    let kept = std::fs::read(p.join("ev.json")).unwrap();

    fn profile(run: &Path, e: &str) -> PathBuf {
        std::fs::read_dir(run.join("executions").join(e)).unwrap().map(|x| x.unwrap().path()).find(|x| x.extension().is_some_and(|x| x == "profraw")).unwrap()
    }
    type Break = Box<dyn Fn(&Path)>;
    let cases: Vec<(&str, Break, &str)> = vec![
        ("exports", Box::new(|r: &Path| exchange(r, &r.join("executions/e1/coverage.json"), &r.join("executions/e2/coverage.json"))), "e1's export"),
        (
            "profiles",
            Box::new(|r: &Path| {
                let (a, b) = (profile(r, "e1"), profile(r, "e2"));
                let (ta, tb) = (r.join("executions/e1").join(b.file_name().unwrap()), r.join("executions/e2").join(a.file_name().unwrap()));
                std::fs::rename(&a, r.join("a.tmp")).unwrap();
                std::fs::rename(&b, &tb).unwrap();
                std::fs::rename(r.join("a.tmp"), &ta).unwrap();
            }),
            "e1's profile",
        ),
        (
            "names",
            Box::new(|r: &Path| {
                let path = r.join("run-record.json");
                let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
                let x = v["executions"].as_array_mut().unwrap();
                let (a, b) = (x[0]["test"].clone(), x[1]["test"].clone());
                x[0]["test"] = b;
                x[1]["test"] = a;
                std::fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
            }),
            "changed after the run closed",
        ),
        (
            "outcome",
            Box::new(|r: &Path| {
                let path = r.join("results.jsonl");
                let t = std::fs::read_to_string(&path).unwrap();
                std::fs::write(&path, t.replacen("\"outcome\":\"pass\"", "\"outcome\":\"fail\"", 1)).unwrap();
            }),
            "the results",
        ),
    ];
    let more: Vec<(&str, Break, &str)> = vec![
        // BIND-08: a file added after the run closed
        ("added", Box::new(|r: &Path| std::fs::write(r.join("executions/e1/extra.profraw"), b"x").unwrap()), "executions/e1/extra.profraw, which its record does not list"),
        // BIND-09: a listed file deleted
        (
            "deleted",
            Box::new(|r: &Path| std::fs::remove_file(r.join("executions/e2/coverage.profdata")).unwrap()),
            "e2's profile data executions/e2/coverage.profdata cannot be read",
        ),
        // BIND-13: the JUnit reports exchanged
        ("junit", Box::new(|r: &Path| exchange(r, &r.join("executions/e1/junit.xml"), &r.join("executions/e2/junit.xml"))), "e1's JUnit report"),
        // BIND-02: one profile overwritten with the other's bytes
        ("overwritten", Box::new(|r: &Path| std::fs::copy(profile(r, "e1"), profile(r, "e2")).map(drop).unwrap()), "e2's profile"),
    ];
    for (what, broken, named) in cases.into_iter().chain(more) {
        let run = p.join(format!("out-{what}"));
        copy_dir(&p.join("out"), &run);
        broken(&run);
        let (code, _, err) = bf(&p, &["ingest", "build", "--run", run.to_str().unwrap(), "-o", "ev.json"]);
        assert_eq!(code, 3, "{what}: {err}");
        assert!(err.contains(named), "{what}: the broken link is named: {err}");
        assert!(err.contains("no test of this run is credited"), "{err}");
        assert_eq!(std::fs::read(p.join("ev.json")).unwrap(), kept, "{what}: nothing is written");
    }
    // a rebuilt executable is no longer the one the tests ran
    std::fs::write(p.join("src/controller.c"), std::fs::read_to_string(p.join("src/controller.c")).unwrap() + "\nint rebuilt(void) { return 1; }\n").unwrap();
    sh(&p, "cmake", &["--build", "build"]);
    let (code, _, err) = bf(&p, &["ingest", "build", "--run", "out", "-o", "ev.json"]);
    assert_eq!(code, 3, "{err}");
    assert!(err.contains("rebuilt after the run"), "{err}");
}

#[test]
fn exports_that_only_carry_a_tests_name_give_no_reach_even_exchanged() {
    // the defect this slice closes: two exports exchanged and named by test
    // made the wrong claim -- accepts_valid_reading verifies LLR-SENSOR-01 --
    // agree, and the trace page drew the exchanged reach
    let Some((p, llvm)) = project("named") else { return };
    let (code, _, err) = collect(&p, &llvm, "out");
    assert_eq!(code, 0, "{err}");
    let named = p.join("named");
    std::fs::create_dir(&named).unwrap();
    std::fs::copy(p.join("out/executions/e2/coverage.json"), named.join("accepts_valid_reading.json")).unwrap();
    std::fs::copy(p.join("out/executions/e1/coverage.json"), named.join("rejects_invalid_reading.json")).unwrap();
    let (code, _, err) = bf(&p, &["ingest", "build", "--coverage", "out/coverage.json", "--tests", "named", "-o", "ev.json"]);
    assert_eq!(code, 0, "{err}");
    let ev = json(&p.join("ev.json"));
    assert!(ev["tests"].as_array().unwrap().iter().all(|t| t.get("execution").is_none()), "no export is linked to an execution");
    let (c, _, e) = bf(&p, &["requirements", "claims/before.yaml", "-o", "req.json"]);
    assert_eq!(c, 0, "{e}");
    let (_, out, e) = bf(&p, &["claims", "ev.json", "--requirements", "req.json", "--json"]);
    let rep: Value = serde_json::from_str(&out).unwrap();
    assert!(rep["agreed"].as_array().unwrap().is_empty(), "nothing agrees on the strength of a name: {out}");
    assert_eq!(rep["notChecked"].as_array().unwrap().len(), 2, "{out}");
    assert!(e.contains("2 per-test coverage export(s) are not linked to the execution they were measured from"), "{e}");
}

/// Every file under `dir` with its bytes: a folder compared whole.
fn tree(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    fn walk(root: &Path, d: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        for e in std::fs::read_dir(d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                out.push((p.strip_prefix(root).unwrap().to_path_buf(), std::fs::read(&p).unwrap()));
            }
        }
    }
    walk(dir, dir, &mut out);
    out.sort();
    out
}

#[test]
fn an_existing_folder_is_never_replaced_and_a_failed_collection_leaves_nothing() {
    // review of 8d0f205, P1-04: collecting again into a run folder deleted
    // a reviewer's notes kept in it
    let Some((p, llvm)) = project("again") else { return };
    let (code, _, err) = collect(&p, &llvm, "out");
    assert_eq!(code, 0, "{err}");
    // the run's debug information is the run's own: nothing is written
    // beside the executable or anywhere in the build
    assert!(!p.join("build/sensor.dSYM").exists(), "collect writes nothing in the build directory");
    if cfg!(target_os = "macos") {
        assert!(p.join("out/symbols/sensor.dSYM/Contents/Resources/DWARF/sensor").is_file());
    }
    type Make = Box<dyn Fn(&Path)>;
    let cases: Vec<(&str, Make)> = vec![
        ("an intact run", Box::new(|d: &Path| copy_dir(&d.join("out"), &d.join("dest")))),
        (
            "a run with notes kept in it",
            Box::new(|d: &Path| {
                copy_dir(&d.join("out"), &d.join("dest"));
                std::fs::write(d.join("dest/notes.txt"), "reviewer note").unwrap();
            }),
        ),
        (
            "a run with a changed member",
            Box::new(|d: &Path| {
                copy_dir(&d.join("out"), &d.join("dest"));
                std::fs::write(d.join("dest/executions/e1/ctest.log"), "edited").unwrap();
            }),
        ),
        ("an empty folder", Box::new(|d: &Path| std::fs::create_dir(d.join("dest")).unwrap())),
        ("a file", Box::new(|d: &Path| std::fs::write(d.join("dest"), "mine").unwrap())),
    ];
    for (what, make) in cases {
        let dest = p.join("dest");
        make(&p);
        let before = if dest.is_dir() { tree(&dest) } else { vec![(PathBuf::new(), std::fs::read(&dest).unwrap())] };
        let (code, _, err) = collect(&p, &llvm, "dest");
        assert_ne!(code, 0, "{what}: {err}");
        assert!(err.contains("exists: collect writes a new run folder and never replaces or deletes one"), "{what}: {err}");
        let after = if dest.is_dir() { tree(&dest) } else { vec![(PathBuf::new(), std::fs::read(&dest).unwrap())] };
        assert_eq!(after, before, "{what}: left exactly as it was");
        if dest.is_dir() {
            std::fs::remove_dir_all(&dest).unwrap();
        } else {
            std::fs::remove_file(&dest).unwrap();
        }
    }
    // a collection that fails leaves no folder, and no staging folder
    let (code, _, err) = bf(&p, &["collect", "--build", "build", "--out", "new", "--llvm-bin", llvm.to_str().unwrap(), "--test", "no_such_test"]);
    assert_ne!(code, 0);
    assert!(err.contains("no test named no_such_test"), "{err}");
    assert!(!p.join("new").exists());
    // a failing test is an outcome, recorded, not a failed collection
    std::fs::write(p.join("build/CTestTestfile.cmake"), std::fs::read_to_string(p.join("build/CTestTestfile.cmake")).unwrap().replace("\"fault\"", "\"unknown\"")).unwrap();
    let (code, _, err) = collect(&p, &llvm, "new");
    assert_eq!(code, 0, "{err}");
    assert_eq!(json(&p.join("new/run-record.json"))["executions"][1]["outcome"], "fail");
    let left: Vec<String> = std::fs::read_dir(&p).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).filter(|n| n.contains(".partial-")).collect();
    assert!(left.is_empty(), "{left:?}");
}

/// The claims the review reversed: each test said to verify the other's
/// requirement.
const INVERTED: &str = "requirements:
  - id: LLR-SENSOR-01
    type: low-level
    status: implemented
    text: A negative sensor reading shall put the controller in the safe state.
    traceability:
      code: [\"src/controller.c::process_reading\"]
      tests: [\"accepts_valid_reading\"]
  - id: LLR-SENSOR-02
    type: low-level
    status: implemented
    text: A nonnegative reading shall keep the controller active.
    traceability:
      code: [\"src/controller.c::process_reading\"]
      tests: [\"rejects_invalid_reading\"]
";

/// `claims` on `ev` for each document: exit code, agreed, disagreements and
/// not checked.
fn claims(p: &Path, ev: &str) -> Vec<(String, i32, usize, usize, usize)> {
    let mut all = Vec::new();
    for doc in ["before", "after", "inverted"] {
        let (_, out, e) = bf(p, &["claims", ev, "--requirements", &format!("req-{doc}.json"), "--json"]);
        let rep: Value = serde_json::from_str(&out).unwrap_or_else(|_| panic!("{doc}: {out}{e}"));
        let n = |k: &str| rep[k].as_array().map_or(0, Vec::len);
        let (code, _, _) = bf(p, &["claims", ev, "--requirements", &format!("req-{doc}.json")]);
        all.push((doc.to_string(), code, n("agreed"), n("disagreements"), n("notChecked")));
    }
    all
}

#[test]
fn a_run_of_other_sources_earns_no_reach_until_it_is_collected_again() {
    // review of 8d0f205, P1-01: the sources changed after the run -- the
    // same behaviour, the two branches and their tags exchanged -- and the
    // old run's counts, laid over the new lines, made the reversed claims
    // agree
    let Some((p, llvm)) = project("eligible") else { return };
    let (code, _, err) = collect(&p, &llvm, "out");
    assert_eq!(code, 0, "{err}");
    std::fs::write(p.join("claims/inverted.yaml"), INVERTED).unwrap();
    for doc in ["before", "after", "inverted"] {
        let (c, _, e) = bf(&p, &["requirements", &format!("claims/{doc}.yaml"), "-o", &format!("req-{doc}.json")]);
        assert_eq!(c, 0, "{e}");
    }
    let (code, _, err) = bf(&p, &["ingest", "--run", "out", "-o", "ev.json"]);
    assert_eq!(code, 0, "{err}");
    let row = |doc: &str, code: i32, agreed: usize, dis: usize, not: usize| (doc.to_string(), code, agreed, dis, not);
    assert_eq!(claims(&p, "ev.json"), [row("before", 3, 1, 1, 0), row("after", 0, 2, 0, 0), row("inverted", 3, 0, 2, 0)]);

    // the sources changed, not rebuilt
    let original = std::fs::read_to_string(p.join("src/controller.c")).unwrap();
    let changed = original
        .replace("value < 0", "value >= 0")
        .replace("return enter_safe_state();  /* @satisfies LLR-SENSOR-01 */", "@@A")
        .replace("return ACTIVE;  /* @satisfies LLR-SENSOR-02 */", "return enter_safe_state();  /* @satisfies LLR-SENSOR-01 */")
        .replace("@@A", "return ACTIVE;  /* @satisfies LLR-SENSOR-02 */");
    assert_ne!(changed, original);
    std::fs::write(p.join("src/controller.c"), &changed).unwrap();
    let unchecked = [row("before", 0, 0, 0, 2), row("after", 0, 0, 0, 2), row("inverted", 0, 0, 0, 2)];
    for (stage, why) in [("modified", "the files the build used do not match commit"), ("committed", "the sources are at commit")] {
        if stage == "committed" {
            sh(&p, "git", &["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false", "commit", "-qam", "exchange the branches"]);
        }
        let (code, _, err) = bf(&p, &["ingest", "--run", "out", "-o", "ev.json"]);
        assert_eq!(code, 0, "{stage}: the run is shown, as diagnostic: {err}");
        assert!(err.contains("is diagnostic") && err.contains(why), "{stage}: {err}");
        let ev = json(&p.join("ev.json"));
        assert!(ev["tests"].as_array().unwrap().iter().all(|t| t.get("execution").is_none()), "{stage}: no test is bound");
        assert!(ev["provenance"]["caveats"][0].as_str().unwrap().contains("is diagnostic"), "{stage}: every page says why");
        assert_eq!(claims(&p, "ev.json"), unchecked, "{stage}: neither agreement nor disagreement from another source's counts");
        let (c, out, _) = bf(&p, &["trace", "check", "--evidence", "ev.json"]);
        assert!(!out.contains("18 satisfied"), "{stage}: {c} {out}");
    }

    // rebuilt and collected again: the measurement is of these lines
    sh(&p, "cmake", &["--build", "build"]);
    let (code, _, err) = collect(&p, &llvm, "out2");
    assert_eq!(code, 0, "{err}");
    let (code, _, err) = bf(&p, &["ingest", "--run", "out2", "-o", "ev2.json"]);
    assert_eq!(code, 0, "{err}");
    assert!(!err.contains("is diagnostic"), "{err}");
    let ev = json(&p.join("ev2.json"));
    assert!(reached(&ev, "rejects_invalid_reading").contains(&13) && !reached(&ev, "rejects_invalid_reading").contains(&11));
    assert!(reached(&ev, "accepts_valid_reading").contains(&11) && !reached(&ev, "accepts_valid_reading").contains(&13));
    assert_eq!(claims(&p, "ev2.json"), [row("before", 3, 1, 1, 0), row("after", 0, 2, 0, 0), row("inverted", 3, 0, 2, 0)]);
}

#[test]
fn the_analysed_executable_is_the_one_the_tests_ran() {
    // review of 8d0f205, P1-02: another build's executable, given with
    // --object, was analysed and the run's tests credited against it
    let Some((p, llvm)) = project("object") else { return };
    let (code, _, err) = collect(&p, &llvm, "out");
    assert_eq!(code, 0, "{err}");
    let alt = p.parent().unwrap().join("alt build");
    let cc = format!("-DCMAKE_C_COMPILER={}", llvm.join("clang").display());
    let mut args = vec!["-S", ".", "-B", alt.to_str().unwrap(), cc.as_str(), "-DCMAKE_C_FLAGS=-fprofile-instr-generate -fcoverage-mapping -O1 -g"];
    let sysroot;
    if cfg!(target_os = "macos") {
        let out = Command::new("xcrun").arg("--show-sdk-path").output().unwrap();
        sysroot = format!("-DCMAKE_OSX_SYSROOT={}", String::from_utf8_lossy(&out.stdout).trim());
        args.push(&sysroot);
    }
    sh(&p, "cmake", &args);
    sh(&p, "cmake", &["--build", alt.to_str().unwrap()]);
    let other = alt.join("sensor");
    assert_ne!(std::fs::read(&other).unwrap(), std::fs::read(p.join("build/sensor")).unwrap());

    for (what, args) in [("no object", vec![]), ("the run's executable", vec!["--object", "build/sensor"])] {
        let mut a = vec!["ingest", "--run", "out", "-o", "ev.json"];
        a.extend(args);
        let (code, _, err) = bf(&p, &a);
        assert_eq!(code, 0, "{what}: {err}");
    }
    let kept = std::fs::read(p.join("ev.json")).unwrap();
    // an export found in a directory given beside --run is another selection
    std::fs::create_dir(p.join("found")).unwrap();
    std::fs::copy(p.join("out/executions/e1/coverage.json"), p.join("found/coverage.json")).unwrap();
    let wrong: [(&str, Vec<&str>, &str); 3] = [
        ("another build's executable", vec!["--object", other.to_str().unwrap()], "is not the executable the tests ran"),
        ("the run's and another", vec!["--object", "build/sensor", "--object", other.to_str().unwrap()], "2 objects are selected"),
        ("an export found in a directory", vec!["found"], "is not the run's coverage"),
    ];
    for (what, args, named) in wrong {
        let mut a = vec!["ingest"];
        a.extend(args);
        a.extend(["--run", "out", "-o", "ev.json"]);
        let (code, _, err) = bf(&p, &a);
        assert_eq!(code, 3, "{what}: {err}");
        assert!(err.contains(named), "{what}: {err}");
        assert_eq!(std::fs::read(p.join("ev.json")).unwrap(), kept, "{what}: nothing is written");
    }
}

fn commit(p: &Path, message: &str) {
    sh(p, "git", &["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false", "commit", "-qam", message]);
}

/// The sensor's controller with its comparison inverted and its two
/// returns, tags with them, exchanged: the same behaviour, the lines of
/// the two requirements exchanged.
fn reverse_branches(p: &Path) {
    let path = p.join("src/controller.c");
    let original = std::fs::read_to_string(&path).unwrap();
    let changed = original
        .replace("value < 0", "value >= 0")
        .replace("return enter_safe_state();  /* @satisfies LLR-SENSOR-01 */", "@@A")
        .replace("return ACTIVE;  /* @satisfies LLR-SENSOR-02 */", "return enter_safe_state();  /* @satisfies LLR-SENSOR-01 */")
        .replace("@@A", "return ACTIVE;  /* @satisfies LLR-SENSOR-02 */");
    assert_ne!(changed, original);
    std::fs::write(&path, changed).unwrap();
}

fn requirement_docs(p: &Path) {
    std::fs::write(p.join("claims/inverted.yaml"), INVERTED).unwrap();
    for doc in ["before", "after", "inverted"] {
        let (c, _, e) = bf(p, &["requirements", &format!("claims/{doc}.yaml"), "-o", &format!("req-{doc}.json")]);
        assert_eq!(c, 0, "{e}");
    }
}

/// `trace check` on `ev`: its summary line's counts.
fn trace_counts(p: &Path, ev: &str) -> String {
    let (_, out, e) = bf(p, &["trace", "check", "--evidence", ev]);
    let line = out.lines().find(|l| l.contains(" satisfied · ")).unwrap_or_else(|| panic!("{out}{e}")).trim();
    // the counts, without the reasons given beside them
    let mut counts = String::new();
    let mut depth = 0;
    for c in line.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ if depth == 0 => counts.push(c),
            _ => {}
        }
    }
    counts.split(" · ").map(str::trim).take(4).collect::<Vec<_>>().join(" · ")
}

/// A collected run that cannot be credited: its results carry no revision,
/// its record says why, ingest binds none of its tests, and neither claims
/// document agrees or disagrees on reach.
fn assert_withheld(p: &Path, out: &str, ev: &str, why: &str, case: &str) {
    let record = json(&p.join(out).join("run-record.json"));
    let withheld: Vec<&str> = record["credit"]["withheld"].as_array().unwrap().iter().map(|w| w.as_str().unwrap()).collect();
    assert!(withheld.iter().any(|w| w.contains(why)), "{case}: {withheld:?}");
    let results = std::fs::read_to_string(p.join(out).join("results.jsonl")).unwrap();
    for line in results.lines().skip(1) {
        let build = &serde_json::from_str::<Value>(line).unwrap()["build"];
        assert!(build.get("revision").is_none(), "{case}: no result of it can be bound: {line}");
        assert_eq!(build["withheld"], record["credit"]["withheld"], "{case}: and it says why: {line}");
    }
    let (code, _, err) = bf(p, &["ingest", "--run", out, "-o", ev]);
    assert_eq!(code, 0, "{case}: {err}");
    assert!(err.contains("is diagnostic") && err.contains(why), "{case}: {err}");
    let e = json(&p.join(ev));
    assert!(e["tests"].as_array().unwrap().iter().all(|t| t.get("execution").is_none()), "{case}: no test is bound");
    let row = |doc: &str| (doc.to_string(), 0, 0, 0, 2);
    assert_eq!(claims(p, ev), [row("before"), row("after"), row("inverted")], "{case}");
}

#[test]
fn an_executable_whose_debug_information_does_not_prove_its_sources_earns_nothing() {
    // review of d099efa, P1-A: the executable of the first commit,
    // collected again after the branches were exchanged and committed,
    // made both wrong claims agree. The debug information lacked the
    // changed unit, or carried no checksums, so a clean checkout was taken
    // for the sources it was compiled from.
    //
    // How a unit goes missing differs by host (review of 52a20f9, P2-01):
    // a Mach-O executable keeps no DWARF of its own, so an object file
    // removed after linking leaves dsymutil nothing to read for it; an ELF
    // executable carries its units' DWARF, so there a unit is left out by
    // compiling it without debug information. That case runs on both.
    #[derive(Clone, Copy, PartialEq)]
    enum Case {
        /// macOS: the controller's object moved away after linking
        ObjectMoved,
        /// macOS: and a partial bundle dsymutil wrote left beside the
        /// executable
        PartialBundleBeside,
        /// the controller compiled without debug information, linked with
        /// a driver compiled with it
        UnitWithoutDebugInfo,
        /// every unit DWARF 4, which records no checksum
        Dwarf4,
    }
    let macos = cfg!(target_os = "macos");
    let cases = [
        (Case::ObjectMoved, "A1 unit missing", "", macos),
        (Case::PartialBundleBeside, "A1 partial dSYM beside it", "", macos),
        (Case::UnitWithoutDebugInfo, "A1 unit without debug information", "", true),
        (Case::Dwarf4, "A2 DWARF 4", "-gdwarf-4", true),
    ];
    for (kind, case, flags, here) in cases {
        if !here {
            continue;
        }
        let tag: String = case.chars().filter(char::is_ascii_alphanumeric).collect();
        let Some((p, llvm)) = project_with(&tag, flags) else { return };
        requirement_docs(&p);
        let kept = p.parent().unwrap().join("controller.c.o");
        let object = p.join("build/CMakeFiles/sensor.dir/src/controller.c.o");
        match kind {
            Case::ObjectMoved | Case::PartialBundleBeside => std::fs::rename(&object, &kept).unwrap(),
            Case::UnitWithoutDebugInfo => {
                // its own compile command, without debug information, then
                // linked again
                let commands: Value = json(&p.join("build/compile_commands.json"));
                let entry = commands.as_array().unwrap().iter().find(|c| c["file"].as_str().unwrap().ends_with("src/controller.c")).unwrap();
                let command = format!("{} -g0", entry["command"].as_str().unwrap());
                sh(Path::new(entry["directory"].as_str().unwrap()), "sh", &["-c", &command]);
                sh(&p, "cmake", &["--build", "build"]);
            }
            Case::Dwarf4 => {}
        }
        if kind == Case::PartialBundleBeside {
            let ours = llvm.join("dsymutil");
            sh(&p, if ours.is_file() { ours.to_str().unwrap() } else { "dsymutil" }, &["build/sensor"]);
        }
        let why = if kind == Case::Dwarf4 { "records no checksum" } else { "names no unit compiled from it" };
        // at its own commit already: what the run cannot prove is not taken
        let (code, _, err) = collect(&p, &llvm, "out0");
        assert_eq!(code, 0, "{case}: {err}");
        assert_withheld(&p, "out0", "ev0.json", why, case);
        if kind == Case::UnitWithoutDebugInfo {
            // the coverage names both files; only the driver is proven
            let names: Vec<String> =
                json(&p.join("out0/coverage.json"))["data"][0]["files"].as_array().unwrap().iter().map(|f| f["filename"].as_str().unwrap().to_string()).collect();
            assert!(names.iter().any(|n| n.ends_with("src/controller.c")) && names.iter().any(|n| n.ends_with("driver.c")), "{names:?}");
            let withheld = json(&p.join("out0/run-record.json"))["credit"]["withheld"].to_string();
            assert!(withheld.contains("controller.c: the debug information names no unit compiled from it"), "{withheld}");
            assert!(!withheld.contains("driver.c"), "the driver is proven: {withheld}");
        }
        // the branches exchanged and committed, the executable not rebuilt
        reverse_branches(&p);
        commit(&p, "exchange the branches");
        let (code, _, err) = collect(&p, &llvm, "out");
        assert_eq!(code, 0, "{case}: {err}");
        assert_withheld(&p, "out", "ev.json", why, case);
        // the trace binds none of its results either
        assert_eq!(trace_counts(&p, "ev.json"), "15 satisfied · 0 declared · 4 gaps · 3 not checked", "{case}");
        if kind == Case::ObjectMoved {
            // A3: the object put back without linking again: the debug
            // information now names the unit, of the source it was
            // compiled from, which is not the one there now
            std::fs::rename(&kept, &object).unwrap();
            let (code, _, err) = collect(&p, &llvm, "out-restored");
            assert_eq!(code, 0, "{err}");
            assert_withheld(&p, "out-restored", "ev-restored.json", "not the file the executable was compiled from", "A3 restored");
        }
        if !matches!(kind, Case::ObjectMoved | Case::UnitWithoutDebugInfo) {
            continue;
        }
        // rebuilt -- the controller compiled again, with DWARF 5 -- and
        // collected again: credited, on the exchanged lines
        sh(&p, "cmake", &["--build", "build"]);
        let (code, _, err) = collect(&p, &llvm, "out-rebuilt");
        assert_eq!(code, 0, "{err}");
        assert!(json(&p.join("out-rebuilt/run-record.json"))["credit"]["withheld"].as_array().unwrap().is_empty(), "{case}: {err}");
        let (code, _, err) = bf(&p, &["ingest", "--run", "out-rebuilt", "-o", "ev2.json"]);
        assert_eq!(code, 0, "{err}");
        assert!(!err.contains("is diagnostic"), "{case}: {err}");
        let ev = json(&p.join("ev2.json"));
        assert!(reached(&ev, "accepts_valid_reading").contains(&11) && !reached(&ev, "accepts_valid_reading").contains(&13), "{case}");
        assert!(reached(&ev, "rejects_invalid_reading").contains(&13) && !reached(&ev, "rejects_invalid_reading").contains(&11), "{case}");
        let row = |doc: &str, code: i32, agreed: usize, dis: usize, not: usize| (doc.to_string(), code, agreed, dis, not);
        assert_eq!(claims(&p, "ev2.json"), [row("before", 3, 1, 1, 0), row("after", 0, 2, 0, 0), row("inverted", 3, 0, 2, 0)], "{case}");
    }
}

#[test]
fn results_of_a_collection_that_cannot_be_credited_are_never_bound() {
    // review of d099efa, P1-B: collected from a modified checkout and
    // ingested after it was restored, the run's results still satisfied
    // both cases' and the procedure's run obligations in the trace
    let Some((p, llvm)) = project("dirty") else { return };
    requirement_docs(&p);
    let path = p.join("src/controller.c");
    let original = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, original.clone() + "\n/* Work in progress */\n").unwrap();
    let (code, _, err) = collect(&p, &llvm, "out");
    assert_eq!(code, 0, "{err}");
    std::fs::write(&path, &original).unwrap();
    // B1: diagnostic, and the trace binds no result of it
    assert_withheld(&p, "out", "dirty.json", "the sources differed from commit", "B1");
    assert_eq!(trace_counts(&p, "dirty.json"), "15 satisfied · 0 declared · 4 gaps · 3 not checked");
    // and the saved trace, by obligation
    let (_, out, err) = bf(&p, &["trace", "build", "--evidence", "dirty.json", "-o", "dirty-trace.json"]);
    assert!(p.join("dirty-trace.json").is_file(), "{out}{err}");
    let rep = json(&p.join("dirty-trace.json"));
    let outcome = |obligation: &str, item: &str| {
        let o = rep["report"]["obligations"].as_array().unwrap().iter().find(|o| o["obligation"] == obligation && o["item"] == item);
        o.unwrap_or_else(|| panic!("no {obligation} for {item}: {out}"))["outcome"].as_str().unwrap().to_string()
    };
    for (obligation, item) in [("O-TC-RUN", "TC-SENSOR-N"), ("O-TC-RUN", "TC-SENSOR-R"), ("O-TP-RUN", "TP-SENSOR-01")] {
        assert_ne!(outcome(obligation, item), "satisfied", "{obligation} of {item}");
    }
    // B2: beside clean evidence of the same build, made without the run,
    // with the run's matching symbols beside the executable
    if cfg!(target_os = "macos") {
        sh(&p, "cp", &["-R", "out/symbols/sensor.dSYM", "build/sensor.dSYM"]);
    }
    let (code, _, err) = bf(&p, &["ingest", "--coverage", "out/coverage.json", "--object", "build/sensor", "-o", "clean.json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(json(&p.join("clean.json"))["provenance"]["sourceRevision"]["state"], "clean", "{err}");
    let (_, out, _) = bf(&p, &["trace", "check", "--evidence", "clean.json"]);
    assert!(out.contains("the run that wrote it is credited with nothing: the sources differed from commit"), "{out}");
    assert_eq!(trace_counts(&p, "clean.json"), "15 satisfied · 0 declared · 4 gaps · 3 not checked", "the old results stay unchecked");
    // collected anew from the clean checkout: all three met again
    std::fs::rename(p.join("out"), p.join("out-dirty")).unwrap();
    let (code, _, err) = collect(&p, &llvm, "out");
    assert_eq!(code, 0, "{err}");
    let (code, _, err) = bf(&p, &["ingest", "--run", "out", "-o", "ev.json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(trace_counts(&p, "ev.json"), "18 satisfied · 0 declared · 4 gaps · 0 not checked");
    // B3: eligible results beside exchanged bare exports of the right
    // executable: both results still pass, and no reach is measured
    let named = p.join("named");
    std::fs::create_dir(&named).unwrap();
    std::fs::copy(p.join("out/executions/e2/coverage.json"), named.join("accepts_valid_reading.json")).unwrap();
    std::fs::copy(p.join("out/executions/e1/coverage.json"), named.join("rejects_invalid_reading.json")).unwrap();
    let (code, _, err) = bf(&p, &["ingest", "--coverage", "out/coverage.json", "--object", "build/sensor", "--tests", "named", "-o", "named.json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(trace_counts(&p, "named.json"), "18 satisfied · 0 declared · 4 gaps · 0 not checked");
    let row = |doc: &str| (doc.to_string(), 0, 0, 0, 2);
    assert_eq!(claims(&p, "named.json"), [row("before"), row("after"), row("inverted")]);
}

#[cfg(unix)]
#[test]
fn a_compiler_that_cannot_be_identified_earns_nothing() {
    // review of 52a20f9, P2-02: the build configured through a link to an
    // LLVM clang, the link then gone. The compiler that built it could not
    // be asked what it is, and the run was credited as if it were eligible.
    let Some((p, llvm)) = project("compiler") else { return };
    let link = p.parent().unwrap().join("clang-selected");
    std::os::unix::fs::symlink(llvm.join("clang"), &link).unwrap();
    let cc = format!("-DCMAKE_C_COMPILER={}", link.display());
    std::fs::remove_dir_all(p.join("build")).unwrap();
    let flags = "-DCMAKE_C_FLAGS=-fprofile-instr-generate -fcoverage-mapping -O0 -g";
    let mut args = vec!["-S", ".", "-B", "build", cc.as_str(), flags];
    let sysroot;
    if cfg!(target_os = "macos") {
        let out = Command::new("xcrun").arg("--show-sdk-path").output().unwrap();
        sysroot = format!("-DCMAKE_OSX_SYSROOT={}", String::from_utf8_lossy(&out.stdout).trim());
        args.push(&sysroot);
    }
    sh(&p, "cmake", &args);
    sh(&p, "cmake", &["--build", "build"]);
    requirement_docs(&p);
    // present: identified, and credited
    let (code, _, err) = collect(&p, &llvm, "out-present");
    assert_eq!(code, 0, "{err}");
    let record = json(&p.join("out-present/run-record.json"));
    assert!(record["tools"]["compiler_version"].as_str().is_some_and(|v| v.contains("clang version")), "{record}");
    assert!(record["credit"]["withheld"].as_array().unwrap().is_empty(), "{err}");
    // gone: not identified, so withheld, the outcomes kept
    std::fs::remove_file(&link).unwrap();
    let (code, _, err) = collect(&p, &llvm, "out");
    assert_eq!(code, 0, "{err}");
    let record = json(&p.join("out/run-record.json"));
    assert_eq!(record["tools"]["compiler_version"], Value::Null);
    assert_eq!(record["tools"]["diagnostic"], true);
    assert_withheld(&p, "out", "ev.json", "cannot be run to identify it", "compiler gone");
    let results = std::fs::read_to_string(p.join("out/results.jsonl")).unwrap();
    assert_eq!(results.matches("\"outcome\":\"pass\"").count(), 2, "{results}");
    assert_eq!(trace_counts(&p, "ev.json"), "15 satisfied · 0 declared · 4 gaps · 3 not checked");
}

// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Trace is opt-in only (trace design draft 3, §9.1): with no `[trace]`
//! section, a stray `trace.json` changes nothing. Every existing command
//! that discovers inputs beside the evidence or in the build directory
//! produces the same bytes with one present as without it.
//!
//! Over examples/c-per-test, the example whose llr.yaml trace's fixture 1
//! reads. Runs only when that example has been built.

use std::path::{Path, PathBuf};
use std::process::Command;

fn example() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/c-per-test")
}

struct Out {
    code: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

fn bf(dir: &Path, args: &[&str]) -> Out {
    let o = Command::new(env!("CARGO_BIN_EXE_butterfly")).current_dir(dir).args(args).output().expect("run");
    Out { code: o.status.code(), stdout: o.stdout, stderr: o.stderr }
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &t);
        } else {
            std::fs::copy(e.path(), &t).unwrap();
        }
    }
}

/// What a trace sidecar will look like from T2. Nothing may read it.
const STRAY: &str = "{\"schema\":\"butterfly-trace/1\",\"evidence\":{\"sha256\":\"00\"},\"obligations\":[]}\n";

fn ingest(work: &Path, build: &Path, out: &Path) -> serde_json::Value {
    let ex = example();
    let tests = build.join("tests");
    let o = bf(work, &["ingest", build.to_str().unwrap(), "--source-root", ex.to_str().unwrap(), "--tests", tests.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    assert_eq!(o.code, Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(out).unwrap()).unwrap();
    // The one field that differs between any two ingests: the clock.
    v["provenance"]["createdUnix"] = serde_json::Value::from(0);
    v
}

/// Every other legacy command whose output could pick up a file it finds,
/// over one fixed evidence file, and what each one printed and wrote.
fn legacy_outputs(work: &Path, build: &Path, ev: &Path) -> Vec<(String, Option<i32>, Vec<u8>)> {
    let ex = example();
    let req = work.join("requirements.json");
    let html = work.join("report.html");
    let mut outs = Vec::new();
    let mut record = |name: &str, o: Out, file: Option<&Path>| {
        let mut bytes = o.stdout;
        bytes.extend_from_slice(b"\n--stderr--\n");
        bytes.extend_from_slice(&o.stderr);
        if let Some(f) = file {
            bytes.extend_from_slice(b"\n--file--\n");
            bytes.extend(std::fs::read(f).unwrap_or_default());
        }
        outs.push((name.to_string(), o.code, bytes));
    };
    let o = bf(work, &["requirements", ex.join("llr.yaml").to_str().unwrap(), "-o", req.to_str().unwrap()]);
    record("requirements", o, Some(&req));
    let e = ev.to_str().unwrap();
    record("summary", bf(work, &["summary", e]), None);
    record("claims", bf(work, &["claims", e, "--requirements", req.to_str().unwrap(), "--json"]), None);
    record("check", bf(work, &["check", e, "--min-lines", "1"]), None);
    let o = bf(work, &["report", e, "-o", html.to_str().unwrap()]);
    record("report", o, Some(&html));
    record("doctor", bf(work, &["doctor", build.to_str().unwrap()]), None);
    outs
}

#[test]
fn a_stray_trace_json_without_a_trace_section_changes_no_output() {
    let ex = example();
    if !ex.join("build/coverage.json").exists() {
        butterfly_testsupport::fixture_missing("run examples/c-per-test/build.sh first");
        return;
    }
    let d = butterfly_testsupport::scratch_dir("trace-legacy");
    let build = d.join("build");
    copy_dir(&ex.join("build"), &build);
    let work = d.join("work");
    std::fs::create_dir_all(&work).unwrap();
    // a butterfly.toml in the working directory, with no [trace] section
    std::fs::write(work.join("butterfly.toml"), "[requirements]\npatterns = ['@satisfies\\s+([A-Za-z0-9_.:-]+)']\n").unwrap();

    let ev = work.join("evidence.json");
    let ingested = ingest(&work, &build, &ev);
    let before = legacy_outputs(&work, &build, &ev);

    // the same, with a trace.json everywhere a discovering command looks:
    // the build directory, beside the evidence, and the working directory
    std::fs::write(build.join("trace.json"), STRAY).unwrap();
    std::fs::write(work.join("trace.json"), STRAY).unwrap();
    let again = work.join("evidence-again.json");
    assert!(ingest(&work, &build, &again) == ingested, "ingest: the evidence changed with a stray trace.json in the build directory");
    let after = legacy_outputs(&work, &build, &ev);

    assert_eq!(before.len(), after.len());
    for ((name, c1, b1), (_, c2, b2)) in before.iter().zip(&after) {
        assert_eq!(c1, c2, "{name}: exit status changed");
        assert!(b1 == b2, "{name}: output changed with a stray trace.json present");
    }
}

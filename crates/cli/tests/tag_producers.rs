// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The tag re-review of 6d2f071, P1 on GCC: a tagged statement in an `#if`
//! arm of a function's body, the arm enabled and disabled, as GCC 16's
//! gcov and as Clang's llvm-cov report it -- the exports in the form each
//! producer wrote for this source, the paths made this test's. gcov gives a
//! function one region spanning all its lines; only the lines its unit
//! states say where its code is. Under both producers the disabled arm's
//! tag credits nothing in the evidence, in `butterfly claims` and in
//! `butterfly trace`, and the enabled arm's agrees; and one header body two
//! units compile with opposite arms, which gcov reports as one function,
//! credits nothing. One unit compiling a header twice into two functions
//! that share its lines, gcov cannot say whose a shared line is, and the
//! tag there credits neither (the re-review of c6d2957).
//!
//! Needs no compiler: the exports are the producers' own output, kept.

use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::Command;

fn bf(cwd: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_butterfly")).current_dir(cwd).env_remove("BUTTERFLY_TOKEN").args(args).output().expect("run butterfly");
    (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

fn source(enabled: bool) -> String {
    format!("int sensor(int n) {{\n#if {}\n    n += 2; /* @satisfies LLR-CHECK */\n#endif\n    return n;\n}}\nint main(void) {{return sensor(0) < 0;}}\n", u8::from(enabled))
}

/// A function as gcov states it: its name, and where it starts and ends
/// (line, column, line, column).
type GcovFn<'a> = (&'a str, u32, u32, u32, u32);
/// A line as gcov states it: its number, its function, its count.
type GcovLine<'a> = (u32, &'a str, u64);

/// One gcov document as GCC 16.2 writes it (`gcov -b --json-format
/// --stdout`): per file, its functions and the lines it holds code on.
fn gcov_doc(cwd: &str, data: &str, files: &[(&str, &[GcovFn], &[GcovLine])]) -> String {
    let files: Vec<Value> = files
        .iter()
        .map(|(file, fns, lines)| {
            serde_json::json!({
                "file": file,
                "functions": fns.iter().map(|(name, sl, sc, el, ec)| serde_json::json!({
                    "name": name, "demangled_name": name, "start_line": sl, "start_column": sc, "end_line": el, "end_column": ec,
                    "blocks": 2, "blocks_executed": 2, "execution_count": 1, "total_prime_paths": 0, "covered_prime_paths": 0, "prime_path_coverage": []
                })).collect::<Vec<_>>(),
                "lines": lines.iter().map(|(n, f, c)| serde_json::json!({
                    "line_number": n, "function_name": f, "count": c, "unexecuted_block": false, "block_ids": [], "branches": [], "calls": [], "conditions": []
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    serde_json::json!({"format_version": "2", "gcc_version": "16.2.0", "current_working_directory": cwd, "data_file": data, "files": files}).to_string()
}

/// What GCC 16 reported for `source(enabled)`: line 3 only with the arm.
fn gcov(cwd: &str, enabled: bool) -> String {
    let mut lines = vec![(1, "sensor", 1)];
    if enabled {
        lines.push((3, "sensor", 1));
    }
    lines.extend([(5, "sensor", 1), (7, "main", 1)]);
    gcov_doc(cwd, "unit.gcda", &[("src/sensor.c", &[("sensor", 1, 5, 6, 1), ("main", 7, 5, 7, 38)], &lines)])
}

/// What Clang (LLVM 21, `llvm-cov export`) reported for `source(enabled)`:
/// without the arm, a skipped region over it.
fn llvm(file: &str, enabled: bool) -> String {
    let (segments, regions) = if enabled {
        (r#"[[1,19,1,true,true,false],[6,2,0,false,false,false],[7,16,1,true,true,false],[7,39,0,false,false,false]]"#, r#"[[1,19,6,2,1,0,0,0]]"#)
    } else {
        (
            r#"[[1,19,1,true,true,false],[2,1,0,false,true,false],[4,7,1,true,false,false],[6,2,0,false,false,false],[7,16,1,true,true,false],[7,39,0,false,false,false]]"#,
            r#"[[1,19,6,2,1,0,0,0],[2,1,4,7,0,0,0,2]]"#,
        )
    };
    let file = serde_json::to_string(file).unwrap();
    format!(
        r#"{{"data":[{{"files":[{{"filename":{file},"branches":[],"expansions":[],"mcdc_records":[],"segments":{segments},"summary":{{}}}}],"functions":[{{"branches":[],"count":1,"filenames":[{file}],"mcdc_records":[],"name":"sensor","regions":{regions}}},{{"branches":[],"count":1,"filenames":[{file}],"mcdc_records":[],"name":"main","regions":[[7,16,7,39,1,0,0,0]]}}],"totals":{{}}}}],"type":"llvm.coverage.json.export","version":"3.1.0"}}"#
    )
}

/// A trace project over `dir`: its records, and the tags read as ingest
/// reads them.
fn trace_project(dir: &Path, ids: &[&str]) {
    let records: String = ids.iter().map(|i| format!("  - id: {i}\n    type: low-level\n    status: implemented\n    text: Tag placement control {i}\n")).collect();
    fs::write(dir.join("records.yaml"), format!("requirements:\n{records}")).unwrap();
    fs::write(
        dir.join("butterfly.toml"),
        "[trace]\nlevel = \"C\"\nsource_root = \".\"\n[trace.files]\nrequirements = [\"records.yaml\"]\n[trace.tags]\nimplements = ['@satisfies\\s+([A-Za-z0-9_.:/-]+)']\n",
    )
    .unwrap();
}

/// Whether each tag edge of `id` the trace gives credits, as the trace of
/// the evidence at `ev` in `dir` says: one resolved to a place, and not
/// withheld from it.
fn trace_credit(dir: &Path, id: &str) -> Vec<bool> {
    let (c, out, err) = bf(dir, &["trace", "check", "--evidence", "ev.json", "--json"]);
    assert!(matches!(c, Some(0) | Some(3)), "trace check: {c:?} {err}");
    let t: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}\n{err}"));
    t["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["source"]["kind"] == "tag" && e["requirement"] == id)
        .map(|e| e["resolution"]["outcome"] == "resolved" && e.get("no_credit").is_none_or(Value::is_null))
        .collect()
}

/// `butterfly claims` of a document claiming `id` on `code`: its exit, what
/// agreed, and the kinds of disagreement.
fn claim(dir: &Path, id: &str, code: &str) -> (Option<i32>, Vec<String>, Vec<String>) {
    let yaml = format!("requirements:\n  - id: {id}\n    type: low-level\n    status: implemented\n    text: A statement.\n    traceability:\n      code: ['{code}']\n");
    fs::write(dir.join("req.yaml"), yaml).unwrap();
    let (c, _, e) = bf(dir, &["requirements", "req.yaml", "-o", "req.json"]);
    assert_eq!(c, Some(0), "{e}");
    let (c, out, e) = bf(dir, &["claims", "ev.json", "--requirements", "req.json", "--json"]);
    let rep: Value = serde_json::from_str(&out).unwrap_or_else(|x| panic!("{x}: exit {c:?} {out}\n{e}"));
    let strings = |v: &Value| v.as_array().unwrap().iter().map(|s| s.as_str().unwrap_or_else(|| s["kind"].as_str().unwrap()).to_string()).collect::<Vec<_>>();
    (c, strings(&rep["agreed"]), strings(&rep["disagreements"]))
}

#[test]
fn an_arm_gcc_or_clang_compiled_out_credits_nothing_and_one_it_compiled_agrees() {
    for producer in ["gcc", "clang"] {
        for enabled in [false, true] {
            let d = butterfly_testsupport::scratch_dir(&format!("tag-producers-{producer}-{enabled}"));
            fs::create_dir_all(d.join("src")).unwrap();
            fs::write(d.join("src/sensor.c"), source(enabled)).unwrap();
            let root = d.canonicalize().unwrap();
            let file = root.join("src/sensor.c");
            let export = match producer {
                "gcc" => gcov(root.to_str().unwrap(), enabled),
                _ => llvm(file.to_str().unwrap(), enabled),
            };
            fs::write(d.join("coverage.json"), export).unwrap();
            let (c, _, e) = bf(&d, &["ingest", "--coverage", "coverage.json", "--source-root", root.to_str().unwrap(), "-o", "ev.json"]);
            assert_eq!(c, Some(0), "{producer} {enabled}: {e}");
            let ev: Value = serde_json::from_str(&fs::read_to_string(d.join("ev.json")).unwrap()).unwrap();
            let sensor = ev["functions"].as_array().unwrap().iter().find(|f| f["name"] == "sensor").expect("sensor");
            let tagged = sensor["lineRequirements"].get("3").is_some_and(|v| v.as_array().unwrap().iter().any(|r| r == "LLR-CHECK"));
            assert_eq!(tagged, enabled, "{producer} {enabled}: {sensor}");
            let arms: Vec<Value> = sensor["compiledArms"].as_array().cloned().unwrap_or_default();
            assert_eq!(arms.len(), usize::from(enabled), "{producer} {enabled}: {sensor}");
            let noted = ev["tagNotes"].as_array().into_iter().flatten().any(|n| n["requirement"] == "LLR-CHECK");
            assert_eq!(noted, !enabled, "{producer} {enabled}: the withheld tag is noted");

            let (c, agreed, disagree) = claim(&d, "LLR-CHECK", "src/sensor.c::sensor");
            if enabled {
                assert_eq!((c, agreed, disagree), (Some(0), vec!["LLR-CHECK".to_string()], vec![]), "{producer}");
            } else {
                assert_eq!((c, agreed, disagree), (Some(3), vec![], vec!["claimed-not-tagged".to_string()]), "{producer}");
            }
            trace_project(&d, &["LLR-CHECK"]);
            assert_eq!(trace_credit(&d, "LLR-CHECK"), [enabled], "{producer} {enabled}: the trace's tag edge");
        }
    }
}

/// One header body, compiled by one unit with its arm and by another
/// without: gcov reports the two copies as one function `shared`, each
/// unit's lines its own (as GCC 16 wrote them). Neither copy's lines show
/// the arm in every record, so the tag credits nothing, and a claim on the
/// function disagrees -- as one on Clang's two copies together does.
#[test]
fn a_header_body_two_units_compile_with_opposite_arms_credits_nothing_under_gcc() {
    let d = butterfly_testsupport::scratch_dir("tag-producers-gcc-units");
    for dir in ["src", "inc"] {
        fs::create_dir_all(d.join(dir)).unwrap();
    }
    fs::write(d.join("inc/h.h"), "static inline int shared(int x) {\n#if ON\n    x += 2; /* @satisfies LLR-SHARED */\n#else\n    x += 4;\n#endif\n    return x;\n}\n").unwrap();
    fs::write(d.join("src/on.c"), "#define ON 1\n#include \"h.h\"\nint on_entry(void) { return shared(0); }\n").unwrap();
    fs::write(d.join("src/off.c"), "#define ON 0\n#include \"h.h\"\nint off_entry(void) { return shared(0); }\n").unwrap();
    let root = d.canonicalize().unwrap();
    let cwd = root.to_str().unwrap();
    let shared: &[GcovFn] = &[("shared", 1, 19, 8, 1)];
    let on = gcov_doc(
        cwd,
        "on.gcda",
        &[("src/on.c", &[("on_entry", 3, 5, 3, 41)], &[(3, "on_entry", 1)]), ("inc/h.h", shared, &[(1, "shared", 1), (3, "shared", 1), (7, "shared", 1)])],
    );
    let off = gcov_doc(
        cwd,
        "off.gcda",
        &[("src/off.c", &[("off_entry", 3, 5, 3, 43)], &[(3, "off_entry", 1)]), ("inc/h.h", shared, &[(1, "shared", 1), (5, "shared", 1), (7, "shared", 1)])],
    );
    fs::write(d.join("coverage.json"), format!("{on}\n{off}\n")).unwrap();
    let (c, _, e) = bf(&d, &["ingest", "--coverage", "coverage.json", "--source-root", cwd, "-o", "ev.json"]);
    assert_eq!(c, Some(0), "{e}");
    let ev: Value = serde_json::from_str(&fs::read_to_string(d.join("ev.json")).unwrap()).unwrap();
    let copies: Vec<&Value> = ev["functions"].as_array().unwrap().iter().filter(|f| f["name"] == "shared").collect();
    assert_eq!(copies.len(), 1, "gcov names both copies alike: one function");
    assert!(copies[0]["lineRequirements"].as_object().is_none_or(|m| m.is_empty()), "{}", copies[0]);
    let note = ev["tagNotes"].as_array().unwrap().iter().find(|n| n["requirement"] == "LLR-SHARED").expect("noted");
    assert!(note["why"].as_str().unwrap().contains("that the build compiled code from, but not into this function"), "{note}");
    let (c, agreed, disagree) = claim(&d, "LLR-SHARED", "inc/h.h::shared");
    assert_eq!((c, agreed, disagree), (Some(3), vec![], vec!["claimed-not-tagged".to_string()]));
    trace_project(&d, &["LLR-SHARED"]);
    assert_eq!(trace_credit(&d, "LLR-SHARED"), [false]);
}

/// The tag re-review of c6d2957, P1 on GCC: one unit includes a header
/// twice, `ENABLED` 1 then 0, so `on` begins on line 2 and `off` on line 4
/// of one body, and the tag on line 8 is `on`'s alone. GCC 16's export, as
/// it wrote it, names `off` on every line of the body; and the same with
/// line 8's name taken away. gcov cannot say whose a line two functions of
/// one unit hold is, so the tag credits neither: no claim on either agrees,
/// and trace credits it nowhere.
#[test]
fn a_header_one_unit_compiles_twice_credits_neither_copy_under_gcc() {
    let d = butterfly_testsupport::scratch_dir("tag-producers-gcc-overlap");
    fs::write(
        d.join("sensor.h"),
        "#if ENABLED\nstatic inline int on(int x) {\n#else\nstatic inline int off(int x) {\n#endif\n#if ENABLED\n    if (x == 0) {\n        x += 2; /* @satisfies LLR-BODY */\n    }\n#else\n    x += 4;\n#endif\n    return x;\n}\n",
    )
    .unwrap();
    fs::write(
        d.join("main.c"),
        "#define ENABLED 1\n#include \"sensor.h\"\n#undef ENABLED\n#define ENABLED 0\n#include \"sensor.h\"\nint main(void) { return on(0) + off(0) != 6; }\n",
    )
    .unwrap();
    let root = d.canonicalize().unwrap();
    let cwd = root.to_str().unwrap();
    let named = gcov_doc(
        cwd,
        "unit.gcda",
        &[
            ("main.c", &[("main", 6, 5, 6, 46)], &[(6, "main", 1)]),
            ("sensor.h", &[("on", 2, 19, 14, 1), ("off", 4, 19, 14, 1)], &[(2, "on", 1), (4, "off", 1), (7, "off", 1), (8, "off", 1), (11, "off", 1), (13, "off", 2)]),
        ],
    );
    // the same, line 8 named for no function
    let mut unnamed: Value = serde_json::from_str(&named).unwrap();
    for l in unnamed["files"][1]["lines"].as_array_mut().unwrap() {
        if l["line_number"] == 8 {
            l.as_object_mut().unwrap().remove("function_name");
        }
    }
    for (case, export) in [("named", named), ("unnamed", unnamed.to_string())] {
        fs::write(d.join("coverage.json"), export).unwrap();
        let (c, _, e) = bf(&d, &["ingest", "--coverage", "coverage.json", "--source-root", cwd, "-o", "ev.json"]);
        assert_eq!(c, Some(0), "{case}: {e}");
        let ev: Value = serde_json::from_str(&fs::read_to_string(d.join("ev.json")).unwrap()).unwrap();
        for f in ev["functions"].as_array().unwrap() {
            let tagged = f["lineRequirements"].as_object().into_iter().flatten().any(|(_, ids)| ids.as_array().unwrap().iter().any(|i| i == "LLR-BODY"));
            assert!(!tagged, "{case}: {f}");
        }
        assert!(ev["tagNotes"].as_array().unwrap().iter().any(|n| n["requirement"] == "LLR-BODY"), "{case}: the withheld tag is noted");
        for code in ["sensor.h::on", "sensor.h::off"] {
            let (c, agreed, disagree) = claim(&d, "LLR-BODY", code);
            assert_eq!((c, agreed, disagree), (Some(3), vec![], vec!["claimed-not-tagged".to_string()]), "{case}: {code}");
        }
        trace_project(&d, &["LLR-BODY"]);
        let credit = trace_credit(&d, "LLR-BODY");
        assert!(!credit.is_empty() && credit.iter().all(|c| !c), "{case}: the trace credits the tag nowhere: {credit:?}");
    }
}

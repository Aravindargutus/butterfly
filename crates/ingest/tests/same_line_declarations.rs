// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Two declarations on one source line whose names demangle alike (#22).
//!
//! `template<class T> void step(T)` instantiated at `int`, and a plain
//! `void step(int)` beside it on the same line, both demangle to
//! `step<int>(int)`. They are two functions: LLVM gives each its own record,
//! at its own columns. Merged by name and lines alone they became one
//! function at the second's columns with the first's count, and the overload
//! that never ran read as executed. Keyed by their columns as well, each
//! keeps its own record, count and line counts.

use butterfly_ingest::IngestOptions;
use butterfly_model::*;
use std::fs;

#[test]
fn two_same_line_declarations_that_demangle_alike_keep_their_own_counts() {
    let d = butterfly_testsupport::scratch_dir("same-line-decls").canonicalize().unwrap();
    // One line, with the two bodies at columns 52-63 and 132-143.
    let mut line = format!("{:<150}", "template <class T> void step(T v)");
    line.replace_range(51..61, "{ v = 1; }");
    line.replace_range(100..117, "void step(int v)");
    line.replace_range(131..141, "{ v = 2; }");
    fs::write(d.join("s.cpp"), format!("{line}\n")).unwrap();
    let path = d.join("s.cpp").display().to_string();
    // The file's segments: the first body ran once, the second never.
    let segments = "[[1,52,1,true,true,false],[1,63,0,false,false,false],[1,132,0,true,true,false],[1,143,0,false,false,false]]";
    let record = |count: u64, c0: u32, c1: u32| {
        format!(r#"{{"name":"step<int>(int)","count":{count},"regions":[[1,{c0},1,{c1},{count},0,0,0]],"branches":[],"mcdc_records":[],"filenames":[{path:?}]}}"#)
    };
    let cov = format!(
        r#"{{"version":"2.0.1","type":"llvm.coverage.json.export","data":[{{"files":[{{"filename":{path:?},"segments":{segments},"branches":[],"summary":{{}}}}],"functions":[{},{}],"totals":{{}}}}]}}"#,
        record(1, 52, 63),
        record(0, 132, 143)
    );
    fs::write(d.join("coverage.json"), cov).unwrap();
    let ev = butterfly_ingest::ingest(&IngestOptions { coverage_json: d.join("coverage.json"), source_root: Some(d.clone()), ..Default::default() }).expect("ingest");

    let mut steps: Vec<&Function> = ev.functions.iter().filter(|f| f.name == "step<int>(int)").collect();
    steps.sort_by_key(|f| f.col_start);
    assert_eq!(steps.len(), 2, "two declarations, not one merged function: {:?}", steps.iter().map(|f| (f.col_start, f.count)).collect::<Vec<_>>());
    let (ran, never) = (steps[0], steps[1]);
    assert_eq!((ran.col_start, ran.col_end, ran.count, ran.instantiations), (Some(52), Some(63), 1, 1));
    assert_eq!((never.col_start, never.col_end, never.count, never.instantiations), (Some(132), Some(143), 0, 1));
    // each one's line counts are its own records', not the other's
    assert_eq!(ran.own_lines.as_deref(), Some(&[Some(1)][..]));
    assert_eq!(never.own_lines.as_deref(), Some(&[Some(0)][..]), "the overload that never ran does not read as executed");
    assert_eq!((ran.lines_covered, never.lines_covered), (1, 0));
    // #23 review: the baseline keeps both, and a change to either is found
    let base = butterfly_ingest::baseline::from_evidence(&ev);
    assert_eq!(base.functions.values().filter(|fp| fp.name == "step<int>(int)").count(), 2, "{:?}", base.functions.keys().collect::<Vec<_>>());
    let same = butterfly_ingest::baseline::compare(&base, &ev, "b.json");
    assert!(same.functions_source_changed.is_empty() && same.functions_object_changed.is_empty(), "{same:?}");
    // a change to one of them alone is found, not overwritten by the other
    let mut changed = ev.clone();
    let i = changed.functions.iter().position(|f| f.name == "step<int>(int)" && f.col_start == Some(132)).unwrap();
    changed.functions[i].object =
        Some(ObjectFn { blocks: vec![Block { instrs: vec![Instr { mnemonic: "ret".into(), ..Default::default() }], ..Default::default() }], ..Default::default() });
    let c = butterfly_ingest::baseline::compare(&base, &changed, "b.json");
    assert_eq!(c.functions_object_changed, vec!["step<int>(int)".to_string()], "{c:?}");
    let _ = fs::remove_dir_all(d);
}

/// #22 review: per-test coverage keeps the two declarations apart too. Each
/// test ran a different one once; each is attributed to the test that ran it,
/// not both to whichever was keyed last.
#[test]
fn per_test_coverage_credits_each_same_line_declaration_to_its_own_test() {
    let d = butterfly_testsupport::scratch_dir("same-line-decls-tests").canonicalize().unwrap();
    let mut line = format!("{:<150}", "template <class T> void step(T v)");
    line.replace_range(51..61, "{ v = 1; }");
    line.replace_range(131..141, "{ v = 2; }");
    fs::write(d.join("s.cpp"), format!("{line}\n")).unwrap();
    let path = d.join("s.cpp").display().to_string();
    let export = |a: u64, b: u64| {
        let segments = format!("[[1,52,{a},true,true,false],[1,63,0,false,false,false],[1,132,{b},true,true,false],[1,143,0,false,false,false]]");
        let record = |count: u64, c0: u32, c1: u32| {
            format!(r#"{{"name":"step<int>(int)","count":{count},"regions":[[1,{c0},1,{c1},{count},0,0,0]],"branches":[],"mcdc_records":[],"filenames":[{path:?}]}}"#)
        };
        format!(
            r#"{{"version":"2.0.1","type":"llvm.coverage.json.export","data":[{{"files":[{{"filename":{path:?},"segments":{segments},"branches":[],"summary":{{}}}}],"functions":[{},{}],"totals":{{}}}}]}}"#,
            record(a, 52, 63),
            record(b, 132, 143)
        )
    };
    fs::write(d.join("coverage.json"), export(1, 1)).unwrap();
    fs::write(d.join("runs_first.json"), export(1, 0)).unwrap();
    fs::write(d.join("runs_second.json"), export(0, 1)).unwrap();
    let ev = butterfly_ingest::ingest(&IngestOptions {
        coverage_json: d.join("coverage.json"),
        source_root: Some(d.clone()),
        tests: vec![d.join("runs_first.json"), d.join("runs_second.json")],
        ..Default::default()
    })
    .expect("ingest");

    let at = |col: u32| ev.functions.iter().find(|f| f.name == "step<int>(int)" && f.col_start == Some(col)).expect("declaration").id;
    let (first, second) = (at(52), at(132));
    let ran = |test: &str| ev.tests.iter().find(|t| t.name.contains(test)).map(|t| t.functions.clone()).unwrap_or_default();
    assert_eq!(ran("runs_first"), vec![first], "the first test ran the declaration at column 52");
    assert_eq!(ran("runs_second"), vec![second], "the second test ran the declaration at column 132");
    let _ = fs::remove_dir_all(d);
}

/// #23 review: a record that gives one column endpoint and not the other is
/// keyed with neither, for its function and for its own records alike, so it
/// still finds its own coverage. Its function is filed under no columns while
/// its records were filed under the one endpoint present, so the lookup
/// missed, and a function that never ran read as executed from the line's
/// total, which another declaration on that line had run.
#[test]
fn a_record_missing_one_column_endpoint_keeps_its_own_line_counts() {
    let d = butterfly_testsupport::scratch_dir("same-line-decls-partial").canonicalize().unwrap();
    let mut line = format!("{:<150}", "template <class T> void step(T v)");
    line.replace_range(51..61, "{ v = 1; }");
    line.replace_range(100..117, "void step(int v)");
    line.replace_range(131..141, "{ v = 2; }");
    fs::write(d.join("s.cpp"), format!("{line}\n")).unwrap();
    let path = d.join("s.cpp").display().to_string();
    // the first body never ran, the second ran once
    let segments = "[[1,52,0,true,true,false],[1,63,0,false,false,false],[1,132,1,true,true,false],[1,143,0,false,false,false]]";
    let record = |count: u64, c0: u32, c1: u32| {
        format!(r#"{{"name":"step<int>(int)","count":{count},"regions":[[1,{c0},1,{c1},{count},0,0,0]],"branches":[],"mcdc_records":[],"filenames":[{path:?}]}}"#)
    };
    let cov = format!(
        r#"{{"version":"2.0.1","type":"llvm.coverage.json.export","data":[{{"files":[{{"filename":{path:?},"segments":{segments},"branches":[],"summary":{{}}}}],"functions":[{},{}],"totals":{{}}}}]}}"#,
        // no start column: a partial pair
        record(0, 0, 63),
        record(1, 132, 143)
    );
    fs::write(d.join("coverage.json"), cov).unwrap();
    let ev = butterfly_ingest::ingest(&IngestOptions { coverage_json: d.join("coverage.json"), source_root: Some(d.clone()), ..Default::default() }).expect("ingest");

    let steps: Vec<&Function> = ev.functions.iter().filter(|f| f.name == "step<int>(int)").collect();
    assert_eq!(steps.len(), 2, "{:?}", steps.iter().map(|f| (f.col_start, f.col_end, f.count)).collect::<Vec<_>>());
    let partial = steps.iter().find(|f| f.count == 0).expect("the one that never ran");
    assert_eq!((partial.col_start, partial.col_end), (None, None), "a partial pair is keyed with neither column");
    assert_eq!(partial.own_lines.as_deref(), Some(&[Some(0)][..]), "its own records' counts, not the line's total");
    assert_eq!(partial.lines_covered, 0, "the declaration that never ran does not read as executed");
    let ran = steps.iter().find(|f| f.count == 1).unwrap();
    assert_eq!(ran.own_lines.as_deref(), Some(&[Some(1)][..]));
    let _ = fs::remove_dir_all(d);
}

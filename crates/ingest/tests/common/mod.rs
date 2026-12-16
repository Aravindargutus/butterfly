// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Builders for synthetic evidence used across integration tests.
#![allow(dead_code)]
use butterfly_ingest::objectcode::RawInstr;
use butterfly_model::*;
use std::collections::BTreeMap;

pub fn ri(addr: u64, m: &str, o: &str) -> RawInstr {
    RawInstr { addr, mnemonic: m.into(), operands: o.into() }
}

pub fn file(lines: &[&str], counts: &[Option<u64>]) -> SourceFile {
    SourceFile {
        id: 0,
        path: "/src/demo.c".into(),
        display: "demo.c".into(),
        sha256: String::new(),
        text: lines.iter().map(|s| s.to_string()).collect(),
        lines: counts.iter().map(|c| LineCov { count: *c }).collect(),
        function_ids: vec![],
        lines_total: counts.iter().filter(|c| c.is_some()).count(),
        lines_covered: counts.iter().filter(|c| matches!(c, Some(n) if *n > 0)).count(),
    }
}

pub fn function(id: usize, name: &str, ls: u32, le: u32) -> Function {
    Function {
        id,
        name: name.into(),
        mangled: name.into(),
        file_id: 0,
        line_start: ls,
        line_end: le,
        count: 1,
        instantiations: 1,
        tests: Vec::new(),
        requirements: vec![],
        line_requirements: BTreeMap::new(),
        verifies: Vec::new(),
        line_verifies: BTreeMap::new(),
        lines_total: 0,
        lines_covered: 0,
        branches: vec![],
        decisions: vec![],
        complexity: Complexity::default(),
        callees: vec![],
        callers: vec![],
        object: None,
        variants: vec![],
        symbol_id: None,
        data_refs: vec![],
        variables: Vec::new(),
        constructs: BTreeMap::new(),
        inlined: vec![],
        own_lines: None,
        compiled_arms: None,
        col_start: None,
        col_end: None,
        folded_calls: vec![],
        indirect_calls: vec![],
        pointer_callers: vec![],
        commits: vec![],
        origin: None,
        unrecorded_within: None,
        object_fingerprint: None,
    }
}

pub fn evidence(files: Vec<SourceFile>, functions: Vec<Function>) -> Evidence {
    Evidence {
        tests: Vec::new(),
        requirements_universe: Vec::new(),
        tag_notes: Vec::new(),
        schema: SCHEMA.into(),
        // tags as the current reader reads them: their roles kept
        provenance: Provenance { tool: "test".into(), tool_version: "0".into(), tag_reader: butterfly_model::TAG_READER, ..Default::default() },
        summary: Summary { files: files.len(), functions: functions.len(), ..Default::default() },
        files,
        functions,
        symbols: vec![],
        globals: vec![],
        image: None,
        measured: None,
        ozone_report: None,
        baseline: None,
        changes: None,
        test_results: None,
        object_mcdc: None,
        mcdc_policy: None,
    }
}

/// Monarch results for the phase 3 cases (#18): `tests` as
/// `(id, requirements, status)`, bound to the build or not.
#[allow(dead_code)]
pub fn monarch(tests: &[(&str, &[&str], butterfly_model::monarch::TestStatus)], bound: bool) -> butterfly_model::monarch::TestResults {
    use butterfly_model::monarch::*;
    TestResults {
        schema: MONARCH_SCHEMA.into(),
        path: "r.jsonl".into(),
        sha256: "d".repeat(64),
        monarch_version: "0.1.0".into(),
        mode: "development".into(),
        executable_path: "/w/t".into(),
        executable_sha256: "a".repeat(64),
        execution: None,
        config_id: None,
        environment: None,
        inputs: vec![],
        registered_tests: tests.len() as u64 + 1,
        target: "aarch64-apple-darwin".into(),
        rustc_version: "rustc 1.97.1".into(),
        revision: None,
        revision_modified: None,
        started_utc: String::new(),
        finished_utc: String::new(),
        tests: tests
            .iter()
            .enumerate()
            .map(|(i, (id, reqs, status))| TestResult {
                id: id.to_string(),
                file: "tests/t.rs".into(),
                line: i as u32 + 1,
                requirements: reqs.iter().map(|r| r.to_string()).collect(),
                test_cases: vec![],
                test_type: "normal".into(),
                method: "low_level".into(),
                status: *status,
                duration_ms: 1,
                message: None,
                disposition: None,
                coverage_profile: None,
                coverage: None,
            })
            .collect(),
        verdict: "pass".into(),
        // a filtered run, with one registered test not executed
        complete: false,
        not_executed: vec!["t::skipped".into()],
        unexplained: 0,
        binding: Some(if bound {
            Binding { executable: Bound::Matches, revision: Bound::Matches }
        } else {
            Binding { executable: Bound::Differs { butterfly: "b".repeat(64), monarch: "a".repeat(64) }, revision: Bound::Matches }
        }),
        coverage_profiles: None,
    }
}

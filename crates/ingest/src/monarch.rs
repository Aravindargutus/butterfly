// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Reads a Monarch results file, `monarch-result/1` (#16).
//!
//! The file is JSON Lines, in this order: one header record; one record per
//! executed test; trailer records listing, per requirement (`coverage`), per
//! test case (`test_case`), and per coupling (`coupling`), the tests that cite
//! it; and a summary last. It is read whole or refused: an unknown schema, a
//! record out of place, an unknown status, a trailer that disagrees with the
//! tests, a cited identifier with no trailer although its input file was
//! given, or a summary that disagrees with the tests it summarises is an error
//! naming the file and the line, never a partial read. A run that ended
//! without its summary (Monarch could not finish writing it, or stopped on a
//! failure of its test environment) has no verdict to show and is refused too.

use butterfly_model::monarch::{CoverageProfile, CoverageProfiles, Disposition, Execution, Input, TestResult, TestResults, TestStatus, MONARCH_SCHEMA};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The trailer records, in the order Monarch writes them, the test field each
/// one groups by, the input whose identifiers it lists, and the Monarch
/// requirement that promises the listing.
const TRAILERS: [(&str, &str, &str, &str); 3] =
    [("coverage", "requirement", "requirements", "TOR-MON-086"), ("test_case", "test_case", "test_cases", "TOR-MON-123"), ("coupling", "coupling", "couplings", "TOR-MON-132")];

fn field<'a>(v: &'a Value, name: &str) -> Result<&'a Value, String> {
    v.get(name).ok_or_else(|| format!("no `{name}`"))
}

fn text(v: &Value, name: &str) -> Result<String, String> {
    field(v, name)?.as_str().map(str::to_string).ok_or_else(|| format!("`{name}` is not a string"))
}

fn opt_text(v: &Value, name: &str) -> Result<Option<String>, String> {
    match v.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(s) => s.as_str().map(|s| Some(s.to_string())).ok_or_else(|| format!("`{name}` is not a string")),
    }
}

fn count(v: &Value, name: &str) -> Result<u64, String> {
    field(v, name)?.as_u64().ok_or_else(|| format!("`{name}` is not a non-negative integer"))
}

fn flag(v: &Value, name: &str) -> Result<bool, String> {
    field(v, name)?.as_bool().ok_or_else(|| format!("`{name}` is not true or false"))
}

fn strings(v: &Value, name: &str) -> Result<Vec<String>, String> {
    field(v, name)?
        .as_array()
        .ok_or_else(|| format!("`{name}` is not a list"))?
        .iter()
        .map(|s| s.as_str().map(str::to_string).ok_or_else(|| format!("`{name}` holds something other than a string")))
        .collect()
}

fn status(v: &Value) -> Result<TestStatus, String> {
    let s = text(v, "status")?;
    TestStatus::ALL.into_iter().find(|t| t.as_str() == s).ok_or_else(|| format!("unknown status {s:?}"))
}

fn counts_of(v: &Value) -> Result<[u64; 5], String> {
    let c = field(v, "counts")?;
    let mut out = [0u64; 5];
    for (slot, s) in out.iter_mut().zip(TestStatus::ALL) {
        *slot = count(c, s.as_str()).map_err(|e| format!("counts: {e}"))?;
    }
    Ok(out)
}

/// A test's `coverage_profile` (Monarch TOR-MON-294 to 298, 303). Its
/// fields' agreement with each other and with the run is checked with the
/// rest, in TestResults::check.
fn profile(p: &Value) -> Result<CoverageProfile, String> {
    Ok(CoverageProfile {
        file: text(p, "file")?,
        state: text(p, "state")?,
        exited: flag(p, "exited")?,
        other_files: count(p, "other_files")?,
        fork_free: flag(p, "fork_free")?,
        // an explicit null is absent, as for the other optional fields
        bytes: p.get("bytes").filter(|v| !v.is_null()).map(|_| count(p, "bytes")).transpose()?,
        sha256: opt_text(p, "sha256")?,
        reason: opt_text(p, "reason")?,
    })
}

/// The header's and the summary's `coverage_profiles`: both or neither
/// (Monarch TOR-MON-300 to 302).
fn profiles_run(header: &Value, summary: &Value) -> Result<Option<CoverageProfiles>, String> {
    match (header.get("coverage_profiles").filter(|v| !v.is_null()), summary.get("coverage_profiles").filter(|v| !v.is_null())) {
        (None, None) => Ok(None),
        (Some(h), Some(s)) => Ok(Some(CoverageProfiles {
            directory: text(h, "directory").map_err(|e| format!("the header's coverage_profiles: {e}"))?,
            collected: count(s, "collected").map_err(|e| format!("the summary's coverage_profiles: {e}"))?,
            absent: count(s, "absent").map_err(|e| format!("the summary's coverage_profiles: {e}"))?,
            unreadable: count(s, "unreadable").map_err(|e| format!("the summary's coverage_profiles: {e}"))?,
        })),
        (Some(_), None) => Err("the header records coverage_profiles, but the summary does not".into()),
        (None, Some(_)) => Err("the summary records coverage_profiles, but the header does not".into()),
    }
}

fn test(v: &Value) -> Result<TestResult, String> {
    let line = count(v, "line")?;
    Ok(TestResult {
        id: text(v, "id")?,
        file: text(v, "file")?,
        line: u32::try_from(line).map_err(|_| format!("`line` {line} is out of range"))?,
        requirements: strings(v, "requirements")?,
        test_cases: strings(v, "test_cases")?,
        test_type: text(v, "test_type")?,
        method: text(v, "method")?,
        status: status(v)?,
        duration_ms: count(v, "duration_ms")?,
        message: opt_text(v, "message")?,
        disposition: match v.get("disposition") {
            None | Some(Value::Null) => None,
            Some(d) => {
                // Its fields are checked with the rest, in TestResults::check.
                let f = |k| text(d, k).map_err(|e| format!("disposition: {e}"));
                Some(Disposition {
                    explanation: f("explanation")?,
                    reviewer: f("reviewer")?,
                    date: f("date")?,
                    problem_report: opt_text(d, "problem_report").map_err(|e| format!("disposition: {e}"))?,
                    legacy: false,
                })
            }
        },
        coverage_profile: match v.get("coverage_profile") {
            None | Some(Value::Null) => None,
            Some(p) => Some(profile(p).map_err(|e| format!("coverage_profile: {e}"))?),
        },
        // Decided by ingest, from the profile files (#20).
        coverage: None,
    })
}

fn execution(h: &Value) -> Result<Option<Execution>, String> {
    // An explicit null is absent, as for the other optional fields.
    let Some(e) = h.get("execution").filter(|v| !v.is_null()) else { return Ok(None) };
    let host = e.get("host_executable").filter(|v| !v.is_null());
    Ok(Some(Execution {
        kind: text(e, "kind")?,
        runner: opt_text(e, "runner")?,
        target: opt_text(e, "target")?,
        host_executable_path: host.map(|h| text(h, "path")).transpose()?,
        host_executable_sha256: host.map(|h| text(h, "sha256")).transpose()?,
    }))
}

fn inputs(h: &Value) -> Result<Vec<Input>, String> {
    field(h, "inputs")?
        .as_array()
        .ok_or("`inputs` is not a list")?
        .iter()
        .map(|i| Ok(Input { role: text(i, "role")?, path: text(i, "path")?, sha256: text(i, "sha256")? }))
        .collect::<Result<_, String>>()
        .map_err(|e: String| format!("inputs: {e}"))
}

/// For each trailer kind (an index into `TRAILERS`) and key, the tests citing
/// it and their statuses counted.
type Citations<'a> = BTreeMap<(usize, &'a str), (BTreeSet<&'a str>, [u64; 5])>;

/// Where in the file a record may appear, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Phase {
    Start,
    Tests,
    /// Index into `TRAILERS`.
    Trailer(usize),
    Done,
}

/// Parses the results file's bytes. `path` and `sha256` identify the file in
/// the evidence and in every error.
pub fn parse(bytes: &[u8], path: &str, sha256: &str) -> Result<TestResults, String> {
    let fail = |line: usize, e: String| format!("{path}:{line}: {e} (monarch-result/1)");
    let text_all = std::str::from_utf8(bytes).map_err(|e| format!("{path}: not UTF-8: {e}"))?;
    let mut phase = Phase::Start;
    let mut header: Option<Value> = None;
    let mut summary: Option<(usize, Value)> = None;
    let mut tests: Vec<TestResult> = Vec::new();
    // A test's couplings, which the evidence does not keep, for checking the
    // `coupling` trailer.
    let mut couplings: Vec<Vec<String>> = Vec::new();
    let mut trailers: Vec<(usize, usize, Value)> = Vec::new();
    let mut lines = 0usize;
    for (i, raw) in text_all.lines().enumerate() {
        let n = i + 1;
        lines = n;
        if raw.trim().is_empty() {
            return Err(fail(n, "an empty line".into()));
        }
        let v: Value = serde_json::from_str(raw).map_err(|e| fail(n, format!("not a JSON record: {e}")))?;
        let kind = text(&v, "record").map_err(|e| fail(n, e))?;
        let next = match kind.as_str() {
            "header" => Phase::Start,
            "test" => Phase::Tests,
            "summary" => Phase::Done,
            k => match TRAILERS.iter().position(|(t, ..)| *t == k) {
                Some(t) => Phase::Trailer(t),
                None => return Err(fail(n, format!("unknown record {kind:?}"))),
            },
        };
        let out_of_place = match (phase, next) {
            (Phase::Start, Phase::Start) => header.is_some(),
            (Phase::Start, _) => header.is_none(),
            (Phase::Done, _) => true,
            (p, q) => q < p,
        };
        if out_of_place {
            return Err(fail(
                n,
                match (phase, &header) {
                    (_, None) => format!("the first record is `{kind}`, not the header"),
                    (Phase::Done, _) => format!("a `{kind}` record after the summary on line {}", summary.as_ref().map_or(0, |s| s.0)),
                    _ if next == Phase::Start => "a second header".into(),
                    _ => format!("a `{kind}` record out of order: Monarch writes the header, the tests, the coverage, test_case and coupling listings, then the summary"),
                },
            ));
        }
        phase = next;
        match next {
            Phase::Start => {
                let schema = text(&v, "schema").map_err(|e| fail(n, e))?;
                if schema != MONARCH_SCHEMA {
                    return Err(fail(n, format!("schema {schema:?}; Butterfly reads {MONARCH_SCHEMA:?} only")));
                }
                header = Some(v);
            }
            Phase::Tests => {
                let t = test(&v).map_err(|e| fail(n, e))?;
                // Couplings are not kept on the results, so nothing later
                // checks them: a blank one is refused here (#19 review).
                let c = strings(&v, "coupling").map_err(|e| fail(n, e))?;
                if c.iter().any(|s| s.trim().is_empty()) {
                    return Err(fail(n, format!("tests: {} cites a blank coupling", t.id)));
                }
                couplings.push(c);
                tests.push(t);
            }
            Phase::Trailer(t) => trailers.push((n, t, v)),
            Phase::Done => summary = Some((n, v)),
        }
    }
    let header = header.ok_or_else(|| format!("{path}: empty; no header record (monarch-result/1)"))?;
    let (sn, summary) =
        summary.ok_or_else(|| format!("{path}: no summary record after line {lines}; the Monarch run did not complete, so it has no verdict (monarch-result/1)"))?;

    // Each trailer lists exactly the tests citing its key, with their counts.
    // Citations are indexed once, in one pass over the tests, so checking the
    // trailers costs the size of the file, not trailers times tests.
    let mut cited: Citations = BTreeMap::new();
    for (test, coupling) in tests.iter().zip(&couplings) {
        let slot = TestStatus::ALL.iter().position(|s| *s == test.status).expect("every status is listed");
        for (t, keys) in [(0, &test.requirements), (1, &test.test_cases), (2, coupling)] {
            for key in keys {
                let e = cited.entry((t, key.as_str())).or_default();
                if e.0.insert(test.id.as_str()) {
                    e.1[slot] += 1;
                }
            }
        }
    }
    let none = (BTreeSet::new(), [0u64; 5]);
    let mut seen: BTreeSet<(usize, String)> = BTreeSet::new();
    for (n, t, v) in &trailers {
        let (kind, key_field, ..) = TRAILERS[*t];
        let key = text(v, key_field).map_err(|e| fail(*n, e))?;
        if key.trim().is_empty() {
            return Err(fail(*n, format!("a `{kind}` record with a blank `{key_field}`")));
        }
        if !seen.insert((*t, key.clone())) {
            return Err(fail(*n, format!("a second `{kind}` record for {key:?}")));
        }
        let raw: Vec<String> = strings(v, "tests").map_err(|e| fail(*n, e))?;
        let listed: BTreeSet<String> = raw.iter().cloned().collect();
        if listed.len() != raw.len() {
            return Err(fail(*n, format!("the `{kind}` record for {key:?} lists a test more than once")));
        }
        let (citing, expected) = cited.get(&(*t, key.as_str())).unwrap_or(&none);
        if listed.len() != citing.len() || !listed.iter().all(|id| citing.contains(id.as_str())) {
            return Err(fail(*n, format!("the `{kind}` record for {key:?} lists {listed:?}, but the tests citing it are {citing:?}")));
        }
        if counts_of(v).map_err(|e| fail(*n, e))? != *expected {
            return Err(fail(*n, format!("the `{kind}` record for {key:?} counts statuses its tests do not have")));
        }
    }
    // A declared input promises a record for every identifier in it, so every
    // identifier a test cites has one; a run that lost its listing is refused
    // rather than read as one whose identifiers no test exercises (#16
    // review). Identifiers in the file that no test cites cannot be checked:
    // the results file names the input, not its contents.
    let declared: BTreeSet<&str> = header.get("inputs").and_then(Value::as_array).into_iter().flatten().filter_map(|i| i.get("role")?.as_str()).collect();
    for ((t, key), (citing, _)) in &cited {
        let (kind, _, role, tor) = TRAILERS[*t];
        // a blank identifier is refused by name: requirements and test
        // cases by the results' own check, couplings as they are read
        if declared.contains(role) && !key.trim().is_empty() && !seen.contains(&(*t, key.to_string())) {
            let by = citing.first().expect("a cited identifier has a citing test");
            return Err(fail(sn, format!("no `{kind}` record for {key:?}, which {by} cites; a run given a {role} file lists every identifier in it ({tor})")));
        }
    }

    let h = |e: String| fail(1, e);
    let s = |e: String| fail(sn, e);
    let executable = field(&header, "executable").map_err(h)?;
    let revision = field(&header, "revision").map_err(h)?;
    let available = flag(revision, "available").map_err(|e| h(format!("revision: {e}")))?;
    let results = TestResults {
        schema: MONARCH_SCHEMA.to_string(),
        path: path.to_string(),
        sha256: sha256.to_string(),
        monarch_version: text(&header, "monarch_version").map_err(h)?,
        mode: text(&header, "mode").map_err(h)?,
        executable_path: text(executable, "path").map_err(|e| h(format!("executable: {e}")))?,
        executable_sha256: text(executable, "sha256").map_err(|e| h(format!("executable: {e}")))?,
        execution: execution(&header).map_err(|e| h(format!("execution: {e}")))?,
        config_id: opt_text(&header, "config_id").map_err(h)?,
        environment: opt_text(&header, "environment").map_err(h)?,
        inputs: inputs(&header).map_err(h)?,
        registered_tests: count(&header, "registered_tests").map_err(h)?,
        target: text(&header, "target").map_err(h)?,
        rustc_version: text(&header, "rustc_version").map_err(h)?,
        revision: if available { Some(text(revision, "commit").map_err(|e| h(format!("revision: {e}")))?) } else { None },
        revision_modified: if available { Some(flag(revision, "modified").map_err(|e| h(format!("revision: {e}")))?) } else { None },
        started_utc: text(&header, "started_utc").map_err(h)?,
        finished_utc: text(&summary, "finished_utc").map_err(s)?,
        verdict: text(&summary, "verdict").map_err(s)?,
        complete: flag(&summary, "complete").map_err(s)?,
        not_executed: strings(&summary, "not_executed").map_err(s)?,
        unexplained: count(&summary, "unexplained").map_err(s)?,
        tests,
        // Decided by ingest, which knows what was analysed (#17).
        binding: None,
        coverage_profiles: profiles_run(&header, &summary).map_err(s)?,
    };
    // The summary's counts must be the test records' own.
    let executed = count(&summary, "executed").map_err(s)?;
    if executed != results.tests.len() as u64 {
        return Err(s(format!("the summary counts {executed} executed test(s), but the file has {} test record(s)", results.tests.len())));
    }
    let said = counts_of(&summary).map_err(s)?;
    for ((st, said), have) in TestStatus::ALL.iter().zip(said).zip(results.counts()) {
        if said != have {
            return Err(s(format!("the summary counts {said} `{}` test(s), but the test records have {have}", st.as_str())));
        }
    }
    results.check().map_err(|e| format!("{path}: {e} (monarch-result/1)"))?;
    Ok(results)
}

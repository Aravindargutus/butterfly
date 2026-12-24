// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The requirements × tests matrix: A-7 objectives 3 and 4 (#42).
//!
//! butterfly already holds requirement → code (the `@satisfies` tags) and,
//! since #41, test → code. Joining them answers the question a
//! certification authority asks first: for every requirement, what
//! implements it, what exercises that implementation, and how much of it did
//! those tests actually reach.
//!
//! The orphans matter more than the filled rows, and in three directions:
//! a requirement with no code (not implemented, or tagged where the scraper
//! cannot see), a requirement with code but no test (implemented,
//! unverified), and code with no requirement — the A-7 obj 9 question in a
//! different guise, and the one that finds extraneous functionality.
//!
//! Three honesty rules. A requirement's coverage is derived from the **tests
//! that touch its own code** — never from aggregate coverage of those lines,
//! because §6.4.4 asks what the requirements-based tests exercised, and
//! aggregate counts cannot say.
//!
//! **A line-level tag scopes to its lines.** `@satisfies` on one line inside
//! a ten-line function claims those lines, not the function. Collapsing that
//! to the function would list every test that entered the function anywhere
//! and count every line of it — turning an implemented-but-unverified
//! requirement into an apparently verified one, which is the single worst
//! error this table can make (review of #42). A function-level tag scopes to
//! the whole function, as it should. When the evidence carries no
//! per-test data at all the matrix falls back to aggregate numbers and
//! `per_test_data` says so, so a reader cannot mistake the proxy for the
//! real thing. And a requirement nobody tagged is only knowable from a
//! supplied universe (`ingest --requirements`); without one, the no-code
//! orphan list is empty because absence cannot be inferred from tags alone.
//!
//! **A hit on a line is a function's only where its code ran there.** Line
//! coverage counts lines of a file, so a test that entered only `g` covers
//! the line `f` shares with it. A test covers a claimed line of `f` only
//! where it entered `f` and no other function it entered holds the line,
//! unless that one's code is `f`'s own text ([`nesting::owner`]) or also
//! claims the line for the requirement (a generic's copies): a line that
//! cannot be told apart is not counted. The aggregate fallback asks the same
//! of the functions that ran at all.

use crate::nesting::{self, Owner};
use crate::Evidence;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// One requirement's row.
#[derive(Debug, Clone, Serialize)]
pub struct ReqRow {
    pub requirement: String,
    /// Implementing functions, by id.
    pub functions: Vec<usize>,
    /// Tests that covered a line this requirement claims, by id -- not
    /// merely tests that entered the function. Empty means unverified when
    /// `Matrix::per_test_data`, and means nothing otherwise.
    pub tests: Vec<usize>,
    /// Instrumented lines this requirement claims: the whole function for a
    /// function-level tag, only the tagged lines for a line-level one.
    pub lines_total: usize,
    /// Of those, lines the attributed tests covered (or, with no per-test
    /// data, the aggregate's covered lines).
    pub lines_covered: usize,
    /// Per test run, by id, how many of those lines it covered itself; a
    /// run that covered none is absent. What one Monarch test reached of the
    /// requirement, in the matrix's own scope (#20 review).
    pub test_reach: BTreeMap<usize, usize>,
    /// The Monarch tests citing this requirement, as indices into
    /// `Evidence.test_results.tests` (#16). Empty without Monarch results.
    pub results: Vec<usize>,
    /// Their statuses, counted: `[pass, fail, panic, timeout, crash]`.
    pub result_counts: [u64; 5],
}

/// The whole table, with its orphans made explicit.
#[derive(Debug, Clone, Serialize)]
pub struct Matrix {
    pub rows: Vec<ReqRow>,
    /// In the supplied universe, tagged nowhere. Empty when no universe was
    /// supplied -- absence cannot be inferred from tags alone.
    pub requirements_without_code: Vec<String>,
    /// Tagged in a source whose function the measurement left out (its
    /// counts not known to be its own), and in no measured function: not
    /// measured, which is neither code that is missing nor a miss. Listed
    /// with or without a supplied universe.
    pub requirements_not_measured: Vec<String>,
    /// Rows whose requirement is also tagged where the measurement left a
    /// function out: their counts are of the part measured, never the whole
    /// (review of a147880, P1).
    pub requirements_partly_measured: Vec<String>,
    /// Tagged, but no attributed test enters any implementing function.
    /// Meaningful only when `per_test_data`.
    pub requirements_without_tests: Vec<String>,
    /// Functions carrying no requirement tag at all, by id.
    pub functions_without_requirement: Vec<usize>,
    /// Whether coverage columns come from named tests or from the aggregate.
    pub per_test_data: bool,
    /// Whether the evidence carries Monarch test results (#16); the three
    /// lists below are empty without them.
    pub test_results: bool,
    /// Requirements tagged in code or in the requirements universe that no
    /// passing Monarch test cites.
    pub requirements_without_passing_test: Vec<String>,
    /// Requirements cited by at least one Monarch test that did not pass.
    pub requirements_with_failing_test: Vec<String>,
    /// Requirements Monarch tests cite that no code is tagged with and the
    /// requirements universe does not list.
    pub requirements_tested_without_code: Vec<String>,
    /// Every requirement a Monarch test cites, with its tests and their
    /// statuses: the one index the rows, the lists and the report read.
    pub results_by_requirement: BTreeMap<String, Verdicts>,
}

/// The Monarch tests citing one requirement.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Verdicts {
    /// Indices into `Evidence.test_results.tests`, in execution order.
    pub tests: Vec<usize>,
    /// `[pass, fail, panic, timeout, crash]`.
    pub counts: [u64; 5],
}

/// Requirement to Monarch tests and statuses, in one pass over the tests.
fn index(ev: &Evidence) -> BTreeMap<String, Verdicts> {
    let mut out: BTreeMap<String, Verdicts> = BTreeMap::new();
    if let Some(tr) = &ev.test_results {
        for (i, t) in tr.tests.iter().enumerate() {
            let slot = crate::monarch::TestStatus::ALL.iter().position(|s| *s == t.status).expect("every status is listed");
            for r in &t.requirements {
                let v = out.entry(r.clone()).or_default();
                // A test citing a requirement twice counts once.
                if v.tests.last() != Some(&i) {
                    v.tests.push(i);
                    v.counts[slot] += 1;
                }
            }
        }
    }
    out
}

/// What a requirement claims inside one function.
#[derive(Debug, Clone)]
pub enum Scope {
    /// A function-level tag: the whole function.
    Whole,
    /// A line-level tag: only these lines.
    Lines(BTreeSet<u32>),
}

impl Scope {
    /// Widen to the whole function -- a function-level tag subsumes any
    /// line-level one for the same requirement.
    fn widen(&mut self) {
        *self = Scope::Whole;
    }
}

/// The instrumented lines a scope actually claims, inside the function's own
/// range. A line the compiler emitted no code for is not coverable and must
/// not sit in a denominator. When a function carries `own_lines` (a
/// monomorphised instantiation sharing its source range with another), its own
/// instrumentation is consulted rather than the file's aggregate (#167).
pub fn scoped_lines(ev: &Evidence, f: usize, scope: &Scope) -> Vec<u32> {
    let func = &ev.functions[f];
    let file = &ev.files[func.file_id];
    let instrumented = |ln: u32| {
        if ln < 1 {
            return false;
        }
        if let Some(own) = &func.own_lines {
            return ln >= func.line_start && own.get((ln - func.line_start) as usize).is_some_and(|c| c.is_some());
        }
        file.lines.get(ln as usize - 1).map(|l| l.count.is_some()).unwrap_or(false)
    };
    match scope {
        // clamped to the file even though validate() already refuses a range
        // outside it: a consumer that trusts its input is one bad document
        // away from a multi-billion-iteration loop
        Scope::Whole => (func.line_start.max(1)..=func.line_end.min(file.text.len() as u32)).filter(|&ln| instrumented(ln)).collect(),
        // clipped to the function: a tag outside it is not this function's
        Scope::Lines(s) => s.iter().copied().filter(|&ln| ln >= func.line_start && ln <= func.line_end && instrumented(ln)).collect(),
    }
}

/// Whether `ln` is covered in `func`'s aggregate counts: from `own_lines` when
/// the function carries per-instantiation counts, else from the file's lines,
/// where the hit is the requirement's (`ran`: the functions whose count is
/// above zero; `claiming`: those claiming the line for it).
fn aggregate_line_covered(ev: &Evidence, f: usize, ln: u32, ran: &[usize], claiming: &[usize]) -> bool {
    let func = &ev.functions[f];
    if let Some(own) = &func.own_lines {
        return ln >= func.line_start && own.get((ln - func.line_start) as usize).and_then(|c| *c).unwrap_or(0) > 0;
    }
    ev.files[func.file_id].lines.get(ln as usize - 1).and_then(|l| l.count).unwrap_or(0) > 0 && claimed_hit(ev, ran, f, ln, claiming)
}

/// Is a hit on line `ln`, by the functions in `ran`, a hit on code claiming
/// it for the requirement, through `f`? `f` ran, and every other function
/// that ran and holds the line is `f`'s own text or claims it too.
fn claimed_hit(ev: &Evidence, ran: &[usize], f: usize, ln: u32, claiming: &[usize]) -> bool {
    match nesting::owner(ev, ran, f, ln) {
        Owner::Its => true,
        Owner::Unclear(others) => others.iter().all(|g| claiming.contains(g)),
        Owner::NotRun => false,
    }
}

/// Build the matrix.
pub fn compute(ev: &Evidence) -> Matrix {
    // linked runs only: an unlinked export names a test, not an execution
    let per_test_data = ev.bound_tests().next().is_some();
    let results_by_requirement = index(ev);
    let verdicts = |req: &str| results_by_requirement.get(req).map(|v| (v.tests.clone(), v.counts)).unwrap_or_default();

    // requirement -> function -> what it claims there. A function-level tag
    // takes the whole function; a line-level tag takes only its lines.
    let mut impls: BTreeMap<&str, BTreeMap<usize, Scope>> = BTreeMap::new();
    for f in &ev.functions {
        for r in &f.requirements {
            impls.entry(r).or_default().entry(f.id).and_modify(Scope::widen).or_insert(Scope::Whole);
        }
        for (&line, rs) in &f.line_requirements {
            for r in rs {
                match impls.entry(r).or_default().entry(f.id).or_insert_with(|| Scope::Lines(BTreeSet::new())) {
                    Scope::Whole => {}
                    Scope::Lines(set) => {
                        set.insert(line);
                    }
                }
            }
        }
    }

    let mut rows = Vec::new();
    let mut without_tests = Vec::new();
    // the functions that ran at all, for the aggregate's question of whose a
    // hit is
    let ran: Vec<usize> = ev.functions.iter().filter(|f| f.count > 0).map(|f| f.id).collect();
    for (req, per_fn) in &impls {
        // A test verifies this requirement only if it covered a line the
        // requirement actually claims. Entering the function elsewhere is
        // not verification of it.
        //
        // Deduplicate by (file_id, line) across functions claiming this
        // requirement so monomorphised instantiations sharing one source range
        // do not double-count the same source lines. In aggregate mode a
        // shared line is covered only when every claiming instantiation
        // covered it (fail closed when one copy missed a branch).
        // the functions claiming each line, first: whose a hit is depends on
        // them all
        let mut claimers: BTreeMap<(usize, u32), Vec<usize>> = BTreeMap::new();
        for (&f, scope) in per_fn {
            let file_id = ev.functions[f].file_id;
            for ln in scoped_lines(ev, f, scope) {
                claimers.entry((file_id, ln)).or_default().push(f);
            }
        }
        let line_covered: BTreeMap<(usize, u32), bool> =
            claimers.iter().map(|(&(file_id, ln), fs)| ((file_id, ln), fs.iter().all(|&f| aggregate_line_covered(ev, f, ln, &ran, fs)))).collect();
        let mut tests: BTreeSet<usize> = BTreeSet::new();
        let mut test_reach: BTreeMap<usize, usize> = BTreeMap::new();
        let (mut lines_total, mut lines_covered) = (0usize, 0usize);
        for (&(file_id, ln), &agg_cov) in &line_covered {
            lines_total += 1;
            if per_test_data {
                // a test that hit the line, in a function claiming it that it
                // entered, with no other code it ran holding the line
                let claiming = &claimers[&(file_id, ln)];
                let hitters: Vec<usize> = ev
                    .bound_tests()
                    .filter(|t| t.lines.get(&file_id).map(|rs| rs.iter().any(|&(a, b)| a <= ln && ln <= b)).unwrap_or(false))
                    .filter(|t| claiming.iter().any(|&f| claimed_hit(ev, &t.functions, f, ln, claiming)))
                    .map(|t| t.id)
                    .collect();
                if !hitters.is_empty() {
                    lines_covered += 1;
                    for &t in &hitters {
                        *test_reach.entry(t).or_default() += 1;
                    }
                    tests.extend(hitters);
                }
            } else if agg_cov {
                // no test identity: fall back to the aggregate, which the
                // caller is told is a proxy
                lines_covered += 1;
            }
        }
        if per_test_data && tests.is_empty() {
            without_tests.push((*req).to_string());
        }
        let (results, result_counts) = verdicts(req);
        rows.push(ReqRow {
            requirement: (*req).to_string(),
            functions: per_fn.keys().copied().collect(),
            tests: tests.into_iter().collect(),
            lines_total,
            lines_covered,
            test_reach,
            results,
            result_counts,
        });
    }

    let requirements_not_measured: Vec<String> = ev
        .provenance
        .unmeasured_functions
        .iter()
        .flat_map(|u| u.requirements.iter())
        .filter(|r| !impls.contains_key(r.as_str()))
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let left_out: BTreeSet<&str> = ev.provenance.unmeasured_functions.iter().flat_map(|u| u.requirements.iter().map(String::as_str)).collect();
    let requirements_partly_measured: Vec<String> = impls.keys().filter(|r| left_out.contains(*r)).map(|r| r.to_string()).collect();
    let requirements_without_code = ev.requirements_universe.iter().filter(|r| !impls.contains_key(r.as_str()) && !requirements_not_measured.contains(r)).cloned().collect();
    let functions_without_requirement = ev.functions.iter().filter(|f| f.requirements.is_empty() && f.line_requirements.is_empty()).map(|f| f.id).collect();

    // Monarch's verdicts per requirement (#16). The requirements in scope
    // are those the code claims and those the universe lists.
    let (mut without_passing, mut with_failing, mut tested_without_code) = (Vec::new(), Vec::new(), Vec::new());
    if ev.test_results.is_some() {
        let known: BTreeSet<&str> = impls.keys().copied().chain(ev.requirements_universe.iter().map(String::as_str)).collect();
        for &req in &known {
            if results_by_requirement.get(req).is_none_or(|v| v.counts[0] == 0) {
                without_passing.push(req.to_string());
            }
        }
        for (req, v) in &results_by_requirement {
            if v.counts[1..].iter().any(|&n| n > 0) {
                with_failing.push(req.clone());
            }
            if !known.contains(req.as_str()) {
                tested_without_code.push(req.clone());
            }
        }
    }

    Matrix {
        rows,
        requirements_without_code,
        requirements_not_measured,
        requirements_partly_measured,
        requirements_without_tests: without_tests,
        functions_without_requirement,
        per_test_data,
        test_results: ev.test_results.is_some(),
        requirements_without_passing_test: without_passing,
        requirements_with_failing_test: with_failing,
        requirements_tested_without_code: tested_without_code,
        results_by_requirement,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Function, LineCov, SourceFile, SCHEMA};

    /// A requirement tagged where the measurement left a function out is
    /// not measured, by its exact identity: another ID that begins the same
    /// is not it (review of 9b767ed, P2).
    #[test]
    fn a_requirement_tagged_in_a_function_left_out_is_not_measured_by_its_own_id() {
        let mut ev = Evidence { schema: SCHEMA.into(), requirements_universe: vec!["LLR-SENSOR-01".into(), "LLR-SENSOR-010".into()], ..Default::default() };
        ev.provenance.unmeasured_functions = vec![crate::UnmeasuredFunction {
            name: "sensor.c:limit".into(),
            files: vec!["a/sensor.c".into()],
            owners_known: true,
            requirements: vec!["LLR-SENSOR-010".into()],
            reason: "shared".into(),
        }];
        let m = compute(&ev);
        assert_eq!(m.requirements_not_measured, ["LLR-SENSOR-010"]);
        assert_eq!(m.requirements_without_code, ["LLR-SENSOR-01"]);
    }

    /// A requirement tagged on a measured function and on one left out of
    /// the measurement is only partly measured: its row is never the whole
    /// (review of a147880, P1).
    #[test]
    fn a_requirement_also_tagged_where_a_function_was_left_out_is_partly_measured() {
        let mut ev = Evidence {
            schema: SCHEMA.into(),
            files: vec![SourceFile {
                id: 0,
                path: "a/sensor.c".into(),
                display: "a/sensor.c".into(),
                text: vec!["int read(void) { return 1; }".into()],
                lines: vec![LineCov { count: Some(1) }],
                function_ids: vec![0],
                lines_total: 1,
                lines_covered: 1,
                ..Default::default()
            }],
            functions: vec![Function {
                id: 0,
                name: "read".into(),
                file_id: 0,
                line_start: 1,
                line_end: 1,
                requirements: vec!["LLR-1".into()],
                lines_total: 1,
                lines_covered: 1,
                ..Default::default()
            }],
            ..Default::default()
        };
        ev.provenance.unmeasured_functions = vec![crate::UnmeasuredFunction {
            name: "sensor.c:limit".into(),
            files: vec!["a/sensor.c".into()],
            owners_known: false,
            requirements: vec!["LLR-1".into()],
            reason: "shared".into(),
        }];
        let m = compute(&ev);
        assert_eq!(m.requirements_partly_measured, ["LLR-1"]);
        assert!(m.requirements_not_measured.is_empty(), "measured in part: a row, not a not-measured entry");
        assert_eq!(m.rows.iter().map(|r| r.requirement.as_str()).collect::<Vec<_>>(), ["LLR-1"]);
    }

    #[test]
    fn monomorphised_copies_do_not_double_count_and_respect_own_lines() {
        let ev = Evidence {
            schema: SCHEMA.into(),
            files: vec![SourceFile {
                id: 0,
                path: "g.rs".into(),
                display: "g.rs".into(),
                text: vec!["fn g<T>() {".into(), "  a();".into(), "  b();".into()],
                lines: vec![LineCov { count: Some(2) }, LineCov { count: Some(2) }, LineCov { count: Some(1) }],
                function_ids: vec![0, 1],
                lines_total: 3,
                lines_covered: 3,
                ..Default::default()
            }],
            functions: vec![
                Function {
                    id: 0,
                    name: "g::<i32>".into(),
                    file_id: 0,
                    line_start: 1,
                    line_end: 3,
                    requirements: vec!["REQ-G".into()],
                    lines_total: 3,
                    lines_covered: 2,
                    own_lines: Some(vec![Some(1), Some(1), Some(0)]),
                    ..Default::default()
                },
                Function {
                    id: 1,
                    name: "g::<u64>".into(),
                    file_id: 0,
                    line_start: 1,
                    line_end: 3,
                    requirements: vec!["REQ-G".into()],
                    lines_total: 3,
                    lines_covered: 3,
                    own_lines: Some(vec![Some(1), Some(1), Some(1)]),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let m = compute(&ev);
        assert_eq!(m.rows.len(), 1);
        let row = &m.rows[0];
        assert_eq!(row.requirement, "REQ-G");
        assert_eq!(row.functions, [0, 1]);
        assert_eq!(row.lines_total, 3, "shared source lines must not be double-counted across monomorphisations");
        assert_eq!(row.lines_covered, 2, "line 3 missed in g::<i32> must not read as covered");
    }
}

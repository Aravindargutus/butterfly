// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The `junit` adapter: what a JUnit XML report says of each test (§8.4).
//!
//! JUnit XML is a convention more than a format, so this reads the least it
//! needs and takes nothing for a pass that it does not understand.
//!
//! **A test's identity** is `classname::name`, or `name` alone where the
//! test case has no `classname`. An `executes` entry names it exactly.
//! - Two tests whose class names and names differ, and which spell the one
//!   identity (`a::b` + `c`, and `a` + `b::c`), are in conflict.
//! - So is one identity found in two test suites.
//!
//! **Where a test is.** A test case is a child of a test suite, and a test
//! suite is the root or a child of one. A `testsuite` or `testcase` element
//! anywhere else (in a wrapper this does not know, in a test's own output)
//! makes the report unreadable: read, it would be a test nobody ran; left
//! out, a test that ran and is not seen.
//!
//! **Its attempts**, in the order they were made:
//! - each `flakyFailure` and `flakyError` child is an earlier, failed
//!   attempt of a test that then passed (Surefire, nextest);
//! - each `rerunFailure` and `rerunError` child is a later, failed attempt
//!   of a test whose first failure is its `failure` or `error` child;
//! - a test case written more than once in one suite is that many attempts.
//!   Whether they are retries or two tests under one name, only the run can
//!   say: the caller credits them as attempts only when the run's manifest
//!   says it reports every attempt.
//!
//! **Its outcome**: failed with a `failure` or `error` child; not run with
//! a `skipped` or `disabled` child; otherwise what its `status` and `result`
//! attributes say, where it has them (Google Test and CTest mark a disabled
//! test only there). A value this does not know, or a child element it does not know,
//! leaves the outcome *unread*: never a pass, and not taken for a test that
//! did not run either. Only `system-out`, `system-err` and `properties` say
//! nothing of the outcome.
//!
//! **What a suite says of its tests** is held against what its test cases
//! show:
//! - its `failures` and `errors`, against the `failure` and `error`
//!   elements of the test cases under it;
//! - its `skipped` and `disabled` tests, against their `skipped` and
//!   `disabled` elements. A test case whose status alone says it failed or
//!   did not run shows one.
//!
//! What a suite declares beyond that is a test that did not pass and that
//! the report does not identify: one that failed, for a failure or an
//! error, and one that did not run, for a skip. It is one test however
//! many of the suites around it count it, as a root that adds up its
//! suites does: it is held against the innermost suite that declares it. A
//! suite's own are the failures it declares beyond those its own test
//! cases show and those the suites it holds declare, and the skips beyond
//! theirs. A failure is not a skip: a skip a suite it holds declares is no
//! failure of its own, nor the other way about.
//!
//! Such a test may be one that is counted and not listed: Rust's libtest
//! and Mocha count the tests they skipped in `tests` and `skipped`, and
//! write no test case for them. A test that a suite counts in `tests`
//! beyond the test cases it holds and the tests that the suites it holds
//! count is one test at most. It is in that suite, or in a suite under it
//! through suites that write no `tests` (one that does accounts for every
//! test under it). It may be such a test of the suite it is in, or of a
//! suite around that one through suites that write no count of that kind
//! (one that does accounts for every test of that kind under it): a test
//! counted for a skip of a suite inside is not also the failure of the
//! suite around it. As many as can be are taken to be tests counted and
//! not listed. Any that need not be may be a test listed under the suite
//! it belongs to: one left over in some such taking.
//!
//! Only a test case that does not rule it out can be that test. One that
//! **states nothing of its outcome** can be a test that failed or one that
//! did not run. One whose status says it ran and nothing more (`run`,
//! `completed`) can be a test that failed, and not one that did not run:
//! GoogleTest writes that of a test that failed, with the failure in a
//! child. One that states a failure, a skip or a pass says what it came to,
//! and the suite's count does not overrule it. GoogleTest counts the tests
//! named `DISABLED_` in `disabled` when it is told to run them, and each
//! says it ran; Catch2 and doctest count assertions, not tests.
//!
//! **A report contradicts itself** ([`Report::contradiction`]) where such a
//! test may be a test listed, and a test case under the suite it belongs
//! to can be it; or where a suite holds, as a child of its own, an element
//! that is not a test suite, a test case, `properties`, `system-out` or
//! `system-err` (an `error` for a failed setup, or one this does not know).
//! Some test of that report did not pass, and it does not say which. So no
//! test case of it that states nothing of its outcome is read as a pass,
//! nor, where a test that failed is not identified, one that says it ran
//! and nothing more: each is *unread*. What a test case states of itself
//! stands. The suite named is the innermost that contradicts its test
//! cases: one with such a test left over when they are taken from the
//! innermost suites out, before one whose test only another suite's may
//! take the place of. What is said of it is how many tests counted and not
//! listed its own may be, and, where those could be all of its own, a
//! suite whose test may be one of them.
//!
//! A suite's `tests` is read for the tests it does not list and where
//! those may be, and for nothing else: generators count different things
//! in it (doctest and Catch2 count assertions, Boost.Test the tests that
//! ran), so it is no bound on the test cases the suite holds. A count that
//! is not a number makes the report unreadable.
//!
//! **Names.** What names a thing is read as written: the `name`,
//! `classname`, `message` and `type` attributes, and every element. What
//! says an outcome is read whatever its case or prefix (`Skipped`,
//! `x:skipped`, `STATUS`), and where it is said more than once the reading
//! furthest from a pass stands: the largest count of tests that did not
//! pass, the smallest `tests`, the worst status (that a test ran, and no
//! more, is worse than that it passed).
//!
//! **A report is the output of a test run, not a trusted input.** It is
//! read with no document type declaration and no entity of its own. Before
//! the XML reader sees it, [`bounded`] refuses what that reader spends more
//! than linear time on, which no test report needs: an element with very
//! many attributes, very many namespaces, very deep nesting.

use crate::results::{brief, Attempt, Reported, Verdict};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

/// The most nodes a report may hold: far more than any real one, and few
/// enough to bound the memory a crafted one can take.
const NODES: u32 = 8_000_000;
/// The most attributes one element may have. A test suite has a dozen.
const ATTRIBUTES: usize = 64;
/// The most distinct namespace declarations a report may make. JUnit XML
/// uses none; generators add one or two for a schema location.
const NAMESPACES: usize = 16;
/// The deepest elements may nest. Suites in suites, a test case, its
/// failure: a handful.
const DEPTH: usize = 64;

/// Refuse a report whose shape the XML reader takes more than linear time
/// over: it compares each attribute of an element with every other, and
/// each namespace declared with every other in scope.
///
/// This walks the markup itself, by the XML grammar for tags, and refuses
/// whatever it cannot follow: a report it lets through is one whose every
/// tag it has counted.
fn bounded(xml: &str) -> Result<(), String> {
    let b = xml.as_bytes();
    let space = |c: u8| matches!(c, b' ' | b'\t' | b'\n' | b'\r');
    let not = |what: &str| Err(format!("it is not XML this reads: {what}"));
    let after = |from: usize, end: &str| xml[from..].find(end).map(|at| from + at + end.len());
    let mut namespaces: HashSet<(&str, &str)> = HashSet::new();
    let mut depth = 0usize;
    let mut i = 0;
    while let Some(lt) = b[i..].iter().position(|&c| c == b'<') {
        i += lt;
        let rest = &xml[i..];
        if rest.starts_with("<!--") {
            let Some(end) = after(i + 4, "-->") else { return not("a comment that does not end") };
            i = end;
        } else if rest.starts_with("<![CDATA[") {
            let Some(end) = after(i + 9, "]]>") else { return not("a CDATA section that does not end") };
            i = end;
        } else if rest.starts_with("<?") {
            let Some(end) = after(i + 2, "?>") else { return not("a processing instruction that does not end") };
            i = end;
        } else if rest.starts_with("<!") {
            return not("a document type declaration, which a test report does not need");
        } else if rest.starts_with("</") {
            let Some(end) = after(i + 2, ">") else { return not("an end tag that does not end") };
            depth = depth.saturating_sub(1);
            i = end;
        } else {
            // a start tag: its name, then attributes, each `name = "value"`
            let mut j = i + 1;
            while j < b.len() && !space(b[j]) && b[j] != b'>' && b[j] != b'/' {
                j += 1;
            }
            let mut attributes = 0usize;
            let mut empty = false;
            loop {
                while j < b.len() && space(b[j]) {
                    j += 1;
                }
                let Some(&c) = b.get(j) else { return not("a tag that does not end") };
                if c == b'>' {
                    j += 1;
                    break;
                }
                if c == b'/' {
                    if b.get(j + 1) != Some(&b'>') {
                        return not("a `/` in a tag that does not end it");
                    }
                    empty = true;
                    j += 2;
                    break;
                }
                let name = j;
                while j < b.len() && !space(b[j]) && !matches!(b[j], b'=' | b'>' | b'/' | b'"' | b'\'' | b'<') {
                    j += 1;
                }
                let name = &xml[name..j];
                while j < b.len() && space(b[j]) {
                    j += 1;
                }
                if name.is_empty() || b.get(j) != Some(&b'=') {
                    return not("an attribute with no value");
                }
                j += 1;
                while j < b.len() && space(b[j]) {
                    j += 1;
                }
                let Some(&quote) = b.get(j).filter(|q| matches!(q, b'"' | b'\'')) else { return not("an attribute value that is not quoted") };
                let value = j + 1;
                let Some(len) = b[value..].iter().position(|&c| c == quote) else { return not("an attribute value that does not end") };
                j = value + len + 1;
                attributes += 1;
                if attributes > ATTRIBUTES {
                    return not(&format!("an element with more than {ATTRIBUTES} attributes"));
                }
                if name == "xmlns" || name.starts_with("xmlns:") {
                    namespaces.insert((name, &xml[value..value + len]));
                    if namespaces.len() > NAMESPACES {
                        return not(&format!("more than {NAMESPACES} namespace declarations"));
                    }
                }
            }
            if !empty {
                depth += 1;
                if depth > DEPTH {
                    return not(&format!("elements nested more than {DEPTH} deep"));
                }
            }
            i = j;
        }
    }
    Ok(())
}

fn is(node: &roxmltree::Node, name: &str) -> bool {
    node.is_element() && node.tag_name().name() == name
}

/// An attribute as the report writes it: the one of exactly this name, in
/// no namespace. What names a thing (a test, a suite, a message) is read
/// this way.
fn plain<'a>(node: &roxmltree::Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes().find(|a| a.namespace().is_none() && a.name() == name).map(|a| a.value())
}

/// Is this an attribute of that name, whatever the case or the prefix it is
/// written with? What says how a test ended, or how many did not pass, is
/// read this way, and every attribute that says it is read: `Skipped="4"`
/// and `x:skipped="4"` are not taken to say nothing.
fn says_of(attribute: &roxmltree::Attribute, name: &str) -> bool {
    attribute.name().eq_ignore_ascii_case(name)
}

/// A message for an attempt: what the element says, kept short.
fn message(node: &roxmltree::Node) -> Option<String> {
    let said = |attribute: &str| plain(node, attribute).map(str::trim).filter(|m| !m.is_empty());
    said("message").or_else(|| said("type")).map(brief)
}

/// What a `status` or `result` attribute says. A value this does not know
/// leaves the outcome unread: nothing it does not understand is a pass.
fn by_attribute(name: &str, value: &str) -> (Verdict, Option<String>) {
    let shown = brief(value);
    match value.trim().to_ascii_lowercase().as_str() {
        "run" | "pass" | "passed" | "success" | "successful" | "ok" | "completed" | "complete" => (Verdict::Pass, None),
        "fail" | "failed" | "failure" | "error" | "errored" | "timeout" | "timedout" | "crash" | "crashed" | "aborted" | "interrupted" => {
            (Verdict::Fail, Some(format!("{name}=\"{shown}\"")))
        }
        "notrun" | "not_run" | "not run" | "disabled" | "skip" | "skipped" | "suppressed" | "ignored" | "pending" | "filtered" => {
            (Verdict::Skip, Some(format!("{name}=\"{shown}\"")))
        }
        _ => (Verdict::Unread, Some(format!("{name}=\"{shown}\" is not an outcome this reads"))),
    }
}

/// How far an outcome is from a pass: the furthest of what a test case says
/// is what it came to.
fn weight(v: Verdict) -> u8 {
    match v {
        Verdict::Pass => 0,
        Verdict::Skip => 1,
        Verdict::Unread => 2,
        Verdict::Fail => 3,
    }
}

/// What a test case says of one attempt: what it came to, and a message.
type Said = (Verdict, Option<String>);

/// One test case element, read: the attempts it reports, in the order made,
/// and what it shows of itself for its suite's counts.
struct Attempts {
    /// The failed attempts it says came before its own outcome.
    before: Vec<Said>,
    /// What the test case itself came to: `None` where it states nothing of
    /// its outcome, which JUnit XML reads as a pass.
    own: Option<Said>,
    /// The failed attempts it says came after.
    later: Vec<Said>,
    /// The failures and errors it shows: its `failure` and `error`
    /// children, or one where only its status says it failed.
    failures: u64,
    /// The skips it shows: its `skipped` and `disabled` children, or one
    /// where only its status says it did not run.
    skips: u64,
    /// Its status says it ran and nothing more (`run`, `completed`): no
    /// failure is shown, and none is ruled out. GoogleTest writes that of a
    /// test that failed, and says the failure in a `failure` child. A status
    /// that says it passed, beside one that says only that it ran, does not
    /// rule a failure out: the reading furthest from a pass stands.
    ran: bool,
}

/// A status that says a test ran, and not how it ended.
fn ran_only(value: &str) -> bool {
    matches!(value.trim().to_ascii_lowercase().as_str(), "run" | "completed" | "complete")
}

fn attempts(case: &roxmltree::Node) -> Attempts {
    let (mut before, mut later) = (Vec::new(), Vec::new());
    let (mut failures, mut skips) = (0u64, 0u64);
    // the furthest from a pass of what is said, the first to say it
    fn says(own: &mut Option<Said>, said: Said) {
        if own.as_ref().is_none_or(|(v, _)| weight(said.0) > weight(*v)) {
            *own = Some(said);
        }
    }
    let mut own: Option<Said> = None;
    for child in case.children().filter(roxmltree::Node::is_element) {
        match child.tag_name().name() {
            "flakyFailure" | "flakyError" => before.push((Verdict::Fail, message(&child))),
            "rerunFailure" | "rerunError" => later.push((Verdict::Fail, message(&child))),
            "failure" | "error" => {
                failures += 1;
                says(&mut own, (Verdict::Fail, message(&child)));
            }
            "skipped" | "disabled" => {
                skips += 1;
                says(&mut own, (Verdict::Skip, message(&child)));
            }
            "system-out" | "system-err" | "properties" => {}
            // an element that may say how the test ended, in words this
            // does not read
            other => says(&mut own, (Verdict::Unread, Some(format!("<{}> is not an element this reads", brief(other))))),
        }
    }
    // the attributes speak where no child does
    let mut ran = false;
    if own.is_none() {
        for name in ["status", "result"] {
            for a in case.attributes().filter(|a| says_of(a, name)) {
                let said = by_attribute(name, a.value());
                // that a test ran, and no more, is further from a pass than
                // that it passed: written with a pass, it stands
                ran |= said.0 == Verdict::Pass && ran_only(a.value());
                says(&mut own, said);
            }
        }
        ran &= matches!(own, Some((Verdict::Pass, _)));
        match &own {
            Some((Verdict::Fail, _)) => failures = 1,
            Some((Verdict::Skip, _)) => skips = 1,
            _ => {}
        }
    }
    Attempts { before, own, later, failures, skips, ran }
}

/// A count a suite declares of its tests, where it declares it: a number,
/// or the report is not one this reads. Where the count is written more
/// than once (in another case, or with a prefix), `of` says which stands.
fn declared(suite: &roxmltree::Node, name: &str, attribute: &str, of: fn(u64, u64) -> u64) -> Result<Option<u64>, String> {
    let mut count: Option<u64> = None;
    for written in suite.attributes().filter(|a| says_of(a, attribute)).map(|a| a.value()) {
        let digits = written.trim();
        let n = if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) { digits.parse::<u64>().ok() } else { None };
        let n = n.ok_or_else(|| format!("suite {name} declares {attribute}=\"{}\", which is not a count", brief(written)))?;
        count = Some(count.map_or(n, |c| of(c, n)));
    }
    Ok(count)
}

/// A JUnit report, read.
#[derive(Debug)]
pub(crate) struct Report {
    /// Each test it reports, by identity.
    pub tests: BTreeMap<String, Reported>,
    /// Why the report contradicts itself, when it does: a suite says of its
    /// tests what its test cases do not show. No test case of such a report
    /// that states no outcome is read as having passed.
    pub contradiction: Option<String>,
}

/// What a JUnit report says of each test it holds, read as the trace reads
/// it, in the spelling of `butterfly-results/1`: `pass`, `fail` or `skip`.
/// For `butterfly collect`, which records one execution of one test per
/// report: a report that contradicts itself, reports a test more than once,
/// or gives an outcome the adapter does not read, is refused. Each outcome
/// comes with what the report says of it, where it says something: a skip's
/// reason (CTest's `SKIP_RETURN_CODE=77`), a failure's message.
pub fn outcomes(xml: &str) -> Result<BTreeMap<String, (&'static str, Option<String>)>, String> {
    let report = parse(xml)?;
    if let Some(c) = report.contradiction {
        return Err(c);
    }
    report
        .tests
        .into_iter()
        .map(|(id, t)| {
            if let Some(c) = t.conflict {
                return Err(format!("test {id}: {c}"));
            }
            match (t.repeats, t.attempts.as_slice()) {
                (r, [a]) if r <= 1 => match a.verdict {
                    Verdict::Pass => Ok((id, ("pass", a.message.clone()))),
                    Verdict::Fail => Ok((id, ("fail", a.message.clone()))),
                    Verdict::Skip => Ok((id, ("skip", a.message.clone()))),
                    Verdict::Unread => Err(format!("test {id} has an outcome the JUnit adapter does not read")),
                },
                _ => Err(format!("test {id} is reported more than once")),
            }
        })
        .collect()
}

/// The longest a suite's name is repeated in what is said of it.
const NAMED: usize = 80;

// What follows is counted in u128: a suite's counts are each at most
// u64::MAX, and a report holds at most NODES suites, so no sum of them comes
// near u128::MAX, and none is ever cut short.

/// What test cases show, and how many there are: those a suite holds
/// itself, or all those under it.
#[derive(Clone, Copy, Default)]
struct Shown {
    /// Their `failure` and `error` elements.
    failures: u128,
    /// Their `skipped` and `disabled` elements.
    skips: u128,
    /// How many state nothing of their outcome.
    silent: u128,
    /// How many say they ran and nothing more: any of them may be a test
    /// that failed, and none a test that did not run.
    ran: u128,
    /// How many there are.
    listed: u128,
}

impl Shown {
    fn add(&mut self, other: Shown) {
        self.failures += other.failures;
        self.skips += other.skips;
        self.silent += other.silent;
        self.ran += other.ran;
        self.listed += other.listed;
    }
}

/// The two kinds of test that did not pass, as a suite counts them: one
/// that failed (`failures` and `errors`), and one that did not run
/// (`skipped` and `disabled`).
const FAILED: usize = 0;
const SKIPPED: usize = 1;
const KINDS: [usize; 2] = [FAILED, SKIPPED];

/// What is known of the tests under a suite, the suites it holds
/// included: at least what it declares, and at least what the test cases
/// and suites under it make up.
#[derive(Clone, Copy, Default)]
struct Tally {
    /// Its tests that failed, and that did not run.
    did_not_pass: [u128; 2],
    /// Its tests, counted in `tests` or listed.
    counted: u128,
}

/// What a suite declares of its own.
#[derive(Clone, Copy, Default)]
struct Declared {
    /// Its failures and errors, and its tests skipped or disabled, as it
    /// writes them.
    says: [u128; 2],
    /// The tests that failed, and that did not run, of its own: what it
    /// declares beyond what its own test cases show and what the suites it
    /// holds declare or show, a failure beyond their failures and a skip
    /// beyond their skips.
    own: [u128; 2],
    /// Whether it writes a count of each kind. One that does accounts for
    /// every test of that kind under it, so no test under it is one of
    /// that kind of a suite around it.
    writes: [bool; 2],
    /// Whether it writes `tests`. One that does accounts for every test
    /// under it, so no test under it is one a suite around it counts.
    counts: bool,
    /// The tests it counts beyond the test cases it holds and the tests
    /// that the suites it holds count or list: counted and not listed.
    spare: u128,
}

/// Tests that did not pass, of `group` (a suite's index twice, and the
/// kind), not yet taken to be tests counted and not listed: going out
/// from that suite to the suites around it.
struct Ask {
    group: usize,
    n: u128,
}

/// Tests counted and not listed, of those suite `of` counts, not yet
/// taken to be tests that did not pass: going out to the suites around it,
/// whose tests of the kinds `kinds` they may be.
struct Spare {
    of: usize,
    kinds: [bool; 2],
    n: u128,
}

/// Read a JUnit XML report.
pub(crate) fn parse(xml: &str) -> Result<Report, String> {
    bounded(xml)?;
    let options = roxmltree::ParsingOptions { allow_dtd: false, nodes_limit: NODES, ..Default::default() };
    let doc = roxmltree::Document::parse_with_options(xml, options).map_err(|e| format!("it is not XML this reads: {e}"))?;
    let root = doc.root_element();
    if !is(&root, "testsuites") && !is(&root, "testsuite") {
        return Err(format!("its root element is <{}>, not <testsuites> or <testsuite>", brief(root.tag_name().name())));
    }
    // Every suite, a parent before its children: the root, and each
    // `testsuite` that is the child of one. Every test case: each
    // `testcase` that is the child of one.
    let mut suites: Vec<roxmltree::Node> = vec![root];
    // the suites each suite holds, listed together after it
    let mut holds: Vec<std::ops::Range<usize>> = Vec::new();
    while let Some(suite) = suites.get(holds.len()).copied() {
        let first = suites.len();
        suites.extend(suite.children().filter(|c| is(c, "testsuite")));
        holds.push(first..suites.len());
    }
    let position: HashMap<roxmltree::NodeId, usize> = suites.iter().enumerate().map(|(i, s)| (s.id(), i)).collect();
    if let Some(stray) = root
        .descendants()
        .find(|n| (is(n, "testsuite") && !position.contains_key(&n.id())) || (is(n, "testcase") && !n.parent_element().is_some_and(|p| position.contains_key(&p.id()))))
    {
        let inside = stray.parent_element().map_or_else(String::new, |p| brief(p.tag_name().name()));
        return Err(format!("it holds a <{}> inside <{inside}>, where no test suite holds it", stray.tag_name().name()));
    }

    let parent: Vec<Option<usize>> = suites.iter().map(|s| s.parent_element().and_then(|p| position.get(&p.id()).copied())).collect();
    // Each suite's name, as what is said of a suite repeats it: read once,
    // however many suites or test cases name it.
    let names: Vec<String> = suites
        .iter()
        .map(|s| {
            let name = plain(s, "name").unwrap_or("(unnamed)").trim();
            let mut short: String = name.chars().take(NAMED).collect();
            if name.chars().nth(NAMED).is_some() {
                short.push('…');
            }
            short
        })
        .collect();

    // Every test case, read once, with the suite that holds it; and what
    // the test cases each suite holds itself show.
    let mut cases: Vec<(usize, roxmltree::Node, Attempts)> = Vec::new();
    let mut held = vec![Shown::default(); suites.len()];
    for (i, s) in suites.iter().enumerate() {
        for case in s.children().filter(|c| is(c, "testcase")) {
            let read = attempts(&case);
            held[i].add(Shown { failures: read.failures.into(), skips: read.skips.into(), silent: u128::from(read.own.is_none()), ran: u128::from(read.ran), listed: 1 });
            cases.push((i, case, read));
        }
    }

    // What each suite declares of its own, against what the test cases
    // under it show. Counted bottom-up: a suite is listed before the suites
    // it holds, so going backwards each is done before the suite that holds
    // it.
    //
    // A suite that declares more failures or skips than its test cases show
    // says that many of its tests did not pass and are not identified. Such
    // a test is one however many of the suites around it count it, as a
    // root that adds up its suites does: it is the innermost declaring
    // suite's own. A failure is not a skip: a skip a suite it holds
    // declares is no failure of its own, nor the other way about.
    let mut under = held.clone();
    let mut below: Vec<Tally> = held.iter().map(|h| Tally { did_not_pass: [h.failures, h.skips], counted: h.listed }).collect();
    let mut declares = vec![Declared::default(); suites.len()];
    for i in (0..suites.len()).rev() {
        let (s, name) = (&suites[i], &names[i]);
        let count = |attribute: &str, of: fn(u64, u64) -> u64| declared(s, name, attribute, of).map(|n| n.map(u128::from));
        let written = [[count("failures", u64::max)?, count("errors", u64::max)?], [count("skipped", u64::max)?, count("disabled", u64::max)?]];
        let tests = count("tests", u64::min)?;
        let says = written.map(|[a, b]| a.unwrap_or(0) + b.unwrap_or(0));
        let b = below[i];
        // its tests that did not pass, and that there are: what it declares,
        // or what is under it, whichever is more
        let all = KINDS.map(|k| says[k].max(b.did_not_pass[k]));
        let counted = tests.unwrap_or(0).max(b.counted);
        declares[i] = Declared {
            says,
            own: KINDS.map(|k| all[k] - b.did_not_pass[k]),
            writes: written.map(|[a, b]| a.is_some() || b.is_some()),
            counts: tests.is_some(),
            spare: counted - b.counted,
        };
        if let Some(p) = parent[i] {
            let u = under[i];
            under[p].add(u);
            let up = &mut below[p];
            for k in KINDS {
                up.did_not_pass[k] += all[k];
            }
            up.counted += counted;
        }
    }

    // A test counted and not listed may be such a test: Rust's libtest and
    // Mocha count the tests they skipped in `tests` and `skipped`, and write
    // no test case for them. It is one test at most, in the suite that
    // counts it or in a suite under that one through suites that write no
    // `tests` (one that does accounts for every test under it). It may be a
    // test that did not pass of the suite it is in, or of a suite around
    // that one through suites that write no count of its kind (one that
    // does accounts for every test of that kind under it). So a suite's own
    // such test may be one counted and not listed that it counts; that a
    // suite around it counts, through suites that write no `tests`, it
    // among them; or that a suite under it counts, through suites that
    // write no count of that kind, that one among them.
    //
    // As many as can be are taken to be tests counted and not listed,
    // bottom-up. At each suite, the tests counted and not listed that came
    // out to it from the suites under it are taken for its own tests of a
    // kind they may be, those that may be one kind only first; then the
    // tests it counts and does not list, for the tests that came out to it
    // from the suites it holds and then for its own. What is left goes out
    // to the suite that holds it, as far as it may go. Taken so, as many as
    // can be are: a test taken where it is met can always be given to the
    // test it would have been taken for further out.
    let group = |suite: usize, kind: usize| 2 * suite + kind;
    let mut taken = vec![0u128; 2 * suites.len()];
    // for each suite, the groups that tests it counts and does not list are
    // taken for, and how many
    let mut takers: Vec<Vec<(usize, u128)>> = vec![Vec::new(); suites.len()];
    let mut asks: Vec<Vec<Ask>> = std::iter::repeat_with(Vec::new).take(suites.len()).collect();
    let mut spares: Vec<Vec<Spare>> = std::iter::repeat_with(Vec::new).take(suites.len()).collect();
    for i in (0..suites.len()).rev() {
        let d = declares[i];
        let mut need = d.own;
        let mut out = std::mem::take(&mut spares[i]);
        for either in [false, true] {
            for spare in out.iter_mut().filter(|s| (s.kinds[FAILED] && s.kinds[SKIPPED]) == either) {
                let kinds = spare.kinds;
                for k in KINDS.into_iter().filter(|&k| kinds[k]) {
                    let n = need[k].min(spare.n);
                    if n > 0 {
                        need[k] -= n;
                        spare.n -= n;
                        taken[group(i, k)] += n;
                        takers[spare.of].push((group(i, k), n));
                    }
                }
            }
        }
        let mut waiting = std::mem::take(&mut asks[i]);
        waiting.extend(KINDS.into_iter().filter(|&k| need[k] > 0).map(|k| Ask { group: group(i, k), n: need[k] }));
        let mut spare = d.spare;
        for ask in &mut waiting {
            let n = spare.min(ask.n);
            if n == 0 {
                break;
            }
            spare -= n;
            ask.n -= n;
            taken[ask.group] += n;
            takers[i].push((ask.group, n));
        }
        if let Some(p) = parent[i] {
            if !d.counts {
                asks[p].extend(waiting.into_iter().filter(|a| a.n > 0));
            }
            let open = d.writes.map(|w| !w);
            out.push(Spare { of: i, kinds: open, n: spare });
            spares[p].extend(out.into_iter().filter_map(|mut s| {
                s.kinds = KINDS.map(|k| s.kinds[k] && open[k]);
                (s.n > 0 && s.kinds != [false, false]).then_some(s)
            }));
        }
    }

    // The tests that did not pass and need not be taken to be tests counted
    // and not listed: those left over, and any whose place one of those may
    // take, and so on. Found breadth-first from those left over, through
    // the tests counted and not listed each may be, to the tests taken to
    // be them. For each group reached, the suite through whose tests it was
    // (none for one left over); for each suite whose tests were reached,
    // the group they were reached from. Each suite's tests are reached once,
    // and each run of suites they are reached through is walked once.
    let mut reached: Vec<Option<Option<usize>>> = vec![None; taken.len()];
    let mut from: Vec<Option<usize>> = vec![None; suites.len()];
    let mut queue: VecDeque<usize> = (0..taken.len()).filter(|&g| taken[g] < declares[g / 2].own[g % 2]).collect();
    for &g in &queue {
        reached[g] = Some(None);
    }
    let (mut outward, mut inward) = (vec![false; suites.len()], vec![[false; 2]; suites.len()]);
    while let Some(g) = queue.pop_front() {
        let (i, kind) = (g / 2, g % 2);
        let mut met: Vec<usize> = Vec::new();
        // it, and the suites around it through suites that write no `tests`
        let mut a = i;
        while !outward[a] {
            outward[a] = true;
            met.push(a);
            match parent[a] {
                Some(p) if !declares[a].counts => a = p,
                _ => break,
            }
        }
        // the suites under it through suites that write no count of its kind
        let mut inside: Vec<usize> = holds[i].clone().rev().collect();
        while let Some(c) = inside.pop() {
            if !declares[c].writes[kind] && !inward[c][kind] {
                inward[c][kind] = true;
                met.push(c);
                inside.extend(holds[c].clone().rev());
            }
        }
        for x in met {
            if declares[x].spare == 0 || from[x].is_some() {
                continue;
            }
            from[x] = Some(g);
            for &(h, _) in &takers[x] {
                if reached[h].is_none() {
                    reached[h] = Some(Some(x));
                    queue.push_back(h);
                }
            }
        }
    }

    // A test case can be such a test where it does not rule it out: one
    // that states nothing of its outcome, or, for a test that failed, one
    // that says only that it ran.
    let can_be = |g: usize| {
        let (i, kind) = (g / 2, g % 2);
        let u = under[i];
        declares[i].own[kind] > 0 && u.silent + if kind == FAILED { u.ran } else { 0 } > 0
    };
    // A report contradicts itself where a test that need not be taken to be
    // one counted and not listed can be one of the test cases under its
    // suite. Whether a test that failed is one of them:
    let failed_unseen = (0..suites.len()).any(|i| reached[group(i, FAILED)].is_some() && can_be(group(i, FAILED)));

    // The innermost suite that contradicts its test cases is the one named:
    // one with such a test left over once those of the suites it holds are
    // taken, or that holds an element that is not read, before one whose
    // test another suite's may take the place of.
    let mut named: Option<(usize, Option<String>)> = None;
    let mut instead: Option<usize> = None;
    for i in (0..suites.len()).rev() {
        if named.is_none() {
            let name = &names[i];
            if KINDS.into_iter().any(|k| taken[group(i, k)] < declares[i].own[k] && can_be(group(i, k))) {
                named = Some((i, None));
            } else if let Some(stray) = suites[i]
                .children()
                .filter(roxmltree::Node::is_element)
                .find(|c| !matches!(c.tag_name().name(), "testsuite" | "testcase" | "properties" | "system-out" | "system-err"))
            {
                named = Some((
                    i,
                    Some(match stray.tag_name().name() {
                        said @ ("error" | "failure" | "skipped" | "disabled") => format!("suite {name} reports <{said}> of its own, outside any test case"),
                        other => format!("suite {name} holds <{}> outside any test case, which is not an element this reads", brief(other)),
                    }),
                ));
            }
        }
        if instead.is_none() && KINDS.into_iter().any(|k| reached[group(i, k)].is_some() && can_be(group(i, k))) {
            instead = Some(i);
        }
    }
    // What is said of it: what it declares and its test cases show, how
    // many tests counted and not listed its own may be, and, where those
    // are as many as its own, a suite whose test may be one of them.
    let why = |i: usize| {
        let (d, u) = (declares[i], under[i]);
        let mut says: Vec<String> = Vec::new();
        if d.own[FAILED] > 0 {
            says.push(format!("{} failures and errors, and the test cases under it show {}", d.says[FAILED], u.failures));
        }
        if d.own[SKIPPED] > 0 {
            says.push(format!("{} tests skipped or disabled, and the test cases under it show {}", d.says[SKIPPED], u.skips));
        }
        // the suites whose tests counted and not listed its own may be, and
        // how many of each kind there are, and of either
        let wanted = d.own.map(|n| n > 0);
        let mut suites_met: Vec<usize> = Vec::new();
        let mut around = 0u128;
        let mut a = i;
        loop {
            around += declares[a].spare;
            suites_met.push(a);
            match parent[a] {
                Some(p) if !declares[a].counts => a = p,
                _ => break,
            }
        }
        let (mut of_kind, mut either) = ([around; 2], around);
        let mut inside: Vec<(usize, [bool; 2])> = holds[i].clone().rev().map(|c| (c, wanted)).collect();
        while let Some((c, open)) = inside.pop() {
            let open = KINDS.map(|k| open[k] && !declares[c].writes[k]);
            if open != [false, false] {
                for k in KINDS.into_iter().filter(|&k| open[k]) {
                    of_kind[k] += declares[c].spare;
                }
                either += declares[c].spare;
                suites_met.push(c);
                inside.extend(holds[c].clone().rev().map(|x| (x, open)));
            }
        }
        let [failed, skipped] = d.own;
        // as many of its own as can be those, whatever the other suites'
        let (may, alone) = match wanted {
            [true, true] => (either, (failed + skipped).min(skipped + of_kind[FAILED]).min(failed + of_kind[SKIPPED]).min(either)),
            [true, false] => (of_kind[FAILED], failed.min(of_kind[FAILED])),
            _ => (of_kind[SKIPPED], skipped.min(of_kind[SKIPPED])),
        };
        let tests = if may == 1 { "1 test".to_string() } else { format!("{may} tests") };
        let other = if may == 0 || alone < failed + skipped {
            None
        } else {
            // the suite of a test that may take the place of one of its own:
            // where its test was reached, the last suite but it on the way;
            // else one whose test was taken to be one of those
            let mut by = None;
            let mut g = KINDS.into_iter().map(|k| group(i, k)).find(|&g| reached[g].is_some() && can_be(g));
            while let Some(Some(x)) = g.and_then(|g| reached[g]) {
                g = from[x];
                if let Some(h) = g.filter(|h| h / 2 != i) {
                    by = Some(h / 2);
                    break;
                }
            }
            by.or_else(|| suites_met.iter().flat_map(|&x| &takers[x]).map(|&(h, _)| h / 2).find(|&s| s != i))
        };
        let clause = match (may, other) {
            (0, _) => String::new(),
            (_, Some(s)) => {
                let which = if may == 1 { "that test" } else { "one of those" };
                format!("; {tests} counted and not listed may be one of them, and a test that suite {} declares and does not show may be {which}", names[s])
            }
            (_, None) if alone < failed + skipped => format!("; only {tests} counted and not listed may be one of them"),
            (_, None) => format!("; {tests} counted and not listed may be one of them"),
        };
        format!("suite {} declares {}{clause}", names[i], says.join(", and "))
    };
    let contradiction = match named {
        Some((_, Some(stray))) => Some(stray),
        Some((i, None)) => Some(why(i)),
        None => instead.map(why),
    };

    let mut out: BTreeMap<String, Reported> = BTreeMap::new();
    // which suite first held each identity, and under which class and name
    let mut first: BTreeMap<String, (usize, BTreeSet<(String, String)>)> = BTreeMap::new();
    for (i, case, read) in cases {
        let name = plain(&case, "name").map(str::trim).filter(|n| !n.is_empty()).ok_or_else(|| format!("suite {} holds a test case with no name", names[i]))?;
        let class = plain(&case, "classname").map(str::trim).unwrap_or("");
        let identity = if class.is_empty() { name.to_string() } else { format!("{class}::{name}") };
        let r = out.entry(identity.clone()).or_default();
        let (suite, spelt) = first.entry(identity).or_insert_with(|| (i, BTreeSet::new()));
        spelt.insert((class.to_string(), name.to_string()));
        if *suite != i {
            r.conflict = Some(format!("more than one test suite holds a test of this identity (among them {})", names[i]));
        } else if spelt.len() > 1 {
            r.conflict = Some(format!("{} tests of different class and name spell this identity", spelt.len()));
        }
        r.repeats += 1;
        // A test case that states nothing of its outcome is a pass, as
        // JUnit XML has it. Not in a report that contradicts itself: some
        // test of it did not pass, the report does not say which, and it
        // may be this one. The reason is the report's, said once with the
        // run and not copied onto every attempt.
        // So is one that says it ran and nothing more, where the test that
        // did not pass may have been one that failed.
        let own = match (read.own, &contradiction) {
            (None, Some(_)) => (Verdict::Unread, None),
            (Some((Verdict::Pass, _)), Some(_)) if read.ran && failed_unseen => (Verdict::Unread, None),
            (Some(own), _) => own,
            (None, None) => (Verdict::Pass, None),
        };
        for (verdict, message) in read.before.into_iter().chain([own]).chain(read.later) {
            let index = u32::try_from(r.attempts.len() + 1).unwrap_or(u32::MAX);
            r.attempts.push(Attempt { index, verdict, message });
        }
    }
    Ok(Report { tests: out, contradiction })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests of a report that is read.
    fn tests(xml: &str) -> BTreeMap<String, Reported> {
        parse(xml).unwrap_or_else(|e| panic!("{e}")).tests
    }

    fn verdicts(xml: &str, id: &str) -> Vec<Verdict> {
        tests(xml).get(id).unwrap_or_else(|| panic!("no {id}")).attempts.iter().map(|a| a.verdict).collect()
    }

    /// Why a report that is read contradicts itself, when it does.
    fn contradiction(xml: &str) -> Option<String> {
        parse(xml).unwrap_or_else(|e| panic!("{e}")).contradiction
    }

    #[test]
    fn a_tests_identity_is_its_class_and_name() {
        let xml = r#"<testsuites><testsuite name="s"><testcase classname="pkg.C" name="adds"/><testcase name="alone"/></testsuite></testsuites>"#;
        assert_eq!(tests(xml).keys().map(String::as_str).collect::<Vec<_>>(), ["alone", "pkg.C::adds"]);
        // a bare <testsuite> root reads the same
        assert_eq!(tests(r#"<testsuite name="s"><testcase classname="pkg.C" name="adds"/></testsuite>"#).len(), 1);
        // nested suites
        let nested = r#"<testsuites><testsuite name="outer"><testsuite name="inner"><testcase name="deep"/></testsuite></testsuite></testsuites>"#;
        assert!(tests(nested).contains_key("deep"));
        // a test case the root holds itself
        assert!(tests(r#"<testsuites><testcase name="top"/></testsuites>"#).contains_key("top"));
    }

    #[test]
    fn an_outcome_is_what_the_test_case_shows_and_never_a_pass_it_does_not_understand() {
        let one = |body: &str| format!(r#"<testsuite name="s">{body}</testsuite>"#);
        assert_eq!(verdicts(&one(r#"<testcase name="t"/>"#), "t"), [Verdict::Pass]);
        assert_eq!(
            verdicts(&one(r#"<testcase name="t"><system-out>x</system-out><system-err/><properties><property name="k" value="v"/></properties></testcase>"#), "t"),
            [Verdict::Pass]
        );
        assert_eq!(verdicts(&one(r#"<testcase name="t"><failure message="no"/></testcase>"#), "t"), [Verdict::Fail]);
        assert_eq!(verdicts(&one(r#"<testcase name="t"><error type="E"/></testcase>"#), "t"), [Verdict::Fail]);
        assert_eq!(verdicts(&one(r#"<testcase name="t"><skipped/></testcase>"#), "t"), [Verdict::Skip]);
        assert_eq!(verdicts(&one(r#"<testcase name="t"><skipped/><failure/></testcase>"#), "t"), [Verdict::Fail], "a failure outweighs a skip");
        // Google Test and CTest say a disabled test only in its attributes
        assert_eq!(verdicts(&one(r#"<testcase name="t" status="notrun" result="suppressed"/>"#), "t"), [Verdict::Skip]);
        assert_eq!(verdicts(&one(r#"<testcase name="t" status="run" result="completed"/>"#), "t"), [Verdict::Pass]);
        assert_eq!(verdicts(&one(r#"<testcase name="t" status="run" result="skipped"/>"#), "t"), [Verdict::Skip]);
        assert_eq!(verdicts(&one(r#"<testcase name="t" status="fail"/>"#), "t"), [Verdict::Fail]);
        // what it does not know is unread: no pass, and not a test that did not run
        assert_eq!(verdicts(&one(r#"<testcase name="t" status="who-knows"/>"#), "t"), [Verdict::Unread]);
        assert_eq!(verdicts(&one(r#"<testcase name="t" status="run" result="executed"/>"#), "t"), [Verdict::Unread]);
        assert_eq!(verdicts(&one(r#"<testcase name="t"><passed/></testcase>"#), "t"), [Verdict::Unread]);
        assert_eq!(verdicts(&one(r#"<testcase name="t"><Failure message="boom"/></testcase>"#), "t"), [Verdict::Unread], "names are matched as written");
        assert_eq!(verdicts(&one(r#"<testcase name="t"><skipped/><aborted/></testcase>"#), "t"), [Verdict::Unread]);
        assert_eq!(verdicts(&one(r#"<testcase name="t"><aborted/><failure/></testcase>"#), "t"), [Verdict::Fail]);
        // the message, or failing one the type
        let said = |body: &str| tests(&one(body))["t"].attempts[0].message.clone();
        assert_eq!(said(r#"<testcase name="t"><failure message="" type="AssertionError"/></testcase>"#).as_deref(), Some("AssertionError"));
        assert_eq!(said(r#"<testcase name="t"><failure message=" expected 3 " type="E"/></testcase>"#).as_deref(), Some("expected 3"));
        assert_eq!(said(&format!(r#"<testcase name="t"><failure message="{}"/></testcase>"#, "m".repeat(500))).map(|m| m.chars().count()), Some(201));
    }

    #[test]
    fn reruns_and_repeats_are_attempts_in_the_order_made() {
        let of = |xml: &str| tests(xml)["t"].attempts.iter().map(|a| (a.verdict, a.message.clone().unwrap_or_default())).collect::<Vec<_>>();
        // flaky: the failures came first, and then it passed
        let flaky = r#"<testsuite name="s"><testcase name="t"><flakyFailure message="first"/><flakyError message="second"/></testcase></testsuite>"#;
        assert_eq!(of(flaky), [(Verdict::Fail, "first".into()), (Verdict::Fail, "second".into()), (Verdict::Pass, String::new())]);
        // rerun: its failure is the first attempt, the reruns the later ones
        let rerun =
            r#"<testsuite name="s"><testcase name="t"><failure message="first run"/><rerunFailure message="second run"/><rerunError message="third run"/></testcase></testsuite>"#;
        assert_eq!(of(rerun), [(Verdict::Fail, "first run".into()), (Verdict::Fail, "second run".into()), (Verdict::Fail, "third run".into())]);
        let repeated = r#"<testsuite name="s"><testcase name="t"><failure/></testcase><testcase name="t"/></testsuite>"#;
        let tests = tests(repeated);
        assert_eq!(tests["t"].attempts.iter().map(|a| (a.index, a.verdict)).collect::<Vec<_>>(), [(1, Verdict::Fail), (2, Verdict::Pass)]);
        assert_eq!(tests["t"].repeats, 2);
        assert!(tests["t"].conflict.is_none(), "one suite, one class and name: the caller decides whether they are attempts");
    }

    #[test]
    fn one_identity_for_two_tests_is_a_conflict() {
        // two suites
        let two = r#"<testsuites><testsuite name="a"><testcase name="t"><failure/></testcase></testsuite><testsuite name="b"><testcase name="t"/></testsuite></testsuites>"#;
        assert!(tests(two)["t"].conflict.as_deref().unwrap().contains("more than one test suite"));
        // two spellings of one identity, in one suite
        let spelt = r#"<testsuite name="s"><testcase classname="a::b" name="c"><failure/></testcase><testcase classname="a" name="b::c"/></testsuite>"#;
        assert!(tests(spelt)["a::b::c"].conflict.as_deref().unwrap().contains("different class and name"));
    }

    #[test]
    fn a_suite_that_declares_more_failures_than_its_test_cases_show_leaves_no_silent_pass() {
        let short = r#"<testsuite name="s" failures="1" errors="1"><testcase name="t"><failure message="no"/></testcase><testcase name="u"/></testsuite>"#;
        let why = "suite s declares 2 failures and errors, and the test cases under it show 1";
        assert_eq!(contradiction(short).as_deref(), Some(why));
        // the failure it shows stands, and the test case that states nothing is not a pass
        let read = tests(short);
        assert_eq!((read["t"].attempts[0].verdict, read["t"].attempts[0].message.as_deref()), (Verdict::Fail, Some("no")));
        // the reason is the report's, and is not copied onto each attempt
        assert_eq!((read["u"].attempts[0].verdict, read["u"].attempts[0].message.as_deref()), (Verdict::Unread, None));
        // counted through nested suites, and at the root
        let nested = r#"<testsuites failures="1"><testsuite name="o" failures="1"><testsuite name="i" failures="1"><testcase name="t"><failure/></testcase><testcase name="u"/></testsuite></testsuite></testsuites>"#;
        assert_eq!(contradiction(nested), None);
        let root = r#"<testsuites failures="2"><testsuite name="o" failures="1"><testcase name="t"><failure/></testcase><testcase name="u"/></testsuite></testsuites>"#;
        assert_eq!(contradiction(root).as_deref(), Some("suite (unnamed) declares 2 failures and errors, and the test cases under it show 1"));
        // a failure the test case says in its status is one it shows
        assert_eq!(contradiction(r#"<testsuite name="s" failures="1"><testcase name="t" status="fail"/><testcase name="u"/></testsuite>"#), None);
        // each failure element is one: a generator that counts failed assertions writes one for each
        let assertions = r#"<testsuite name="s" failures="2"><testcase name="t"><failure message="a"/><failure message="b"/></testcase><testcase name="u"/></testsuite>"#;
        assert_eq!((contradiction(assertions), verdicts(assertions, "u")), (None, vec![Verdict::Pass]));
        // fewer declared than shown is the generator's own counting, and is read
        let fewer = r#"<testsuite name="s" failures="0"><testcase name="t"><failure/></testcase><testcase name="u"/></testsuite>"#;
        assert_eq!(contradiction(fewer), None);
        assert_eq!(verdicts(fewer, "u"), [Verdict::Pass]);
        // a test that then passed is no failure the suite must show
        let flaky = r#"<testsuite name="s" failures="0"><testcase name="t"><flakyFailure/></testcase></testsuite>"#;
        assert_eq!((contradiction(flaky), verdicts(flaky, "t")), (None, vec![Verdict::Fail, Verdict::Pass]));
        // a suite's name is repeated no longer than it need be, so what it declares is still said
        let long = format!(r#"<testsuite name="{}" failures="1"><testcase name="u"/></testsuite>"#, "n".repeat(500));
        let said = contradiction(&long).unwrap();
        assert!(said.chars().count() < 170 && said.ends_with("… declares 1 failures and errors, and the test cases under it show 0"), "{said}");
    }

    #[test]
    fn a_suite_that_declares_more_skips_than_its_test_cases_show_leaves_no_silent_pass() {
        let bare = r#"<testcase name="a"/><testcase name="b"/><testcase name="c"/><testcase name="d"/>"#;
        // four tests declared skipped, and four test cases that state nothing
        let all = format!(r#"<testsuite name="s" tests="4" skipped="4">{bare}</testsuite>"#);
        let why = "suite s declares 4 tests skipped or disabled, and the test cases under it show 0";
        assert_eq!(contradiction(&all).as_deref(), Some(why));
        for t in ["a", "b", "c", "d"] {
            let read = &tests(&all)[t];
            assert_eq!((read.attempts.len(), read.attempts[0].verdict, read.attempts[0].message.as_deref()), (1, Verdict::Unread, None), "{t}");
        }
        // the same count on the suite that holds the suite that holds them
        let above = format!(r#"<testsuites><testsuite name="o" tests="4" skipped="4"><testsuite name="i">{bare}</testsuite></testsuite></testsuites>"#);
        assert_eq!(contradiction(&above).as_deref(), Some("suite o declares 4 tests skipped or disabled, and the test cases under it show 0"));
        assert_eq!(verdicts(&above, "a"), [Verdict::Unread]);
        // a report that says which were skipped is read: its passes are passes
        let mixed = r#"<testsuite name="s" tests="4" skipped="2"><testcase name="a"/><testcase name="b"><skipped/></testcase><testcase name="c"/><testcase name="d"><skipped message="later"/></testcase></testsuite>"#;
        assert_eq!(contradiction(mixed), None);
        assert_eq!(["a", "b", "c", "d"].map(|t| verdicts(mixed, t)[0]), [Verdict::Pass, Verdict::Skip, Verdict::Pass, Verdict::Skip]);
        // one skip short: which of the two that state nothing did not run is not told
        let short = r#"<testsuite name="s" skipped="2"><testcase name="a"/><testcase name="b"><skipped/></testcase><testcase name="c"/></testsuite>"#;
        assert_eq!(contradiction(short).as_deref(), Some("suite s declares 2 tests skipped or disabled, and the test cases under it show 1"));
        assert_eq!(["a", "b", "c"].map(|t| verdicts(short, t)[0]), [Verdict::Unread, Verdict::Skip, Verdict::Unread]);
        // `disabled` counts tests that did not run too, and the two add up
        assert!(contradiction(&format!(r#"<testsuite name="s" disabled="1">{bare}</testsuite>"#)).unwrap().contains("declares 1 tests skipped or disabled"));
        let both = r#"<testsuite name="s" skipped="1" disabled="1"><testcase name="a"><skipped/></testcase><testcase name="b"/></testsuite>"#;
        assert!(contradiction(both).unwrap().contains("declares 2 tests skipped or disabled, and the test cases under it show 1"));
        // failures and skips the suite does not show are said together
        let either = r#"<testsuite name="s" failures="1" skipped="1"><testcase name="a"/><testcase name="b"/></testsuite>"#;
        assert_eq!(
            contradiction(either).as_deref(),
            Some("suite s declares 1 failures and errors, and the test cases under it show 0, and 1 tests skipped or disabled, and the test cases under it show 0")
        );
        // Google Test and CTest say a test did not run in its attributes
        let gtest = r#"<testsuites tests="3" failures="0" disabled="1" errors="0"><testsuite name="g" tests="3" failures="0" disabled="1" skipped="1" errors="0"><testcase name="a" status="run" result="completed"/><testcase name="b" status="notrun" result="suppressed"/><testcase name="c" status="run" result="skipped"><skipped message="not here"/></testcase></testsuite></testsuites>"#;
        assert_eq!(contradiction(gtest), None);
        assert_eq!(["a", "b", "c"].map(|t| verdicts(gtest, t)[0]), [Verdict::Pass, Verdict::Skip, Verdict::Skip]);
        // a `disabled` child is a skip the test case shows
        assert_eq!(contradiction(r#"<testsuite name="s" disabled="1"><testcase name="a"><disabled/></testcase><testcase name="b"/></testsuite>"#), None);
        // counted through nested suites, and at the root
        let nested = format!(r#"<testsuites skipped="1"><testsuite name="o"><testsuite name="i">{bare}</testsuite></testsuite></testsuites>"#);
        assert_eq!(contradiction(&nested).as_deref(), Some("suite (unnamed) declares 1 tests skipped or disabled, and the test cases under it show 0"));
        let inner = r#"<testsuites skipped="1"><testsuite name="o" skipped="1"><testsuite name="i" skipped="1"><testcase name="a"><skipped/></testcase></testsuite><testcase name="b"/></testsuite></testsuites>"#;
        assert_eq!((contradiction(inner), verdicts(inner, "b")), (None, vec![Verdict::Pass]));
        // the innermost suite that contradicts its test cases is the one named
        let within = format!(r#"<testsuites skipped="1"><testsuite name="o" skipped="1"><testsuite name="i" skipped="1">{bare}</testsuite></testsuite></testsuites>"#);
        assert!(contradiction(&within).unwrap().starts_with("suite i declares 1 tests skipped"));
        // no test case that states nothing is a pass anywhere in a report that contradicts itself
        let elsewhere = format!(
            r#"<testsuites><testsuite name="x" skipped="1">{bare}</testsuite><testsuite name="y"><testcase name="e"/><testcase name="f"><failure/></testcase></testsuite></testsuites>"#
        );
        assert_eq!((verdicts(&elsewhere, "e"), verdicts(&elsewhere, "f")), (vec![Verdict::Unread], vec![Verdict::Fail]));
        // a test case that shows a skip and a failure shows both: pytest writes a skipped test whose teardown failed so
        let twice = r#"<testsuite name="pytest" errors="1" failures="0" skipped="1" tests="2"><testcase name="a"><skipped type="pytest.skip" message="no hw"/><error message="failed on teardown"/></testcase><testcase name="b"/></testsuite>"#;
        assert_eq!((contradiction(twice), verdicts(twice, "a"), verdicts(twice, "b")), (None, vec![Verdict::Fail], vec![Verdict::Pass]));
        // a test that then passed, in a report that contradicts itself, is not one that passed
        let flaky = r#"<testsuite name="s" skipped="1"><testcase name="t"><flakyFailure/></testcase></testsuite>"#;
        assert_eq!(verdicts(flaky, "t"), [Verdict::Fail, Verdict::Unread]);
    }

    #[test]
    fn a_test_the_suite_counts_and_does_not_list_accounts_for_one_it_does_not_show() {
        let listed = |n: usize| (0..n).map(|i| format!(r#"<testcase classname="limits" name="t{i}" time="0"/>"#)).collect::<String>();
        let passes = |xml: &str| tests(xml).values().filter(|r| r.attempts.iter().all(|a| a.verdict == Verdict::Pass)).count();
        // Rust's libtest: an ignored test is counted in `tests` and `skipped`, and no test case is written for it
        let libtest = |tests: usize, skipped: usize| {
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?><testsuites><testsuite name="test" package="test" id="0" errors="0" failures="0" tests="{tests}" skipped="{skipped}" >{}<system-out/><system-err/></testsuite></testsuites>"#,
                listed(12)
            )
        };
        assert_eq!((contradiction(&libtest(13, 1)), passes(&libtest(13, 1))), (None, 12));
        assert_eq!((contradiction(&libtest(15, 3)), passes(&libtest(15, 3))), (None, 12));
        // Mocha: the root counts the pending tests, which no suite lists
        let mocha = format!(
            r#"<testsuites name="Mocha Tests" time="0.012" tests="13" failures="0" skipped="1"><testsuite name="Root Suite" tests="0" time="0.000" failures="0"/><testsuite name="limits" tests="13" time="0.010" failures="0">{}</testsuite></testsuites>"#,
            listed(12)
        );
        assert_eq!((contradiction(&mocha), passes(&mocha)), (None, 12));
        // a failure counted, and its test not listed: the test cases that are listed are what they show
        let lost = format!(r#"<testsuite name="s" tests="13" errors="1">{}</testsuite>"#, listed(12));
        assert_eq!((contradiction(&lost), passes(&lost)), (None, 12));
        // one more skipped than the tests it does not list: one of those listed did not run
        assert_eq!(
            contradiction(&libtest(13, 2)).as_deref(),
            Some("suite test declares 2 tests skipped or disabled, and the test cases under it show 0; only 1 test counted and not listed may be one of them")
        );
        assert_eq!(passes(&libtest(13, 2)), 0);
        assert!(contradiction(&libtest(16, 5)).unwrap().ends_with("; only 4 tests counted and not listed may be one of them"));
        // a count of tests that is no more than the test cases accounts for none
        for tests in [12, 3, 0] {
            assert_eq!(
                contradiction(&libtest(tests, 1)).as_deref(),
                Some("suite test declares 1 tests skipped or disabled, and the test cases under it show 0"),
                "tests=\"{tests}\""
            );
        }
        // and that is all the count of tests is read for: it is no bound on the test cases
        for tests in [0, 1, 12, 9000] {
            assert_eq!((contradiction(&libtest(tests, 0)), passes(&libtest(tests, 0))), (None, 12), "tests=\"{tests}\"");
        }
        // the test cases under the suites it holds are test cases it lists
        let parent =
            format!(r#"<testsuites tests="13" skipped="1"><testsuite name="a">{}</testsuite><testsuite name="b"><testcase name="last"/></testsuite></testsuites>"#, listed(12));
        assert!(contradiction(&parent).is_some(), "thirteen counted, thirteen listed, and one declared skipped");
        // and a test the suite it holds counts and does not list is one it does not list either; that suite counts
        // its own skips, so the test is none of the skips of the suite around it
        let around = |skipped: usize| format!(r#"<testsuites skipped="{skipped}"><testsuite name="test" tests="13" skipped="1">{}</testsuite></testsuites>"#, listed(12));
        assert_eq!((contradiction(&around(1)), passes(&around(1))), (None, 12));
        assert_eq!(contradiction(&around(2)).as_deref(), Some("suite (unnamed) declares 2 tests skipped or disabled, and the test cases under it show 0"));
    }

    #[test]
    fn a_test_case_that_states_its_outcome_is_not_overruled_by_its_suites_count() {
        let stated = |verdicts: &BTreeMap<String, Reported>, v: Verdict| verdicts.values().filter(|r| r.attempts.len() == 1 && r.attempts[0].verdict == v).count();
        // GoogleTest, told to run its disabled tests, counts them in `disabled`, and each says it ran
        let run = |n: usize| {
            (0..n).map(|i| format!(r#"<testcase name="t{i}" file="tests.cc" line="10" status="run" result="completed" time="0." classname="limits" />"#)).collect::<String>()
        };
        let also_run = format!(
            r#"<testsuites tests="12" failures="0" disabled="1" errors="0" name="AllTests"><testsuite name="limits" tests="12" failures="0" disabled="1" skipped="0" errors="0">{}</testsuite></testsuites>"#,
            run(12)
        );
        assert_eq!((contradiction(&also_run), stated(&tests(&also_run), Verdict::Pass)), (None, 12));
        // Criterion writes the tests it skipped under `disabled` and under `skipped`
        let passed = |n: usize| (0..n).map(|i| format!(r#"<testcase name="t{i}" assertions="1" status="PASSED" time="0.000"> </testcase>"#)).collect::<String>();
        let criterion = format!(
            r#"<testsuites name="Criterion Tests" tests="13" failures="0" errors="0" disabled="1"><testsuite name="limits" tests="13" failures="0" errors="0" disabled="1" skipped="1" time="0.000">{}<testcase name="soak" assertions="0" status="SKIPPED" time="0.000"> <skipped/> </testcase></testsuite></testsuites>"#,
            passed(12)
        );
        let read = tests(&criterion);
        assert_eq!((contradiction(&criterion), stated(&read, Verdict::Pass), read["soak"].attempts[0].verdict), (None, 12, Verdict::Skip));
        // and counts a test that crashed as a failure and as an error
        let crashed = format!(
            r#"<testsuite name="limits" tests="13" failures="1" errors="1" disabled="0" skipped="0">{}<testcase name="boom" assertions="0" status="ERRORED" time="0.000"> <error type="crash" message="The test crashed." /> </testcase></testsuite>"#,
            passed(12)
        );
        assert_eq!((contradiction(&crashed), stated(&tests(&crashed), Verdict::Pass), tests(&crashed)["boom"].attempts[0].verdict), (None, 12, Verdict::Fail));
        // Catch2 and doctest count assertions, and say of every test case that it ran
        let ran = |n: usize| (0..n).map(|i| format!(r#"<testcase classname="limits" name="t{i}" time="0.000" status="run"/>"#)).collect::<String>();
        let skipped_twice = format!(
            r#"<testsuites><testsuite name="app" errors="0" failures="0" skipped="2" tests="26" hostname="tbd">{}<testcase classname="limits" name="hw" time="0.000" status="run"> <skipped message="i &gt; 1" type="SKIP"> SKIPPED at tests.cpp:40 </skipped> </testcase></testsuite></testsuites>"#,
            ran(12)
        );
        assert_eq!(
            (contradiction(&skipped_twice), stated(&tests(&skipped_twice), Verdict::Pass), tests(&skipped_twice)["limits::hw"].attempts[0].verdict),
            (None, 12, Verdict::Skip)
        );
        let failed_twice = format!(
            r#"<testsuite name="app" errors="0" failures="2" tests="11">{}<testcase classname="limits" name="two" time="0.000" status="run"> <failure message="1 == 2" type="CHECK"> FAILED </failure> </testcase></testsuite>"#,
            ran(10)
        );
        // Catch2 (since 3.14) writes one failure for a test that failed two assertions, and counts two. Each test
        // case says only that it ran, so any of them may be the failure not written: none is read as a pass.
        let read = tests(&failed_twice);
        assert_eq!(contradiction(&failed_twice).as_deref(), Some("suite app declares 2 failures and errors, and the test cases under it show 1"));
        assert_eq!((stated(&read, Verdict::Pass), stated(&read, Verdict::Unread), read["limits::two"].attempts[0].verdict), (0, 10, Verdict::Fail));
        // a test case that says it passed is not one that may have failed
        let passed_twice = failed_twice.replace(r#"status="run"/>"#, r#"status="passed"/>"#);
        assert_eq!((contradiction(&passed_twice), stated(&tests(&passed_twice), Verdict::Pass)), (None, 10));
        // one that says it ran and nothing more, beside a failure the suite does not show
        let completed = r#"<testsuite failures="1"><testcase classname="" name="t" result="completed"></testcase></testsuite>"#;
        assert_eq!((contradiction(completed).is_some(), verdicts(completed, "t")), (true, vec![Verdict::Unread]));
        // a skip the suite does not show cannot be a test that says it ran
        let ran_skip = r#"<testsuite skipped="1"><testcase name="t" status="run"/></testsuite>"#;
        assert_eq!((contradiction(ran_skip), verdicts(ran_skip, "t")), (None, vec![Verdict::Pass]));
        // a test case that states nothing, beside them, may be the test the suite does not show
        let beside = format!(r#"<testsuite name="limits" tests="13" disabled="1">{}<testcase name="quiet" classname="limits"/></testsuite>"#, run(12));
        let read = tests(&beside);
        assert_eq!(contradiction(&beside).as_deref(), Some("suite limits declares 1 tests skipped or disabled, and the test cases under it show 0"));
        assert_eq!((stated(&read, Verdict::Pass), read["limits::quiet"].attempts[0].verdict), (12, Verdict::Unread), "what the others state of themselves stands");
        // Reports merged under one root, which adds the counts up: the test the first suite declares is that
        // suite's, and is not held against the test cases of the suite beside it.
        let merged = |disabled: usize| {
            format!(
                r#"<testsuites disabled="{disabled}"><testsuite name="limits" tests="12" disabled="1">{}</testsuite><testsuite name="other"><testcase name="quiet"/></testsuite></testsuites>"#,
                run(12)
            )
        };
        assert_eq!((contradiction(&merged(1)), tests(&merged(1))["quiet"].attempts[0].verdict), (None, Verdict::Pass));
        // one more than the suites it holds declare is a test of its own
        assert_eq!(contradiction(&merged(2)).as_deref(), Some("suite (unnamed) declares 2 tests skipped or disabled, and the test cases under it show 0"));
        assert_eq!(tests(&merged(2))["quiet"].attempts[0].verdict, Verdict::Unread);
        // the same count on a suite and on the suite that holds it is one test, named where it is first declared
        let twice = r#"<testsuites skipped="1"><testsuite name="o" skipped="1"><testcase name="a"/></testsuite></testsuites>"#;
        assert_eq!(contradiction(twice).as_deref(), Some("suite o declares 1 tests skipped or disabled, and the test cases under it show 0"));
    }

    #[test]
    fn a_failure_a_suite_declares_is_not_a_skip_a_suite_it_holds_declares() {
        let four = |xml: &str| ["a", "b", "c", "d"].map(|t| verdicts(xml, t)[0]);
        // The review of 111b5e5: a suite counts a disabled test, and its one test case says it ran (GoogleTest, told
        // to run its disabled tests); a suite beside it holds three test cases that state nothing; the suite around
        // both declares a failure. The test that did not run is not the failure: any of the four may be that.
        let nested = |around: &str, child: &str| {
            format!(
                r#"<testsuites><testsuite name="parent" {around}><testsuite name="child" tests="1" {child}><testcase name="d" status="run" result="completed"/></testsuite><testsuite name="sibling"><testcase name="a"/><testcase name="b"/><testcase name="c"/></testsuite></testsuite></testsuites>"#
            )
        };
        assert_eq!((contradiction(&nested(r#"failures="0""#, r#"disabled="1""#)), four(&nested(r#"failures="0""#, r#"disabled="1""#))), (None, [Verdict::Pass; 4]));
        let why = "suite parent declares 1 failures and errors, and the test cases under it show 0";
        for (around, child) in [
            (r#"failures="1""#, r#"disabled="1""#),
            (r#"errors="1""#, r#"disabled="1""#),
            (r#"failures="1""#, r#"skipped="1""#),
            (r#"failures="1" disabled="1""#, r#"disabled="1""#),
        ] {
            let xml = nested(around, child);
            assert_eq!((contradiction(&xml).as_deref(), four(&xml)), (Some(why), [Verdict::Unread; 4]), "{around} {child}");
        }
        // a root that adds the counts up says the same of the same tests
        let added = format!(
            r#"<testsuites failures="1" disabled="1">{}</testsuites>"#,
            nested(r#"failures="1""#, r#"disabled="1""#).trim_start_matches("<testsuites>").trim_end_matches("</testsuites>")
        );
        assert_eq!(contradiction(&added).as_deref(), Some(why));
        let added = added.replace(r#"failures="1""#, r#"failures="0""#);
        assert_eq!((contradiction(&added), four(&added)), (None, [Verdict::Pass; 4]));
        // two suites down
        let deeper = r#"<testsuites failures="1"><testsuite name="mid"><testsuite name="child" disabled="1"><testcase name="d" status="run"/></testsuite></testsuite><testsuite name="sibling"><testcase name="a"/></testsuite></testsuites>"#;
        assert_eq!(contradiction(deeper).as_deref(), Some("suite (unnamed) declares 1 failures and errors, and the test cases under it show 0"));
        assert_eq!((verdicts(deeper, "a"), verdicts(deeper, "d")), (vec![Verdict::Unread], vec![Verdict::Unread]));
        // the test case that says it ran is the only one that may be the failure, and it is not a pass
        let alone = r#"<testsuite name="parent" failures="1"><testsuite name="child" disabled="1"><testcase name="d" result="completed"/></testsuite></testsuite>"#;
        assert_eq!((contradiction(alone).is_some(), verdicts(alone, "d")), (true, vec![Verdict::Unread]));
        // where a test case shows the failure, nothing is left to be one of them
        let shown = r#"<testsuite name="parent" failures="1"><testsuite name="child" disabled="1"><testcase name="d" result="completed"/></testsuite><testsuite name="sibling"><testcase name="e"><failure/></testcase><testcase name="a"/></testsuite></testsuite>"#;
        assert_eq!((contradiction(shown), verdicts(shown, "a"), verdicts(shown, "d")), (None, vec![Verdict::Pass], vec![Verdict::Pass]));

        // The other way about: a suite declares a failure that its test case rules out (it says it passed), and the
        // suite around it declares a skip. The failure is not the skip: a test case that states nothing may be that.
        let other = |around: &str| {
            format!(
                r#"<testsuites><testsuite name="parent" {around}><testsuite name="child" failures="1"><testcase name="d" status="passed"/></testsuite><testsuite name="sibling"><testcase name="a"/><testcase name="b"/><testcase name="c"/></testsuite></testsuite></testsuites>"#
            )
        };
        assert_eq!(contradiction(&other(r#"skipped="1""#)).as_deref(), Some("suite parent declares 1 tests skipped or disabled, and the test cases under it show 0"));
        assert_eq!(four(&other(r#"skipped="1""#)), [Verdict::Unread, Verdict::Unread, Verdict::Unread, Verdict::Pass], "what a test case states of itself stands");
        assert_eq!((contradiction(&other(r#"failures="1""#)), four(&other(r#"failures="1""#))), (None, [Verdict::Pass; 4]), "the same failure, counted again");
    }

    #[test]
    fn a_test_counted_and_not_listed_is_one_test_at_most() {
        // Rust's libtest under a suite that declares a failure: the test the inner suite counts and does not list is
        // its skip, and is not the failure too. The failure may be any test case that states nothing.
        let libtest = |around: &str| {
            format!(
                r#"<testsuites><testsuite name="parent" {around}><testsuite name="test" tests="2" skipped="1"><testcase name="a"/></testsuite><testsuite name="sibling"><testcase name="b"/></testsuite></testsuite></testsuites>"#
            )
        };
        assert_eq!((contradiction(&libtest("")), verdicts(&libtest(""), "a"), verdicts(&libtest(""), "b")), (None, vec![Verdict::Pass], vec![Verdict::Pass]));
        assert_eq!(contradiction(&libtest(r#"skipped="1""#)), None, "the skip, counted again");
        let failed = libtest(r#"failures="1""#);
        assert_eq!(
            contradiction(&failed).as_deref(),
            Some("suite parent declares 1 failures and errors, and the test cases under it show 0; 1 test counted and not listed may be one of them, and a test that suite test declares and does not show may be that test")
        );
        assert_eq!((verdicts(&failed, "a"), verdicts(&failed, "b")), (vec![Verdict::Unread], vec![Verdict::Unread]));
        // one more test that the suite around them counts and does not list may be the failure
        assert_eq!(contradiction(&libtest(r#"failures="1" tests="4""#)), None);
        assert_eq!(contradiction(&libtest(r#"failures="1" tests="3""#)).as_deref().map(|w| w.starts_with("suite parent")), Some(true));
        // a test counted and not listed beside the skip, in the suite that holds it, may be the failure
        let beside = r#"<testsuite name="parent" failures="1"><testsuite name="test" tests="2" skipped="1"><testcase name="a"/></testsuite><testsuite name="other" tests="2"><testcase name="b"/></testsuite></testsuite>"#;
        assert_eq!((contradiction(beside), verdicts(beside, "b")), (None, vec![Verdict::Pass]));
        // and one counted and not listed in the suite beside is not a skip of its own
        let apart = r#"<testsuite name="parent"><testsuite name="test" skipped="1"><testcase name="a"/></testsuite><testsuite name="other" tests="2"><testcase name="b"/></testsuite></testsuite>"#;
        assert_eq!(contradiction(apart).as_deref(), Some("suite test declares 1 tests skipped or disabled, and the test cases under it show 0"));

        // A suite counts a test it does not list and declares a failure, so the test it does not list is that
        // failure (a failure counted, its test not listed); its one test case says it ran. The suite around it
        // declares a skip it does not show, which may be that same test: then its test case is the failure.
        let instead = |around: &str| {
            format!(r#"<testsuites {around}><testsuite name="c" tests="2" failures="1"><testcase name="t" status="run" result="completed"/></testsuite></testsuites>"#)
        };
        assert_eq!((contradiction(&instead("")), verdicts(&instead(""), "t")), (None, vec![Verdict::Pass]));
        assert_eq!(
            contradiction(&instead(r#"skipped="1""#)).as_deref(),
            Some("suite c declares 1 failures and errors, and the test cases under it show 0; 1 test counted and not listed may be one of them, and a test that suite (unnamed) declares and does not show may be that test")
        );
        assert_eq!(verdicts(&instead(r#"skipped="1""#), "t"), [Verdict::Unread]);
        // where the suite around it counts a test of its own that it does not list, that test may be the skip
        assert_eq!((contradiction(&instead(r#"skipped="1" tests="3""#)), verdicts(&instead(r#"skipped="1" tests="3""#), "t")), (None, vec![Verdict::Pass]));
        // where the inner suite declares the skip too, its two counted tests are a failure and a skip, and it lists one
        let both = r#"<testsuites skipped="1"><testsuite name="c" tests="2" failures="1" skipped="1"><testcase name="t" status="run"/></testsuite></testsuites>"#;
        assert_eq!(
            contradiction(both).as_deref(),
            Some("suite c declares 1 failures and errors, and the test cases under it show 0, and 1 tests skipped or disabled, and the test cases under it show 0; only 1 test counted and not listed may be one of them")
        );
        // more than one test it does not list
        let two =
            r#"<testsuites skipped="1"><testsuite name="c" tests="4" failures="2"><testcase name="t" status="run"/><testcase name="u" status="run"/></testsuite></testsuites>"#;
        assert_eq!(
            contradiction(two).as_deref(),
            Some("suite c declares 2 failures and errors, and the test cases under it show 0; 2 tests counted and not listed may be one of them, and a test that suite (unnamed) declares and does not show may be one of those")
        );
        // a suite whose own tests are more than can be taken to be those not listed is the one named, before one
        // that only a test of a suite around it makes so
        let named = r#"<testsuites skipped="2"><testsuite name="c" tests="2" failures="1"><testcase name="t" status="run"/></testsuite><testsuite name="d"><testcase name="q"/></testsuite></testsuites>"#;
        assert_eq!(
            contradiction(named).as_deref(),
            Some("suite (unnamed) declares 2 tests skipped or disabled, and the test cases under it show 0; only 1 test counted and not listed may be one of them")
        );
        assert_eq!((verdicts(named, "t"), verdicts(named, "q")), (vec![Verdict::Unread], vec![Verdict::Unread]));
    }

    #[test]
    fn what_says_an_outcome_is_read_whatever_its_case_or_prefix() {
        let suite = |attributes: &str| format!(r#"<testsuites xmlns:x="urn:x" xmlns:y="urn:y"><testsuite name="s" {attributes}><testcase name="t"/></testsuite></testsuites>"#);
        for spelt in ["skipped", "Skipped", "SKIPPED", "x:skipped", "x:SKIPPED", "disabled", "Disabled", "failures", "Failures", "y:errors", "ERRORS"] {
            assert!(contradiction(&suite(&format!(r#"{spelt}="1""#))).is_some(), "{spelt}");
            assert_eq!(
                parse(&suite(&format!(r#"{spelt}="one""#))).unwrap_err(),
                format!("suite s declares {}=\"one\", which is not a count", spelt.rsplit(':').next().unwrap().to_ascii_lowercase()),
                "{spelt}"
            );
        }
        // written more than once, the largest stands, whichever comes first
        for twice in [r#"skipped="0" x:skipped="1""#, r#"x:skipped="1" skipped="0""#, r#"x:skipped="0" y:skipped="1""#, r#"Skipped="1" skipped="0""#] {
            assert!(contradiction(&suite(twice)).is_some(), "{twice}");
        }
        // and of `tests` the smallest: a test is not accounted for by the larger count of two
        assert_eq!(contradiction(&suite(r#"skipped="1" tests="2""#)), None);
        assert!(contradiction(&suite(r#"skipped="1" tests="2" x:tests="1""#)).is_some());
        assert!(contradiction(&suite(r#"skipped="1" Tests="1" tests="2""#)).is_some());
        // a test case's status and result
        let case = |attributes: &str| format!(r#"<testsuite name="s" xmlns:x="urn:x"><testcase name="t" {attributes}/></testsuite>"#);
        for (attributes, verdict) in [
            (r#"Status="notrun""#, Verdict::Skip),
            (r#"RESULT="skipped""#, Verdict::Skip),
            (r#"status="run" x:status="notrun""#, Verdict::Skip),
            (r#"x:status="notrun" status="run""#, Verdict::Skip),
            (r#"x:result="failed" status="run""#, Verdict::Fail),
            (r#"x:status="who-knows""#, Verdict::Unread),
            (r#"STATUS="run" Result="completed""#, Verdict::Pass),
        ] {
            assert_eq!(verdicts(&case(attributes), "t"), [verdict], "{attributes}");
        }
        // The review of 9f8b52c: that a test ran, and no more, is further from a pass than that it passed, so a test
        // case that says both may be a failure its suite declares and does not show
        let failed =
            |attributes: &str| format!(r#"<testsuite name="s" failures="1" xmlns:x="urn:x"><testcase name="t" {attributes}/><testcase name="u" status="passed"/></testsuite>"#);
        for attributes in [r#"status="run" x:status="passed""#, r#"status="run" Status="passed""#, r#"status="run" result="passed""#, r#"result="passed" status="completed""#] {
            let xml = failed(attributes);
            assert_eq!((contradiction(&xml).is_some(), verdicts(&xml, "t"), verdicts(&xml, "u")), (true, vec![Verdict::Unread], vec![Verdict::Pass]), "{attributes}");
        }
        assert_eq!((contradiction(&failed(r#"status="passed" Status="PASSED""#)), verdicts(&failed(r#"status="passed""#), "t")), (None, vec![Verdict::Pass]));
        // what names a thing is read as written
        assert_eq!(tests(&case(r#"x:name="other" x:classname="c""#)).keys().collect::<Vec<_>>(), ["t"]);
        assert!(parse(r#"<testsuite name="s"><testcase Name="t"/></testsuite>"#).unwrap_err().contains("no name"));
        // a count under a name that is not one of these is not read
        for other in ["skips", "skip", "ignored", "pending", "todo"] {
            assert_eq!(contradiction(&suite(&format!(r#"{other}="1""#))), None, "{other}");
        }
    }

    #[test]
    fn what_a_suite_holds_outside_its_test_cases_is_not_read_as_saying_nothing() {
        let with = |own: &str| format!(r#"<testsuite name="s">{own}<testcase name="t"/><testcase name="u"><failure/></testcase></testsuite>"#);
        for said in ["error", "failure", "skipped", "disabled"] {
            let xml = with(&format!(r#"<{said} message="setup failed"/>"#));
            assert_eq!(contradiction(&xml), Some(format!("suite s reports <{said}> of its own, outside any test case")));
            assert_eq!((verdicts(&xml, "t"), verdicts(&xml, "u")), (vec![Verdict::Unread], vec![Verdict::Fail]), "{said}");
        }
        assert_eq!(contradiction(&with("<aborted/>")).as_deref(), Some("suite s holds <aborted> outside any test case, which is not an element this reads"));
        assert_eq!(
            contradiction(&with("<Skipped/>")).as_deref(),
            Some("suite s holds <Skipped> outside any test case, which is not an element this reads"),
            "names are matched as written"
        );
        // at the root, too
        let root = r#"<testsuites><error/><testsuite name="s"><testcase name="t"/></testsuite></testsuites>"#;
        assert_eq!(contradiction(root).as_deref(), Some("suite (unnamed) reports <error> of its own, outside any test case"));
        // it is said even where every test case states its outcome, and those stand
        let stated = r#"<testsuite name="s"><error message="teardown failed"/><testcase name="t" status="run"/></testsuite>"#;
        assert_eq!((contradiction(stated).is_some(), verdicts(stated, "t")), (true, vec![Verdict::Pass]));
        // what says nothing of an outcome says nothing, and only a suite's own children are its own
        let silent = with(r#"<properties><property name="k" value="v"/><skipped/></properties><system-out>ERROR <![CDATA[<error/>]]></system-out><system-err/>"#);
        assert_eq!((contradiction(&silent), verdicts(&silent, "t")), (None, vec![Verdict::Pass]));
        assert_eq!(contradiction(r#"<testsuites><properties/><testsuite name="s"><testcase name="t"/></testsuite></testsuites>"#), None);
    }

    #[test]
    fn a_count_that_is_not_one_is_not_read_as_none() {
        let with = |count: &str| parse(&format!(r#"<testsuite name="s" {count}><testcase name="t"/></testsuite>"#));
        assert!(with(r#"tests="1" failures="0" errors="0" skipped="0" disabled="0""#).is_ok_and(|r| r.contradiction.is_none()));
        assert!(with(r#"tests=" 1 " failures=" 0 " skipped=" 0 ""#).is_ok_and(|r| r.contradiction.is_none()));
        for name in ["tests", "failures", "errors", "skipped", "disabled"] {
            for bad in ["1.0", "0x1", "-1", "", "one", "true", "18446744073709551616", "١"] {
                let e = with(&format!(r#"{name}="{bad}""#)).unwrap_err();
                assert_eq!(e, format!("suite s declares {name}=\"{bad}\", which is not a count"));
            }
        }
        // the largest count there is, and one more: added up exactly, with no overflow
        let most = with(r#"failures="18446744073709551615" errors="1""#).unwrap().contradiction.unwrap();
        assert!(most.starts_with("suite s declares 18446744073709551616 failures and errors"), "{most}");
        let most = with(r#"skipped="18446744073709551615" disabled="18446744073709551615" tests="18446744073709551615""#).unwrap().contradiction.unwrap();
        assert!(most.starts_with("suite s declares 36893488147419103230 tests skipped or disabled"), "{most}");
        // and through nested suites, where the largest counts of each are added up again
        let max = u64::MAX;
        let deep = format!(
            r#"<testsuites failures="{max}" skipped="{max}" tests="{max}"><testsuite name="a" failures="{max}" disabled="{max}" tests="{max}"><testcase name="t"/></testsuite><testsuite name="b" errors="{max}" skipped="{max}" tests="{max}"><testcase name="u" status="run"/></testsuite></testsuites>"#
        );
        assert!(parse(&deep).unwrap().contradiction.unwrap().starts_with("suite b declares 18446744073709551615 failures and errors"));
    }

    #[test]
    fn a_suite_or_test_case_out_of_place_is_refused() {
        let in_wrapper = r#"<testsuite name="s"><group><testcase name="hidden"/></group></testsuite>"#;
        assert_eq!(parse(in_wrapper).unwrap_err(), "it holds a <testcase> inside <group>, where no test suite holds it");
        let in_output = r#"<testsuite name="s"><testcase name="t"><system-out><testsuite name="fake"><testcase name="forged"/></testsuite></system-out></testcase></testsuite>"#;
        assert_eq!(parse(in_output).unwrap_err(), "it holds a <testsuite> inside <system-out>, where no test suite holds it");
        let in_case = r#"<testsuite name="s"><testcase name="t"><testcase name="inner"/></testcase></testsuite>"#;
        assert!(parse(in_case).unwrap_err().contains("<testcase> inside <testcase>"));
        // the same text as text is only output
        let escaped =
            r#"<testsuite name="s"><testcase name="t"><system-out>&lt;testcase name="forged"/&gt; <![CDATA[<testcase name="forged"/>]]></system-out></testcase></testsuite>"#;
        assert_eq!(tests(escaped).keys().collect::<Vec<_>>(), ["t"]);
    }

    #[test]
    fn what_is_not_a_report_is_refused() {
        assert!(parse("not xml").unwrap_err().contains("not XML"));
        assert!(parse("<html/>").unwrap_err().contains("<html>"));
        assert!(parse(r#"<testsuite name="s"><testcase/></testsuite>"#).unwrap_err().contains("no name"));
        // no document type declaration, so no entity of the report's own making
        let dtd = r#"<?xml version="1.0"?><!DOCTYPE t [<!ENTITY x "y">]><testsuite name="s"><testcase name="&x;"/></testsuite>"#;
        assert!(parse(dtd).unwrap_err().starts_with("it is not XML this reads: a document type declaration"));
        assert!(parse(r#"<!DOCTYPE testsuite><testsuite name="s"/>"#).is_err());
    }

    #[test]
    fn a_report_is_bounded_before_the_xml_reader_sees_it() {
        let suite = |inner: &str| format!(r#"<testsuite name="s">{inner}<testcase name="t"/></testsuite>"#);
        // attributes on one element
        let attributes = |n: usize| (0..n).map(|i| format!(r#" a{i}="""#)).collect::<String>();
        assert!(parse(&suite(&format!("<properties{}/>", attributes(ATTRIBUTES)))).is_ok());
        assert_eq!(parse(&suite(&format!("<properties{}/>", attributes(ATTRIBUTES + 1)))).unwrap_err(), "it is not XML this reads: an element with more than 64 attributes");
        assert!(parse(&suite(&format!("<properties{}/>", attributes(200_000)))).is_err(), "refused at once, whatever its size");
        // distinct namespaces, nested or side by side
        let nested = |n: usize| {
            format!("{}{}{}", (0..n).map(|i| format!(r#"<testsuite name="n{i}" xmlns:p{i}="u">"#)).collect::<String>(), r#"<testcase name="t"/>"#, "</testsuite>".repeat(n))
        };
        assert!(parse(&nested(NAMESPACES)).is_ok());
        assert_eq!(parse(&nested(NAMESPACES + 1)).unwrap_err(), "it is not XML this reads: more than 16 namespace declarations");
        let beside = |n: usize| suite(&(0..n).map(|i| format!(r#"<properties xmlns:p{i}="u"/>"#)).collect::<String>());
        assert!(parse(&beside(NAMESPACES + 1)).is_err());
        // one declaration repeated on every suite, as a merged report has it, is one
        let merged = format!(
            "<testsuites>{}</testsuites>",
            (0..5000).map(|i| format!(r#"<testsuite name="s{i}" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:noNamespaceSchemaLocation="x.xsd"><testcase classname="c{i}" name="t"/></testsuite>"#)).collect::<String>()
        );
        assert_eq!(tests(&merged).len(), 5000);
        // depth
        let deep = |n: usize| format!("{}{}{}", r#"<testsuite name="s">"#.repeat(n), r#"<testcase name="t"/>"#, "</testsuite>".repeat(n));
        assert!(parse(&deep(DEPTH - 1)).is_ok());
        assert_eq!(parse(&deep(DEPTH + 1)).unwrap_err(), "it is not XML this reads: elements nested more than 64 deep");
        assert!(parse(&deep(100_000)).is_err());
        // what the walk does not follow is refused, not let through
        for (bad, says) in [
            (r#"<testsuite name="s"><!-- never closed"#, "a comment that does not end"),
            (r#"<testsuite name="s"><![CDATA[ never closed"#, "a CDATA section that does not end"),
            (r#"<testsuite name="s" "#, "a tag that does not end"),
            (r#"<testsuite name=s/>"#, "an attribute value that is not quoted"),
            (r#"<testsuite name/>"#, "an attribute with no value"),
            (r#"<testsuite name="s/>"#, "an attribute value that does not end"),
        ] {
            assert_eq!(parse(bad).unwrap_err(), format!("it is not XML this reads: {says}"), "{bad}");
        }
        // and what a tag may hold is followed: both quotes, `>` and `/` in a value, space around `=`
        let odd = "<?xml version='1.0'?>\n<!-- a > b --><testsuite\n  name = 'a>b/c'  tests=\"1\" ><testcase name=\"t\" classname='x' /><![CDATA[ <not a=tag ]]></testsuite >";
        assert_eq!(tests(odd).keys().collect::<Vec<_>>(), ["x::t"]);
    }

    #[test]
    fn a_suites_name_is_read_once_however_many_suites_or_test_cases_name_it() {
        // A suite's name padded with spaces, which what is said of it trims, and 400 suites or test cases whose
        // messages name that suite. Trimmed for each, it is 400 times the padding: minutes in a debug build, where
        // once it is a moment.
        let padded = format!("{}outer", " ".repeat(1 << 18));
        let n = 400;
        // each suite inside counts its skip as a test it does not list; the suite around them declares a failure,
        // which may be any of those tests, each taken for the skip of the suite that counts it
        let inner = (0..n).map(|i| format!(r#"<testsuite name="i{i}" tests="2" skipped="1"><testcase name="t{i}"/></testsuite>"#)).collect::<String>();
        let around = format!(r#"<testsuites name="{padded}" failures="1">{inner}</testsuites>"#);
        // each test case of the padded suite is a test that a suite before it holds
        let cases = (0..n).map(|i| format!(r#"<testcase name="t{i}"/>"#)).collect::<String>();
        let again = format!(r#"<testsuites><testsuite name="first">{cases}</testsuite><testsuite name="{padded}">{cases}</testsuite></testsuites>"#);
        let start = std::time::Instant::now();
        assert_eq!(
            contradiction(&around).as_deref(),
            Some("suite outer declares 1 failures and errors, and the test cases under it show 0; 400 tests counted and not listed may be one of them, and a test that suite i0 declares and does not show may be one of those")
        );
        assert_eq!(tests(&again)["t0"].conflict.as_deref(), Some("more than one test suite holds a test of this identity (among them outer)"));
        let took = start.elapsed();
        assert!(took < std::time::Duration::from_secs(10), "read in {took:?}");
    }

    #[test]
    fn a_test_counted_and_not_listed_is_in_the_suites_that_do_not_count_it_out() {
        let listed = |n: usize| (0..n).map(|i| format!(r#"<testcase classname="limits" name="t{i}"/>"#)).collect::<String>();
        let passes = |xml: &str| tests(xml).values().filter(|r| r.attempts.iter().all(|a| a.verdict == Verdict::Pass)).count();
        // The review of 9f8b52c: a suite counts one test more than it lists, and declares a failure and a skip, so
        // one of the twelve it lists did not pass.
        let p = |counts: &str, inner: &str| format!(r#"<testsuite name="P" tests="13" {counts}>{}{inner}</testsuite>"#, listed(12));
        assert_eq!(
            (contradiction(&p(r#"failures="1" skipped="1""#, "")).as_deref(), passes(&p(r#"failures="1" skipped="1""#, ""))),
            (Some("suite P declares 1 failures and errors, and the test cases under it show 0, and 1 tests skipped or disabled, and the test cases under it show 0; only 1 test counted and not listed may be one of them"), 0)
        );
        // An empty suite inside it repeats the failure. It counts no tests, so the test that P counts and does not
        // list may be in it, and its failure may be that test: then the skip is among the twelve listed.
        let why = "suite P declares 1 tests skipped or disabled, and the test cases under it show 0; 1 test counted and not listed may be one of them, and a test that suite I declares and does not show may be that test";
        for (counts, inner) in [
            (r#"failures="1" skipped="1""#, r#"<testsuite name="I" failures="1"/>"#),
            (r#"skipped="1""#, r#"<testsuite name="I" failures="1"/>"#),
            (r#"skipped="1""#, r#"<testsuite name="M"><testsuite name="I" errors="1"/></testsuite>"#),
            // where it counts its failed test, P's test is that one, and the same holds
            (r#"skipped="1""#, r#"<testsuite name="I" tests="1" failures="1"/>"#),
        ] {
            let xml = p(counts, inner);
            assert_eq!((contradiction(&xml).as_deref(), passes(&xml)), (Some(why), 0), "{inner}");
        }
        // where it lists a test that says it passed, and P lists eleven
        let said =
            format!(r#"<testsuite name="P" tests="13" skipped="1">{}<testsuite name="I" errors="1"><testcase name="said" status="passed"/></testsuite></testsuite>"#, listed(11));
        assert_eq!((contradiction(&said).as_deref(), passes(&said), verdicts(&said, "said")), (Some(why), 1, vec![Verdict::Pass]));
        // under a root that adds the counts up
        let added = format!(r#"<testsuites tests="13" skipped="1" failures="1">{}</testsuites>"#, p(r#"failures="1" skipped="1""#, r#"<testsuite name="I" failures="1"/>"#));
        assert_eq!((contradiction(&added).as_deref(), passes(&added)), (Some(why), 0));
        // the kinds the other way about: the failure may be any of the twelve that say they ran
        let ran = format!(r#"<testsuite name="P" tests="13" failures="1">{}<testsuite name="I" skipped="1"/></testsuite>"#, listed(12).replace("/>", r#" status="run"/>"#));
        assert_eq!((contradiction(&ran).is_some(), tests(&ran)["limits::t0"].attempts[0].verdict), (true, Verdict::Unread));
        // A suite that counts no test, none, holds none of those P counts: its failure is no test of the report.
        // No test case is under it, so none can be its failure, and P's skip is the test P does not list.
        let none = p(r#"skipped="1""#, r#"<testsuite name="I" tests="0" failures="1"/>"#);
        assert_eq!((contradiction(&none), passes(&none)), (None, 12));

        // A test that a suite counts and does not list, and that it does not count among its failures, may be a
        // failure of the suite around it, as Mocha's root counts its pending tests in the suites' `tests`.
        let child = |counts: &str| format!(r#"<testsuite name="parent" failures="1"><testsuite name="child" tests="13" {counts}>{}</testsuite></testsuite>"#, listed(12));
        assert_eq!((contradiction(&child("")), passes(&child(""))), (None, 12));
        // One that counts its failures, none, says that test did not fail: the failure is among those it lists.
        for counts in [r#"failures="0" errors="0" skipped="0""#, r#"failures="0""#, r#"errors="0""#] {
            assert_eq!(
                (contradiction(&child(counts)).as_deref(), passes(&child(counts))),
                (Some("suite parent declares 1 failures and errors, and the test cases under it show 0"), 0),
                "{counts}"
            );
        }
        // its skips are another kind: the test may still be the failure
        assert_eq!((contradiction(&child(r#"skipped="0""#)), passes(&child(r#"skipped="0""#))), (None, 12));
        // a suite beside the test cases it may be among
        let beside = format!(
            r#"<testsuite name="parent" failures="1"><testsuite name="A" tests="7">{}</testsuite><testsuite name="B">{}</testsuite></testsuite>"#,
            listed(6),
            listed(12).replace("name=\"t", "name=\"u").split("<testcase").skip(1).take(6).map(|c| format!("<testcase{c}")).collect::<String>()
        );
        assert_eq!((contradiction(&beside), passes(&beside)), (None, 12));
        // a count of tests smaller than what the suites under it count bounds nothing
        let smaller = format!(r#"<testsuites tests="12" failures="1"><testsuite name="child" tests="13">{}</testsuite></testsuites>"#, listed(12));
        assert_eq!((contradiction(&smaller), passes(&smaller)), (None, 12));
        // The other way: a suite counts a test it does not list, and a suite inside it that counts no tests declares
        // a skip. The test may be in that suite, and be the skip.
        let inward = format!(r#"<testsuite name="parent" tests="13"><testsuite name="child" skipped="1">{}</testsuite></testsuite>"#, listed(12));
        assert_eq!((contradiction(&inward), passes(&inward)), (None, 12));
        // Not where that suite counts its tests: its skip is among those it lists.
        let counted = format!(
            r#"<testsuite name="X" tests="13"><testsuite name="D" tests="1" skipped="1">{}</testsuite><testsuite name="E" tests="11">{}</testsuite></testsuite>"#,
            listed(1),
            listed(12).split("<testcase").skip(2).map(|c| format!("<testcase{c}")).collect::<String>()
        );
        assert_eq!((contradiction(&counted).as_deref(), passes(&counted)), (Some("suite D declares 1 tests skipped or disabled, and the test cases under it show 0"), 0));

        // Each test is taken where it can be: the skip of X is the test X does not list, the skip of D the test Y
        // does not list. Then Y's failure is its one test case, which says only that it ran.
        let chain = r#"<testsuite name="X" tests="4" skipped="2"><testcase name="p" status="passed"/><testsuite name="D" skipped="1"><testsuite name="Y" tests="2" failures="1"><testcase name="t" status="run"/></testsuite></testsuite></testsuite>"#;
        assert_eq!(
            contradiction(chain).as_deref(),
            Some("suite Y declares 1 failures and errors, and the test cases under it show 0; 1 test counted and not listed may be one of them, and a test that suite D declares and does not show may be that test")
        );
        assert_eq!((verdicts(chain, "t"), verdicts(chain, "p")), (vec![Verdict::Unread], vec![Verdict::Pass]));
        // with one more test counted, there are tests enough for each
        let more = chain.replace(r#"tests="4""#, r#"tests="5""#);
        assert_eq!((contradiction(&more), verdicts(&more, "t")), (None, vec![Verdict::Pass]));
    }
}

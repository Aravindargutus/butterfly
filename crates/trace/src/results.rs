// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Contract 4, results (§8): which test runs are this build's, what each
//! declared execution came to, and the two obligations decided from them,
//! `O-TC-RUN` and `O-TP-RUN`.
//!
//! A result gives credit only when every layer of its identity holds (§8.1):
//! - **build**: the executable's SHA-256 is an analysed object of the
//!   evidence, and its source revision is the Git commit the evidence found
//!   its sources clean at. Two binaries from one commit differ by digest
//!   and cannot exchange credit;
//! - **run**: one result input, by digest, with the identifier it gives the
//!   run. Two inputs may be parts of one run and share its identifier: each
//!   is still read by itself, against the versions it recorded. A test that
//!   more than one bound input reports is credited from none: which is the
//!   build's is then not established;
//! - **execution**: the `(adapter, test id)` of an `executes` entry, matched
//!   exactly;
//! - **attempt**: every attempt of the test in that run (§8.3). Under
//!   `retries = all` each must have passed: one that failed, was skipped or
//!   is not read is an attempt that did not;
//! - **version**: the procedure's and each case's version when the run was
//!   made, as the run recorded them, against what the records say today.
//!
//! Whatever is missing shows in the outcome, and is never read as a pass:
//! a result not bound to the build is *not checked*; one bound to another
//! version of its case or procedure is *stale* (`TR-C-02`) and a gap. No
//! step here takes "nothing recorded" for "nothing wrong".
//!
//! Three adapters read results (§8.4):
//! - `monarch`: the results the evidence already holds, bound by Butterfly's
//!   own comparison of the executable and revision. Monarch records neither
//!   its attempts nor the versions of this project's cases and procedures,
//!   so a Monarch pass is *not checked* until it does;
//! - `junit`: JUnit XML ([`crate::junit`]), which says nothing of the build
//!   it ran, with the run manifest (`butterfly-run/1`) that CI writes beside
//!   it. Without a manifest whose `junit_sha256` is that report's, it is not
//!   bound. A report whose suite says more of its tests did not pass than
//!   its test cases show contradicts itself, and gives no pass to a test
//!   case that states nothing of its outcome;
//! - `generic`: `butterfly-results/1`, JSON Lines, every record carrying its
//!   build. A file with a record that carries none is refused whole.
//!
//! Where the versions are recorded. A run is made with one version of
//! every case and procedure, so both formats record them once for the run,
//! as the maps `case_versions` and `procedure_versions` that
//! `butterfly trace digests --json` prints: in the run manifest for JUnit,
//! in the header line for `butterfly-results/1`.
//!
//! A result input that is not there yet is evidence not yet supplied
//! (§6.3): `TR-I-09`, a warning under `development` and an error under
//! `release`, with its executions *not checked*. One that is there and
//! cannot be read as its format is `TR-I-12`, an error under both.
//!
//! Codes this module adds to the draft-3 catalogue:
//! - `TR-R-07`, a warning: a waiver that names no failed execution of a
//!   bound run, and so waives nothing.

use crate::config::{Config, Retries};
use crate::finding::{Finding, Severity};
use crate::model::{Class, Kind, Obligation, Outcome, Profile};
use crate::records::{Record, Set};
use crate::sidecar::FileDigest;
use butterfly_model::limits::{self, Limits};
use butterfly_model::monarch;
use butterfly_model::revision::{SourceState, Vcs};
use butterfly_model::Evidence;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub const RUN_SCHEMA: &str = "butterfly-run/1";
pub const RESULTS_SCHEMA: &str = "butterfly-results/1";

/// The adapters an `executes` entry may name (§8.4).
pub const ADAPTERS: [&str; 3] = ["monarch", "junit", "generic"];

fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn short(digest: &str) -> &str {
    digest.get(..12).unwrap_or(digest)
}

pub(crate) fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The most of a run's own words that are repeated: of a message, or of a
/// name in a finding.
const LONGEST: usize = 200;

/// What a test run says, kept short: a message is the run's text, of any
/// length, and is repeated wherever its execution is.
pub(crate) fn brief(said: &str) -> String {
    let said = said.trim();
    let mut short: String = said.chars().take(LONGEST).collect();
    if said.chars().nth(LONGEST).is_some() {
        short.push('…');
    }
    short
}

/// What one attempt of a test came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Pass,
    Fail,
    /// Skipped, filtered out or disabled: it did not run.
    Skip,
    /// Reported, with an outcome the adapter does not read: one in words it
    /// does not know, or none of its own in a report that says some of its
    /// tests did not pass and not which. It is no pass, and nothing says it
    /// did not run.
    Unread,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Attempt {
    /// 1 for the first attempt.
    pub index: u32,
    pub verdict: Verdict,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// How much of a test's attempts a run reports (§8.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum History {
    /// Every attempt is reported.
    All,
    /// Only the last attempt of each test is.
    FinalOnly,
    /// The run allowed no retries, so the one attempt reported is all.
    NoneAllowed,
}

/// An explanation of a failure, recorded with its result (§8.3). The
/// execution stays failed. Read as `butterfly-results/1` writes it, and
/// reported in the report's own spelling.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"), deny_unknown_fields)]
pub struct Disposition {
    pub explanation: String,
    pub reviewer: String,
    pub date: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem_report: Option<String>,
}

impl Disposition {
    /// What Monarch requires of one it writes, required of every one: an
    /// explanation, a reviewer, a calendar date, and no blank problem report.
    fn check(&self) -> Result<(), String> {
        monarch::Disposition {
            explanation: self.explanation.clone(),
            reviewer: self.reviewer.clone(),
            date: self.date.clone(),
            problem_report: self.problem_report.clone(),
            legacy: false,
        }
        .check()
    }
}

/// What one run reports of one test.
#[derive(Debug, Clone, Default)]
pub(crate) struct Reported {
    pub attempts: Vec<Attempt>,
    /// The cases the result itself names, when it names any.
    pub cases: Option<Vec<String>>,
    /// The requirements it cites, when it cites any (Monarch).
    pub requirements: Option<Vec<String>>,
    /// The explanation recorded with its final attempt.
    pub disposition: Option<Disposition>,
    /// Why what the run holds for it is not one test's history.
    pub conflict: Option<String>,
    /// How many times the run reports it as a test of its own, apart from
    /// the attempts it marks as reruns.
    pub repeats: usize,
    /// Why these records are not about the analysed build; `None` when they
    /// are. The run's own, except where each record carries its build.
    pub unbound: Option<String>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// One run: a result input, read.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub adapter: &'static str,
    /// The run's identifier: the manifest's or the results file's `run_id`;
    /// for Monarch, the results file's SHA-256. Two inputs may give one.
    pub id: String,
    /// The result input, as the configuration or the evidence names it.
    pub input: String,
    pub sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manifest: Option<FileDigest>,
    /// Why no result of this input is about the analysed build; absent when
    /// one is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unbound: Option<String>,
    pub attempts: History,
    /// How many tests it reports.
    pub tests: usize,
    /// How many of them are not the analysed build's, where each record
    /// names its own build (`butterfly-results/1`).
    #[serde(skip_serializing_if = "is_zero")]
    pub unbound_tests: usize,
    /// Why the input contradicts itself, when it does (a JUnit report whose
    /// suite says of its tests what its test cases do not show). No test of
    /// such an input that states nothing of its outcome is read as a pass.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contradiction: Option<String>,
    #[serde(skip)]
    procedure_versions: BTreeMap<String, String>,
    #[serde(skip)]
    case_versions: BTreeMap<String, String>,
    /// The other files the run recorded reading: path and digest (Monarch).
    #[serde(skip)]
    also_read: Vec<(String, String)>,
    #[serde(skip)]
    reported: BTreeMap<String, Reported>,
}

impl Run {
    /// Why `r`, one of this run's tests, is not about the analysed build:
    /// its own reason where each record names its build, and otherwise the
    /// run's.
    fn unbound_for<'a>(&'a self, r: &'a Reported) -> Option<&'a str> {
        r.unbound.as_deref().or(self.unbound.as_deref())
    }

    /// Is this a run of the analysed build, so that a test absent from it
    /// did not run?
    fn bound(&self) -> bool {
        self.unbound.is_none()
    }

    /// The run, for a message: its identifier and the input that holds it.
    fn named(&self) -> String {
        format!("{} in {}", self.id, self.input)
    }
}

/// Why a result naming this executable and revision is not about the
/// analysed build (§8.1); `None` when it is.
fn unbound(executable: &str, revision: Option<&str>, ev: Option<&Evidence>) -> Option<String> {
    let Some(ev) = ev else { return Some("no evidence was given to bind it to".into()) };
    if !is_sha256(executable) {
        return Some(format!("its executable digest {:?} is not a SHA-256", brief(executable)));
    }
    let objects: Vec<&str> = ev.provenance.inputs.iter().filter(|i| i.role == "object").map(|i| i.sha256.as_str()).collect();
    if objects.is_empty() {
        return Some("the evidence records no analysed object".into());
    }
    if !objects.contains(&executable) {
        return Some(format!("its executable {} is not the analysed object ({})", short(executable), objects.iter().map(|o| short(o)).collect::<Vec<_>>().join(", ")));
    }
    let Some(theirs) = revision.map(str::trim).filter(|r| !r.is_empty()) else { return Some("it records no source revision".into()) };
    let Some(r) = &ev.provenance.source_revision else { return Some("the evidence records no source revision".into()) };
    let Some(id) = &r.id else { return Some("the evidence records no source revision".into()) };
    // A commit names its sources wherever it is. A Subversion revision is a
    // number in one repository, and a run records no repository: the
    // evidence itself does not take such a number alone for an identity.
    if r.vcs != Vcs::Git {
        return Some("the analysed sources are not at a Git commit, and a revision number alone names no repository".into());
    }
    match &r.state {
        SourceState::Clean => {}
        SourceState::Modified => return Some("the analysed sources differ from their revision".into()),
        SourceState::Unknown(why) => return Some(format!("the analysed sources' revision is not established ({why})")),
    }
    let ours = id.revision.as_str();
    // One side may record an abbreviated commit: a shared prefix of at
    // least seven hex digits names the same commit, as for Monarch. Two
    // full IDs are compared whole.
    let hex = |s: &str| s.bytes().all(|b| b.is_ascii_hexdigit());
    let shorter = ours.len().min(theirs.len());
    let abbreviated = (7..40).contains(&shorter) && hex(ours) && hex(theirs) && (ours.starts_with(theirs) || theirs.starts_with(ours));
    (ours != theirs && !abbreviated).then(|| format!("its source revision {} is not the analysed one ({ours})", brief(theirs)))
}

// ---- the result inputs, as written ----

/// The versions a run recorded: each ID once. Read through serde's own map,
/// an ID written twice would silently be the last one written.
#[derive(Default)]
struct Versions(BTreeMap<String, String>);

impl<'de> Deserialize<'de> for Versions {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = Versions;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a map from record IDs to SHA-256 digests")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Versions, A::Error> {
                let mut out = BTreeMap::new();
                while let Some((id, digest)) = map.next_entry::<String, String>()? {
                    if out.insert(id.clone(), digest).is_some() {
                        return Err(serde::de::Error::custom(format!("{id} is written twice")));
                    }
                }
                Ok(Versions(out))
            }
        }
        d.deserialize_map(V)
    }
}

impl Versions {
    /// Each a SHA-256.
    fn checked(self, what: &str) -> Result<BTreeMap<String, String>, String> {
        match self.0.iter().find(|(_, v)| !is_sha256(v)) {
            Some((k, v)) => Err(format!("{what}: {k} = {:?} is not a SHA-256 digest", brief(v))),
            None => Ok(self.0),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: String,
    run_id: String,
    junit_sha256: String,
    executable_sha256: String,
    #[serde(default)]
    revision: Option<String>,
    #[serde(default)]
    attempts: Option<History>,
    #[serde(default)]
    procedure_versions: Versions,
    #[serde(default)]
    case_versions: Versions,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    schema: String,
    run_id: String,
    #[serde(default)]
    attempts: Option<History>,
    #[serde(default)]
    procedure_versions: Versions,
    #[serde(default)]
    case_versions: Versions,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Build {
    executable_sha256: String,
    #[serde(default)]
    revision: Option<String>,
    /// Why the run that wrote it can be credited with nothing (`butterfly
    /// collect`'s `credit.withheld`): a result of it is then bound to no
    /// build, whatever evidence it is read beside (review of d099efa,
    /// P1-B).
    #[serde(default)]
    withheld: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    #[serde(default)]
    build: Option<Build>,
    /// The run the record is of: the header's, when it is given.
    #[serde(default)]
    run: Option<String>,
    #[serde(default)]
    attempt: Option<u32>,
    test: String,
    outcome: String,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    cases: Option<Vec<String>>,
    #[serde(default)]
    disposition: Option<Disposition>,
}

/// A run's identifier: a name, which every execution decided from the run
/// then carries.
fn identifier(run_id: &str) -> Result<(), String> {
    if run_id.trim().is_empty() {
        Err("its run_id is empty".into())
    } else if run_id.chars().nth(LONGEST).is_some() {
        Err(format!("its run_id is longer than {LONGEST} characters"))
    } else {
        Ok(())
    }
}

/// JSON as an editor may have saved it: a byte-order mark is not content.
fn unmarked(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

/// What a results file says of one test, as it is read.
#[derive(Default)]
struct Told {
    /// Each attempt and outcome once, with what was first said of it.
    attempts: BTreeMap<(u32, Verdict), (Option<String>, Option<Disposition>)>,
    cases: Option<BTreeSet<String>>,
    /// The builds its records name, as indices into the file's.
    builds: BTreeSet<usize>,
    records: usize,
}

/// A `butterfly-results/1` file as one run.
fn generic_run(input: &str, text: &str, ev: Option<&Evidence>) -> Result<Run, String> {
    let mut lines = unmarked(text).lines().enumerate().filter(|(_, l)| !l.trim().is_empty());
    let (_, first) = lines.next().ok_or("it is empty")?;
    let header: Header = serde_json::from_str(first).map_err(|e| format!("line 1 is not a {RESULTS_SCHEMA} header: {e}"))?;
    if header.schema != RESULTS_SCHEMA {
        return Err(format!("its schema is {:?}, not {RESULTS_SCHEMA}", brief(&header.schema)));
    }
    identifier(&header.run_id)?;
    let procedure_versions = header.procedure_versions.checked("procedure_versions")?;
    let case_versions = header.case_versions.checked("case_versions")?;

    // every build the file names, each compared with the evidence once
    let mut builds: BTreeMap<(String, Option<String>, Vec<String>), usize> = BTreeMap::new();
    let mut why_unbound: Vec<Option<String>> = Vec::new();
    let mut told: BTreeMap<String, Told> = BTreeMap::new();
    for (n, l) in lines {
        let at = n + 1;
        let rec: Line = serde_json::from_str(l).map_err(|e| {
            let e = e.to_string();
            // draft 3 of the design had these on each record
            if e.contains("procedure_sha256") || e.contains("case_sha256") {
                format!("line {at}: versions are recorded once for the run, as `procedure_versions` and `case_versions` in the header line, and not on a record")
            } else {
                format!("line {at} is not a result record: {e}")
            }
        })?;
        let build = rec.build.ok_or_else(|| format!("line {at} carries no build, so which build it is a result of is not recorded"))?;
        if let Some(run) = rec.run.as_deref().filter(|r| *r != header.run_id) {
            return Err(format!("line {at} is a record of run {:?}, in the file of run {:?}", brief(run), brief(&header.run_id)));
        }
        if let Some(Err(e)) = rec.disposition.as_ref().map(Disposition::check) {
            return Err(format!("line {at}: a disposition gives its explanation, its reviewer and its date ({e})"));
        }
        let verdict = match rec.outcome.as_str() {
            "pass" => Verdict::Pass,
            "fail" | "error" => Verdict::Fail,
            "skip" => Verdict::Skip,
            other => return Err(format!("line {at}: outcome {:?} is not one of pass, fail, error, skip", brief(other))),
        };
        let index = rec.attempt.unwrap_or(1);
        if index == 0 {
            return Err(format!("line {at}: attempts are numbered from 1"));
        }
        if rec.test.trim().is_empty() {
            return Err(format!("line {at} names no test"));
        }
        let message = match (rec.outcome.as_str(), rec.message.as_deref().map(brief)) {
            ("error", Some(m)) => Some(format!("error: {m}")),
            ("error", None) => Some("error".to_string()),
            (_, m) => m,
        };
        let key = (build.executable_sha256, build.revision, build.withheld);
        let build = match builds.get(&key) {
            Some(&i) => i,
            None => {
                why_unbound.push(match key.2.is_empty() {
                    true => unbound(&key.0, key.1.as_deref(), ev),
                    false => Some(format!("the run that wrote it is credited with nothing: {}", key.2.join("; "))),
                });
                builds.insert(key, why_unbound.len() - 1);
                why_unbound.len() - 1
            }
        };
        let t = told.entry(rec.test).or_default();
        t.records += 1;
        t.builds.insert(build);
        // the same attempt said twice the same way is said once
        t.attempts.entry((index, verdict)).or_insert((message, rec.disposition));
        if let Some(named) = rec.cases {
            t.cases.get_or_insert_with(BTreeSet::new).extend(named);
        }
    }

    let mut reported: BTreeMap<String, Reported> = BTreeMap::new();
    for (test, t) in told {
        let last = t.attempts.keys().map(|(i, _)| *i).max().unwrap_or(1);
        // the explanation of the attempt that decides, where it failed
        let disposition = t.attempts.get(&(last, Verdict::Fail)).and_then(|(_, d)| d.clone());
        let attempts = t.attempts.into_iter().map(|((index, verdict), (message, _))| Attempt { index, verdict, message }).collect();
        // Records of one build are that build's, and the analysed build is
        // one however its commit is written. Records of the analysed build
        // and of another are not one test's history: a conflict, since the
        // run then reports the test for this build. Records of other
        // builds only are not this build's at all.
        let reasons: Vec<&Option<String>> = t.builds.iter().map(|&b| &why_unbound[b]).collect();
        let (unbound, conflict) = match reasons.as_slice() {
            all if all.iter().all(|r| r.is_none()) => (None, None),
            some if some.iter().any(|r| r.is_none()) => (None, Some("its records name more than one build".to_string())),
            [one] => ((*one).clone(), None),
            _ => (Some("its records name more than one build, none of them the analysed one".to_string()), None),
        };
        reported.insert(test, Reported { attempts, cases: t.cases.map(|c| c.into_iter().collect()), requirements: None, disposition, conflict, repeats: t.records, unbound });
    }
    let unbound_tests = reported.values().filter(|r| r.unbound.is_some()).count();
    // a file none of whose results is this build's is not a run of it
    let whole = if reported.is_empty() {
        Some("it holds no result, and so names no build".to_string())
    } else if unbound_tests == reported.len() {
        Some(reported.values().filter_map(|r| r.unbound.as_deref()).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>().join("; "))
    } else {
        None
    };
    Ok(Run {
        adapter: "generic",
        id: header.run_id,
        input: input.to_string(),
        sha256: sha(text.as_bytes()),
        manifest: None,
        unbound: whole,
        attempts: header.attempts.unwrap_or(History::FinalOnly),
        tests: reported.len(),
        unbound_tests,
        contradiction: None,
        procedure_versions,
        case_versions,
        also_read: Vec::new(),
        reported,
    })
}

/// Why a named result input gave no text.
enum Unread {
    /// It is not there: evidence not yet supplied.
    Missing,
    /// It is there, and cannot be read.
    Broken,
}

/// A JUnit report as one run, bound by its manifest when it has one that
/// names it.
fn junit_run(input: &str, xml: &str, manifest: Option<(&str, Result<String, Unread>)>, ev: Option<&Evidence>, findings: &mut Vec<Finding>) -> Result<Run, String> {
    let report = crate::junit::parse(xml)?;
    // A report that contradicts itself is read for what its test cases state
    // of themselves, and gives no pass to one that states nothing: said once
    // here, and for each such test where its execution is decided.
    if let Some(why) = &report.contradiction {
        findings.push(
            Finding::error("TR-I-12", format!("[trace.results] junit: {input} contradicts itself, so no test case of it that states no outcome is read as having passed: {why}"))
                .in_file(input),
        );
    }
    let mut reported = report.tests;
    let digest = sha(xml.as_bytes());
    let mut run = Run {
        adapter: "junit",
        id: format!("unidentified ({})", short(&digest)),
        input: input.to_string(),
        sha256: digest.clone(),
        manifest: None,
        unbound: None,
        attempts: History::FinalOnly,
        tests: reported.len(),
        unbound_tests: 0,
        contradiction: report.contradiction,
        procedure_versions: BTreeMap::new(),
        case_versions: BTreeMap::new(),
        also_read: Vec::new(),
        reported: BTreeMap::new(),
    };
    match manifest {
        None => run.unbound = Some("it has no run manifest, and JUnit XML does not say which build it ran".into()),
        // said once already, where it was read
        Some((_, Err(Unread::Missing))) => run.unbound = Some("its run manifest is not there".into()),
        Some((_, Err(Unread::Broken))) => run.unbound = Some("its run manifest cannot be read".into()),
        Some((path, Ok(text))) => {
            run.manifest = Some(FileDigest { path: path.to_string(), sha256: sha(text.as_bytes()) });
            let parsed = serde_json::from_str::<Manifest>(unmarked(&text)).map_err(|e| e.to_string()).and_then(|m| {
                if m.schema != RUN_SCHEMA {
                    return Err(format!("its schema is {:?}, not {RUN_SCHEMA}", brief(&m.schema)));
                }
                identifier(&m.run_id)?;
                let procedures = m.procedure_versions.checked("procedure_versions")?;
                let cases = m.case_versions.checked("case_versions")?;
                Ok((m.run_id, m.junit_sha256, m.executable_sha256, m.revision, m.attempts, procedures, cases))
            });
            match parsed {
                Err(e) => {
                    findings.push(Finding::error("TR-I-12", format!("[trace.results] junit: {path} is not a {RUN_SCHEMA} run manifest: {e}")).in_file(path));
                    run.unbound = Some("its run manifest cannot be read".into());
                }
                Ok((id, of, executable, revision, attempts, procedures, cases)) => {
                    run.id = id;
                    run.unbound = if of != digest {
                        Some(format!("its run manifest is for another report ({}, and this one is {})", short(&brief(&of)), short(&digest)))
                    } else {
                        unbound(&executable, revision.as_deref(), ev)
                    };
                    // a missing value is read as the least it could mean
                    run.attempts = attempts.unwrap_or(History::FinalOnly);
                    run.procedure_versions = procedures;
                    run.case_versions = cases;
                }
            }
        }
    }
    // A test reported more than once is its attempts only in a run that
    // says it reports every attempt: otherwise two results share a name.
    if run.attempts != History::All {
        for r in reported.values_mut().filter(|r| r.repeats > 1 && r.conflict.is_none()) {
            r.conflict = Some(format!("it is reported {} times, in a run that does not say it reports every attempt", r.repeats));
        }
    }
    run.reported = reported;
    Ok(run)
}

/// The Monarch results the evidence holds, as one run.
fn monarch_run(ev: &Evidence) -> Option<Run> {
    let tr = ev.test_results.as_ref()?;
    // the roles ingest and the evidence's own check bind Monarch's executable
    // to: an analysed object, or the instrumented binary a coverage run's
    // coverage is exported from
    let objects: Vec<&butterfly_model::InputArtifact> = ev.provenance.inputs.iter().filter(|i| monarch::BINDS_EXECUTABLE.contains(&i.role.as_str())).collect();
    // decided here from the evidence, not taken from what it says of itself
    let binding = monarch::Binding::of(tr, &objects, ev.provenance.source_revision.as_ref());
    let say = |what: &str, b: &monarch::Bound| match b {
        monarch::Bound::Matches => None,
        monarch::Bound::Differs { butterfly, monarch } => Some(format!("its {what} {} is not the analysed one ({})", short(monarch), short(butterfly))),
        monarch::Bound::Unknown { reason } => Some(format!("its {what} cannot be compared ({reason})")),
    };
    let why: Vec<String> = [say("executable", &binding.executable), say("source revision", &binding.revision)].into_iter().flatten().collect();
    let mut reported: BTreeMap<String, Reported> = BTreeMap::new();
    for t in &tr.tests {
        let r = reported.entry(t.id.clone()).or_default();
        r.repeats += 1;
        let (verdict, message) = match t.status {
            monarch::TestStatus::Pass => (Verdict::Pass, None),
            other => (Verdict::Fail, Some(t.message.as_ref().map_or_else(|| other.as_str().to_string(), |m| format!("{}: {}", other.as_str(), brief(m))))),
        };
        r.attempts.push(Attempt { index: 1, verdict, message });
        if !t.test_cases.is_empty() {
            r.cases = Some(t.test_cases.clone());
        }
        r.requirements = Some(t.requirements.clone());
        // a disposition Monarch would refuse is not one it wrote
        r.disposition = t.disposition.as_ref().filter(|d| d.check().is_ok()).map(|d| Disposition {
            explanation: d.explanation.clone(),
            reviewer: d.reviewer.clone(),
            date: d.date.clone(),
            problem_report: d.problem_report.clone(),
        });
    }
    for id in &tr.not_executed {
        let r = reported.entry(id.clone()).or_default();
        r.repeats += 1;
        r.attempts.push(Attempt { index: 1, verdict: Verdict::Skip, message: Some("registered, and not executed".into()) });
    }
    for r in reported.values_mut().filter(|r| r.repeats > 1) {
        r.conflict = Some(format!("the run reports it {} times", r.repeats));
    }
    Some(Run {
        adapter: "monarch",
        id: tr.sha256.clone(),
        input: tr.path.clone(),
        sha256: tr.sha256.clone(),
        manifest: None,
        unbound: (!why.is_empty()).then(|| why.join(", and ")),
        // Monarch reports one verdict a test, and no attempts
        attempts: History::FinalOnly,
        tests: reported.len(),
        unbound_tests: 0,
        contradiction: None,
        procedure_versions: BTreeMap::new(),
        case_versions: BTreeMap::new(),
        also_read: tr.inputs.iter().map(|i| (i.path.clone(), i.sha256.clone())).collect(),
        reported,
    })
}

/// Every result input, read.
struct Loaded {
    runs: Vec<Run>,
    findings: Vec<Finding>,
    /// Per adapter: why an input of its gave no results.
    refused: BTreeMap<&'static str, Vec<String>>,
}

/// A result input named by `[trace.results]`, as text.
/// - One that is not there is evidence not yet supplied (§6.3): `TR-I-09`,
///   a warning under `development` and an error under `release`.
/// - One that is there and cannot be read is `TR-I-12`, an error.
fn read(cfg: &Config, limits: &Limits, profile: Profile, what: &str, rel: &str, findings: &mut Vec<Finding>) -> Result<String, (Unread, String)> {
    let path = cfg.root.join(rel);
    limits::read_bounded_string(&path, limits::Kind::Auxiliary, limits).map_err(|e| {
        // only a path that surely does not exist is a missing input
        if matches!(path.try_exists(), Ok(false)) {
            let f = Finding::error("TR-I-09", format!("[trace.results] {what}: {rel} is not there, so the results it was meant to bring in are absent")).in_file(rel);
            findings.push(Finding { severity: if profile == Profile::Release { Severity::Error } else { Severity::Warning }, ..f });
            (Unread::Missing, format!("{rel} is not there"))
        } else {
            findings.push(Finding::error("TR-I-12", format!("[trace.results] {what}: {rel} cannot be read, so the results it was meant to bring in are absent: {e}")).in_file(rel));
            (Unread::Broken, format!("{rel}: {e}"))
        }
    })
}

fn load(cfg: &Config, profile: Profile, ev: Option<&Evidence>) -> Loaded {
    let limits = Limits::from_env();
    let mut out = Loaded { runs: Vec::new(), findings: Vec::new(), refused: BTreeMap::new() };
    if let Some(run) = ev.and_then(monarch_run) {
        out.runs.push(run);
    }
    for j in &cfg.results.junit {
        let report = read(cfg, &limits, profile, "junit", &j.report, &mut out.findings);
        // the manifest is read whether or not the report is
        let manifest = j.manifest.as_deref().map(|m| (m, read(cfg, &limits, profile, "junit", m, &mut out.findings).map_err(|(why, _)| why)));
        let run = report.map_err(|(_, said)| said).and_then(|xml| {
            junit_run(&j.report, &xml, manifest, ev, &mut out.findings).map_err(|e| {
                out.findings.push(Finding::error("TR-I-12", format!("[trace.results] junit: {} is not read as a JUnit report: {e}", j.report)).in_file(&j.report));
                format!("{}: {e}", j.report)
            })
        });
        match run {
            Ok(run) => out.runs.push(run),
            Err(said) => out.refused.entry("junit").or_default().push(said),
        }
    }
    for g in &cfg.results.generic {
        let run = read(cfg, &limits, profile, "generic", g, &mut out.findings).map_err(|(_, said)| said).and_then(|text| {
            generic_run(g, &text, ev).map_err(|e| {
                out.findings.push(Finding::error("TR-I-12", format!("[trace.results] generic: {g} is not read as {RESULTS_SCHEMA}: {e}")).in_file(g));
                format!("{g}: {e}")
            })
        });
        match run {
            Ok(run) => out.runs.push(run),
            Err(said) => out.refused.entry("generic").or_default().push(said),
        }
    }
    // results that are not this build's count for nothing, and say so
    for run in &out.runs {
        let message = if run.unbound_tests > 0 {
            let whys: BTreeSet<&str> = run.reported.values().filter_map(|r| r.unbound.as_deref()).collect();
            Some(format!(
                "{} of the {} tests in {} results {} are not bound to the analysed build: {}",
                run.unbound_tests,
                run.reported.len(),
                run.adapter,
                run.input,
                whys.into_iter().collect::<Vec<_>>().join("; ")
            ))
        } else {
            run.unbound.as_ref().map(|why| format!("{} results {} are not bound to the analysed build: {why}", run.adapter, run.input))
        };
        if let Some(message) = message {
            let f = Finding::error("TR-R-02", format!("{message}. They are not checked, and give no credit")).in_file(&run.input);
            out.findings.push(Finding { severity: if profile == Profile::Release { Severity::Error } else { Severity::Warning }, ..f });
        }
    }
    out
}

/// The files `[trace.results]` and an implicit procedure name, by digest, as
/// they are now: what a sidecar's result binding is compared with (§9.2).
pub fn inputs(cfg: &Config) -> Vec<FileDigest> {
    let limits = Limits::from_env();
    let mut names: Vec<&str> = Vec::new();
    for j in &cfg.results.junit {
        names.push(&j.report);
        names.extend(j.manifest.as_deref());
    }
    names.extend(cfg.results.generic.iter().map(String::as_str));
    names.extend(cfg.implicit.as_ref().map(|i| i.script.as_str()));
    names
        .into_iter()
        .map(|rel| FileDigest {
            path: rel.to_string(),
            sha256: match limits::read_bounded(&cfg.root.join(rel), limits::Kind::Auxiliary, &limits) {
                Ok(bytes) => sha(&bytes),
                Err(e) => format!("unread: {e}"),
            },
        })
        .collect()
}

// ---- what each declared execution came to (§8.3) ----

/// How one declared execution ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Ended {
    Pass,
    PassAfterRetry,
    Fail,
    Flaky,
    Conflict,
    NotRun,
    NotChecked,
}

impl Ended {
    pub fn name(self) -> &'static str {
        match self {
            Ended::Pass => "pass",
            Ended::PassAfterRetry => "pass after a retry",
            Ended::Fail => "fail",
            Ended::Flaky => "flaky",
            Ended::Conflict => "conflict",
            Ended::NotRun => "not run",
            Ended::NotChecked => "not checked",
        }
    }
}

/// What an execution gives its procedure, once its run's build and the
/// versions it ran are taken into account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Credit {
    /// It passed, in a run of this build, of the versions that stand.
    Credited,
    /// It failed, and a waiver the profile accepts covers every case of it.
    Waived,
    /// What would establish it was not given or not recorded.
    NotChecked,
    Gap,
}

/// One `executes` entry of an active procedure, with what its test came to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Execution {
    pub procedure: String,
    pub adapter: String,
    pub test: String,
    pub cases: Vec<String>,
    pub ended: Ended,
    pub reason: String,
    /// The run it was decided from, and the input that holds it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub attempts: Vec<Attempt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disposition: Option<Disposition>,
    /// The cases a waiver covers, each with the waiver's ID (§8.3).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub waived: BTreeMap<String, String>,
    /// The cases of this failed execution a waiver names, each with the
    /// waiver's ID, where it has no effect because the profile does not
    /// accept waivers.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub waivers_not_accepted: BTreeMap<String, String>,
    /// What stands between this execution and credit even where its test
    /// passed: a version the run did not record, or records another of.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub currency: Vec<String>,
    /// What it gives its procedure.
    pub credit: Credit,
    /// Why a test that passed gives its procedure no credit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub no_credit: Option<String>,
    #[serde(skip)]
    line: usize,
    #[serde(skip)]
    file: String,
    /// The run it was decided from, among those read.
    #[serde(skip)]
    source: Option<usize>,
    /// What the run recorded of the versions: for the procedure under `""`,
    /// and per case. Held by every execution decided from a run.
    #[serde(skip)]
    versions: BTreeMap<String, State>,
    /// Per case, and for the procedure under `""`: where it stands.
    #[serde(skip)]
    states: BTreeMap<String, State>,
}

/// Where an execution stands for one obligation, least bad first.
#[derive(Debug, Clone, PartialEq, Eq)]
enum State {
    Pass,
    /// Failed, and waived by this waiver.
    Waived(String),
    NotChecked(String),
    Gap(String),
}

fn rank(s: &State) -> u8 {
    match s {
        State::Pass => 0,
        State::Waived(_) => 1,
        State::NotChecked(_) => 2,
        State::Gap(_) => 3,
    }
}

fn why(s: &State) -> &str {
    match s {
        State::Pass => "",
        State::Waived(w) | State::NotChecked(w) | State::Gap(w) => w,
    }
}

/// The worst of `states`, with every reason given for it, each once.
fn worst(states: &[State]) -> State {
    let top = states.iter().map(rank).max().unwrap_or(0);
    let mut whys: Vec<&str> = Vec::new();
    for s in states.iter().filter(|s| rank(s) == top) {
        if !whys.contains(&why(s)) {
            whys.push(why(s));
        }
    }
    match top {
        0 => State::Pass,
        1 => State::Waived(whys.join(", ")),
        2 => State::NotChecked(whys.join("; ")),
        _ => State::Gap(whys.join("; ")),
    }
}

/// How the reason begins for a test reported with an outcome its adapter
/// does not read.
const UNREAD: &str = "its outcome is not one this reads";

/// A test that is not taken to have run, said: one the run skipped or does
/// not hold was not run; one whose outcome is not read may have been.
fn not_run(reason: &str) -> String {
    if reason.starts_with(UNREAD) {
        format!("is not taken to have run: {reason}")
    } else {
        format!("was not run: {reason}")
    }
}

/// What the attempts a run reports of a test come to (§8.3's table).
///
/// `withheld` is why the run's input gives no pass to a test that states
/// nothing of its outcome, where that is so (a JUnit report that
/// contradicts itself): the reason of an attempt it left unread.
fn ended(retries: Retries, history: History, r: &Reported, withheld: Option<&str>) -> (Ended, String) {
    if let Some(why) = &r.conflict {
        return (Ended::Conflict, why.clone());
    }
    let mut by_index: BTreeMap<u32, BTreeSet<Verdict>> = BTreeMap::new();
    for a in &r.attempts {
        by_index.entry(a.index).or_default().insert(a.verdict);
    }
    if let Some((i, _)) = by_index.iter().find(|(_, v)| v.len() > 1) {
        return (Ended::Conflict, format!("attempt {i} is reported with more than one outcome"));
    }
    let attempts: Vec<(u32, Verdict)> = by_index.iter().filter_map(|(i, v)| v.iter().next().map(|v| (*i, *v))).collect();
    let Some(&(last, verdict)) = attempts.last() else { return (Ended::NotRun, "the run reports no attempt of it".into()) };
    // A run that allowed no retry holds one attempt of each test, the
    // first. Anything else is a retry it says did not happen.
    if history == History::NoneAllowed && (attempts.len() > 1 || last != 1) {
        return (
            Ended::Conflict,
            if attempts.len() > 1 {
                format!("the run says no retries were allowed, and reports {} attempts", attempts.len())
            } else {
                format!("the run says no retries were allowed, and reports attempt {last}")
            },
        );
    }
    let message = r.attempts.iter().rev().find(|a| a.index == last).and_then(|a| a.message.clone());
    match verdict {
        Verdict::Skip => return (Ended::NotRun, message.map_or_else(|| "skipped".to_string(), |m| format!("skipped: {m}"))),
        Verdict::Unread => {
            let why = message.or_else(|| withheld.map(|report| format!("it shows none; {report}")));
            return (Ended::NotRun, why.map_or_else(|| UNREAD.to_string(), |m| format!("{UNREAD} ({m})")));
        }
        Verdict::Fail => return (Ended::Fail, message.map_or_else(|| "failed".to_string(), |m| format!("failed: {m}"))),
        Verdict::Pass => {}
    }
    // The last attempt passed. Every earlier one that did not is said by
    // what it came to: one that failed, one that was skipped, and one whose
    // outcome is not read are each an attempt that did not pass.
    let earlier = |v: Verdict| -> Option<String> {
        let on: Vec<String> = attempts.iter().filter(|(i, w)| *i != last && *w == v).map(|(i, _)| i.to_string()).collect();
        match on.as_slice() {
            [] => None,
            [one] => Some(format!("attempt {one}")),
            many => Some(format!("attempts {}", many.join(", "))),
        }
    };
    let (failed, skipped, unread) = (earlier(Verdict::Fail), earlier(Verdict::Skip), earlier(Verdict::Unread));
    let did_not_pass = failed.is_some() || skipped.is_some() || unread.is_some();
    // every attempt is known when the run reports them all, from the first
    // one on with none missing, or allowed no retry
    let complete = match history {
        History::NoneAllowed => true,
        History::All => attempts.iter().map(|(i, _)| *i).eq(1..=last),
        History::FinalOnly => false,
    };
    match retries {
        // every attempt must have passed: one that is known not to have is
        // a gap, whatever else the run reports
        Retries::All if did_not_pass => {
            let said: Vec<String> = [
                failed.map(|on| format!("failed on {on}")),
                skipped.map(|on| format!("was skipped on {on}")),
                unread.map(|on| format!("had an outcome this does not read on {on}")),
            ]
            .into_iter()
            .flatten()
            .collect();
            (Ended::Flaky, format!("{}, and passed on attempt {last}", said.join(", ")))
        }
        Retries::All if complete => (Ended::Pass, "passed".into()),
        Retries::All => (Ended::NotChecked, "attempt history not recorded".into()),
        // the last attempt decides, and the others stay listed
        Retries::Last if did_not_pass => {
            let said: Vec<String> = [
                failed.map(|on| format!("failing on {on}")),
                skipped.map(|on| format!("being skipped on {on}")),
                unread.map(|on| format!("an outcome this does not read on {on}")),
            ]
            .into_iter()
            .flatten()
            .collect();
            (Ended::PassAfterRetry, format!("passed on attempt {last}, after {}", said.join(" and ")))
        }
        Retries::Last => (Ended::Pass, "passed".into()),
    }
}

/// The results, decided: what `O-TC-RUN` and `O-TP-RUN` come to, and
/// everything found on the way.
#[derive(Debug, Clone, Default)]
pub struct Decided {
    pub runs: Vec<Run>,
    pub executions: Vec<Execution>,
    pub findings: Vec<Finding>,
    cases: BTreeMap<String, (Outcome, String)>,
    procedures: BTreeMap<String, (Outcome, String)>,
}

impl Decided {
    /// The outcome of a result-based obligation for one item.
    pub fn outcome(&self, o: Obligation, item: &str) -> Option<(Outcome, String)> {
        match o {
            Obligation::TcRun => self.cases.get(item).cloned(),
            Obligation::TpRun => self.procedures.get(item).cloned(),
            _ => None,
        }
    }
}

/// A case's executions, each named with where it stands, and the
/// procedures they are of.
type Standing<'a> = (Vec<(String, &'a State)>, BTreeSet<&'a str>);

/// One outcome from where each execution stands: the worst decides. A gap
/// names the executions that are one; what is not checked gives each
/// reason once.
fn combine(states: &[(String, &State)], passed: String) -> (Outcome, String) {
    let gaps: Vec<String> = states.iter().filter(|(_, s)| matches!(s, State::Gap(_))).map(|(what, s)| format!("{what} {}", why(s))).collect();
    if !gaps.is_empty() {
        return (Outcome::Gap, gaps.join("; "));
    }
    let unchecked: BTreeSet<&str> = states.iter().filter(|(_, s)| matches!(s, State::NotChecked(_))).map(|(_, s)| why(s)).collect();
    if !unchecked.is_empty() {
        return (Outcome::NotChecked, unchecked.into_iter().collect::<Vec<_>>().join("; "));
    }
    let waivers: BTreeSet<&str> = states.iter().filter(|(_, s)| matches!(s, State::Waived(_))).flat_map(|(_, s)| why(s).split(", ")).collect();
    if !waivers.is_empty() {
        return (Outcome::Declared, format!("waived: {}", waivers.into_iter().collect::<Vec<_>>().join(", ")));
    }
    (Outcome::Satisfied, passed)
}

/// The version of `what` when `run` was made, against what it is today.
fn current(run: &Run, recorded: Option<&String>, today: Option<&str>, what: &str, kind: &str) -> State {
    match (recorded, today) {
        (_, None) => State::NotChecked(format!("the version of {what} cannot be taken")),
        (None, _) => State::NotChecked(format!("{kind} version at run time not recorded")),
        (Some(then), Some(now)) if then == now => State::Pass,
        (Some(then), Some(now)) => State::Gap(format!("stale result: {what} is not the version run {} ran ({} then, {} now)", run.id, short(then), short(now))),
    }
}

/// The procedure's version when `run` was made, against today's.
///
/// A run records it in its manifest or header. A Monarch run records the
/// files it read instead, and so an implicit procedure's script: enough to
/// show the script has changed since, and not to show what the procedure
/// declared of it then, which is the rest of its version.
fn procedure_version(run: &Run, p: Option<&Record>, id: &str) -> State {
    let today = p.and_then(|p| p.version.as_deref());
    let recorded = run.procedure_versions.get(id);
    if recorded.is_none() {
        if let Some(imp) = p.and_then(|p| p.implicit.as_ref()) {
            let read = run.also_read.iter().find(|(path, _)| same_path(path, &imp.script));
            if let (Some((_, then)), Some(now)) = (read, imp.sha256.as_deref()) {
                if then != now {
                    return State::Gap(format!("stale result: {} is not the script run {} ran ({} then, {} now)", imp.script, run.id, short(then), short(now)));
                }
            }
        }
    }
    current(run, recorded, today, id, "procedure")
}

/// Decide the result-based obligations of `set` from the results the
/// configuration names and those the evidence holds (§8).
pub fn decide(cfg: &Config, profile: Profile, set: &Set, ev: Option<&Evidence>) -> Decided {
    let loaded = load(cfg, profile, ev);
    let mut out = Decided { findings: loaded.findings, ..Decided::default() };
    let runs = loaded.runs;
    let accept_waivers = cfg.profile_settings(profile).accept_waivers;
    let active = |r: &&Record| r.class == Class::Active && r.kind == Some(Kind::TestProcedure);
    // Each case an active procedure implements. An execution of a case its
    // procedure does not implement is TR-L-07 and runs nothing for that
    // case, as O-TC-RUN's declared executions say (obligations.rs): it
    // counts neither for nor against the case.
    let implements: BTreeSet<(&str, &str)> = set.records.iter().filter(active).flat_map(|p| p.implements.iter().map(move |i| (p.id.as_str(), i.id.as_str()))).collect();

    // ---- each declared execution, against the runs ----
    // an entry that names no test is owed a run all the same: (procedure, cases)
    let mut nameless: Vec<(&str, Vec<&str>)> = Vec::new();
    for p in set.records.iter().filter(active) {
        for e in &p.executes {
            let (Some(adapter), Some(test)) = (&e.adapter, &e.test) else {
                nameless.push((p.id.as_str(), e.cases.iter().map(|c| c.id.as_str()).collect()));
                continue;
            };
            let cases: Vec<String> = e.cases.iter().map(|c| c.id.clone()).collect();
            let mut x = Execution {
                procedure: p.id.clone(),
                adapter: adapter.clone(),
                test: test.clone(),
                cases,
                ended: Ended::NotChecked,
                reason: String::new(),
                run: None,
                input: None,
                attempts: Vec::new(),
                disposition: None,
                waived: BTreeMap::new(),
                waivers_not_accepted: BTreeMap::new(),
                currency: Vec::new(),
                credit: Credit::NotChecked,
                no_credit: None,
                line: e.line,
                file: p.file.clone(),
                source: None,
                versions: BTreeMap::new(),
                states: BTreeMap::new(),
            };
            let of_adapter: Vec<(usize, &Run)> = runs.iter().enumerate().filter(|(_, r)| r.adapter == adapter.as_str()).collect();
            let holding: Vec<(usize, &Run, &Reported)> = of_adapter.iter().filter_map(|(i, r)| r.reported.get(test).map(|rep| (*i, *r, rep))).collect();
            let bound: Vec<&(usize, &Run, &Reported)> = holding.iter().filter(|(_, r, rep)| r.unbound_for(rep).is_none()).collect();
            // an input of this adapter that gave no results may be the one
            // that held the test
            let refused = loaded.refused.get(adapter.as_str()).map(|why| format!("its results could not be read ({})", why.join("; ")));
            match (of_adapter.is_empty(), bound.as_slice()) {
                (true, _) => x.reason = refused.unwrap_or_else(|| "no results given".to_string()),
                (_, [(index, run, rep)]) => {
                    (x.ended, x.reason) = ended(cfg.retries, run.attempts, rep, run.contradiction.as_deref());
                    x.run = Some(run.id.clone());
                    x.input = Some(run.input.clone());
                    x.source = Some(*index);
                    x.attempts = rep.attempts.clone();
                    x.disposition = rep.disposition.clone();
                    // What this run recorded of the versions, and what the
                    // result itself says it exercised.
                    x.versions.insert(String::new(), procedure_version(run, Some(p), &p.id));
                    for c in &x.cases {
                        let today = set.get(c).and_then(|c| c.version.as_deref());
                        let mut s = current(run, run.case_versions.get(c), today, c, "case");
                        if let Some(named) = rep.cases.as_ref().filter(|n| !n.contains(c)) {
                            s = worst(&[
                                s,
                                State::Gap(format!(
                                    "names {} as the cases it exercised, and not {c}",
                                    if named.is_empty() { "none".to_string() } else { brief(&named.join(", ")) }
                                )),
                            ]);
                        }
                        x.versions.insert(c.clone(), s);
                    }
                }
                (_, []) => match (holding.first(), refused) {
                    // reported, but not about this build
                    (Some((_, r, rep)), _) => x.reason = format!("its result is not bound to the analysed build: {}", r.unbound_for(rep).unwrap_or_default()),
                    (None, Some(refused)) => x.reason = refused,
                    (None, None) if of_adapter.iter().any(|(_, r)| r.bound()) => {
                        x.ended = Ended::NotRun;
                        x.reason = "absent from the run".to_string();
                    }
                    (None, None) => {
                        let whys: BTreeSet<&str> = of_adapter.iter().filter_map(|(_, r)| r.unbound.as_deref()).collect();
                        x.reason = format!("no result is bound to the analysed build: {}", whys.into_iter().collect::<Vec<_>>().join("; "));
                    }
                },
                (_, several) => {
                    x.ended = Ended::Conflict;
                    x.reason = format!(
                        "{} runs of this build report it ({}), so which is the one to credit is not established",
                        several.len(),
                        several.iter().map(|(_, r, _)| r.named()).collect::<Vec<_>>().join(", ")
                    );
                }
            }
            out.executions.push(x);
        }
    }

    // ---- waivers (§8.3) ----
    let mut by_test: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
    for (i, x) in out.executions.iter().enumerate() {
        by_test.entry((x.adapter.clone(), x.test.clone())).or_default().push(i);
    }
    for w in &set.waivers {
        // `TR-L-08` is a link between the register and the records: a case
        // the waiver's execution does not list, whatever the runs say.
        let declared: &[usize] = by_test.get(&(w.adapter.clone(), w.test.clone())).map_or(&[], Vec::as_slice);
        for c in &w.cases {
            if !declared.iter().any(|&i| out.executions[i].cases.contains(&c.id)) {
                let why = if declared.is_empty() { " (no active procedure declares that execution)" } else { "" };
                out.findings.push(
                    Finding::error("TR-L-08", format!("waiver {} names {}, which its execution {}:{} does not list{why}", w.id, c.id, w.adapter, w.test))
                        .on(&w.id)
                        .at(&w.file, c.line),
                );
            }
        }
        // It applies to that execution where it failed, in the run it names.
        let failed: Vec<usize> = declared.iter().copied().filter(|&i| out.executions[i].ended == Ended::Fail && out.executions[i].run.as_deref() == Some(w.run.as_str())).collect();
        if failed.is_empty() {
            if runs.iter().any(|r| r.adapter == w.adapter.as_str() && r.bound()) {
                out.findings.push(
                    Finding::warning("TR-R-07", format!("waiver {} waives nothing: no run of this build reports {}:{} as failed in run {}", w.id, w.adapter, w.test, w.run))
                        .on(&w.id)
                        .at(&w.file, w.line),
                );
            }
            continue;
        }
        for i in failed {
            let x = &mut out.executions[i];
            // a waiver the profile does not accept is said, on the cases it
            // names, to have no effect
            let into = if accept_waivers { &mut x.waived } else { &mut x.waivers_not_accepted };
            for c in w.cases.iter().filter(|c| x.cases.contains(&c.id)) {
                // two waivers of one case are both named, each once
                let ids = into.entry(c.id.clone()).or_default();
                if !ids.split(", ").any(|id| id == w.id) {
                    if !ids.is_empty() {
                        ids.push_str(", ");
                    }
                    ids.push_str(&w.id);
                }
            }
        }
    }

    // ---- where each execution stands, for its procedure and each case ----
    for x in out.executions.iter_mut() {
        let base = |case: Option<&str>| -> State {
            match x.ended {
                Ended::Pass | Ended::PassAfterRetry => State::Pass,
                Ended::NotChecked => State::NotChecked(x.reason.clone()),
                Ended::Flaky => State::Gap(format!("is flaky: {}", x.reason)),
                Ended::Conflict => State::Gap(format!("is in conflict: {}", x.reason)),
                Ended::NotRun => State::Gap(not_run(&x.reason)),
                Ended::Fail => {
                    // a waiver covers the cases it lists, and a procedure's
                    // execution only when it covers every case of it
                    let covering: BTreeSet<&str> = match case {
                        Some(c) => x.waived.get(c).into_iter().flat_map(|ids| ids.split(", ")).collect(),
                        None if x.cases.iter().all(|c| x.waived.contains_key(c)) => x.waived.values().flat_map(|ids| ids.split(", ")).collect(),
                        None => BTreeSet::new(),
                    };
                    if !covering.is_empty() {
                        State::Waived(covering.into_iter().collect::<Vec<_>>().join(", "))
                    } else {
                        // those that name this case, or for the procedure any
                        let ignored: BTreeSet<&str> = match case {
                            Some(c) => x.waivers_not_accepted.get(c).into_iter().flat_map(|ids| ids.split(", ")).collect(),
                            None => x.waivers_not_accepted.values().flat_map(|ids| ids.split(", ")).collect(),
                        };
                        if ignored.is_empty() {
                            State::Gap(x.reason.clone())
                        } else {
                            State::Gap(format!(
                                "{}; waiver {} has no effect: this profile does not set accept_waivers",
                                x.reason,
                                ignored.into_iter().collect::<Vec<_>>().join(", ")
                            ))
                        }
                    }
                }
            }
        };
        let stands = |case: Option<&str>| -> State {
            let b = base(case);
            // a failure is the gap to show; anything less gives way to a
            // result that is stale
            if matches!(b, State::Gap(_)) {
                return b;
            }
            // Only a result decided from a run can count, and that run's
            // word on the versions is then held for the procedure and for
            // each case. One that is not there is not a version that
            // stands.
            let version = |of: &str| x.versions.get(of).cloned().unwrap_or_else(|| State::NotChecked("the versions it ran are not established".to_string()));
            let mut all = vec![b];
            if x.source.is_some() {
                all.push(version(""));
                match case {
                    Some(c) => all.push(version(c)),
                    None => all.extend(x.cases.iter().map(|c| version(c))),
                }
            }
            worst(&all)
        };
        let mut states = BTreeMap::new();
        states.insert(String::new(), stands(None));
        for c in &x.cases {
            states.insert(c.clone(), stands(Some(c)));
        }
        x.currency = x.versions.values().filter(|s| **s != State::Pass).map(|s| why(s).to_string()).collect::<BTreeSet<_>>().into_iter().collect();
        let procedure = &states[""];
        x.credit = match procedure {
            State::Pass => Credit::Credited,
            State::Waived(_) => Credit::Waived,
            State::NotChecked(_) => Credit::NotChecked,
            State::Gap(_) => Credit::Gap,
        };
        x.no_credit = (matches!(x.ended, Ended::Pass | Ended::PassAfterRetry) && x.credit != Credit::Credited).then(|| why(procedure).to_string());
        x.states = states;
    }

    // ---- O-TP-RUN and O-TC-RUN ----
    let unnamed = State::Gap("names no test".to_string());
    for p in set.records.iter().filter(active) {
        let mine: Vec<&Execution> = out.executions.iter().filter(|x| x.procedure == p.id).collect();
        let mut states: Vec<(String, &State)> = mine.iter().map(|x| (format!("{}:{}", x.adapter, x.test), &x.states[""])).collect();
        states.extend(nameless.iter().filter(|(id, _)| *id == p.id).map(|_| ("an execution".to_string(), &unnamed)));
        if states.is_empty() {
            out.procedures.insert(p.id.clone(), (Outcome::Gap, "it declares no execution".to_string()));
            continue;
        }
        let runs_named: BTreeSet<&str> = mine.iter().filter_map(|x| x.run.as_deref()).collect();
        let retried = mine.iter().filter(|x| x.ended == Ended::PassAfterRetry).count();
        let passed = format!(
            "{} of {} executions passed in run {}{}",
            mine.len(),
            mine.len(),
            runs_named.into_iter().collect::<Vec<_>>().join(", "),
            if retried > 0 { format!("; {retried} after a retry") } else { String::new() }
        );
        out.procedures.insert(p.id.clone(), combine(&states, passed));
    }
    let mut by_case: BTreeMap<&str, Standing> = BTreeMap::new();
    for x in &out.executions {
        for c in x.cases.iter().filter(|c| implements.contains(&(x.procedure.as_str(), c.as_str()))) {
            let (states, procedures) = by_case.entry(c.as_str()).or_default();
            states.push((format!("{} {}:{}", x.procedure, x.adapter, x.test), &x.states[c.as_str()]));
            procedures.insert(x.procedure.as_str());
        }
    }
    // every entry of a procedure implementing the case counts, one that
    // names no test included
    for (procedure, cases) in &nameless {
        for c in cases.iter().filter(|c| implements.contains(&(*procedure, **c))) {
            by_case.entry(c).or_default().0.push((format!("{procedure}: an execution"), &unnamed));
        }
    }
    for (case, (states, procedures)) in by_case {
        out.cases.insert(case.to_string(), combine(&states, format!("passed in {}", procedures.into_iter().collect::<Vec<_>>().join(", "))));
    }

    // ---- what the results show, said once per execution ----
    for x in &out.executions {
        let what = format!("{}:{}", x.adapter, x.test);
        let at = |f: Finding| f.on(&x.procedure).at(&x.file, x.line);
        match x.ended {
            Ended::Fail => out.findings.push(at(match x.disposition.as_ref().filter(|d| d.problem_report.as_deref().is_some_and(|p| !p.trim().is_empty())) {
                Some(d) => Finding::warning(
                    "TR-R-01",
                    format!(
                        "{what} failed; explained under {} by {} on {}: {}. The execution stays failed",
                        d.problem_report.as_deref().unwrap_or_default(),
                        d.reviewer,
                        d.date,
                        d.explanation
                    ),
                ),
                None => Finding::warning("TR-R-01", format!("{what} failed, with no disposition that names a problem report (DO-178C 6.4.5.c): {}", x.reason)),
            })),
            Ended::Conflict => out.findings.push(at(Finding::warning("TR-R-04", format!("{what} is in conflict: {}", x.reason)))),
            Ended::Flaky | Ended::PassAfterRetry => out.findings.push(at(Finding::warning("TR-R-05", format!("{what} is flaky: {}", x.reason)))),
            Ended::NotRun => out.findings.push(at(Finding::warning("TR-R-06", format!("{what} {}", not_run(&x.reason))))),
            Ended::Pass | Ended::NotChecked => {}
        }
        for stale in x.currency.iter().filter(|c| c.starts_with("stale result")) {
            out.findings.push(at(Finding::warning("TR-C-02", format!("{what}: {stale}"))));
        }
    }

    reverse(profile, set, &runs, &mut out.findings);
    cited(set, &runs, &out.executions, &implements, &mut out.findings);
    out.runs = runs;
    out
}

/// Do two paths name one file, as far as their spelling says? Both written
/// with `/`, compared whole once `./` is dropped. An absolute path is never
/// the same as a relative one.
fn same_path(a: &str, b: &str) -> bool {
    fn norm(p: &str) -> (bool, Vec<&str>) {
        (p.starts_with('/'), p.split('/').filter(|c| !c.is_empty() && *c != ".").collect())
    }
    norm(a) == norm(b)
}

/// §8.6: every test of a bound run, against the executions declared.
fn reverse(profile: Profile, set: &Set, runs: &[Run], findings: &mut Vec<Finding>) {
    let severity = if profile == Profile::Release { Severity::Error } else { Severity::Warning };
    let mut push = |code: &'static str, message: String, input: &str| findings.push(Finding { severity, ..Finding::error(code, message).in_file(input) });
    // the procedures naming each test, whatever their status
    let mut by_test: BTreeMap<(&str, &str), Vec<&Record>> = BTreeMap::new();
    for p in set.records.iter().filter(|r| r.kind == Some(Kind::TestProcedure)) {
        for e in &p.executes {
            if let (Some(adapter), Some(test)) = (e.adapter.as_deref(), e.test.as_deref()) {
                let naming = by_test.entry((adapter, test)).or_default();
                if !naming.iter().any(|q| std::ptr::eq(*q, p)) {
                    naming.push(p);
                }
            }
        }
    }
    for run in runs {
        for (test, rep) in &run.reported {
            // A test that did not run, or is not this build's, binds to
            // nothing. One whose outcome is not read is not known not to
            // have run, and is matched like any that did.
            if run.unbound_for(rep).is_some() || rep.attempts.iter().all(|a| a.verdict == Verdict::Skip) {
                continue;
            }
            let what = format!("{}:{}", run.adapter, brief(test));
            let naming: &[&Record] = by_test.get(&(run.adapter, test.as_str())).map_or(&[], Vec::as_slice);
            let list = |class: &dyn Fn(Class) -> bool| {
                naming.iter().filter(|p| class(p.class)).map(|p| format!("{} ({})", p.id, p.status.as_deref().unwrap_or("no status"))).collect::<Vec<_>>()
            };
            if !naming.iter().any(|p| p.class == Class::Active) {
                let retired = list(&|c| c == Class::Retired);
                let other = list(&|c| c != Class::Retired);
                if !retired.is_empty() && other.is_empty() {
                    push("TR-U-06", format!("{what} ran in run {}, and binds only to retired procedures: {}", run.id, retired.join(", ")), &run.input);
                } else if !other.is_empty() {
                    push("TR-U-04", format!("{what} ran in run {}, and traces to no active procedure: only to {}", run.id, other.join(", ")), &run.input);
                } else {
                    push("TR-U-04", format!("{what} ran in run {}, and traces to no case or procedure (DO-178C 6.4.4.1.d)", run.id), &run.input);
                }
                continue;
            }
            // the cases the result names, against those its executions list
            let listed: BTreeSet<&str> = naming
                .iter()
                .filter(|p| p.class == Class::Active)
                .flat_map(|p| p.executes.iter())
                .filter(|e| e.adapter.as_deref() == Some(run.adapter) && e.test.as_deref() == Some(test.as_str()))
                .flat_map(|e| e.cases.iter().map(|c| c.id.as_str()))
                .collect();
            for c in rep.cases.iter().flatten().filter(|c| !listed.contains(c.as_str())) {
                let is = match set.get(c) {
                    None => "is not defined".to_string(),
                    Some(r) if r.class == Class::Retired => format!("is retired ({})", r.status.as_deref().unwrap_or("")),
                    Some(_) => "no execution of this test lists".to_string(),
                };
                push("TR-U-06", format!("{what} in run {} names {} as a case it exercised, which {is}", run.id, brief(c)), &run.input);
            }
        }
    }
}

/// `TR-R-03`: a case none of whose executions cites a requirement the case
/// verifies, where its results cite requirements at all. Only a result's
/// own citations are read (Monarch's): a `@verifies` tag is on a function,
/// and nothing here says which test a function is. Only an execution whose
/// procedure implements the case executes it.
fn cited(set: &Set, runs: &[Run], executions: &[Execution], implements: &BTreeSet<(&str, &str)>, findings: &mut Vec<Finding>) {
    let mut by_case: BTreeMap<&str, Vec<&Vec<String>>> = BTreeMap::new();
    for x in executions {
        // from the run the execution was decided from, and no other
        let cites = x.source.and_then(|i| runs.get(i)).and_then(|r| r.reported.get(&x.test)).and_then(|rep| rep.requirements.as_ref());
        if let Some(reqs) = cites {
            for c in x.cases.iter().filter(|c| implements.contains(&(x.procedure.as_str(), c.as_str()))) {
                by_case.entry(c.as_str()).or_default().push(reqs);
            }
        }
    }
    for (case, cites) in by_case {
        let Some(rec) = set.get(case).filter(|r| r.class == Class::Active) else { continue };
        let verifies: BTreeSet<&str> = rec.verifies.iter().map(|v| v.id.as_str()).collect();
        let cited: BTreeSet<&str> = cites.iter().flat_map(|r| r.iter().map(String::as_str)).collect();
        if !cited.is_empty() && cited.is_disjoint(&verifies) {
            findings.push(
                Finding::warning(
                    "TR-R-03",
                    format!(
                        "{case} verifies {}, and the tests that execute it cite {}",
                        verifies.into_iter().collect::<Vec<_>>().join(", "),
                        brief(&cited.into_iter().collect::<Vec<_>>().join(", "))
                    ),
                )
                .on(case)
                .at(&rec.file, rec.line),
            );
        }
    }
}

/// The version of every test case and procedure, as the records stand
/// (§8.1): what a run records as its `case_versions` and
/// `procedure_versions`, in a run manifest or a `butterfly-results/1`
/// header. Retired records have none to run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Digests {
    pub case_versions: BTreeMap<String, String>,
    pub procedure_versions: BTreeMap<String, String>,
}

pub fn digests(set: &Set) -> Digests {
    let mut out = Digests::default();
    for r in set.records.iter().filter(|r| r.class != Class::Retired) {
        let into = match r.kind {
            Some(Kind::TestCase) => &mut out.case_versions,
            Some(Kind::TestProcedure) => &mut out.procedure_versions,
            _ => continue,
        };
        if let Some(v) = &r.version {
            into.insert(r.id.clone(), v.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reported(attempts: &[(u32, Verdict)]) -> Reported {
        Reported { attempts: attempts.iter().map(|&(index, verdict)| Attempt { index, verdict, message: None }).collect(), ..Default::default() }
    }

    #[test]
    fn a_run_that_allowed_no_retry_holds_the_first_attempt_and_no_other() {
        use Verdict::*;
        for retries in [Retries::All, Retries::Last] {
            let came_to = |attempts: &[(u32, Verdict)]| ended(retries, History::NoneAllowed, &reported(attempts), None).0;
            assert_eq!(came_to(&[(1, Pass)]), Ended::Pass);
            assert_eq!(came_to(&[(1, Fail)]), Ended::Fail);
            // a later attempt is a retry the run says did not happen
            assert_eq!(came_to(&[(2, Pass)]), Ended::Conflict);
            assert_eq!(came_to(&[(7, Pass)]), Ended::Conflict);
            assert_eq!(came_to(&[(1, Fail), (2, Pass)]), Ended::Conflict);
            assert_eq!(came_to(&[(1, Pass), (2, Pass)]), Ended::Conflict);
        }
        assert_eq!(ended(Retries::All, History::NoneAllowed, &reported(&[(2, Pass)]), None).1, "the run says no retries were allowed, and reports attempt 2");
    }

    #[test]
    fn a_pass_counts_under_retries_all_only_with_every_attempt_known() {
        use Verdict::*;
        let all = |history, attempts: &[(u32, Verdict)]| ended(Retries::All, history, &reported(attempts), None).0;
        assert_eq!(all(History::All, &[(1, Pass)]), Ended::Pass);
        assert_eq!(all(History::All, &[(1, Pass), (2, Pass), (3, Pass)]), Ended::Pass);
        assert_eq!(all(History::All, &[(2, Pass)]), Ended::NotChecked, "the first is missing");
        assert_eq!(all(History::All, &[(1, Pass), (3, Pass)]), Ended::NotChecked, "the second is missing");
        assert_eq!(all(History::FinalOnly, &[(1, Pass)]), Ended::NotChecked);
        assert_eq!(all(History::All, &[(1, Fail), (3, Pass)]), Ended::Flaky, "a failure shown is one known");
        assert_eq!(all(History::All, &[]), Ended::NotRun);
        assert_eq!(all(History::All, &[(1, Pass), (2, Skip)]), Ended::NotRun);
        assert_eq!(all(History::All, &[(1, Unread)]), Ended::NotRun, "an outcome that is not read is no pass");
        assert_eq!(all(History::All, &[(1, Pass), (1, Unread)]), Ended::Conflict);
    }

    #[test]
    fn under_retries_all_a_pass_counts_only_where_every_attempt_passed() {
        use Verdict::*;
        let came_to = |retries, history, attempts: &[(u32, Verdict)]| ended(retries, history, &reported(attempts), None);
        // An earlier attempt that did not pass is one known, however much of
        // the history the run says it reports.
        for history in [History::All, History::FinalOnly] {
            for earlier in [Fail, Skip, Unread] {
                assert_eq!(came_to(Retries::All, history, &[(1, earlier), (2, Pass)]).0, Ended::Flaky, "{earlier:?}, then a pass, {history:?}");
                assert_eq!(came_to(Retries::All, history, &[(1, Pass), (2, earlier), (3, Pass)]).0, Ended::Flaky, "a pass, {earlier:?}, then a pass, {history:?}");
                // the last attempt decides, and the earlier one is still said
                assert_eq!(came_to(Retries::Last, history, &[(1, earlier), (2, Pass)]).0, Ended::PassAfterRetry, "{earlier:?}, then a pass, {history:?}");
            }
        }
        // every attempt passed
        assert_eq!(came_to(Retries::All, History::All, &[(1, Pass), (2, Pass)]), (Ended::Pass, "passed".into()));
        assert_eq!(came_to(Retries::Last, History::All, &[(1, Pass), (2, Pass)]), (Ended::Pass, "passed".into()));
        // the last attempt is still what the test came to
        assert_eq!(came_to(Retries::All, History::All, &[(1, Skip), (2, Fail)]).0, Ended::Fail);
        assert_eq!(came_to(Retries::All, History::All, &[(1, Unread), (2, Skip)]).0, Ended::NotRun);
        // each is said by what it came to
        let said = |retries, attempts: &[(u32, Verdict)]| came_to(retries, History::All, attempts).1;
        assert_eq!(said(Retries::All, &[(1, Fail), (2, Pass)]), "failed on attempt 1, and passed on attempt 2");
        assert_eq!(said(Retries::All, &[(1, Skip), (2, Pass)]), "was skipped on attempt 1, and passed on attempt 2");
        assert_eq!(said(Retries::All, &[(1, Unread), (2, Pass)]), "had an outcome this does not read on attempt 1, and passed on attempt 2");
        assert_eq!(
            said(Retries::All, &[(1, Fail), (2, Skip), (3, Fail), (4, Unread), (5, Pass)]),
            "failed on attempts 1, 3, was skipped on attempt 2, had an outcome this does not read on attempt 4, and passed on attempt 5"
        );
        assert_eq!(said(Retries::Last, &[(1, Fail), (2, Pass)]), "passed on attempt 2, after failing on attempt 1");
        assert_eq!(said(Retries::Last, &[(1, Skip), (2, Pass)]), "passed on attempt 2, after being skipped on attempt 1");
        assert_eq!(said(Retries::Last, &[(1, Unread), (2, Pass)]), "passed on attempt 2, after an outcome this does not read on attempt 1");
        assert_eq!(said(Retries::Last, &[(1, Fail), (2, Skip), (3, Pass)]), "passed on attempt 3, after failing on attempt 1 and being skipped on attempt 2");
    }

    #[test]
    fn the_worst_state_decides_and_keeps_every_reason_once() {
        let n = |s: &str| State::NotChecked(s.to_string());
        let g = |s: &str| State::Gap(s.to_string());
        assert_eq!(worst(&[]), State::Pass);
        assert_eq!(worst(&[State::Pass, State::Pass]), State::Pass);
        assert_eq!(worst(&[State::Pass, n("a"), n("b"), n("a")]), n("a; b"));
        assert_eq!(worst(&[n("a"), g("stale"), State::Waived("W-1".into())]), g("stale"));
        assert_eq!(worst(&[State::Pass, State::Waived("W-1".into())]), State::Waived("W-1".into()));
    }

    #[test]
    fn a_message_is_kept_short() {
        assert_eq!(brief("  boom  "), "boom");
        assert_eq!(brief(&"x".repeat(200)).chars().count(), 200);
        let long = brief(&"é".repeat(5000));
        assert_eq!(long.chars().count(), 201);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn a_version_written_twice_is_refused_and_not_the_last_one_read() {
        let header = |versions: &str| format!("{{\"schema\":\"{RESULTS_SCHEMA}\",\"run_id\":\"r\",\"case_versions\":{versions}}}");
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        assert!(generic_run("f", &header(&format!("{{\"TC-1\":\"{a}\"}}")), None).is_ok());
        let e = generic_run("f", &header(&format!("{{\"TC-1\":\"{a}\",\"TC-1\":\"{b}\"}}")), None).unwrap_err();
        assert!(e.contains("TC-1 is written twice"), "{e}");
        // a byte-order mark is not content
        assert!(generic_run("f", &format!("\u{feff}{}", header("{}")), None).is_ok());
    }

    /// COL-02 negative control (Module 04 V1, F4): a run with trace not
    /// selected omits both version keys, which reads as no versions; an
    /// explicit null in their place is not that and is refused, as is a
    /// non-object.
    #[test]
    fn explicit_null_versions_are_refused() {
        let line = |rest: &str| format!("{{\"schema\":\"{RESULTS_SCHEMA}\",\"run_id\":\"r\"{rest}}}");
        assert!(generic_run("f", &line(""), None).is_ok(), "both keys absent");
        assert!(generic_run("f", &line(",\"case_versions\":{},\"procedure_versions\":{}"), None).is_ok(), "two empty maps");
        for bad in [",\"case_versions\":null", ",\"procedure_versions\":null", ",\"case_versions\":[]"] {
            assert!(generic_run("f", &line(bad), None).is_err(), "{bad}");
        }
    }
}

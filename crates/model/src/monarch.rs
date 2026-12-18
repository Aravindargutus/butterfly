// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Requirements-based test verdicts from a Monarch results file (#16).
//!
//! Monarch is a separately qualified DO-178C test harness for Rust. Butterfly
//! shares no code with it: it reads Monarch's documented results file,
//! `monarch-result/1` (JSON Lines), and keeps what the evidence needs to say
//! which requirements each test verifies and whether it passed. The verdicts
//! are Monarch's; Butterfly records and joins them and attributes them to the
//! Monarch run by the results file's digest.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The only results format Butterfly reads.
pub const MONARCH_SCHEMA: &str = "monarch-result/1";

/// A test's status as Monarch determined it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TestStatus {
    Pass,
    Fail,
    Panic,
    Timeout,
    Crash,
}

impl TestStatus {
    pub const ALL: [TestStatus; 5] = [TestStatus::Pass, TestStatus::Fail, TestStatus::Panic, TestStatus::Timeout, TestStatus::Crash];

    pub fn as_str(self) -> &'static str {
        match self {
            TestStatus::Pass => "pass",
            TestStatus::Fail => "fail",
            TestStatus::Panic => "panic",
            TestStatus::Timeout => "timeout",
            TestStatus::Crash => "crash",
        }
    }
}

/// One test Monarch executed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestResult {
    /// The test's identity, unique in the run.
    pub id: String,
    /// Where the test is declared, as Monarch recorded it.
    pub file: String,
    pub line: u32,
    /// The requirements the test cites.
    pub requirements: Vec<String>,
    #[serde(default)]
    pub test_cases: Vec<String>,
    /// `normal` or `robustness`.
    pub test_type: String,
    /// The test method, for example `low_level`.
    pub method: String,
    pub status: TestStatus,
    pub duration_ms: u64,
    /// Monarch's message for a status other than `pass`, when it gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// A reviewer's explanation of a discrepancy, recorded with the result
    /// by Monarch; the status is unchanged by it.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "disposition_or_legacy")]
    pub disposition: Option<Disposition>,
    /// The test's coverage profile as Monarch recorded it, with
    /// `--coverage-profiles` (Monarch TOR §28).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage_profile: Option<CoverageProfile>,
    /// What Butterfly made of that profile, with `--monarch-profiles` (#20).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage: Option<TestCoverage>,
}

/// A test's coverage profile as Monarch recorded it (Monarch TOR-MON-294 to
/// 298, 303). Monarch measures nothing: this names the file the test's own
/// process wrote and says whether it can be trusted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverageProfile {
    /// Relative to the coverage directory: `<sha256 of id>/<pid>.profraw`.
    pub file: String,
    /// `collected`, `absent` or `unreadable`.
    pub state: String,
    /// The test's process ended by exiting, not by a signal.
    pub exited: bool,
    /// Entries in the test's directory other than its own profile.
    pub other_files: u64,
    /// Monarch established that the test's process attempted no `fork`.
    pub fork_free: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// The provenance roles whose digest Monarch's executable is compared with:
/// the analysed objects, and the instrumented binary a coverage run's
/// coverage is exported from (#17, #20).
pub const BINDS_EXECUTABLE: [&str; 2] = ["object", "coverage-binary"];

/// Whether a profile's `file` is exactly `<sha256 of id>/<decimal
/// pid>.profraw`: the test's own directory, as Monarch names it (Monarch
/// TOR-MON-292, 294). Applied at ingest and again on load (#20, #20
/// review).
pub fn names_its_test(file: &str, id: &str) -> bool {
    use sha2::{Digest, Sha256};
    let Some((dir, name)) = file.split_once('/') else { return false };
    let Some(pid) = name.strip_suffix(".profraw") else { return false };
    let own: String = Sha256::digest(id.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    dir == own && !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit())
}

/// Why a test's profile is not attributed to it (#20).
pub const PROFILE_REASONS: [&str; 7] = ["absent", "unreadable", "not-exited", "fork-free-not-established", "digest-mismatch", "missing-file", "wrong-path"];

/// What Butterfly made of a test's profile (#20).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestCoverage {
    /// Merged into the run's aggregate: collected, exited, and the file the
    /// record names.
    pub in_aggregate: bool,
    /// Attributed to the test: in the aggregate, and fork-free.
    pub eligible: bool,
    /// One of [`PROFILE_REASONS`] when not eligible.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The index of the test run its export was attributed as, when it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test_run: Option<usize>,
}

/// The run's coverage directory and how many profiles had each state, as
/// Monarch recorded them in the header and the summary (Monarch TOR-MON-300,
/// 301).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverageProfiles {
    pub directory: String,
    pub collected: u64,
    pub absent: u64,
    pub unreadable: u64,
}

/// Evidence written before #17 kept a disposition's explanation alone, as a
/// string. It still loads, as a legacy disposition that is shown but earns no
/// credit, since the reviewer and date it would be credited on were not kept
/// (#17 review). Re-ingesting the Monarch results file records them.
fn disposition_or_legacy<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Disposition>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Either {
        Legacy(String),
        Record(Disposition),
    }
    Ok(Option::<Either>::deserialize(d)?.map(|e| match e {
        Either::Legacy(explanation) => Disposition { explanation, reviewer: String::new(), date: String::new(), problem_report: None, legacy: true },
        Either::Record(r) => r,
    }))
}

/// A reviewer's explanation of a discrepancy, as Monarch records it
/// (TOR-MON-150/151: every field non-blank, `date` a calendar date).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Disposition {
    pub explanation: String,
    pub reviewer: String,
    /// YYYY-MM-DD.
    pub date: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem_report: Option<String>,
    /// Read from evidence written before #17, which kept the explanation
    /// only: shown, never credited.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub legacy: bool,
}

impl Disposition {
    /// Monarch refuses a dispositions file that breaks these, so a record
    /// that does is not one Monarch wrote, and earns no credit. A legacy
    /// disposition has no reviewer or date to check and earns none either.
    pub fn check(&self) -> Result<(), String> {
        if self.legacy {
            if self.explanation.trim().is_empty() {
                return Err("its explanation is blank".into());
            }
            return Err("it was recorded before Butterfly kept a disposition's reviewer and date; re-ingest the Monarch results to credit it".into());
        }
        for (name, v) in [("explanation", Some(&self.explanation)), ("reviewer", Some(&self.reviewer)), ("problemReport", self.problem_report.as_ref())] {
            if v.is_some_and(|v| v.trim().is_empty()) {
                return Err(format!("its {name} is blank"));
            }
        }
        if !is_date(&self.date) {
            return Err(format!("its date {:?} is not a calendar date YYYY-MM-DD", self.date));
        }
        Ok(())
    }
}

/// A claim written `file::id`, with a file path (a `/` or a `.rs`), split.
fn file_qualified(claim: &str) -> Option<(&str, &str)> {
    let i = claim.find("::")?;
    let (path, id) = (&claim[..i], &claim[i + 2..]);
    (path.contains('/') || path.ends_with(".rs")).then_some((path, id))
}

/// Do two paths name the same file? Only when both are relative or both
/// absolute and, with `.` dropped and `..` resolved, they are equal. The
/// evidence records no root to resolve one against the other, and a suffix
/// match would make `/tests/t.rs` the file `/work/tests/t.rs` (#18 review),
/// so a relative path is never matched to an absolute one.
fn same_file(a: &str, b: &str) -> bool {
    fn normal(p: &str) -> Option<(bool, Vec<&str>)> {
        let mut parts: Vec<&str> = Vec::new();
        for c in p.split(['/', '\\']).filter(|c| !c.is_empty() && *c != ".") {
            if c == ".." {
                // a `..` with nothing before it to resolve leaves the path
                // with no known location
                parts.pop()?;
            } else {
                parts.push(c);
            }
        }
        (!parts.is_empty()).then_some((p.starts_with(['/', '\\']), parts))
    }
    matches!((normal(a), normal(b)), (Some(x), Some(y)) if x == y)
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' || !s.bytes().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit()) {
        return false;
    }
    let (y, m, d): (u32, u32, u32) = (s[..4].parse().unwrap_or(0), s[5..7].parse().unwrap_or(0), s[8..].parse().unwrap_or(0));
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&d)
}

/// Where Monarch executed the tests.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Execution {
    /// `host` or `target`.
    pub kind: String,
    /// On a target: the runner command as given (an emulator, or a script
    /// that loads a board).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner: Option<String>,
    /// On a target: the target triple from the target's own report.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// On a target: the host program that drove the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_executable_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_executable_sha256: Option<String>,
}

/// Whether one thing Monarch recorded agrees with what Butterfly analysed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Bound {
    /// The same.
    Matches,
    /// Different: the results belong to another build than the one analysed.
    Differs { butterfly: String, monarch: String },
    /// Not decidable, and why.
    Unknown { reason: String },
}

/// Whether the Monarch results belong to the build Butterfly analysed (#17).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Binding {
    /// Monarch's executable or target image against the analysed object.
    pub executable: Bound,
    /// Monarch's source revision against Butterfly's.
    pub revision: Bound,
}

impl Binding {
    /// Both match: the verdicts are about the code whose coverage is shown.
    pub fn bound(&self) -> bool {
        self.executable == Bound::Matches && self.revision == Bound::Matches
    }

    /// The provenance caveat for results not bound to the build: which
    /// side differs or cannot be compared, and why. `None` when bound.
    pub fn caveat(&self, path: &str) -> Option<String> {
        if self.bound() {
            return None;
        }
        let say = |what: &str, b: &Bound| match b {
            Bound::Matches => None,
            Bound::Differs { .. } => Some(format!("the {what} differs")),
            Bound::Unknown { reason } => Some(format!("the {what} cannot be compared ({reason})")),
        };
        let why: Vec<String> = [say("executable", &self.executable), say("source revision", &self.revision)].into_iter().flatten().collect();
        Some(format!("Monarch results {path} are not bound to this build: {}; their verdicts count towards no gate, retest or claim", why.join(", and ")))
    }

    /// Compares what Monarch recorded with the objects Butterfly analysed
    /// (by digest) and the source revision it recorded.
    pub fn of(tr: &TestResults, objects: &[&crate::InputArtifact], revision: Option<&crate::revision::SourceRevision>) -> Binding {
        let executable = if objects.is_empty() {
            Bound::Unknown { reason: "Butterfly analysed no object file".into() }
        } else if objects.iter().any(|o| o.sha256 == tr.executable_sha256) {
            Bound::Matches
        } else {
            Bound::Differs { butterfly: objects.iter().map(|o| o.sha256.as_str()).collect::<Vec<_>>().join(", "), monarch: tr.executable_sha256.clone() }
        };
        use crate::revision::SourceState;
        let revision = match (&tr.revision, revision, tr.revision_modified) {
            (None, _, _) => Bound::Unknown { reason: "Monarch recorded no source revision".into() },
            (Some(_), _, Some(true)) => Bound::Unknown { reason: "Monarch ran from a working tree with uncommitted changes".into() },
            (Some(_), _, None) => Bound::Unknown { reason: "Monarch did not record whether its working tree had uncommitted changes".into() },
            (Some(_), None, _) => Bound::Unknown { reason: "Butterfly recorded no source revision".into() },
            // Monarch records a Git commit; any other revision cannot name
            // the same thing (an SVN revision number is digits, which look
            // like a commit prefix).
            (Some(_), Some(r), _) if r.vcs != crate::revision::Vcs::Git => {
                Bound::Unknown { reason: format!("Butterfly's source revision is not a Git commit ({:?})", r.vcs).to_lowercase() }
            }
            (Some(m), Some(r), _) => match (&r.id, &r.state) {
                (None, _) => Bound::Unknown { reason: "Butterfly recorded no source revision".into() },
                (Some(_), SourceState::Modified) => Bound::Unknown { reason: "the analysed sources differ from their revision".into() },
                (Some(_), SourceState::Unknown(why)) => Bound::Unknown { reason: why.clone() },
                // One may record an abbreviated commit; a shared prefix of at
                // least seven digits names the same commit. Two full ids
                // (a SHA-1 against a SHA-256 commit) are compared whole.
                (Some(id), SourceState::Clean) => {
                    let (b, m) = (id.revision.as_str(), m.as_str());
                    let shorter = b.len().min(m.len());
                    if b == m || ((7..40).contains(&shorter) && (b.starts_with(m) || m.starts_with(b))) {
                        Bound::Matches
                    } else {
                        Bound::Differs { butterfly: b.to_string(), monarch: m.to_string() }
                    }
                }
            },
        };
        Binding { executable, revision }
    }
}

/// An input file Monarch identified the run by.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Input {
    /// For example `requirements`, `test_cases`, `couplings`,
    /// `dispositions`, `artifact`.
    pub role: String,
    pub path: String,
    pub sha256: String,
}

/// The tests of one Monarch run and how the run identified itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestResults {
    /// The results file's format, always [`MONARCH_SCHEMA`].
    pub schema: String,
    /// The results file, as given to `ingest`.
    pub path: String,
    /// SHA-256 of the results file, which is what the verdicts are
    /// attributed to.
    pub sha256: String,
    pub monarch_version: String,
    /// `development` or `formal`.
    pub mode: String,
    /// The operating system of the host Monarch ran on, as its header
    /// states it (`macos`, `linux`, `windows`): how the paths it records are
    /// spelt -- on Windows a `\` separates as `/` does, and elsewhere it is
    /// a byte of a name (BF-TRACE-027). Absent from evidence written before
    /// Butterfly kept it, whose paths are read both ways.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_os: Option<String>,
    /// The test executable, or on a target run the target image, that Monarch
    /// identified the run by.
    pub executable_path: String,
    pub executable_sha256: String,
    /// Where the tests executed. Absent from results written before Monarch
    /// recorded it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution: Option<Execution>,
    /// The configuration identifier and environment named for the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<String>,
    /// The input files Monarch read, by role and digest.
    #[serde(default)]
    pub inputs: Vec<Input>,
    /// The number of tests registered in the executable; every one is either
    /// executed or listed in `not_executed`.
    pub registered_tests: u64,
    pub target: String,
    pub rustc_version: String,
    /// The source revision Monarch recorded, when one was available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    /// Whether the working tree had changes, when a revision was available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_modified: Option<bool>,
    pub started_utc: String,
    pub finished_utc: String,
    /// In the order Monarch executed them.
    pub tests: Vec<TestResult>,
    /// Monarch's verdict for the run: `pass` or `fail`.
    pub verdict: String,
    /// Whether every registered test was executed.
    pub complete: bool,
    /// Registered tests that were not executed.
    #[serde(default)]
    pub not_executed: Vec<String>,
    /// Tests with a status other than `pass` and no disposition.
    pub unexplained: u64,
    /// Whether these results belong to the analysed build, decided at ingest
    /// (#17) and checked again on every load. Absent in evidence written
    /// before it was recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binding: Option<Binding>,
    /// With `--coverage-profiles`: where the run's profiles were written and
    /// the summary's counts (Monarch TOR §28).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage_profiles: Option<CoverageProfiles>,
    /// How often the run executes a test again after it did not pass, as the
    /// header states it: Monarch executes each test at most once and states
    /// 0 (Monarch TOR-MON-311). Absent from results written before Monarch
    /// stated it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retries: Option<u64>,
    /// The versions of the trace records the run was given
    /// (`--trace-versions`), copied into its header as given (Monarch
    /// TOR-MON-312, 313). Monarch computes and compares none of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trace_versions: Option<TraceVersions>,
}

/// The versions of the trace records a Monarch run was given: each test
/// case's and procedure's identifier and SHA-256, as
/// `butterfly trace digests --json` prints them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceVersions {
    /// Whatever the file said its format was: copied, and not read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    /// Each identifier once, in a saved file as in Monarch's
    /// ([`once`]).
    pub case_versions: BTreeMap<String, String>,
    pub procedure_versions: BTreeMap<String, String>,
}

// A derived struct alone also accepts a positional JSON array. Require
// an object just as at ingest, and preserve duplicate keys for 'once'.
impl<'de> Deserialize<'de> for TraceVersions {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Object;
        impl<'de> serde::de::Visitor<'de> for Object {
            type Value = TraceVersions;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a traceVersions object")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase", deny_unknown_fields)]
                struct Fields {
                    schema: Option<String>,
                    #[serde(deserialize_with = "once")]
                    case_versions: BTreeMap<String, String>,
                    #[serde(deserialize_with = "once")]
                    procedure_versions: BTreeMap<String, String>,
                }
                let fields = Fields::deserialize(serde::de::value::MapAccessDeserializer::new(map))?;
                Ok(TraceVersions { schema: fields.schema, case_versions: fields.case_versions, procedure_versions: fields.procedure_versions })
            }
        }
        d.deserialize_map(Object)
    }
}

/// A map of identifiers and versions that gives each identifier once. A
/// saved file that gives one twice is not one Butterfly wrote from a run --
/// Monarch's results give each once, and ingest refuses them otherwise --
/// and keeping either value would make the run's credit turn on which came
/// last (the review of aafc715): the file is refused before any obligation
/// is decided, whatever the two values are.
fn once<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<String, String>, D::Error> {
    struct Once;
    impl<'de> serde::de::Visitor<'de> for Once {
        type Value = BTreeMap<String, String>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a map of identifiers and SHA-256 digests")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut out = BTreeMap::new();
            while let Some((id, version)) = map.next_entry::<String, String>()? {
                if out.insert(id.clone(), version).is_some() {
                    return Err(serde::de::Error::custom(format!("the identifier {id:?} is given twice")));
                }
            }
            Ok(out)
        }
    }
    d.deserialize_map(Once)
}

impl TraceVersions {
    /// Monarch refuses a versions file with an empty identifier or a digest
    /// that is not 64 lowercase hexadecimal digits (its TOR-MON-314), so
    /// versions that break these are not ones it copied.
    pub fn check(&self) -> Result<(), String> {
        for (what, map) in [("caseVersions", &self.case_versions), ("procedureVersions", &self.procedure_versions)] {
            if map.contains_key("") {
                return Err(format!("{what}: an identifier is empty"));
            }
            if let Some((id, _)) = map.iter().find(|(_, d)| !is_sha256(d)) {
                return Err(format!("{what}: the version of {id:?} is not a SHA-256 digest"));
            }
        }
        Ok(())
    }
}

/// A commit identifier as Monarch records one: 7 to 64 lowercase hex digits.
fn is_commit(s: &str) -> bool {
    (7..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(crate) fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Whether a test's coverage decision is the one ingest gives its profile
/// (#21 review): the reason follows from the profile's state, whether it
/// exited, is in its own test's directory and is fork-free, so a decision
/// edited to contradict them is refused on load. `wrong-path` is a profile
/// outside its own test's directory, or one inside it that is found, when
/// read, to be a link elsewhere; only a profile that exited is read, so one
/// in its own directory that did not exit is never `wrong-path` (review of
/// c3b6a95).
fn decision_fits(c: &TestCoverage, p: &CoverageProfile, id: &str) -> bool {
    let reason = c.reason.as_deref();
    match p.state.as_str() {
        "absent" => !c.in_aggregate && !c.eligible && reason == Some("absent"),
        "unreadable" => !c.in_aggregate && !c.eligible && reason == Some("unreadable"),
        "collected" if c.in_aggregate => {
            p.exited && names_its_test(&p.file, id) && if p.fork_free { c.eligible && reason.is_none() } else { !c.eligible && reason == Some("fork-free-not-established") }
        }
        "collected" => {
            !c.eligible
                && match reason {
                    Some("wrong-path") => !names_its_test(&p.file, id) || p.exited,
                    Some("not-exited") => names_its_test(&p.file, id) && !p.exited,
                    Some("missing-file" | "digest-mismatch") => names_its_test(&p.file, id) && p.exited,
                    _ => false,
                }
        }
        _ => false,
    }
}

impl TestResults {
    /// Internal consistency, as `Evidence::validate` requires of every
    /// section: what a reader of the evidence will rely on without checking.
    /// Bound to the analysed build (#17): only then are these verdicts
    /// about the code the evidence describes.
    pub fn is_bound(&self) -> bool {
        self.binding.as_ref().is_some_and(Binding::bound)
    }

    /// The test a claim names: its Monarch ID exactly, or, when the claim
    /// is written `file::id` with a file path (a `/` or a `.rs`), that ID
    /// declared in that file as Monarch recorded it. Nothing looser: a near
    /// miss would be a false agreement, and so would a right ID in the wrong
    /// file (#18 review), which `unverified_file` explains instead.
    pub fn find(&self, claim: &str) -> Option<&TestResult> {
        let claim = claim.trim();
        if let Some(t) = self.tests.iter().find(|t| t.id == claim) {
            return Some(t);
        }
        let (path, id) = file_qualified(claim)?;
        self.tests.iter().find(|t| t.id == id && same_file(path, &t.file))
    }

    /// As `find`, among the registered tests that were not executed. Monarch
    /// lists those by ID alone, so only an unqualified claim can name one.
    pub fn find_not_executed(&self, claim: &str) -> Option<&str> {
        let claim = claim.trim();
        self.not_executed.iter().find(|n| n.as_str() == claim).map(String::as_str)
    }

    /// Why a file-qualified claim whose ID is a test of this run cannot be
    /// matched to it: Monarch recorded the test in another file, or, for a
    /// test it did not execute, recorded no file at all.
    pub fn unverified_file(&self, claim: &str) -> Option<String> {
        let (path, id) = file_qualified(claim.trim())?;
        if let Some(t) = self.tests.iter().find(|t| t.id == id) {
            return (!same_file(path, &t.file))
                .then(|| format!("Monarch ran `{id}`, declared in `{}`, which is not shown to be `{path}`, so which test the claim means is not established", t.file));
        }
        self.not_executed
            .iter()
            .any(|n| n == id)
            .then(|| format!("`{id}` is registered with Monarch but was not executed, and Monarch records no file for a test it did not execute, so `{path}` cannot be checked"))
    }

    pub fn check(&self) -> Result<(), String> {
        if self.schema != MONARCH_SCHEMA {
            return Err(format!("unsupported schema {:?} (expected {MONARCH_SCHEMA})", self.schema));
        }
        for (what, v) in [("sha256", &self.sha256), ("executableSha256", &self.executable_sha256)] {
            if !is_sha256(v) {
                return Err(format!("{what}: {v:?} is not a SHA-256 digest"));
            }
        }
        if !matches!(self.mode.as_str(), "development" | "formal") {
            return Err(format!("mode: {:?} is neither development nor formal", self.mode));
        }
        let mut ids: Vec<&str> = self.tests.iter().map(|t| t.id.as_str()).collect();
        ids.sort_unstable();
        if let Some(w) = ids.windows(2).find(|w| w[0] == w[1]) {
            return Err(format!("tests: identity {:?} appears more than once", w[0]));
        }
        if let Some(t) = self.tests.iter().find(|t| t.id.trim().is_empty()) {
            return Err(format!("tests: a test at {}:{} has a blank identity", t.file, t.line));
        }
        // Monarch refuses a blank requirement or test case when the tests
        // compile, so one here means the file is not what Monarch wrote.
        for t in &self.tests {
            if t.requirements.iter().any(|r| r.trim().is_empty()) {
                return Err(format!("tests: {} cites a blank requirement", t.id));
            }
            if t.test_cases.iter().any(|c| c.trim().is_empty()) {
                return Err(format!("tests: {} cites a blank test case", t.id));
            }
            match &t.disposition {
                Some(d) if !d.legacy => d.check().map_err(|e| format!("tests: {}'s disposition: {e}", t.id))?,
                // a legacy disposition earns no credit, but is still shown
                Some(d) if d.explanation.trim().is_empty() => return Err(format!("tests: {}'s disposition: its explanation is blank", t.id)),
                _ => {}
            }
        }
        match (&self.revision, self.revision_modified) {
            (None, None) => {}
            (Some(c), Some(_)) if is_commit(c) => {}
            (Some(c), Some(_)) => return Err(format!("revision: {c:?} is not a commit identifier")),
            _ => return Err("revision: a commit and its modified flag are recorded together or not at all".into()),
        }
        // Every registered test is accounted for exactly once: executed, or
        // listed as not executed.
        let mut skipped: Vec<&str> = self.not_executed.iter().map(String::as_str).collect();
        if skipped.iter().any(|s| s.trim().is_empty()) {
            return Err("notExecuted: contains a blank identity".into());
        }
        skipped.sort_unstable();
        if let Some(w) = skipped.windows(2).find(|w| w[0] == w[1]) {
            return Err(format!("notExecuted: identity {:?} appears more than once", w[0]));
        }
        if let Some(id) = skipped.iter().find(|id| ids.binary_search(id).is_ok()) {
            return Err(format!("notExecuted: {id:?} is also an executed test"));
        }
        let accounted = (ids.len() + skipped.len()) as u64;
        if accounted != self.registered_tests {
            return Err(format!("registeredTests: {}, but {} test(s) executed and {} not executed account for {accounted}", self.registered_tests, ids.len(), skipped.len()));
        }
        if let Some(e) = &self.execution {
            match e.kind.as_str() {
                "host" => {}
                "target" => {
                    let blank = |v: &Option<String>| v.as_deref().is_none_or(|s| s.trim().is_empty());
                    if blank(&e.runner) || blank(&e.target) || blank(&e.host_executable_path) {
                        return Err("execution: a target run names its runner, target, and host executable".into());
                    }
                    if !e.host_executable_sha256.as_deref().is_some_and(is_sha256) {
                        return Err("execution: the host executable's digest is not a SHA-256 digest".into());
                    }
                    // The report names one target; the two records must agree
                    // on which ran the tests.
                    if e.target.as_deref() != Some(self.target.as_str()) {
                        return Err(format!("execution: target {:?} disagrees with the header's target {:?}", e.target.as_deref().unwrap_or(""), self.target));
                    }
                }
                k => return Err(format!("execution: kind {k:?} is neither host nor target")),
            }
        }
        if let Some(i) = self.inputs.iter().find(|i| !is_sha256(&i.sha256)) {
            return Err(format!("inputs: {} ({}) has no SHA-256 digest", i.path, i.role));
        }
        if let Some(v) = &self.trace_versions {
            v.check().map_err(|e| format!("traceVersions: {e}"))?;
        }
        // Monarch copies the versions from the one file it records with the
        // role trace_versions: the copy and that input come together.
        match (&self.trace_versions, self.inputs.iter().filter(|i| i.role == "trace_versions").count()) {
            (None, 0) | (Some(_), 1) => {}
            (None, n) => return Err(format!("inputs: {n} of role trace_versions, and no traceVersions")),
            (Some(_), n) => return Err(format!("traceVersions: recorded with {n} inputs of role trace_versions, not one")),
        }

        // Monarch's verdict is `pass` exactly when tests ran and all passed.
        let all_passed = !self.tests.is_empty() && self.tests.iter().all(|t| t.status == TestStatus::Pass);
        let expected = if all_passed { "pass" } else { "fail" };
        if self.verdict != expected {
            return Err(format!("verdict: {:?}, but the test statuses give {expected:?}", self.verdict));
        }
        let unexplained = self.tests.iter().filter(|t| t.status != TestStatus::Pass && t.disposition.is_none()).count() as u64;
        if self.unexplained != unexplained {
            return Err(format!("unexplained: {}, but {unexplained} test(s) have a status other than pass and no disposition", self.unexplained));
        }
        if self.complete != self.not_executed.is_empty() {
            return Err(format!("complete: {}, but {} registered test(s) were not executed", self.complete, self.not_executed.len()));
        }
        self.check_profiles()?;
        // Last, so a file inconsistent in itself is reported as such first.
        if self.mode == "formal" {
            self.check_formal()?;
        }
        Ok(())
    }

    /// What Monarch guarantees of a formal run and Butterfly relies on when
    /// it labels the evidence formal: the complete test set, a named
    /// configuration and environment, a clean revision, the requirements and
    /// test-case files, and a test case cited by every test.
    fn check_formal(&self) -> Result<(), String> {
        let fail = |why: &str| Err(format!("a formal run {why}"));
        if !self.complete || !self.not_executed.is_empty() {
            return fail("executes every registered test, but this one did not");
        }
        let named = |v: &Option<String>| v.as_deref().is_some_and(|s| !s.trim().is_empty());
        if !named(&self.config_id) {
            return fail("names its configuration, but this one has no configId");
        }
        if !named(&self.environment) {
            return fail("names its environment, but this one has no environment");
        }
        if self.revision.is_none() || self.revision_modified != Some(false) {
            return fail("is made from a committed revision with no uncommitted changes, but this one is not");
        }
        for role in ["requirements", "test_cases"] {
            if !self.inputs.iter().any(|i| i.role == role) {
                return fail(&format!("reads a {role} file, but this one lists none among its inputs"));
            }
        }
        if let Some(t) = self.tests.iter().find(|t| t.test_cases.is_empty()) {
            return fail(&format!("has a test case for every test, but {} cites none", t.id));
        }
        Ok(())
    }

    /// The run's profile records agree with each other, in both directions
    /// (Monarch TOR §2.2): with the header's `coverage_profiles` every test
    /// carries its profile and the summary's counts are the tests' states;
    /// without it, no test carries one (#20).
    fn check_profiles(&self) -> Result<(), String> {
        let Some(run) = &self.coverage_profiles else {
            if let Some(t) = self.tests.iter().find(|t| t.coverage_profile.is_some() || t.coverage.is_some()) {
                return Err(format!("tests: {} carries a coverage profile, but the run recorded no coverage_profiles", t.id));
            }
            return Ok(());
        };
        let mut counts = [0u64; 3];
        for t in &self.tests {
            let Some(p) = &t.coverage_profile else {
                return Err(format!("tests: {} carries no coverage profile, but the run recorded coverage_profiles", t.id));
            };
            let slot = ["collected", "absent", "unreadable"]
                .iter()
                .position(|s| *s == p.state)
                .ok_or_else(|| format!("tests: {}'s profile state {:?} is not collected, absent or unreadable", t.id, p.state))?;
            counts[slot] += 1;
            let collected = p.state == "collected";
            // Both ways: a profile that is not collected has neither, not
            // only one of them (#21 review).
            let digest_ok = if collected { p.bytes.is_some() && p.sha256.as_deref().is_some_and(is_sha256) } else { p.bytes.is_none() && p.sha256.is_none() };
            if !digest_ok {
                return Err(format!("tests: {}'s profile has bytes and a sha256 exactly when it is collected", t.id));
            }
            let reason_ok = if p.state == "unreadable" { p.reason.as_deref().is_some_and(|r| !r.trim().is_empty()) } else { p.reason.is_none() };
            if !reason_ok {
                return Err(format!("tests: {}'s profile has a reason exactly when it is unreadable", t.id));
            }
            if let Some(c) = &t.coverage {
                if c.test_run.is_some() && !c.eligible {
                    return Err(format!("tests: {} is attributed, but not eligible", t.id));
                }
                if !decision_fits(c, p, &t.id) {
                    return Err(format!(
                        "tests: {}'s coverage decision (in aggregate {}, eligible {}, reason {:?}) is not the one its profile gives (state {}, exited {}, fork-free {})",
                        t.id, c.in_aggregate, c.eligible, c.reason, p.state, p.exited, p.fork_free
                    ));
                }
            }
        }
        if counts != [run.collected, run.absent, run.unreadable] {
            return Err(format!(
                "coverageProfiles: the summary counts {}/{}/{} collected/absent/unreadable, but the tests' profiles are {}/{}/{}",
                run.collected, run.absent, run.unreadable, counts[0], counts[1], counts[2]
            ));
        }
        Ok(())
    }

    /// The number of tests with each status, in [`TestStatus::ALL`] order.
    pub fn counts(&self) -> [u64; 5] {
        let mut c = [0u64; 5];
        for t in &self.tests {
            c[TestStatus::ALL.iter().position(|s| *s == t.status).expect("every status is listed")] += 1;
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::revision::{RevisionId, SourceRevision, SourceState};
    use crate::InputArtifact;

    fn results(commit: Option<&str>, modified: Option<bool>) -> TestResults {
        TestResults {
            schema: MONARCH_SCHEMA.into(),
            path: "r.jsonl".into(),
            sha256: "0".repeat(64),
            monarch_version: "0.1.0".into(),
            mode: "development".into(),
            host_os: None,
            executable_path: "/work/t".into(),
            executable_sha256: "a".repeat(64),
            execution: None,
            config_id: None,
            environment: None,
            inputs: vec![],
            registered_tests: 0,
            target: "aarch64-apple-darwin".into(),
            rustc_version: "rustc 1.97.1".into(),
            revision: commit.map(str::to_string),
            revision_modified: modified,
            started_utc: String::new(),
            finished_utc: String::new(),
            tests: vec![],
            verdict: "fail".into(),
            complete: true,
            not_executed: vec![],
            unexplained: 0,
            binding: None,
            coverage_profiles: None,
            retries: None,
            trace_versions: None,
        }
    }

    fn object(sha: &str) -> InputArtifact {
        InputArtifact { role: "object".into(), path: "/work/t".into(), sha256: sha.into(), bytes: 1 }
    }

    fn rev(id: Option<&str>, state: SourceState) -> SourceRevision {
        SourceRevision { vcs: crate::revision::Vcs::Git, id: id.map(|r| RevisionId { revision: r.into(), repository_uuid: None, path: None }), state, ..Default::default() }
    }

    const C: &str = "1aa22502ed607cf46f2c8007c374c3c1b6da43a5";

    #[test]
    fn executable_by_digest() {
        let tr = results(None, None);
        let (same, other) = (object(&"a".repeat(64)), object(&"b".repeat(64)));
        assert_eq!(Binding::of(&tr, &[&other, &same], None).executable, Bound::Matches, "any analysed object");
        assert!(matches!(Binding::of(&tr, &[&other], None).executable, Bound::Differs { .. }));
        assert!(matches!(Binding::of(&tr, &[], None).executable, Bound::Unknown { .. }));
    }

    #[test]
    fn revision_cases() {
        let o = object(&"a".repeat(64));
        let r = |tr: &TestResults, s: Option<&SourceRevision>| Binding::of(tr, &[&o], s).revision;
        let clean = rev(Some(C), SourceState::Clean);
        assert_eq!(r(&results(Some(C), Some(false)), Some(&clean)), Bound::Matches);
        assert_eq!(r(&results(Some(&C[..7]), Some(false)), Some(&clean)), Bound::Matches, "an abbreviated commit");
        assert!(matches!(r(&results(Some("1aa2250"), Some(false)), Some(&rev(Some("1aa2251deadbeef"), SourceState::Clean))), Bound::Differs { .. }));
        assert!(matches!(r(&results(Some("abc1234"), Some(false)), Some(&clean)), Bound::Differs { .. }));
        for (tr, s, why) in [
            (results(None, None), Some(&clean), "Monarch recorded no"),
            (results(Some(C), Some(true)), Some(&clean), "uncommitted"),
            (results(Some(C), None), Some(&clean), "did not record whether"),
            (results(Some(C), Some(false)), None, "Butterfly recorded no"),
            (results(Some(C), Some(false)), Some(&rev(None, SourceState::Clean)), "Butterfly recorded no"),
            (results(Some(C), Some(false)), Some(&rev(Some(C), SourceState::Modified)), "differ from their revision"),
        ] {
            match r(&tr, s) {
                Bound::Unknown { reason } => assert!(reason.contains(why), "{reason}"),
                other => panic!("expected unknown ({why}), got {other:?}"),
            }
        }
        // a full SHA-1 commit is not a prefix match for a SHA-256 one
        let sha256_commit = format!("{C}{}", "0".repeat(24));
        assert!(matches!(r(&results(Some(C), Some(false)), Some(&rev(Some(&sha256_commit), SourceState::Clean))), Bound::Differs { .. }));
        let b = Binding::of(&results(Some(C), Some(false)), &[&o], Some(&clean));
        assert!(b.bound());
        assert_eq!(b.caveat("r.jsonl"), None);
        let unbound = Binding::of(&results(Some(C), Some(true)), &[&object(&"b".repeat(64))], Some(&clean));
        let c = unbound.caveat("r.jsonl").unwrap();
        assert!(c.contains("r.jsonl are not bound") && c.contains("the executable differs") && c.contains("source revision cannot be compared"), "{c}");
        // An SVN revision number is digits, like a commit prefix; it is
        // never compared with a Git commit.
        let svn = SourceRevision { vcs: crate::revision::Vcs::Svn, ..rev(Some("1234567"), SourceState::Clean) };
        match r(&results(Some("12345678"), Some(false)), Some(&svn)) {
            Bound::Unknown { reason } => assert!(reason.contains("not a git commit"), "{reason}"),
            other => panic!("expected unknown, got {other:?}"),
        }
    }

    /// Evidence written before #17 kept a disposition as its explanation
    /// alone. It loads, and is never credited (#17 review).
    #[test]
    fn a_phase_one_disposition_loads_as_legacy() {
        let row = |d: serde_json::Value| {
            serde_json::json!({"id": "t::a", "file": "src/lib.rs", "line": 1, "requirements": ["REQ-1"], "testType": "normal",
                "method": "low_level", "status": "fail", "durationMs": 1, "disposition": d})
        };
        let t: TestResult = serde_json::from_value(row(serde_json::json!("known defect PR-12"))).unwrap();
        let d = t.disposition.clone().unwrap();
        assert!(d.legacy && d.explanation == "known defect PR-12");
        assert!(d.check().unwrap_err().contains("re-ingest"), "no credit");
        let mut tr = results(None, None);
        tr.registered_tests = 1;
        tr.tests = vec![t.clone()];
        tr.check().expect("loads");
        // It stays legacy when the evidence is written again.
        let again: TestResult = serde_json::from_value(serde_json::to_value(&t).unwrap()).unwrap();
        assert!(again.disposition.unwrap().legacy);
        // The current shape is not legacy, and a malformed one is refused.
        let t: TestResult = serde_json::from_value(row(serde_json::json!({"explanation": "PR-12", "reviewer": "QA", "date": "2026-11-27"}))).unwrap();
        assert!(!t.disposition.unwrap().legacy);
        assert!(serde_json::from_value::<TestResult>(row(serde_json::json!(7))).is_err());
    }

    /// The review of aafc715: saved results that give a case's or a
    /// procedure's version twice are refused as they are read, whichever of
    /// two values comes last and when the two are the same; given once each,
    /// the same file is read, and in any order.
    #[test]
    fn a_version_given_twice_in_saved_results_is_refused() {
        let (a, b) = ("a".repeat(64), "b".repeat(64));
        let mut tr = results(None, None);
        tr.trace_versions = Some(TraceVersions {
            schema: None,
            case_versions: [("TC-1".to_string(), a.clone()), ("TC-2".to_string(), b.clone())].into(),
            procedure_versions: [("TP-1".to_string(), a.clone())].into(),
        });
        let text = serde_json::to_string(&tr).unwrap();
        let read = |text: &str| serde_json::from_str::<TestResults>(text);
        assert_eq!(read(&text).unwrap(), tr, "each identifier once");
        for (id, now) in [("TC-1", &a), ("TP-1", &a)] {
            let once = format!("\"{id}\":\"{now}\"");
            assert_eq!(text.matches(&once).count(), 1, "{once}");
            for (first, last) in [(&b, now), (now, &b), (now, now)] {
                let twice = text.replace(&once, &format!("\"{id}\":\"{first}\",\"{id}\":\"{last}\""));
                let e = read(&twice).unwrap_err().to_string();
                assert!(e.starts_with(&format!("the identifier \"{id}\" is given twice at line 1 column ")), "{id} {first} {last}: {e}");
            }
        }
        // the same identifiers in another order are the same versions
        let swapped = text.replace(&format!("\"TC-1\":\"{a}\",\"TC-2\":\"{b}\""), &format!("\"TC-2\":\"{b}\",\"TC-1\":\"{a}\""));
        assert_ne!(swapped, text);
        assert_eq!(read(&swapped).unwrap(), tr);
    }
}

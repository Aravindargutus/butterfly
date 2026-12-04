//! Binding a trace to a real Monarch run (BF-OMCDC-045, TOR-MON-new-4).
//!
//! Monarch starts the target once for each test. With its `--evidence`
//! directory it tells each start its test's ordinal, gives the runner
//! command the run's identifier, and after the run writes a sealed manifest
//! of the directory: the identifier, each ordinal's test, and the digests of
//! the results file and of every file the runner left there (the traces)
//! or that was put there before (the trace plan).
//!
//! [`bind_monarch`] binds one start's trace through that manifest to the
//! exact results file Monarch wrote. Nothing is taken on a caller's word:
//! - the manifest's seal covers its own contents;
//! - the results file is the one whose digest the manifest holds, and its
//!   header names the manifest's run;
//! - the trace and the plan are files the manifest lists, by digest;
//! - the trace was recorded as that run's start for that ordinal
//!   (`<invocation>-<ordinal>`), with that plan;
//! - the test at that ordinal is the same in the manifest and the results.
//!
//! A trace or a results file of another run of Monarch, even of the same
//! tests on the same image, fails one of these and is refused.
//!
//! Evaluations of different starts are never pooled here: one start is one
//! bound run. Both of a condition's evaluations can come from one test
//! (design H79).

use crate::reconstruct::Plan;
use crate::trace::{read_within, sha256_hex, Bound, Qualified, ResultRecord, Results, RunBinding, Trace};
use serde::{Deserialize, Serialize};

/// The name Monarch gives its manifest in the evidence directory.
pub const MANIFEST: &str = "monarch-evidence.json";
const SCHEMA: &str = "monarch-evidence/1";

/// Monarch's evidence manifest, field for field and in its order: the seal
/// is the digest of this structure serialised with `seal` empty.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub schema: String,
    pub invocation: String,
    pub results_sha256: Option<String>,
    pub tests: Vec<EvidenceTest>,
    pub files: Vec<EvidenceFile>,
    pub seal: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceTest {
    pub ordinal: u64,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceFile {
    pub name: String,
    pub sha256: String,
    pub bytes: u64,
}

impl Evidence {
    /// Parse a manifest and check its seal.
    pub fn read(bytes: &[u8]) -> Result<Evidence, RunBinding> {
        let no = |why: String| RunBinding(format!("the Monarch evidence manifest: {why}"));
        let evidence: Evidence = serde_json::from_slice(bytes).map_err(|e| no(e.to_string()))?;
        if evidence.schema != SCHEMA {
            return Err(no(format!("schema {:?}, expected {SCHEMA:?}", evidence.schema)));
        }
        let mut unsealed = evidence.clone();
        unsealed.seal = String::new();
        if sha256_hex(&serde_json::to_vec(&unsealed).expect("serialises")) != evidence.seal {
            return Err(no("its seal does not match its contents".into()));
        }
        if evidence.invocation.len() != 32 || !evidence.invocation.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(no("its run identifier is not 32 hexadecimal digits".into()));
        }
        Ok(evidence)
    }

    fn file(&self, name: &str) -> Result<&EvidenceFile, RunBinding> {
        let mut found = self.files.iter().filter(|f| f.name == name);
        match (found.next(), found.next()) {
            (Some(f), None) => Ok(f),
            (None, _) => Err(RunBinding(format!("the Monarch evidence manifest lists no file {name}"))),
            _ => Err(RunBinding(format!("the Monarch evidence manifest lists {name} twice"))),
        }
    }

    /// The name Monarch's run gives the start for `ordinal`: what the
    /// runner command passes the plugin as its run, and names its trace by.
    pub fn start(&self, ordinal: u32) -> String {
        format!("{}-{ordinal}", self.invocation)
    }
}

/// Bind the trace of the start for `ordinal` to Monarch's results.
/// `manifest` and `results` are the bytes of Monarch's evidence manifest
/// and of the results file it wrote (JSON Lines, `monarch-result/1`);
/// `trace_name` and `plan_name` are the names of the trace and of the plan
/// file in the evidence directory.
pub fn bind_monarch(manifest: &[u8], results: &[u8], ordinal: u32, trace_name: &str, trace: &[u8], plan_name: &str, plan: &Plan) -> Result<Bound, RunBinding> {
    let (evidence, records) = run_map(manifest, results)?;
    let no = |why: String| Err(RunBinding(why));
    let record = records.into_iter().find(|r| r.get("ordinal").and_then(|o| o.as_u64()) == Some(u64::from(ordinal)));
    let record = record.ok_or_else(|| RunBinding(format!("the results hold no test with ordinal {ordinal}")))?;
    let text = |key: &str| record.get(key).and_then(|v| v.as_str()).map(str::to_owned).ok_or_else(|| RunBinding(format!("the results' test record has no {key}")));
    let (test, status) = (text("id")?, text("status")?);
    let requirements = match record.get("requirements").and_then(|r| r.as_array()) {
        Some(items) => items.iter().filter_map(|r| r.as_str().map(str::to_owned)).collect(),
        None => return no("the results' test record has no requirements".into()),
    };
    // The same test at that ordinal in the manifest.
    let listed: Vec<&EvidenceTest> = evidence.tests.iter().filter(|t| t.ordinal == u64::from(ordinal)).collect();
    if listed.len() != 1 || listed[0].id != test {
        return no(format!("the evidence manifest and the results disagree on the test at ordinal {ordinal}"));
    }
    let trace = sealed_trace(&evidence, ordinal, trace_name, trace, plan_name, plan)?;
    let results = Results { run_id: evidence.start(ordinal), records: vec![ResultRecord { ordinal, test, status, requirements }] };
    Ok(Bound::from_parts(trace, results))
}

/// The listing start of a Monarch run: ordinal 0, where the target lists
/// its tests and runs none. It is checked as every start is (the whole run's
/// map, the seal, the trace and plan files, the run id, the plan) and its
/// configuration must be a qualified one, but it has no test record and is
/// never reconstructed: it gives no evaluations
/// (object-mcdc-cli-and-viewer.md §6.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listing {
    /// `<invocation>-0`.
    pub run_id: String,
    /// The qualified configuration it ran in.
    pub configuration: String,
}

/// Bind the listing start's trace ([`Listing`]).
pub fn bind_listing(manifest: &[u8], results: &[u8], trace_name: &str, trace: &[u8], plan_name: &str, plan: &Plan, qualified: &[Qualified]) -> Result<Listing, RunBinding> {
    let trace = bind_listing_trace(manifest, results, trace_name, trace, plan_name, plan)?;
    let configuration = trace.header.qualified_as(qualified).map_err(RunBinding)?.name.clone();
    Ok(Listing { run_id: trace.header.run_id.clone(), configuration })
}

/// The listing start's trace, with every check of [`bind_listing`] but the
/// configuration's: for a campaign whose configuration is not (yet)
/// approved, which earns no credit but is still checked whole.
pub fn bind_listing_trace(manifest: &[u8], results: &[u8], trace_name: &str, trace: &[u8], plan_name: &str, plan: &Plan) -> Result<Trace, RunBinding> {
    let (evidence, _) = run_map(manifest, results)?;
    sealed_trace(&evidence, 0, trace_name, trace, plan_name, plan)
}

/// The checks of the whole run, before any start is chosen: the manifest's
/// seal, the results it seals, the full test map (review of 209f424) and the
/// results' header. Returns the manifest and the results' test records.
fn run_map(manifest: &[u8], results: &[u8]) -> Result<(Evidence, Vec<serde_json::Value>), RunBinding> {
    let evidence = Evidence::read(manifest)?;
    let no = |why: String| Err(RunBinding(why));
    // The results are the ones Monarch wrote in this run.
    if evidence.results_sha256.as_deref() != Some(sha256_hex(results).as_str()) {
        return no("the results are not the ones the Monarch evidence manifest seals".into());
    }
    let mut header = None;
    let mut records = Vec::new();
    for (n, line) in results.split(|b| *b == b'\n').filter(|l| !l.is_empty()).enumerate() {
        let value: serde_json::Value = serde_json::from_slice(line).map_err(|e| RunBinding(format!("the results, line {}: {e}", n + 1)))?;
        match value.get("record").and_then(|r| r.as_str()) {
            Some("header") if header.is_some() => return no("the results have two headers".into()),
            Some("header") => header = Some(value),
            Some("test") => records.push(value),
            _ => {}
        }
    }
    // The whole map, before any boot is chosen (review of 209f424): the
    // manifest lists ordinals 1 to n in order, once each, and the results'
    // test records are those same tests at those same ordinals, in the same
    // order. One entry wrong anywhere refuses every boot of the run.
    for (n, t) in evidence.tests.iter().enumerate() {
        if t.ordinal != n as u64 + 1 {
            return no(format!("the evidence manifest's tests are not ordinals 1 to {} in order (entry {} is ordinal {})", evidence.tests.len(), n + 1, t.ordinal));
        }
    }
    let in_results: Vec<(Option<u64>, Option<&str>)> = records.iter().map(|r| (r.get("ordinal").and_then(|o| o.as_u64()), r.get("id").and_then(|i| i.as_str()))).collect();
    let in_manifest: Vec<(Option<u64>, Option<&str>)> = evidence.tests.iter().map(|t| (Some(t.ordinal), Some(t.id.as_str()))).collect();
    if in_results != in_manifest {
        return no(format!("the evidence manifest's test map {in_manifest:?} is not the results' {in_results:?}"));
    }
    let header = header.ok_or_else(|| RunBinding("the results have no header".into()))?;
    if header.get("schema").and_then(|s| s.as_str()) != Some("monarch-result/1") {
        return no("the results are not of schema monarch-result/1".into());
    }
    if header.get("invocation").and_then(|s| s.as_str()) != Some(evidence.invocation.as_str()) {
        return no("the results are of another run of Monarch than the evidence manifest".into());
    }
    Ok((evidence, records))
}

/// One start's trace: the trace and the plan are files the manifest seals,
/// the trace is of this run's start `ordinal`, and it was recorded with
/// `plan`.
fn sealed_trace(evidence: &Evidence, ordinal: u32, trace_name: &str, trace: &[u8], plan_name: &str, plan: &Plan) -> Result<Trace, RunBinding> {
    let no = |why: String| Err(RunBinding(why));
    if evidence.file(trace_name)?.sha256 != sha256_hex(trace) {
        return no(format!("the trace is not the {trace_name} the Monarch evidence manifest seals"));
    }
    if evidence.file(plan_name)?.sha256 != plan.digest() {
        return no(format!("the plan is not the {plan_name} the Monarch evidence manifest seals"));
    }
    let limit = crate::trace::max_trace_bytes().map_err(|e| RunBinding(format!("the trace: {e}")))?;
    let trace = read_within(trace, limit).map_err(|e| RunBinding(format!("the trace: {e}")))?;
    let start = evidence.start(ordinal);
    if trace.header.run_id != start {
        return no(format!("the trace is of run {}, not of this Monarch run's start {start}", trace.header.run_id));
    }
    if trace.header.plan_digest != plan.digest() {
        return no("the trace was recorded with another plan".into());
    }
    Ok(trace)
}

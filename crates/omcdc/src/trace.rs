//! The sealed trace `butterfly-cond-trace/1` (BF-OMCDC-040, 041, 042) and the
//! sealed run manifest binding a trace to its Monarch results (BF-OMCDC-045).
//!
//! Layout:
//!
//! - One JSON header line, ending in `\n`.
//! - Fixed 64-byte records, little-endian:
//!   `kind u8 · irq u8 · vcpu u8 · nregs u8 · pad u32 · addr u64 · cpsr u64 ·
//!   sp u64 · regs [u64; 4]`.
//!   - `kind = 0`: an observation point.
//!   - `kind = 1`: a Monarch boundary call. `regs[0]` is the boundary kind
//!     (0 begin, 1 end, 2 run end) and `regs[1]` the test ordinal.
//! - One end record: `kind = 0xFF`, the record count in `addr`, and in
//!   `regs` the SHA-256 of every byte before the end record, the header
//!   included.
//!
//! A truncated, edited or appended trace fails the seal and is refused.
//!
//! The seals (trace and manifest) are unkeyed SHA-256. They detect
//! corruption and accidental mix-ups, not forgery: whoever rewrites the
//! trace, the results and the manifest together passes. Protection against
//! forgery is configuration management's job, not the seal's (M5).

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;

pub const FORMAT: &str = "butterfly-cond-trace/1";
pub const RECORD: usize = 64;
const END: u8 = 0xFF;

/// The trace header (BF-OMCDC-041).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Header {
    pub format: String,
    pub run_id: String,
    pub plan_digest: String,
    /// Loaded-image digests by region name (BF-OMCDC-030, 034).
    pub image_digests: Vec<(String, String)>,
    /// The SHA-256 of the code of the QEMU that ran, as loaded in its
    /// process and measured there by the plugin (BF-OMCDC-041, 060;
    /// [`loaded_code_sha256`]).
    pub qemu_sha256: String,
    /// The machine and CPU model of that QEMU's own command line.
    pub machine: String,
    pub cpu: String,
    /// The QEMU options that can change what the guest sees or give access
    /// to it (`semihosting`, `nodefaults`, `serial:<value>`,
    /// `loader:<properties>`, …), with `M` and `cpu` where the machine and
    /// CPU options come, in command-line order, joined by `;`. QEMU applies
    /// its options in order, so launches ordered differently differ here.
    /// The plugin refuses any option it does not know.
    pub options: String,
    pub plugin_api: u32,
    /// The SHA-256 of the plugin's code as loaded in that process.
    pub plugin_sha256: String,
    pub vcpus: u32,
    pub boundary_addr: u64,
    /// The executable region the plugin hashed and watched (BF-OMCDC-034).
    pub text_addr: u64,
    pub text_len: u64,
    /// The loadable segments the plugin hashed in guest memory before the
    /// first guest instruction ran (BF-OMCDC-030). Empty: the run carries
    /// only `.text` evidence, and gives no flight credit.
    #[serde(default)]
    pub segments: Vec<Segment>,
    /// Additional code the plugin allowed to execute and protected against
    /// stores. Must equal the declared harness's `.text`, or be empty.
    pub guarded: Vec<(u64, u64)>,
    /// Whether the plugin failed the run on any instruction outside the
    /// executable region and the guarded code: nothing else ran.
    #[serde(default)]
    pub confined: bool,
}

/// One qualified configuration (BF-OMCDC-060): a QEMU executable, the
/// machine and CPU model it emulates, its plugin API version and the plugin
/// binary. `name` and `qemu_version` describe the entry; the executable is
/// identified by its digest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Qualified {
    pub name: String,
    pub qemu_version: String,
    pub qemu_sha256: String,
    pub machine: String,
    pub cpu: String,
    /// As [`Header::options`]: empty when none is given.
    pub options: String,
    pub plugin_api: u32,
    pub plugin_sha256: String,
}

impl Qualified {
    fn is_digest(s: &str) -> bool {
        s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }

    /// Whether the entry identifies a configuration at all: a name, the
    /// QEMU version it is of, two SHA-256 digests, a machine, a CPU model,
    /// and a plugin API of at least 6.
    pub fn is_complete(&self) -> bool {
        Self::is_digest(&self.qemu_sha256)
            && Self::is_digest(&self.plugin_sha256)
            && !self.machine.is_empty()
            && !self.cpu.is_empty()
            && self.plugin_api >= 6
            && !self.name.trim().is_empty()
            && !self.qemu_version.trim().is_empty()
    }
}

impl Header {
    /// The qualified configuration this run was made in: the entry of
    /// `list` that every measured part of the header equals. `Err` says
    /// what the run's configuration is when no entry does.
    pub fn qualified_as<'a>(&self, list: &'a [Qualified]) -> Result<&'a Qualified, String> {
        if let Some(bad) = list.iter().find(|q| !q.is_complete()) {
            return Err(format!("the qualified configuration {:?} is incomplete", bad.name));
        }
        let same = |q: &&Qualified| {
            q.qemu_sha256 == self.qemu_sha256
                && q.plugin_sha256 == self.plugin_sha256
                && q.machine == self.machine
                && q.cpu == self.cpu
                && q.options == self.options
                && q.plugin_api == self.plugin_api
        };
        list.iter().find(same).ok_or_else(|| {
            format!(
                "the run's configuration is no qualified one (QEMU {}, machine {}, cpu {}, options {:?}, plugin API {}, plugin {}; {} qualified)",
                self.qemu_sha256,
                self.machine,
                self.cpu,
                self.options,
                self.plugin_api,
                self.plugin_sha256,
                list.len()
            )
        })
    }
}

/// The SHA-256 of the read-only code a program or shared object at `path`
/// is loaded with: the digest the plugin takes of the running QEMU and of
/// itself from memory, computed from the file. It is what a
/// qualified-configuration entry holds.
/// - Mach-O: the `__TEXT` segment (header, code and constants).
/// - ELF: every `PT_LOAD` segment that is not writable, in header order,
///   over its file-backed length.
pub fn loaded_code_sha256(path: &std::path::Path) -> Result<String, String> {
    use object::read::elf::{FileHeader, ProgramHeader};
    use object::read::macho::{MachHeader, Segment as _};
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let no = |why: &str| format!("{}: {why}", path.display());
    let mut hash = Sha256::new();
    match object::FileKind::parse(&*bytes).map_err(|e| no(&e.to_string()))? {
        object::FileKind::MachO64 => {
            let header = object::macho::MachHeader64::<object::Endianness>::parse(&*bytes, 0).map_err(|e| no(&e.to_string()))?;
            let endian = header.endian().map_err(|e| no(&e.to_string()))?;
            let mut commands = header.load_commands(endian, &*bytes, 0).map_err(|e| no(&e.to_string()))?;
            let mut found = false;
            while let Some(command) = commands.next().map_err(|e| no(&e.to_string()))? {
                if let Some((segment, _)) = command.segment_64().map_err(|e| no(&e.to_string()))? {
                    let (off, size) = segment.file_range(endian);
                    if segment.name() == b"__TEXT" && off == 0 && size == segment.vmsize(endian) && size > 0 {
                        hash.update(bytes.get(..size as usize).ok_or_else(|| no("__TEXT lies outside the file"))?);
                        found = true;
                    }
                }
            }
            if !found {
                return Err(no("no __TEXT segment mapped from the start of the file"));
            }
        }
        object::FileKind::Elf64 => {
            let header = object::elf::FileHeader64::<object::Endianness>::parse(&*bytes).map_err(|e| no(&e.to_string()))?;
            let endian = header.endian().map_err(|e| no(&e.to_string()))?;
            let mut found = false;
            for ph in header.program_headers(endian, &*bytes).map_err(|e| no(&e.to_string()))? {
                if ph.p_type(endian) == object::elf::PT_LOAD && ph.p_flags(endian) & object::elf::PF_W == 0 && ph.p_filesz(endian) > 0 {
                    hash.update(ph.data(endian, &*bytes).map_err(|_| no("a segment lies outside the file"))?);
                    found = true;
                }
            }
            if !found {
                return Err(no("no read-only loadable segment"));
            }
        }
        other => return Err(no(&format!("{other:?} is neither a 64-bit Mach-O nor a 64-bit ELF image"))),
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// One file-backed loadable segment: physical address, file-backed length
/// and the digest of those bytes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Segment {
    pub addr: u64,
    pub len: u64,
    pub sha256: String,
}

/// One record (BF-OMCDC-042).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    pub kind: Kind,
    pub irq: u8,
    pub vcpu: u8,
    pub addr: u64,
    pub cpsr: u64,
    pub sp: u64,
    pub regs: [u64; 4],
    pub nregs: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Point,
    Boundary,
}

/// A Monarch boundary, decoded from a boundary record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boundary {
    Begin(u32),
    End(u32),
    RunEnd,
}

impl Record {
    pub fn point(addr: u64, cpsr: u64, sp: u64, regs: &[u64]) -> Record {
        let mut r = [0u64; 4];
        r[..regs.len()].copy_from_slice(regs);
        Record { kind: Kind::Point, irq: 0, vcpu: 0, addr, cpsr, sp, regs: r, nregs: regs.len() as u8 }
    }

    pub fn boundary(addr: u64, b: Boundary) -> Record {
        let (k, ord) = match b {
            Boundary::Begin(o) => (0, o),
            Boundary::End(o) => (1, o),
            Boundary::RunEnd => (2, 0),
        };
        Record { kind: Kind::Boundary, irq: 0, vcpu: 0, addr, cpsr: 0, sp: 0, regs: [k, ord as u64, 0, 0], nregs: 2 }
    }

    pub fn as_boundary(&self) -> Option<Boundary> {
        // Both arguments (kind and ordinal) must have been captured: a
        // boundary with fewer registers is not decoded as Begin(0)
        // (prototype review 2).
        if self.kind != Kind::Boundary || self.nregs < 2 {
            return None;
        }
        // An ordinal is 1 to 4294967295 (TOR-MON-307): a larger one is not
        // taken for another, and the run's end carries 0 (review of
        // 209f424).
        let ordinal = u32::try_from(self.regs[1]).ok().filter(|k| *k >= 1);
        match self.regs[0] {
            0 => ordinal.map(Boundary::Begin),
            1 => ordinal.map(Boundary::End),
            2 if self.regs[1] == 0 => Some(Boundary::RunEnd),
            _ => None,
        }
    }

    /// EL from `cpsr` bits 3:2 and SPSel from bit 0 (BF-OMCDC-042).
    pub fn el(&self) -> u8 {
        (self.cpsr >> 2 & 3) as u8
    }
    pub fn spsel(&self) -> u8 {
        (self.cpsr & 1) as u8
    }

    fn encode(&self, out: &mut Vec<u8>) {
        out.push(match self.kind {
            Kind::Point => 0,
            Kind::Boundary => 1,
        });
        out.extend_from_slice(&[self.irq, self.vcpu, self.nregs, 0, 0, 0, 0]);
        for v in [self.addr, self.cpsr, self.sp] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for v in self.regs {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

/// Why a trace was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TraceError {
    Header(String),
    /// The record area is not a whole number of records.
    Ragged(usize),
    NoEndRecord,
    /// The end record is not the last record.
    DataAfterEnd,
    Count {
        sealed: u64,
        found: u64,
    },
    Seal,
    BadRecord {
        index: u64,
        why: String,
    },
    /// The trace is larger than the configured limit (BF-OMCDC-044).
    TooLarge {
        bytes: u64,
        limit: u64,
    },
    /// `BUTTERFLY_MAX_TRACE_MB` is not a whole number of megabytes.
    Limit(String),
}

impl fmt::Display for TraceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TraceError::Header(w) => write!(f, "trace header: {w}"),
            TraceError::Ragged(n) => write!(f, "trace records: {n} bytes is not a whole number of {RECORD}-byte records"),
            TraceError::NoEndRecord => write!(f, "trace has no end record: truncated"),
            TraceError::DataAfterEnd => write!(f, "trace has records after its end record: appended"),
            TraceError::Count { sealed, found } => write!(f, "trace seals {sealed} records but holds {found}"),
            TraceError::Seal => write!(f, "trace seal does not match its contents: edited"),
            TraceError::BadRecord { index, why } => write!(f, "trace record {index}: {why}"),
            TraceError::TooLarge { bytes, limit } => write!(f, "trace of {bytes} bytes passes the limit of {limit} ({MAX_TRACE_ENV}): volume is refused, never sampled"),
            TraceError::Limit(v) => write!(f, "{MAX_TRACE_ENV}={v:?} is not a whole number of megabytes, at least 1"),
        }
    }
}

/// Writes a sealed trace.
pub struct Writer {
    bytes: Vec<u8>,
    count: u64,
}

impl Writer {
    pub fn new(header: &Header) -> Writer {
        let mut bytes = serde_json::to_vec(header).expect("header serialises");
        bytes.push(b'\n');
        Writer { bytes, count: 0 }
    }

    pub fn push(&mut self, r: &Record) {
        r.encode(&mut self.bytes);
        self.count += 1;
    }

    pub fn finish(mut self) -> Vec<u8> {
        let digest = Sha256::digest(&self.bytes);
        let mut end = vec![END, 0, 0, 0, 0, 0, 0, 0];
        end.extend_from_slice(&self.count.to_le_bytes());
        end.extend_from_slice(&[0u8; 16]);
        end.extend_from_slice(&digest);
        debug_assert_eq!(end.len(), RECORD);
        self.bytes.extend_from_slice(&end);
        self.bytes
    }
}

/// A trace that passed its seal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trace {
    pub header: Header,
    pub records: Vec<Record>,
}

/// Read and verify a sealed trace (BF-OMCDC-040). Nothing is tolerated: one
/// lost or added record changes a vector.
pub fn read(bytes: &[u8]) -> Result<Trace, TraceError> {
    let nl = bytes.iter().position(|&b| b == b'\n').ok_or_else(|| TraceError::Header("no header line".into()))?;
    let header: Header = serde_json::from_slice(&bytes[..nl]).map_err(|e| TraceError::Header(e.to_string()))?;
    if header.format != FORMAT {
        return Err(TraceError::Header(format!("format {:?}, expected {FORMAT:?}", header.format)));
    }
    // BF-OMCDC-041 / 060: v1 is one vCPU, plugin API 6 or later (D5).
    if header.vcpus != 1 {
        return Err(TraceError::Header(format!("{} vCPUs; v1 traces exactly one", header.vcpus)));
    }
    if header.plugin_api < 6 {
        return Err(TraceError::Header(format!("plugin API {}; at least 6 is required", header.plugin_api)));
    }
    let body = &bytes[nl + 1..];
    if body.len() % RECORD != 0 {
        return Err(TraceError::Ragged(body.len()));
    }
    let n = body.len() / RECORD;
    let end_at = (0..n).find(|&i| body[i * RECORD] == END).ok_or(TraceError::NoEndRecord)?;
    if end_at + 1 != n {
        return Err(TraceError::DataAfterEnd);
    }
    let end = &body[end_at * RECORD..];
    let sealed = u64_at(end, 8);
    if sealed != end_at as u64 {
        return Err(TraceError::Count { sealed, found: end_at as u64 });
    }
    if end[1..8].iter().chain(&end[16..32]).any(|&b| b != 0) {
        return Err(TraceError::BadRecord { index: end_at as u64, why: "end record padding is not zero".into() });
    }
    let digest = Sha256::digest(&bytes[..nl + 1 + end_at * RECORD]);
    if digest.as_slice() != &end[32..64] {
        return Err(TraceError::Seal);
    }
    let mut records = Vec::with_capacity(end_at);
    for i in 0..end_at {
        let b = &body[i * RECORD..(i + 1) * RECORD];
        let kind = match b[0] {
            0 => Kind::Point,
            1 => Kind::Boundary,
            k => return Err(TraceError::BadRecord { index: i as u64, why: format!("unknown kind {k}") }),
        };
        let nregs = b[3];
        if nregs > 4 {
            return Err(TraceError::BadRecord { index: i as u64, why: format!("{nregs} registers, at most 4") });
        }
        let mut regs = [0u64; 4];
        for (j, r) in regs.iter_mut().enumerate() {
            *r = u64_at(b, 32 + 8 * j);
        }
        if regs[nregs as usize..].iter().any(|&r| r != 0) || b[4..8].iter().any(|&x| x != 0) {
            return Err(TraceError::BadRecord { index: i as u64, why: "bytes past the carried registers are not zero".into() });
        }
        if b[2] != 0 {
            return Err(TraceError::BadRecord { index: i as u64, why: format!("vCPU {}; v1 traces one vCPU", b[2]) });
        }
        records.push(Record { kind, irq: b[1], vcpu: b[2], nregs, addr: u64_at(b, 8), cpsr: u64_at(b, 16), sp: u64_at(b, 24), regs });
    }
    Ok(Trace { header, records })
}

/// The environment variable holding the trace limit, in mebibytes
/// (BF-OMCDC-044); the plugin reads the same one.
pub const MAX_TRACE_ENV: &str = "BUTTERFLY_MAX_TRACE_MB";
/// The limit when the variable is not set.
pub const DEFAULT_MAX_TRACE_MB: u64 = 256;

/// The configured trace limit in bytes.
pub fn max_trace_bytes() -> Result<u64, TraceError> {
    match std::env::var(MAX_TRACE_ENV) {
        Err(_) => Ok(DEFAULT_MAX_TRACE_MB << 20),
        Ok(v) => v.trim().parse::<u64>().ok().filter(|n| (1..=1 << 40).contains(n)).map(|n| n << 20).ok_or(TraceError::Limit(v)),
    }
}

/// [`read`], after refusing a trace of more than `limit` bytes: the ingest
/// enforces the limit itself, whatever wrote the trace.
pub fn read_within(bytes: &[u8], limit: u64) -> Result<Trace, TraceError> {
    if bytes.len() as u64 > limit {
        return Err(TraceError::TooLarge { bytes: bytes.len() as u64, limit });
    }
    read(bytes)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// One Monarch results record, as far as binding and credit need it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultRecord {
    pub ordinal: u32,
    pub test: String,
    /// Monarch status: `pass`, `fail`, `panic`, `timeout`, `crash`.
    pub status: String,
    pub requirements: Vec<String>,
}

/// A Monarch run's results, as far as binding and credit need them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Results {
    pub run_id: String,
    pub records: Vec<ResultRecord>,
}

/// The sealed run manifest (BF-OMCDC-045, TOR-MON-new-4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub run_id: String,
    pub trace_sha256: String,
    pub results_sha256: String,
    pub plan_digest: String,
    /// Ordinal → test id, as the runner recorded it.
    pub map: Vec<(u32, String)>,
    /// SHA-256 over the canonical JSON of every other field.
    pub seal: String,
}

impl Manifest {
    fn body_digest(&self) -> String {
        let mut m = self.clone();
        m.seal = String::new();
        sha256_hex(&serde_json::to_vec(&m).expect("manifest serialises"))
    }

    pub fn sealed(mut self) -> Manifest {
        self.seal = self.body_digest();
        self
    }

    pub fn seal_ok(&self) -> bool {
        self.seal == self.body_digest()
    }
}

/// Why a trace and a results file are not one run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunBinding(pub String);

impl fmt::Display for RunBinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "run-binding: {}", self.0)
    }
}

/// A trace and its Monarch results, bound by a sealed manifest. Only [`bind`]
/// makes one, and reconstruction accepts nothing else, so other results can
/// never be paired with a bound trace (prototype review 2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bound {
    trace: Trace,
    results: Results,
}

impl Bound {
    /// A trace and results that a binding in this crate has checked.
    pub(crate) fn from_parts(trace: Trace, results: Results) -> Bound {
        Bound { trace, results }
    }

    /// The qualified configuration this start ran in, without reconstructing
    /// it: for a start that gives no evaluations, such as one whose test did
    /// not pass (object-mcdc-cli-and-viewer.md §6.3).
    pub fn configuration<'a>(&self, qualified: &'a [Qualified]) -> Result<&'a Qualified, String> {
        self.trace.header.qualified_as(qualified)
    }
    pub fn trace(&self) -> &Trace {
        &self.trace
    }
    pub fn results(&self) -> &Results {
        &self.results
    }
}

/// Bind a trace and a results file through the sealed manifest
/// (BF-OMCDC-045). Run before any pairing. Parses both from the bytes it
/// checks, so what is reconstructed is exactly what was bound (M6).
pub fn bind(trace_bytes: &[u8], results_bytes: &[u8], manifest: Option<&Manifest>) -> Result<Bound, RunBinding> {
    let trace = max_trace_bytes().and_then(|limit| read_within(trace_bytes, limit)).map_err(|e| RunBinding(format!("the trace: {e}")))?;
    let results: Results = serde_json::from_slice(results_bytes).map_err(|e| RunBinding(format!("the results: {e}")))?;
    let m = manifest.ok_or_else(|| RunBinding("no run manifest".into()))?;
    if !m.seal_ok() {
        return Err(RunBinding("the manifest's seal does not match its contents".into()));
    }
    let ids = [&m.run_id, &trace.header.run_id, &results.run_id];
    if ids.iter().any(|id| *id != &m.run_id) {
        return Err(RunBinding(format!("run identifiers differ: manifest {}, trace {}, results {}", m.run_id, trace.header.run_id, results.run_id)));
    }
    if sha256_hex(trace_bytes) != m.trace_sha256 {
        return Err(RunBinding("the trace is not the one the manifest seals".into()));
    }
    if sha256_hex(results_bytes) != m.results_sha256 {
        return Err(RunBinding("the results are not the ones the manifest seals".into()));
    }
    if m.plan_digest != trace.header.plan_digest {
        return Err(RunBinding("the trace's plan is not the manifest's".into()));
    }
    let mut from_results: Vec<(u32, String)> = results.records.iter().map(|r| (r.ordinal, r.test.clone())).collect();
    from_results.sort();
    if from_results.windows(2).any(|w| w[0].0 == w[1].0) {
        return Err(RunBinding("an ordinal appears twice in the results".into()));
    }
    let mut from_manifest = m.map.clone();
    from_manifest.sort();
    if from_results != from_manifest {
        return Err(RunBinding("the manifest's ordinal-to-test map differs from the results records".into()));
    }
    Ok(Bound { trace, results })
}

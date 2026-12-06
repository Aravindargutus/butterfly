//! From trace records to evaluations (BF-OMCDC-043, 050, 052).
//!
//! The plan says what each traced address is. One address may hold several
//! roles (BF-OMCDC-016), for example a returned `bool`'s outcome at `ret`,
//! which is also the function's return. The roles are:
//! - a condition point of a compiled copy;
//! - that copy's outcome point;
//! - a return of the function holding copies.
//!
//! Records are read in order:
//!
//! 1. **Test windows.** Records between begin(k) and end(k) belong to test k.
//!    - Boundaries must come in order, once each, and every ordinal of the
//!      results must have its window.
//!    - At end(k), every evaluation still open becomes incomplete. A record
//!      in the next window never extends or closes it (H73).
//! 2. **Keys.** An evaluation is open per (copy, SP, EL, SPSel, IRQ depth).
//!    - A condition point opens one, or extends the open one.
//!    - Reaching the *same point* (address) again before the outcome means a
//!      new entry: the old evaluation is incomplete, and a new one opens.
//!    - A second point of the same condition, at another address, must agree
//!      with the first. A disagreement contradicts the mapping.
//!    - The outcome point closes the evaluation, under its key: the
//!      outcome's SP minus the role's `sp_delta`, so an outcome read at `ret`
//!      with the caller's SP still finds its frame.
//!    - An outcome with nothing open in its window is an *orphan*, and earns
//!      nothing.
//! 3. **Checks** (BF-OMCDC-052), at the outcome. Any failure is
//!    `trace-contradicts-mapping`, and that copy then gives no credit at all.
//!    - *Path* (052.3): every condition on the evaluated path was observed,
//!      and no control-dependent point was observed off it.
//!    - *Outcome* (052.1): the tree's outcome equals the observed outcome.
//!    - *Entry* (052.5, at each condition point): the records just before
//!      the point's are its lead's ([`Lead`]), and for a point that reads
//!      flags they are the flags its compare gives for the register that
//!      compare recorded (052.2 for immediate compares).
//!
//!    An evaluation that never reaches its outcome (boundary, return,
//!    re-entry, trace end) is *incomplete*: it is counted and gives nothing.
//!
//! **Refused outright:**
//! - a plan that reads a register the record did not carry (or past 4);
//! - a record from a vCPU other than 0 (v1 is single-vCPU);
//! - duplicate ordinals;
//! - a plan that does not match the trace's plan digest.
//!
//! **Not yet here:**
//! - operand recomputation (052.2) beyond immediate compares, and the
//!   conditional-compare template check (052.4);
//! - the static uniqueness proof (020), which belongs to the plan's producer.

use crate::cc::{Nzcv, ValueFn};
use crate::decision::{Decision, Val, WalkError};
use crate::pairs::{EvalId, Evaluation};
use crate::trace::{sha256_hex, Bound, Boundary, Kind, Qualified, Record, ResultRecord, Results, Segment};
use std::collections::{BTreeMap, BTreeSet};

/// What a traced address is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Role {
    /// Condition `cond` of compiled copy `copy`. `control_dependent`: the
    /// point runs only when the source evaluates the condition
    /// (BF-OMCDC-021), so observing it off the path is a contradiction.
    Condition { copy: String, cond: usize, value: ValueFn, reg: usize, control_dependent: bool },
    /// The outcome point of `copy`. The evaluation's key SP is the record's SP
    /// minus `sp_delta`: 0 for a then/else entry, and the frame size for an
    /// outcome read at `ret` (BF-OMCDC-017).
    Outcome { copy: String, value: ValueFn, reg: usize, sp_delta: u64 },
    /// A return of the function that holds `copies`. In a function with a
    /// frame, the frame's SP is below the SP at `ret`. A `frameless` function
    /// keeps one SP throughout and cannot recurse, so its open evaluations at
    /// exactly that SP die too.
    Return { copies: Vec<String>, frameless: bool },
}

/// What must run just before a condition point for the point to be an
/// evaluation of its condition (review of 1d9a091): the straight-line code
/// from the instruction that produces what the point tests, up to the
/// point. The mapper shows that no branch of the function enters it past
/// its start; a computed branch can, so the trace is checked too. Each of
/// `addrs` is traced, and a record at the point must directly follow
/// records at exactly these addresses, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lead {
    pub addrs: Vec<u64>,
    /// For a point that reads flags: the compare at the last of `addrs`,
    /// whose record carries the compared register in slot 0. The flags at
    /// the point must be the ones that compare gives for that value.
    pub compare: Option<Compare>,
}

/// `cmp`/`subs reg, #imm` (or, with `add`, `cmn`/`adds`) on `bits` bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Compare {
    pub add: bool,
    pub imm: u64,
    pub bits: u32,
}

impl Compare {
    /// The flags it leaves for the register value `reg`.
    pub fn flags(&self, reg: u64) -> Nzcv {
        if self.add {
            Nzcv::cmn(reg, self.imm, self.bits)
        } else {
            Nzcv::cmp(reg, self.imm, self.bits)
        }
    }
}

/// Indirect calls in the whole image. A plain BLR records the named target
/// register in slot 0. None means this call form cannot expose its effective
/// target to the plugin, so executing it is grounds for refusal.
///
/// Returns and indirect jumps are checked the same way (`transfers`): each
/// names the register holding its destination (`None`: an authenticated
/// form, whose destination the plugin cannot read) and which of `groups`
/// holds the destinations the mapper's analysis allowed it: for a return,
/// the instructions its function may return to; for an indirect jump, any
/// callable address or any instruction of its own function.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IndirectCalls {
    pub sites: BTreeMap<u64, Option<u8>>,
    pub targets: BTreeSet<u64>,
    pub transfers: BTreeMap<u64, (Option<u8>, usize)>,
    pub groups: Vec<BTreeSet<u64>>,
}

impl IndirectCalls {
    /// Every site with the register it captures.
    fn captures(&self) -> impl Iterator<Item = (u64, Option<u8>)> + '_ {
        self.sites.iter().map(|(a, r)| (*a, *r)).chain(self.transfers.iter().map(|(a, (r, _))| (*a, *r)))
    }
}

/// The trace plan: decisions by copy, and roles by address.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub decisions: BTreeMap<String, Decision>,
    pub roles: BTreeMap<u64, Vec<Role>>,
    /// The general register (`xN`) the plugin captures into a record's slot 0
    /// at an address: the tested register of a `cbz`/`tbz` point. Without an
    /// entry, slot 0 holds `x0`.
    pub capture: BTreeMap<u64, u8>,
    /// The flight image region the plan was mapped from: the SHA-256 of its
    /// bytes, its address and its length (BF-OMCDC-030). `reconstruct` refuses
    /// a trace whose verified region differs, and any plan address outside it
    /// (re-review P2-1).
    pub image: Option<ImageRegion>,
    /// The address of the test boundary function ([`BOUNDARY_SYMBOL`]) in
    /// the image that holds the tests (BF-OMCDC-043; review of 7eb46a8). A
    /// whole-image mapping always sets it, to [`NO_BOUNDARY`] when that
    /// image has none. A trace whose boundary is any other address is
    /// refused: another function's calls would open and close the test
    /// windows.
    pub boundary: Option<u64>,
    /// The separately loaded test harness the mapping had in view
    /// ([`Harness`]); `None` when the tests are part of the flight image.
    pub harness: Option<Harness>,
    /// Source decision → its compiled copies (BF-OMCDC-025/032). A decision
    /// is proven only when every copy is (see `verdict`).
    pub copies: BTreeMap<String, Vec<String>>,
    /// Condition point → its lead. Every point the mapper makes has one.
    pub leads: BTreeMap<u64, Lead>,
    /// Call sites and target set used by whole-image mapping.
    pub indirect_calls: Option<IndirectCalls>,
}

/// The Monarch function whose calls delimit the tests (§4.8).
pub const BOUNDARY_SYMBOL: &str = "monarch_test_boundary";
/// The bound boundary of an image with no boundary function: no address a
/// trace can name.
pub const NO_BOUNDARY: u64 = u64::MAX;

/// A test harness loaded beside an unmodified flight image
/// (TOR-MON-new-3): its `.text`, which the mapper followed calls and returns
/// through, and every range it loads. The plan's digest covers it, and a
/// run is reconstructed only if it loaded exactly these ranges, so the
/// continuations a flight function may return to are the ones analysed.
/// The test boundary may lie in its `.text`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Harness {
    pub text: ImageRegion,
    pub segments: Vec<Segment>,
}

/// An executable region of the flight image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageRegion {
    pub sha256: String,
    pub addr: u64,
    pub len: u64,
}

impl Plan {
    /// Whether the plan holds nothing at all.
    pub fn is_empty(&self) -> bool {
        self.decisions.is_empty()
            && self.roles.is_empty()
            && self.capture.is_empty()
            && self.image.is_none()
            && self.copies.is_empty()
            && self.leads.is_empty()
            && self.indirect_calls.is_none()
            && self.harness.is_none()
            && self.boundary.is_none()
    }

    /// Every role, lead instruction and monitored indirect call.
    pub fn traced(&self) -> BTreeSet<u64> {
        self.roles
            .keys()
            .copied()
            .chain(self.leads.values().flat_map(|l| l.addrs.iter().copied()))
            .chain(self.indirect_calls.iter().flat_map(|g| g.captures().map(|(a, _)| a)))
            .collect()
    }

    /// Whether a role at `addr` reads the register in slot 0.
    fn reads_slot(&self, addr: u64) -> bool {
        self.roles.get(&addr).is_some_and(|rs| {
            rs.iter().any(|r| {
                matches!(r, Role::Condition { value: ValueFn::Zero { .. } | ValueFn::Bit { .. }, .. } | Role::Outcome { value: ValueFn::Zero { .. } | ValueFn::Bit { .. }, .. })
            })
        })
    }

    /// Add a role at an address.
    pub fn add(&mut self, addr: u64, role: Role) {
        self.roles.entry(addr).or_default().push(role);
    }

    /// Merge another plan into this one: decisions, roles *and* register
    /// captures. A capture conflict (two registers for one address) is
    /// refused (fuzz finding: a hand-written merge that forgot the captures
    /// traced the wrong register, and the runtime checks then denied credit).
    pub fn merge(&mut self, other: Plan) -> Result<(), Refusal> {
        // Every conflict is checked before either plan changes, so a refused
        // merge leaves this plan exactly as it was (review of d75bb85).
        match (&self.image, &other.image) {
            (Some(a), Some(b)) if a != b => {
                return Err(Refusal(format!("the plans were mapped from different images ({} at {:#x}, {} at {:#x})", a.sha256, a.addr, b.sha256, b.addr)));
            }
            // The side without an image must be completely empty: roles and
            // captures carry image-specific addresses even without decisions
            // (review of 56f0f7c).
            (None, Some(_)) if !self.is_empty() => {
                return Err(Refusal("merging a plan with an image into a non-empty one without".into()));
            }
            (Some(_), None) if !other.is_empty() => {
                return Err(Refusal("merging a non-empty plan without an image into one with".into()));
            }
            _ => {}
        }
        if let Some(copy) = other.decisions.keys().find(|c| self.decisions.contains_key(*c)) {
            return Err(Refusal(format!("copy {copy} is in both plans")));
        }
        if let Some(dec) = other.copies.keys().find(|c| self.copies.contains_key(*c)) {
            return Err(Refusal(format!("decision {dec} is in both plans")));
        }
        // A planned address with no capture entry captures x0, so it
        // conflicts with an explicit capture of another register. One
        // exception: the destination register of a checked call, return or
        // indirect jump may be captured where the other plan's roles read
        // no register at all (a return, a constant outcome).
        let (mine, theirs) = (self.traced(), other.traced());
        let slot = |p: &Plan, traced: &BTreeSet<u64>, a: &u64| p.capture.get(a).copied().or_else(|| traced.contains(a).then_some(0));
        let site = |p: &Plan, a: &u64| p.capture.contains_key(a) && p.indirect_calls.as_ref().is_some_and(|c| c.captures().any(|(s, _)| s == *a));
        let silent = |p: &Plan, a: &u64| !p.capture.contains_key(a) && !p.reads_slot(*a);
        let addrs: std::collections::BTreeSet<&u64> = theirs.iter().chain(other.capture.keys()).collect();
        for a in addrs {
            if let (Some(x), Some(y)) = (slot(self, &mine, a), slot(&other, &theirs, a)) {
                if x != y && !(site(self, a) && silent(&other, a)) && !(site(&other, a) && silent(self, a)) {
                    return Err(Refusal(format!("{a:#x} captures x{x} in one plan and x{y} in the other")));
                }
            }
        }
        // A point has one lead: two plans that lead into it differently
        // cannot both be checked, and keeping either would drop the other's
        // (review of cb634ae).
        if let Some(a) = other.leads.iter().find(|(a, l)| self.leads.get(*a).is_some_and(|m| m != *l)).map(|(a, _)| a) {
            return Err(Refusal(format!("the plans lead into {a:#x} differently")));
        }
        if matches!((&self.boundary, &other.boundary), (Some(a), Some(b)) if a != b) {
            return Err(Refusal("the plans bind different test boundaries".into()));
        }
        if matches!((&self.harness, &other.harness), (Some(a), Some(b)) if a != b) {
            return Err(Refusal("the plans were mapped with different harnesses".into()));
        }
        if matches!((&self.indirect_calls, &other.indirect_calls), (Some(a), Some(b)) if a != b) {
            return Err(Refusal("the plans disagree on indirect call sites or targets".into()));
        }
        if self.indirect_calls.is_none() {
            self.indirect_calls = other.indirect_calls;
        }
        if self.harness.is_none() {
            self.harness = other.harness;
        }
        if self.boundary.is_none() {
            self.boundary = other.boundary;
        }
        if self.image.is_none() {
            self.image = other.image;
        }
        self.decisions.extend(other.decisions);
        for (addr, roles) in other.roles {
            self.roles.entry(addr).or_default().extend(roles);
        }
        self.capture.extend(other.capture);
        self.copies.extend(other.copies);
        self.leads.extend(other.leads);
        Ok(())
    }

    /// The digest of the plan's *meaning*: its decisions (copies and trees),
    /// every role (with its condition, value function, register slot, flags
    /// and SP offset) and every capture. All are ordered maps, so the
    /// rendering is deterministic.
    pub fn semantic_digest(&self) -> String {
        let mut meaning = format!("{:?}\n{:?}\n{:?}\n{:?}\n{:?}\n{:?}", self.decisions, self.roles, self.capture, self.image, self.copies, self.leads);
        if let Some(calls) = &self.indirect_calls {
            use std::fmt::Write;
            write!(meaning, "\n{calls:?}").unwrap();
        }
        if let Some(harness) = &self.harness {
            use std::fmt::Write;
            write!(meaning, "\n{harness:?}").unwrap();
        }
        if let Some(boundary) = self.boundary {
            use std::fmt::Write;
            write!(meaning, "\nboundary {boundary:#x}").unwrap();
        }
        sha256_hex(meaning.as_bytes())
    }

    /// The plan file the plugin reads and hashes into the trace header:
    /// - a `# semantic <digest>` line, so the trace binds the plan's meaning
    ///   and not only its addresses (prototype review 2);
    /// - executable byte ranges the writer must enforce, as hex address
    ///   and decimal length. Only a declared harness has a second range;
    /// - then one hex address per line (roles, leads and monitored calls),
    ///   sorted, with ` xN` when slot 0 captures a register other than `x0`.
    pub fn file_text(&self) -> String {
        use std::fmt::Write;
        let mut out = format!("# semantic {}\n", self.semantic_digest());
        if let Some(t) = &self.image {
            writeln!(out, "# flight-text {:x}:{}", t.addr, t.len).unwrap();
        }
        if let Some(h) = &self.harness {
            writeln!(out, "# harness-text {:x}:{}", h.text.addr, h.text.len).unwrap();
        }
        for a in &self.traced() {
            match self.capture.get(a) {
                Some(r) => out.push_str(&format!("{a:x} x{r}\n")),
                None => out.push_str(&format!("{a:x}\n")),
            }
        }
        out
    }

    /// The plan's digest, as the plugin records it in the trace header.
    pub fn digest(&self) -> String {
        sha256_hex(self.file_text().as_bytes())
    }

    /// Check the plan's internal consistency:
    /// - every role names a decision;
    /// - every condition is in range;
    /// - every register is one of the four a record carries;
    /// - every decision has an outcome point.
    pub fn validate(&self) -> Result<(), Refusal> {
        if let Some(calls) = &self.indirect_calls {
            for (site, reg) in calls.captures() {
                if reg.is_some_and(|r| r > 30 || self.capture.get(&site).copied().unwrap_or(0) != r) {
                    return Err(Refusal(format!("indirect call at {site:#x} has the wrong target register capture")));
                }
                if reg.is_some() && self.reads_slot(site) && self.capture.get(&site) != Some(&0) {
                    return Err(Refusal(format!("{site:#x}: a role reads x0 where an indirect transfer's destination is captured")));
                }
            }
            if let Some((site, _)) = calls.transfers.iter().find(|(a, (_, g))| *g >= calls.groups.len() || calls.sites.contains_key(*a)) {
                return Err(Refusal(format!("{site:#x}: a transfer with no destinations to check against")));
            }
        }
        for (addr, roles) in &self.roles {
            for role in roles {
                let (copy, cond, reg) = match role {
                    Role::Condition { copy, cond, reg, .. } => (copy, Some(*cond), Some(*reg)),
                    Role::Outcome { copy, reg, .. } => (copy, None, Some(*reg)),
                    Role::Return { copies, .. } => {
                        if let Some(c) = copies.iter().find(|c| !self.decisions.contains_key(*c)) {
                            return Err(Refusal(format!("{addr:#x}: return names copy {c}, which has no decision")));
                        }
                        continue;
                    }
                };
                let d = self.decisions.get(copy).ok_or_else(|| Refusal(format!("{addr:#x}: copy {copy} has no decision")))?;
                if let Some(c) = cond.filter(|&c| c >= d.conditions) {
                    return Err(Refusal(format!("{addr:#x}: condition {c} of {copy}, which has {}", d.conditions)));
                }
                if let Some(r) = reg.filter(|&r| r >= 4) {
                    return Err(Refusal(format!("{addr:#x}: register {r}; a record carries at most 4")));
                }
            }
        }
        for (point, lead) in &self.leads {
            if !self.roles.get(point).is_some_and(|rs| rs.iter().any(|r| matches!(r, Role::Condition { .. }))) {
                return Err(Refusal(format!("{point:#x}: a lead for an address that is no condition point")));
            }
            if lead.compare.is_some_and(|c| c.bits != 32 && c.bits != 64) {
                return Err(Refusal(format!("{point:#x}: a compare of neither 32 nor 64 bits")));
            }
            if lead.compare.is_some() && lead.addrs.is_empty() {
                return Err(Refusal(format!("{point:#x}: a compare to check, and no address it is at")));
            }
        }
        for copy in self.decisions.keys() {
            let has_outcome = self.roles.values().flatten().any(|r| matches!(r, Role::Outcome { copy: c, .. } if c == copy));
            if !has_outcome {
                return Err(Refusal(format!("copy {copy} has no outcome point")));
            }
        }
        Ok(())
    }
}

/// Why an evaluation did not complete.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Incomplete {
    /// Its test window ended first (H73).
    Boundary,
    /// Its function returned first.
    Return,
    /// The same point was reached again first: a new entry.
    Reentry,
    /// The trace ended first.
    TraceEnd,
}

/// What reconstruction found.
/// One check of BF-OMCDC-052 for one copy in one start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckState {
    /// It ran this many times and never failed.
    Passed(u64),
    /// It failed: the first reason. The copy gives no credit in this start.
    Failed(String),
    /// It does not apply to this copy: why.
    Inapplicable(String),
    /// It applies, but this start gave it nothing to check: why.
    Unavailable(String),
}

impl CheckState {
    fn pass(&mut self) {
        *self = match std::mem::replace(self, CheckState::Passed(0)) {
            CheckState::Passed(n) => CheckState::Passed(n + 1),
            CheckState::Unavailable(_) => CheckState::Passed(1),
            other => other,
        };
    }
    fn fail(&mut self, why: String) {
        if !matches!(self, CheckState::Failed(_)) {
            *self = CheckState::Failed(why);
        }
    }
}

/// The five checks of BF-OMCDC-052 for one copy in one start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checks {
    /// 1. The tree's leaf for the observed values is the observed outcome.
    pub outcome: CheckState,
    /// 2. A condition recomputed from its compare's recorded register is the
    ///    observed one (immediate compares; run with the entry check).
    pub operands: CheckState,
    /// 3. Observed exactly at the on-path points, and consistently.
    pub path: CheckState,
    /// 4. Conditional-compare chains: refused at mapping in this version.
    pub template: CheckState,
    /// 5. Each condition point is reached through its lead.
    pub entry: CheckState,
}

impl Checks {
    /// Before the start runs: what applies to `copy` under `plan`.
    fn of(plan: &Plan, copy: &str) -> Checks {
        let none = || CheckState::Unavailable("not evaluated in this start".into());
        let points: Vec<u64> = plan.roles.iter().filter(|(_, roles)| roles.iter().any(|r| matches!(r, Role::Condition { copy: c, .. } if c == copy))).map(|(a, _)| *a).collect();
        let leads: Vec<&Lead> = points.iter().filter_map(|a| plan.leads.get(a)).collect();
        Checks {
            outcome: none(),
            operands: if leads.iter().any(|l| l.compare.is_some()) {
                none()
            } else {
                CheckState::Unavailable("no condition point's operand is a register compared with an immediate".into())
            },
            path: none(),
            template: CheckState::Inapplicable("conditional-compare chains are refused at mapping".into()),
            entry: if leads.is_empty() { CheckState::Inapplicable("no condition point of this copy has a lead".into()) } else { none() },
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Reconstruction {
    /// Complete evaluations, with their test's credit facts.
    pub evaluations: Vec<Evaluation>,
    pub incomplete: Vec<(String, Incomplete)>,
    /// Outcome records with no evaluation open in their window.
    pub orphans: Vec<(String, u64)>,
    /// Copies whose mapping the trace contradicts: they give no credit.
    pub contradicted: BTreeMap<String, String>,
    /// Point records outside every test window.
    pub outside_tests: u64,
    /// The five checks of BF-OMCDC-052 for every copy of the plan, as this
    /// start ran them (object-mcdc-cli-and-viewer.md §9.2).
    pub checks: BTreeMap<String, Checks>,
    /// The run and plan this came from, set only by [`reconstruct`] (review
    /// of 3910721): a verdict checks it, so evaluations cannot be pooled
    /// across runs or credited against another image's plan.
    seal: Option<RunSeal>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RunSeal {
    run_id: String,
    plan_digest: String,
    /// The loadable segments the run loaded (from the sealed trace header).
    loaded: Vec<Segment>,
    content: String,
    /// The qualified configuration the run was made in.
    configuration: String,
}

impl Reconstruction {
    fn content_digest(&self, run_id: &str, plan_digest: &str, loaded: &[Segment]) -> String {
        sha256_hex(
            format!(
                "{run_id}\n{plan_digest}\n{loaded:?}\n{:?}\n{:?}\n{:?}\n{:?}\n{}\n{:?}",
                self.evaluations, self.incomplete, self.orphans, self.contradicted, self.outside_tests, self.checks
            )
            .as_bytes(),
        )
    }

    /// The loadable segments the run loaded, sorted by address; empty when
    /// the run recorded only `.text` evidence or came from no bound run.
    pub fn loaded_segments(&self) -> &[Segment] {
        self.seal.as_ref().map(|s| s.loaded.as_slice()).unwrap_or(&[])
    }

    /// The name of the qualified configuration the run was made in.
    pub fn configuration(&self) -> Option<&str> {
        self.seal.as_ref().map(|s| s.configuration.as_str())
    }

    /// The run this reconstruction is of, after checking that it came from
    /// [`reconstruct`] of `plan`, unaltered.
    pub fn verified_run(&self, plan: &Plan) -> Result<&str, Refusal> {
        let s = self.seal.as_ref().ok_or_else(|| Refusal("the evaluations come from no bound run".into()))?;
        if s.plan_digest != plan.digest() {
            return Err(Refusal("the evaluations were reconstructed with another plan".into()));
        }
        if self.content_digest(&s.run_id, &s.plan_digest, &s.loaded) != s.content {
            return Err(Refusal("the evaluations were changed after reconstruction".into()));
        }
        if let Some(e) = self.evaluations.iter().find(|e| e.id.run != s.run_id) {
            return Err(Refusal(format!("an evaluation of run {} is in run {}", e.id.run, s.run_id)));
        }
        Ok(&s.run_id)
    }
}

/// Why records could not be reconstructed at all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal(pub String);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    copy: String,
    sp: u64,
    el: u8,
    spsel: u8,
    irq: u8,
}

struct Open {
    first: u64,
    obs: BTreeMap<usize, bool>,
    points: BTreeSet<u64>,
}

/// Reconstruct a bound run. The plan must be the one the trace was recorded
/// with, in meaning as well as addresses (its digest covers both).
///
/// `qualified` is the list of qualified configurations (BF-OMCDC-060). The
/// run must have been made in one of them, as the plugin measured it: a
/// run in any other, or with an empty list, is refused before a record is
/// read.
pub fn reconstruct(plan: &Plan, bound: &Bound, qualified: &[Qualified]) -> Result<Reconstruction, Refusal> {
    let trace = bound.trace();
    let configuration = trace.header.qualified_as(qualified).map_err(Refusal)?.name.clone();
    if trace.header.plan_digest != plan.digest() {
        return Err(Refusal("the trace was recorded with another plan".into()));
    }
    // Only the flight image's code and a declared harness's ran: code of
    // any other origin could have driven the flight functions unseen.
    if !trace.header.confined {
        return Err(Refusal("the run was not confined to the verified code".into()));
    }
    // The image the plan was mapped from is the image that ran, over the
    // region the plugin verified, and every planned address lies in it.
    let img = plan.image.as_ref().ok_or_else(|| Refusal("the plan names no image region".into()))?;
    let h = &trace.header;
    if h.text_addr != img.addr || h.text_len != img.len {
        return Err(Refusal(format!("the trace verified {:#x}+{}, the plan was mapped from {:#x}+{}", h.text_addr, h.text_len, img.addr, img.len)));
    }
    if !h.image_digests.iter().any(|(name, d)| name == "text" && d == &img.sha256) {
        return Err(Refusal("the image that ran is not the image the plan was mapped from".into()));
    }
    let end = img.addr.checked_add(img.len).filter(|_| img.len > 0).ok_or_else(|| Refusal("the plan's image region is empty or overflows".into()))?;
    // Flight code, or (a checked transfer) the code of a declared harness.
    let in_harness = |a: u64| plan.harness.as_ref().is_some_and(|hn| a.checked_sub(hn.text.addr).is_some_and(|off| off < hn.text.len));
    let checked: BTreeSet<u64> = plan.indirect_calls.iter().flat_map(|c| c.captures().map(|(a, _)| a)).collect();
    if let Some(a) = plan.traced().iter().find(|&&a| (a < img.addr || a >= end) && !(checked.contains(&a) && in_harness(a))) {
        return Err(Refusal(format!("{a:#x} lies outside the verified region")));
    }
    // The harness the mapping had in view must be the one that was loaded.
    if let Some(s) = plan.harness.iter().flat_map(|hn| &hn.segments).find(|s| !h.segments.contains(s)) {
        return Err(Refusal(format!("the run did not load the harness the plan was mapped with ({:#x}+{})", s.addr, s.len)));
    }
    // A guard also permits execution. A superset would admit unhashed code.
    let expected_guard = plan.harness.as_ref().map(|hn| (hn.text.addr, hn.text.len));
    if h.guarded.as_slice() != expected_guard.as_slice() {
        return Err(Refusal("the trace's executable guards differ from the plan".into()));
    }
    // The boundary is flight code, or code of that harness.
    let b = h.boundary_addr;
    if (b < img.addr || b >= end) && !plan.harness.as_ref().is_some_and(|hn| b.checked_sub(hn.text.addr).is_some_and(|off| off < hn.text.len)) {
        return Err(Refusal(format!("{b:#x} lies outside the verified region")));
    }
    let mut rec = reconstruct_core(plan, trace.header.boundary_addr, &trace.records, bound.results())?;
    let (run_id, plan_digest) = (trace.header.run_id.clone(), plan.digest());
    let mut loaded = trace.header.segments.clone();
    loaded.sort();
    let content = rec.content_digest(&run_id, &plan_digest, &loaded);
    rec.seal = Some(RunSeal { run_id, plan_digest, loaded, content, configuration });
    Ok(rec)
}

/// Reconstruct from raw records and results that nothing has bound: for the
/// crate's own tests only (feature `test-unbound`). Its evaluations prove
/// nothing about a run.
#[cfg(feature = "test-unbound")]
pub fn reconstruct_records(plan: &Plan, boundary_addr: u64, records: &[Record], results: &Results) -> Result<Reconstruction, Refusal> {
    reconstruct_core(plan, boundary_addr, records, results)
}

fn reconstruct_core(plan: &Plan, boundary_addr: u64, records: &[Record], results: &Results) -> Result<Reconstruction, Refusal> {
    plan.validate()?;
    if let Some(bound) = plan.boundary.filter(|b| *b != boundary_addr) {
        let bound = if bound == NO_BOUNDARY { format!("no {BOUNDARY_SYMBOL} in the image holding the tests") } else { format!("{BOUNDARY_SYMBOL} at {bound:#x}") };
        return Err(Refusal(format!("the trace's test boundary is {boundary_addr:#x}; the plan binds {bound}")));
    }
    if plan.indirect_calls.as_ref().is_some_and(|c| c.captures().any(|(a, _)| a == boundary_addr)) {
        return Err(Refusal("the test boundary masks an indirect call capture".into()));
    }
    let mut by_ordinal: BTreeMap<u32, &ResultRecord> = BTreeMap::new();
    for r in &results.records {
        if by_ordinal.insert(r.ordinal, r).is_some() {
            return Err(Refusal(format!("ordinal {} appears twice in the results", r.ordinal)));
        }
    }
    let mut out = Reconstruction::default();
    // Every copy of the plan has its checks, run or not.
    for copy in plan.decisions.keys() {
        out.checks.insert(copy.clone(), Checks::of(plan, copy));
    }
    let mut window: Option<u32> = None;
    let mut windows_seen: BTreeSet<u32> = BTreeSet::new();
    let mut last_ordinal: Option<u32> = None;
    let mut ended = false;
    let mut open: BTreeMap<Key, Open> = BTreeMap::new();
    let traced = plan.traced();
    // Looked up for every record: sets, not scans of the site tables.
    let lead_addrs: BTreeSet<u64> = plan.leads.values().flat_map(|l| l.addrs.iter().copied()).collect();
    let checked_sites: BTreeSet<u64> = plan.indirect_calls.iter().flat_map(|c| c.captures().map(|(a, _)| a)).collect();

    let close_all = |open: &mut BTreeMap<Key, Open>, out: &mut Reconstruction, why: Incomplete| {
        for (k, _) in std::mem::take(open) {
            out.incomplete.push((k.copy, why.clone()));
        }
    };

    for (idx, r) in records.iter().enumerate() {
        let idx = idx as u64;
        // After the run's end, only a call, return or indirect jump that
        // holds no role may still run (the boundary function's own return):
        // it is checked like any other, and is nothing else.
        let checked_only = r.kind == Kind::Point && !plan.roles.contains_key(&r.addr) && !lead_addrs.contains(&r.addr) && checked_sites.contains(&r.addr);
        if ended && !checked_only {
            return Err(Refusal(format!("record {idx} after the run's end boundary")));
        }
        if r.vcpu != 0 {
            return Err(Refusal(format!("record {idx} from vCPU {}; v1 traces one vCPU", r.vcpu)));
        }
        if r.kind == Kind::Boundary {
            if r.addr != boundary_addr {
                return Err(Refusal(format!("record {idx}: boundary at {:#x}, the plan's boundary is {boundary_addr:#x}", r.addr)));
            }
            match r.as_boundary() {
                Some(Boundary::Begin(k)) => {
                    if window.is_some() {
                        return Err(Refusal(format!("record {idx}: begin({k}) inside an open test window")));
                    }
                    if last_ordinal.is_some_and(|l| k <= l) {
                        return Err(Refusal(format!("record {idx}: ordinal {k} out of order or repeated")));
                    }
                    if !by_ordinal.contains_key(&k) {
                        return Err(Refusal(format!("record {idx}: ordinal {k} is not in the results")));
                    }
                    window = Some(k);
                    last_ordinal = Some(k);
                    windows_seen.insert(k);
                }
                Some(Boundary::End(k)) => {
                    if window != Some(k) {
                        return Err(Refusal(format!("record {idx}: end({k}) without its begin")));
                    }
                    close_all(&mut open, &mut out, Incomplete::Boundary);
                    window = None;
                }
                Some(Boundary::RunEnd) => {
                    if window.is_some() {
                        return Err(Refusal(format!("record {idx}: run end inside a test window")));
                    }
                    ended = true;
                }
                None => return Err(Refusal(format!("record {idx}: undecodable boundary (kind {}, {} argument(s) captured; both are required)", r.regs[0], r.nregs))),
            }
            continue;
        }
        if let Some(calls) = &plan.indirect_calls {
            if let Some(reg) = calls.sites.get(&r.addr) {
                let reg = reg.ok_or_else(|| Refusal(format!("record {idx}: effective target of indirect call at {:#x} cannot be checked", r.addr)))?;
                if r.nregs == 0 || !calls.targets.contains(&r.regs[0]) {
                    return Err(Refusal(format!(
                        "record {idx}: indirect call at {:#x} has no verified target in x{reg} (captured {:?})",
                        r.addr,
                        (r.nregs > 0).then_some(r.regs[0])
                    )));
                }
            }
        }
        if let Some((reg, group)) = plan.indirect_calls.as_ref().and_then(|c| Some((c, c.transfers.get(&r.addr)?))).map(|(c, (reg, g))| (*reg, &c.groups[*g])) {
            let reg = reg.ok_or_else(|| Refusal(format!("record {idx}: the effective destination of the transfer at {:#x} cannot be checked", r.addr)))?;
            if r.nregs == 0 || !group.contains(&r.regs[0]) {
                return Err(Refusal(format!(
                    "record {idx}: the return or indirect jump at {:#x} goes to {:#x?} (x{reg}), nowhere the mapper's analysis allowed it",
                    r.addr,
                    (r.nregs > 0).then_some(r.regs[0])
                )));
            }
        }
        if checked_only {
            continue;
        }
        const NO_ROLES: &[Role] = &[];
        let roles = match plan.roles.get(&r.addr) {
            Some(roles) => roles.as_slice(),
            // Part of a lead only: read when its point's record comes.
            None if traced.contains(&r.addr) => NO_ROLES,
            None => return Err(Refusal(format!("record {idx}: address {:#x} is not in the plan", r.addr))),
        };
        let Some(test) = window else {
            out.outside_tests += 1;
            continue;
        };
        let flags = Nzcv::from_cpsr(r.cpsr);
        let read = |value: &ValueFn, reg: usize| -> Result<bool, Refusal> {
            let needs_reg = matches!(value, ValueFn::Zero { .. } | ValueFn::Bit { .. });
            if needs_reg && reg >= r.nregs as usize {
                return Err(Refusal(format!("record {idx}: the plan reads register {reg}, the record carries {}", r.nregs)));
            }
            Ok(value.eval(flags, if needs_reg { r.regs[reg] } else { 0 }))
        };
        let key = |copy: &str, sp: u64| Key { copy: copy.to_string(), sp, el: r.el(), spsel: r.spsel(), irq: r.irq };
        // Conditions, then outcomes, then returns: a `ret` that is a returned
        // bool's outcome closes the evaluation before the frame dies.
        let mut ordered: Vec<&Role> = roles.iter().collect();
        ordered.sort_by_key(|role| match role {
            Role::Condition { .. } => 0,
            Role::Outcome { .. } => 1,
            Role::Return { .. } => 2,
        });
        // An outcome block may serve several copies (H38: both guard copies'
        // true edges reach one block). It closes whichever copy is open, and
        // is an orphan only when it closes none.
        let mut outcome_copies: Vec<String> = Vec::new();
        let mut closed_any = false;
        // The entry check: a condition point counts only when its lead ran
        // just before it, and (flags) left the flags it reads.
        let lead = plan.leads.get(&r.addr);
        let entered = match lead {
            Some(lead) => entry_check(lead, records, idx as usize, flags)?,
            None => Ok(()),
        };
        for role in ordered {
            match role {
                Role::Condition { copy, cond, value, reg, .. } => {
                    let checks = out.checks.entry(copy.clone()).or_insert_with(|| Checks::of(plan, copy));
                    match &entered {
                        Err((operands, why)) => {
                            if *operands {
                                checks.entry.pass();
                                checks.operands.fail(why.clone());
                            } else {
                                checks.entry.fail(why.clone());
                            }
                            out.contradicted.entry(copy.clone()).or_insert(format!("entry check: {why}"));
                            continue;
                        }
                        Ok(()) if lead.is_some() => {
                            checks.entry.pass();
                            if lead.is_some_and(|l| l.compare.is_some()) {
                                checks.operands.pass();
                            }
                        }
                        Ok(()) => {}
                    }
                    let v = read(value, *reg)?;
                    let k = key(copy, r.sp);
                    if open.get(&k).is_some_and(|o| o.points.contains(&r.addr)) {
                        open.remove(&k);
                        out.incomplete.push((copy.clone(), Incomplete::Reentry));
                    }
                    let o = open.entry(k.clone()).or_insert_with(|| Open { first: idx, obs: BTreeMap::new(), points: BTreeSet::new() });
                    o.points.insert(r.addr);
                    match o.obs.insert(*cond, v) {
                        Some(prev) if prev != v => {
                            let why = format!("two points of condition {cond} disagree in one evaluation (records {}..{idx})", o.first);
                            out.checks.entry(copy.clone()).or_insert_with(|| Checks::of(plan, copy)).path.fail(why.clone());
                            out.contradicted.entry(copy.clone()).or_insert(why);
                            open.remove(&k);
                        }
                        _ => {}
                    }
                }
                Role::Outcome { copy, value, reg, sp_delta } => {
                    let observed = read(value, *reg)?;
                    outcome_copies.push(copy.clone());
                    let Some(o) = open.remove(&key(copy, r.sp.wrapping_sub(*sp_delta))) else {
                        continue;
                    };
                    closed_any = true;
                    let d = &plan.decisions[copy];
                    let w = match d.walk(|i| o.obs.get(&i).map(|&v| (v, false))) {
                        Ok(w) => w,
                        Err(WalkError::Missing(i)) => {
                            let why = format!("path check: condition {i} is on the evaluated path but was not observed before the outcome (records {}..{idx})", o.first);
                            out.checks.entry(copy.clone()).or_insert_with(|| Checks::of(plan, copy)).path.fail(why.clone());
                            out.contradicted.entry(copy.clone()).or_insert(why);
                            continue;
                        }
                        Err(e) => return Err(Refusal(format!("copy {copy}: {e}"))),
                    };
                    let off_path = o.obs.keys().find(|&&i| w.values[i] == Val::NotEvaluated && control_dependent(plan, copy, i));
                    let checks = out.checks.entry(copy.clone()).or_insert_with(|| Checks::of(plan, copy));
                    if let Some(i) = off_path {
                        let why = format!("path check: condition {i} observed at a control-dependent point off the evaluated path (records {}..{idx})", o.first);
                        checks.path.fail(why.clone());
                        out.contradicted.entry(copy.clone()).or_insert(why);
                    } else if w.outcome != observed {
                        checks.path.pass();
                        let why =
                            format!("outcome check: the tree gives {} for the observed values, the outcome point observed {observed} (records {}..{idx})", w.outcome, o.first);
                        checks.outcome.fail(why.clone());
                        out.contradicted.entry(copy.clone()).or_insert(why);
                    } else {
                        checks.path.pass();
                        checks.outcome.pass();
                        let rec = by_ordinal[&test];
                        out.evaluations.push(Evaluation {
                            id: EvalId { run: results.run_id.clone(), ordinal: test, test: rec.test.clone(), copy: copy.clone(), records: (o.first, idx) },
                            values: w.values,
                            outcome: w.outcome,
                            passed: rec.status == "pass",
                            traced: rec.requirements.iter().any(|q| !q.trim().is_empty()),
                        });
                    }
                }
                Role::Return { copies, frameless } => {
                    let dead: Vec<Key> = open
                        .keys()
                        .filter(|k| copies.contains(&k.copy) && k.el == r.el() && k.spsel == r.spsel() && k.irq == r.irq && (k.sp < r.sp || (*frameless && k.sp == r.sp)))
                        .cloned()
                        .collect();
                    for k in dead {
                        open.remove(&k);
                        out.incomplete.push((k.copy, Incomplete::Return));
                    }
                }
            }
        }
        if !closed_any {
            for c in outcome_copies {
                out.orphans.push((c, idx));
            }
        }
    }
    if window.is_some() {
        return Err(Refusal("the trace ends inside a test window".into()));
    }
    if !ended {
        return Err(Refusal("the trace has no run-end boundary".into()));
    }
    if let Some(missing) = by_ordinal.keys().find(|o| !windows_seen.contains(o)) {
        return Err(Refusal(format!("ordinal {missing} is in the results but has no test window in the trace")));
    }
    close_all(&mut open, &mut out, Incomplete::TraceEnd);
    // A contradicted copy gives no credit at all (BF-OMCDC-052).
    out.evaluations.retain(|e| !out.contradicted.contains_key(&e.id.copy));
    Ok(out)
}

/// Whether the records just before `records[idx]`, a condition point's, are
/// its lead's, in the same exception context; and, for a compare, whether
/// the point's flags are the ones it gives for the register it recorded.
/// `Err` says what the trace shows instead: the mapping's claim that the
/// lead always runs first does not hold for this record.
/// The entry check, and with it the operand check of an immediate compare.
/// `Err((true, why))`: the operand check failed; `Err((false, why))`: the
/// entry check did.
fn entry_check(lead: &Lead, records: &[Record], idx: usize, flags: Nzcv) -> Result<Result<(), (bool, String)>, Refusal> {
    let r = &records[idx];
    let n = lead.addrs.len();
    let run = idx.checked_sub(n).map(|from| &records[from..idx]);
    let same = |p: &Record, a: u64| p.kind == Kind::Point && p.addr == a && p.irq == r.irq && p.el() == r.el() && p.spsel() == r.spsel();
    if !run.is_some_and(|run| run.iter().zip(&lead.addrs).all(|(p, &a)| same(p, a))) {
        let first = lead.addrs.first().copied().unwrap_or(r.addr);
        return Ok(Err((
            false,
            format!("record {idx} reaches the point at {:#x} without running the {n} instruction(s) from {first:#x} that lead to it: control entered past them", r.addr),
        )));
    }
    if let Some(c) = lead.compare {
        let p = &records[idx - 1];
        if p.nregs < 1 {
            return Err(Refusal(format!("record {}: the compare at {:#x} carries no register", idx - 1, p.addr)));
        }
        let want = c.flags(p.regs[0]);
        if want != flags {
            return Ok(Err((true, format!("record {idx}: the flags at {:#x} are {flags:?}, the compare at {:#x} of {:#x} gives {want:?}", r.addr, p.addr, p.regs[0]))));
        }
    }
    Ok(Ok(()))
}

fn control_dependent(plan: &Plan, copy: &str, cond: usize) -> bool {
    plan.roles.values().flatten().any(|r| matches!(r, Role::Condition { copy: c, cond: i, control_dependent: true, .. } if c == copy && *i == cond))
}

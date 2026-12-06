//! Static mapping for branchy decisions (M6; BF-OMCDC-012..017, §5.4).
//!
//! Input:
//! - one function's AArch64 disassembly (`llvm-objdump -d` text);
//! - a DWARF line/column lookup;
//! - the decision's source specification: its tree, and each condition's
//!   line, column span and relation `operand <rel> constant`.
//!
//! Output: a [`Plan`] holding the decision's condition points, outcome points
//! and returns, or a refusal with a reason code from §5.5.
//!
//! Rules:
//!
//! 1. **Producer column (BF-OMCDC-014).** A conditional branch `b.cc` belongs
//!    to condition *i* only when its *producer*, the flag-setting
//!    `subs`/`cmp`/`adds`/`cmn` with an immediate that immediately precedes
//!    it, has a DWARF column inside condition *i*'s span on its line.
//! 2. **Typed value function (BF-OMCDC-013, P4).** The branch's code `cc`, or
//!    its inverse, must reproduce the source relation at every boundary value
//!    of the operand type ([`check_rewrite`]). Which edge is "true" comes from
//!    that check, never from taken versus fall-through.
//! 3. **Static walk (§5.4).** For every assignment of the conditions, the
//!    object graph is walked from condition 0's point, taking each point's
//!    edge for that condition's value, until an outcome block is reached.
//!    - The conditions visited must be exactly those the source walk
//!      evaluates.
//!    - Each outcome block must always mean the same outcome, and the two
//!      outcomes must be different blocks.
//!    - The walk of one evaluation ends where the source's does. A point
//!      of condition 0 reached after that begins another evaluation: the
//!      next iteration of a loop, or the next copy where the decision is
//!      inlined twice in a row.
//!
//!    This is translation validation: the object graph is checked against
//!    the source decision on every input, not inferred from it.
//!
//! 4. **Leads.** Each point carries its lead: the straight-line code from
//!    the instruction producing what it tests up to the point. The plan
//!    traces it, and reconstruction refuses a point reached without it (a
//!    computed branch past the compare; review of 1d9a091).
//!
//! **Prototype limits:**
//! - immediate compares only;
//! - one `b.cc` point per condition;
//! - no slice beyond the immediate producer (the uniqueness proof of
//!   BF-OMCDC-020 rests on the producer columns here);
//! - `if` decisions only.
//!
//! Anything else is refused with a reason code.

use crate::cc::{check_rewrite, Cc, IntTy, Rel, Rewrite, ValueFn};
use crate::decision::{parse, Decision};
use crate::elf::FlightElf;
use crate::reconstruct::{Compare, Harness, IndirectCalls, Lead, Plan, Role, NO_BOUNDARY};
use std::collections::BTreeMap;

/// One disassembled instruction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Insn {
    pub addr: u64,
    pub mnem: String,
    pub ops: String,
}

/// Parse `llvm-objdump -d --no-show-raw-insn` text: lines `addr: mnem ops`.
pub fn parse_objdump(text: &str) -> Vec<Insn> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Some((a, rest)) = line.trim_start().split_once(':') else { continue };
        let Ok(addr) = u64::from_str_radix(a.trim(), 16) else { continue };
        let rest = rest.split("//").next().unwrap_or("").trim();
        if rest.is_empty() {
            continue;
        }
        let (mnem, ops) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        out.push(Insn { addr, mnem: mnem.to_string(), ops: ops.trim().to_string() });
    }
    out
}

/// One condition's source facts: `operand <rel> k` at `line`, columns
/// `cols.0..=cols.1` (1-based bytes, BF-OMCDC-010).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CondSpec {
    pub line: u32,
    pub cols: (u32, u32),
    pub ty: IntTy,
    pub rel: Rel,
    pub k: u64,
}

/// A decision to map: its compiled copy's name, tree text, and conditions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecisionSpec {
    pub copy: String,
    pub text: String,
    pub conds: Vec<CondSpec>,
}

/// A refusal with its §5.5 reason code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub code: &'static str,
    pub detail: String,
}

fn refuse<T>(code: &'static str, detail: impl Into<String>) -> Result<T, Refused> {
    Err(Refused { code, detail: detail.into() })
}

fn cc_of(mnem: &str) -> Option<Cc> {
    // `b.cc`, and `bc.cc` (FEAT_HBC). `al`/`nv` are not conditions: they are
    // unconditional branches (see [`flow`]).
    let s = mnem.strip_prefix("b.").or_else(|| mnem.strip_prefix("bc."))?;
    Some(match s {
        "eq" => Cc::Eq,
        "ne" => Cc::Ne,
        "hs" | "cs" => Cc::Hs,
        "lo" | "cc" => Cc::Lo,
        "mi" => Cc::Mi,
        "pl" => Cc::Pl,
        "vs" => Cc::Vs,
        "vc" => Cc::Vc,
        "hi" => Cc::Hi,
        "ls" => Cc::Ls,
        "ge" => Cc::Ge,
        "lt" => Cc::Lt,
        "gt" => Cc::Gt,
        "le" => Cc::Le,
        _ => return None,
    })
}

/// How an instruction transfers control: the one decoder used for branch
/// targets, the static walk and the dominance walk (closes the review of
/// d75bb85: `b.al` was treated as fall-through by one site and not another).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flow {
    /// Falls through to the next instruction.
    Next,
    /// Always goes to the target: `b`, `b.al`, `b.nv`.
    Jump(u64),
    /// Goes to the target or falls through: `b.cc`, `bc.cc`, `cbz`, `cbnz`,
    /// `tbz`, `tbnz`.
    Cond(u64),
    /// Calls and returns to the next instruction: `bl`, `blr*`.
    Call,
    /// Leaves the function: `ret*`.
    Return,
    /// Any other control transfer (indirect jump, exception return, a
    /// branch whose target cannot be read): refused, never guessed.
    Unmodeled,
}

fn flow(x: &Insn) -> Flow {
    let m = x.mnem.as_str();
    let t = target(&x.ops);
    match m {
        "b" | "b.al" | "b.nv" | "bc.al" | "bc.nv" => t.map_or(Flow::Unmodeled, Flow::Jump),
        "cbz" | "cbnz" | "tbz" | "tbnz" => t.map_or(Flow::Unmodeled, Flow::Cond),
        "bl" => Flow::Call,
        _ if cc_of(m).is_some() => t.map_or(Flow::Unmodeled, Flow::Cond),
        _ if m.starts_with("blr") => Flow::Call,
        _ if RETURNS.contains(&m) => Flow::Return,
        // A return spelling this decoder does not know the reads of.
        _ if m.starts_with("ret") => Flow::Unmodeled,
        _ if m.starts_with("br") && !m.starts_with("brk") => Flow::Unmodeled,
        _ if m.starts_with("eret") || m == "drps" => Flow::Unmodeled,
        _ if m.starts_with("b.") || m.starts_with("bc.") => Flow::Unmodeled,
        // Branch-like families the decoder does not model refuse by default,
        // never fall through: compare-and-branch (FEAT_CMPBR: cb<cc>,
        // cbb<cc>, cbh<cc>) and test-and-branch variants beyond tbz/tbnz
        // (review of 56f0f7c). tbl/tbx are table lookups, not branches.
        _ if m.starts_with("cb") => Flow::Unmodeled,
        _ if m.starts_with("tb") && !matches!(m, "tbl" | "tbx") => Flow::Unmodeled,
        // Traps that may not return to the next instruction.
        "udf" | "brk" | "hlt" => Flow::Unmodeled,
        _ => Flow::Next,
    }
}

/// The returns whose register reads are modelled ([`reg_use`]): `ret [xN]`
/// reads its operand, or x30 without one; the authenticated returns
/// (FEAT_PAuth, FEAT_PAuth_LR) read x30, and `retaasppcr`/`retabsppcr` their
/// modifier register as well (review of 1d9a091).
const RETURNS: &[&str] = &["ret", "retaa", "retab", "retaasppc", "retabsppc", "retaasppcr", "retabsppcr"];

/// Slot 0 can capture x0 through x30. Only the operandless RET implies x30.
fn transfer_register(x: &Insn) -> Option<u8> {
    match (x.mnem.as_str(), x.ops.as_str()) {
        ("ret", "") => Some(30),
        ("ret" | "blr" | "br", operand) => operand.strip_prefix('x')?.parse::<u8>().ok().filter(|&r| r <= 30),
        _ => None,
    }
}

/// The target of a direct call (`bl`).
fn call_target(x: &Insn) -> Option<u64> {
    (x.mnem == "bl").then(|| target(&x.ops)).flatten()
}

/// The target of a direct branch: the first `0x…` in its operands.
fn target(ops: &str) -> Option<u64> {
    let t = ops.split(|c: char| c == ',' || c.is_whitespace()).find(|w| w.starts_with("0x"))?;
    u64::from_str_radix(&t[2..], 16).ok()
}

/// The rewrite a flag-setting immediate producer makes with branch code
/// `cc`: `subs wd, wn, #imm` / `cmp wn, #imm` subtract; `adds` / `cmn` add,
/// with an addition's own carry and overflow (fuzz finding).
fn producer_rewrite(p: &Insn, cc: Cc) -> Option<Rewrite> {
    let add = matches!(p.mnem.as_str(), "adds" | "cmn");
    if !matches!(p.mnem.as_str(), "subs" | "cmp" | "adds" | "cmn") {
        return None;
    }
    let ops: Vec<&str> = p.ops.split(',').map(str::trim).collect();
    // The compared register: `subs/adds wd, wn, #imm` compare wn; `cmp/cmn
    // wn, #imm` compare wn. Its width (w: 32, x: 64) must be the operand
    // type's (check_rewrite refuses a mismatch). Exactly one immediate,
    // unshifted: `#imm, lsl #12` and register forms are refused here.
    let (reg, imm) = match (p.mnem.as_str(), ops.as_slice()) {
        ("subs" | "adds", [_, n, imm]) => (*n, *imm),
        ("cmp" | "cmn", [n, imm]) => (*n, *imm),
        _ => return None,
    };
    let width = match reg.chars().next()? {
        'w' => 32,
        'x' => 64,
        _ => return None,
    };
    let imm = imm.strip_prefix('#')?;
    let v = if let Some(h) = imm.strip_prefix("0x") { u64::from_str_radix(h, 16).ok()? } else { imm.parse::<u64>().ok()? };
    Some(if add { Rewrite::CmnImm { imm: v, cc, width } } else { Rewrite::CmpImm { imm: v, cc, width } })
}

/// The general register a flag-setting immediate producer compares: `wn` of
/// `subs/adds wd, wn, #imm` and of `cmp/cmn wn, #imm`.
fn compared(p: &Insn) -> Option<u8> {
    let at = usize::from(matches!(p.mnem.as_str(), "subs" | "adds"));
    match gprs(&p.ops).get(at) {
        Some((regs, true)) => regs.first().copied(),
        _ => None,
    }
}

/// Whether an instruction writes SP: `sub sp, sp, #n`, `mov sp, …`, or a
/// pre- or post-indexed access through SP (`[sp, #-16]!`, `[sp], #16`).
fn writes_sp(x: &Insn) -> bool {
    let o = x.ops.replace(' ', "");
    o.starts_with("sp,") || (o.contains("[sp") && (o.ends_with('!') || o.contains("[sp],")))
}

/// One observation point: its condition, its value function, the test under
/// which the branch is taken, and the general register the plugin captures
/// into slot 0 (register tests only).
struct Point {
    cond: usize,
    value: ValueFn,
    taken: ValueFn,
    capture: Option<u8>,
}

/// The condition whose span holds a producer's DWARF column, if any. Two
/// owners refuse with `merged-condition`.
fn owner(spec: &DecisionSpec, at: Option<(u32, u32)>) -> Result<Option<usize>, Refused> {
    let Some((line, col)) = at else { return Ok(None) };
    if line == 0 || col == 0 {
        return Ok(None);
    }
    let owners: Vec<usize> = (0..spec.conds.len()).filter(|&c| spec.conds[c].line == line && (spec.conds[c].cols.0..=spec.conds[c].cols.1).contains(&col)).collect();
    match owners.as_slice() {
        [] => Ok(None),
        [c] => Ok(Some(*c)),
        _ => refuse("merged-condition", format!("line {line} column {col} lies in the spans of conditions {owners:?}")),
    }
}

/// Whether a full definition of general register `reg` dominates the
/// register test at `insns[at]` (re-review N1–N3). Walking back through
/// straight-line code:
/// - an instruction from [`FULL_GPR_WRITES`] whose destination is exactly
///   `w<reg>` or `x<reg>` is the definer: dominated;
/// - an instruction that names the register only where it is read (a store's
///   data or address, a compare, a source operand of an instruction whose
///   destinations [`dests`] knows) is walked past;
/// - any other instruction that names it refuses: a partial write such as
///   `movk`/`bfi`, a store-exclusive's status, an atomic's loaded value, a
///   pair load's second register, or something not modelled (review of
///   cb634ae: this list was once of the writes, and missed some); so does
///   a base-register writeback, and any instruction that may use registers
///   it does not name ([`explicit`]): `ld64b` writes x8–x15 naming x8
///   alone, pointer authentication writes x30 or x17;
/// - any branch, call (`bl*`, `blr*`, `svc`, `hvc`, `smc`), return or
///   exception return refuses: calls clobber x0–x18, and code after a `ret`
///   is not a successor of code before it;
/// - a branch target between the definer and the test refuses: another path
///   enters after the definition;
/// - reaching the function entry is accepted only for an argument register
///   (x0–x7), which the caller defined.
///
/// Register names are matched exactly: `s0`, `d0` and `q0` are not x0.
///
/// Returns the first instruction of that straight-line run: the definer, or
/// the function's entry.
fn register_dominated(insns: &[Insn], at: usize, reg: u8, targets: &std::collections::BTreeSet<u64>) -> Option<usize> {
    let mut j = at;
    while j > 0 {
        j -= 1;
        let d = &insns[j];
        let m = d.mnem.as_str();
        if flow(d) != Flow::Next || matches!(m, "svc" | "hvc" | "smc" | "brk" | "hlt") {
            return None;
        }
        // A base-register writeback (`[x0, #8]!`, `[x0], #8`) writes x0
        // whatever the instruction does with its first operand.
        let writeback = d.ops.replace(' ', "").contains(&format!("[x{reg}")) && (d.ops.trim_end().ends_with('!') || d.ops.contains("], "));
        // An instruction that may use registers it does not name (`ld64b`
        // writes x8–x15, `autiasp` x30, `autia1716` x17) refuses unless it
        // is known to read only (review of cb634ae).
        if writeback || !(explicit(d) || only_reads(m)) {
            return None;
        }
        let ops = gprs(&d.ops);
        let n = dests(m);
        if ops.iter().take(n).any(|(regs, bare)| *bare && regs.contains(&reg)) {
            // A destination: the definer only if it is the one written in
            // full and alone.
            return (n == 1 && FULL_GPR_WRITES.contains(&m)).then_some(j);
        }
        if ops.iter().any(|(regs, _)| regs.contains(&reg)) && !(n > 0 || only_reads(m)) {
            return None;
        }
        if targets.contains(&d.addr) {
            return None;
        }
    }
    (reg <= 7).then_some(0)
}

/// Whether `m` reads every general register it names and writes none: a
/// plain or release store, a store-only atomic (`stadd`, `stsetl`, ...),
/// a compare, or `nop`.
fn only_reads(m: &str) -> bool {
    const STORES: &[&str] = &[
        "str", "stur", "strb", "sturb", "strh", "sturh", "stp", "stnp", "stlr", "stlrb", "stlrh", "stlur", "stlurb", "stlurh", "stllr", "stllrb", "stllrh", "sttr", "sttrb",
        "sttrh",
    ];
    let lse = ["stadd", "stclr", "steor", "stset", "stsmax", "stsmin", "stumax", "stumin"]
        .iter()
        .any(|p| m.strip_prefix(p).is_some_and(|rest| matches!(rest, "" | "l" | "b" | "h" | "lb" | "lh")));
    STORES.contains(&m) || lse || matches!(m, "cmp" | "cmn" | "tst" | "ccmp" | "ccmn" | "nop")
}

/// The general registers each comma-separated operand names: every `wN` or
/// `xN` (N up to 30) that stands as a word of its own, wherever it appears
/// (`[x1, #8]`, `w9, lsl #2`, `za0h.b[w12, 0]`). Comments are dropped. The
/// flag says whether the operand is that register and nothing else.
fn gprs(ops: &str) -> Vec<(Vec<u8>, bool)> {
    let reg = |t: &str| {
        t.strip_prefix('w')
            .or_else(|| t.strip_prefix('x'))
            .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|n| n.parse::<u8>().ok())
            .filter(|n| *n <= 30)
    };
    let ops = ops.split("//").next().unwrap_or("");
    ops.split(',').map(|o| (o.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter_map(reg).collect(), reg(o.trim()).is_some())).collect()
}

/// How many leading operands of `m` are general registers written in full
/// and not read. Any mnemonic not listed gets 0: every register it names
/// counts as read and none as overwritten, which errs towards refusing.
fn dests(m: &str) -> usize {
    const MORE: &[&str] = &[
        "mrs", "adc", "adcs", "sbc", "sbcs", "ngc", "ngcs", "clz", "cls", "rev", "rev16", "rev32", "rbit", "extr", "mneg", "umull", "smull", "umulh", "smulh", "umaddl", "smaddl",
        "umsubl", "smsubl", "umnegl", "smnegl", "asrv", "lslv", "lsrv", "rorv", "ldar", "ldarb", "ldarh", "ldxr", "ldxrb", "ldxrh", "ldaxr", "ldaxrb", "ldaxrh",
    ];
    if matches!(m, "ldp" | "ldpsw" | "ldnp" | "ldxp" | "ldaxp") {
        2
    } else {
        usize::from(FULL_GPR_WRITES.contains(&m) || MORE.contains(&m))
    }
}

/// Whether `y` reads general register `reg`, and whether it overwrites it.
/// Only a leading operand that is a bare register, of a mnemonic [`dests`]
/// knows, is a write; every other mention is a read. Registers an
/// instruction uses without naming them:
/// - a call (`bl`, `blr*`) overwrites x30;
/// - a return reads x30, except `ret xN`, which reads the register it names
///   ([`RETURNS`]);
/// - anything [`explicit`] does not know reads every register.
fn reg_use(y: &Insn, reg: u8) -> (bool, bool) {
    let n = dests(&y.mnem);
    let (mut reads, mut overwrites) = (!explicit(y), false);
    let ops = gprs(&y.ops);
    for (i, (regs, bare)) in ops.iter().enumerate() {
        if regs.contains(&reg) {
            if i < n && *bare {
                overwrites = true;
            } else {
                reads = true;
            }
        }
    }
    // RETAA/RETAB read x16 as well when FEAT_PAuth_LR is
    // present and PSTATE.PACM is set (review of 7367d6a). Nothing bound to
    // the ELF rules that mode out, so it counts as a read.
    if reg == 16 && matches!(y.mnem.as_str(), "retaa" | "retab") {
        reads = true;
    }
    if reg == 30 {
        match flow(y) {
            Flow::Call => overwrites = true,
            Flow::Return if y.mnem != "ret" || ops.iter().all(|(r, _)| r.is_empty()) => reads = true,
            _ => {}
        }
    }
    (reads, overwrites)
}

/// The code a function is mapped in: the function alone ([`map`]), or every
/// function of the ELF's `.text` ([`map_elf`]). What a mapped evaluation
/// leaves behind (its flags, a register) is followed through it on every
/// path the code shows ([`Image::reach`]).
struct Image {
    insns: Vec<Insn>,
    index: BTreeMap<u64, usize>,
    /// Each instruction's function.
    func: Vec<usize>,
    /// Each function's first instruction.
    starts: Vec<usize>,
    /// Each function: the instructions control may return to from it.
    returns_to: Vec<std::collections::BTreeSet<usize>>,
    /// Whether this is all the code there is: a direct call to an address
    /// not in it then has nowhere known to go.
    whole: bool,
    survival: std::cell::RefCell<BTreeMap<Tracked, Vec<bool>>>,
    /// Each instruction: whether control starting there may come to a
    /// return ([`Image::returning`]).
    may_return: Vec<bool>,
    /// Where an indirect call may go: every function's start, and every
    /// other instruction whose address the image takes ([`Image::taken`]).
    callable: std::collections::BTreeSet<usize>,
    /// Every instruction a direct branch names.
    leaders: std::collections::BTreeSet<usize>,
}

/// What [`Image::reach`] follows.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Tracked {
    Flags,
    Reg(u8),
}

/// Where a tracked value goes.
#[derive(Default)]
struct Reach {
    /// Every instruction that may read it.
    readers: std::collections::BTreeSet<usize>,
    /// Where it stops being followed while still in place, and why: a use
    /// beyond that point would not be seen.
    lost: Option<String>,
}

/// A 64-bit ADD-immediate using the specified base register.
fn address_offset(insn: &Insn, base: &str) -> Option<u64> {
    if insn.mnem != "add" {
        return None;
    }
    let mut operands = insn.ops.split("//").next()?.split(',').map(str::trim);
    let dst = operands.next()?;
    if !(dst.starts_with('x') || dst == "sp") || operands.next()? != base {
        return None;
    }
    let imm = operands.next()?.strip_prefix('#')?;
    let imm: u64 = if let Some(hex) = imm.strip_prefix("0x") { u64::from_str_radix(hex, 16).ok()? } else { imm.parse().ok()? };
    let shift = match operands.next() {
        None | Some("lsl #0") => 0,
        Some("lsl #12") => 12,
        _ => return None,
    };
    (operands.next().is_none() && imm <= 4095).then_some(imm << shift)
}

/// Whether `insn` names the register `base` only as the base of a memory
/// operand (`[x8]`, `[x8, #16]`): it then reads or writes data at an
/// address made from it, and does not take the register's value.
fn only_a_base(insn: &Insn, base: &str) -> bool {
    let ops = insn.ops.split("//").next().unwrap_or("");
    let word = |text: &str| text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|w| w == base);
    let Some((before, memory)) = ops.split_once('[') else { return false };
    let (inside, after) = memory.split_once(']').unwrap_or((memory, ""));
    inside.split(',').next().map(str::trim) == Some(base) && !word(before) && !word(after) && !inside.split(',').skip(1).any(word)
}

impl Image {
    /// Find a PC-relative base and each immediate ADD that may consume it in
    /// the same function. The worklist follows both arms of a branch; a full
    /// write kills the base on that path only. Execution checks cover targets
    /// formed in other ways.
    fn taken(&self) -> std::collections::BTreeSet<usize> {
        let mut out = std::collections::BTreeSet::new();
        for (i, x) in self.insns.iter().enumerate() {
            if !matches!(x.mnem.as_str(), "adr" | "adrp") {
                continue;
            }
            let (Some(base), Some((regs, true))) = (target(&x.ops), gprs(&x.ops).into_iter().next()) else { continue };
            let reg = regs[0];
            let name = format!("x{reg}");
            // An `adr` forms the address itself. An `adrp` forms its page,
            // which is an address the code takes only when the register
            // is then used as it is: every page of `.text` holds an
            // instruction at its base, and most `adrp` are of data.
            let mut bare = x.mnem == "adr";
            let mut work = Vec::from_iter(self.next(i));
            let mut seen = std::collections::BTreeSet::new();
            while let Some(j) = work.pop() {
                if self.func.get(j) != Some(&self.func[i]) || !seen.insert(j) {
                    continue;
                }
                let y = &self.insns[j];
                let (read, overwritten) = reg_use(y, reg);
                let argument = reg <= 7 && (flow(y) == Flow::Call || matches!(y.mnem.as_str(), "svc" | "hvc" | "smc"));
                if let Some(offset) = address_offset(y, &name) {
                    out.extend(self.index.get(&base.wrapping_add(offset)));
                } else if (read && !only_a_base(y, &name)) || argument || flow(y) == Flow::Return && reg <= 7 {
                    // Read as a value (copied, stored, called, passed).
                    bare = true;
                }
                if overwritten {
                    continue;
                }
                match flow(y) {
                    Flow::Jump(t) => work.extend(self.index.get(&t)),
                    Flow::Cond(t) => {
                        work.extend(self.index.get(&t));
                        work.extend(self.next(j));
                    }
                    Flow::Next | Flow::Call => work.extend(self.next(j)),
                    _ => {}
                }
            }
            if bare {
                out.extend(self.index.get(&base));
            }
        }
        out
    }

    /// The instruction that follows `insns[j]` in memory. In a whole image
    /// that is the one at the next address: where two images, or two ranges
    /// of code, are apart, nothing follows the last instruction of the
    /// first (review of 7eb46a8: a call's continuation was taken to be the
    /// start of a harness loaded elsewhere). A single listing is taken in
    /// the order given.
    fn next(&self, j: usize) -> Option<usize> {
        if self.whole {
            // By address, whichever image holds it: a harness may end
            // where the flight image begins (review of 438783d).
            return self.index.get(&self.insns[j].addr.wrapping_add(4)).copied();
        }
        (j + 1 < self.insns.len()).then_some(j + 1)
    }

    /// Every instruction of the function `insns[j]` is in.
    fn own(&self, j: usize) -> std::ops::Range<usize> {
        let f = self.func[j];
        self.starts[f]..self.starts.get(f + 1).copied().unwrap_or(self.insns.len())
    }

    /// Where an indirect jump may land inside its own function: the start
    /// of a block. A jump table's entries are blocks, and a block starts
    /// at the function's first instruction, at a direct branch's target,
    /// or after an instruction that does not simply run on (a branch, a
    /// call, a return). Any instruction of the function would be sound
    /// too, and useless: the middle of every compare-and-select would be a
    /// landing place. A jump that lands anywhere else is refused when it
    /// runs ([`Image::indirect_call_plan`]).
    fn blocks(&self, j: usize) -> Vec<usize> {
        let own = self.own(j);
        own.clone().filter(|&k| k == own.start || self.leaders.contains(&k) || flow(&self.insns[k - 1]) != Flow::Next).collect()
    }

    /// The same target set that reach() explored is bound into the trace
    /// plan. Plain BLR exposes its destination in a general register. For
    /// other indirect call forms the register need not be the destination
    /// after authentication; an executed site of that kind refuses the run.
    ///
    /// The transfers of a declared harness (`harness`, its `.text`) are
    /// traced and checked too (review of a454349): an address the harness
    /// forms in a way the analysis does not follow must not let it enter
    /// flight code where the analysis says nothing enters.
    fn indirect_call_plan(&self, image: crate::reconstruct::ImageRegion, harness: Option<&crate::reconstruct::ImageRegion>) -> Plan {
        let inside = |r: &crate::reconstruct::ImageRegion, a: u64| a.checked_sub(r.addr).is_some_and(|off| off < r.len);
        let flight = |a: u64| inside(&image, a) || harness.is_some_and(|h| inside(h, a));
        let mut plan = Plan { image: Some(image.clone()), ..Plan::default() };
        let mut sites = BTreeMap::new();
        for x in &self.insns {
            if flow(x) != Flow::Call || call_target(x).is_some() || !flight(x.addr) {
                continue;
            }
            let reg = transfer_register(x);
            if let Some(r) = reg {
                plan.capture.insert(x.addr, r);
            }
            sites.insert(x.addr, reg);
        }
        // Returns and indirect jumps, each with the destinations
        // [`Image::reach`] gives it: the two things its follow-through
        // took on trust are checked on every executed one.
        let addrs = |js: &mut dyn Iterator<Item = usize>| js.map(|j| self.insns[j].addr).collect::<std::collections::BTreeSet<u64>>();
        let targets = addrs(&mut self.callable.iter().copied());
        let mut groups: Vec<std::collections::BTreeSet<u64>> = Vec::new();
        let mut transfers = BTreeMap::new();
        for (j, x) in self.insns.iter().enumerate().filter(|(_, x)| flight(x.addr)) {
            let (reg, to) = match flow(x) {
                Flow::Return => (transfer_register(x), addrs(&mut self.returns_to[self.func[j]].iter().copied())),
                Flow::Unmodeled if x.mnem.starts_with("br") && x.mnem != "brk" => {
                    let mut to = targets.clone();
                    to.extend(addrs(&mut self.blocks(j).into_iter()));
                    (transfer_register(x), to)
                }
                _ => continue,
            };
            if let Some(r) = reg {
                plan.capture.insert(x.addr, r);
            }
            let group = groups.iter().position(|g| *g == to).unwrap_or_else(|| {
                groups.push(to);
                groups.len() - 1
            });
            transfers.insert(x.addr, (reg, group));
        }
        if !sites.is_empty() || !transfers.is_empty() {
            plan.indirect_calls = Some(IndirectCalls { sites, targets, transfers, groups });
        }
        plan
    }

    /// `pointers`: the code addresses the image's data holds.
    fn new(functions: &[&[Insn]], whole: bool, pointers: &std::collections::BTreeSet<u64>) -> Image {
        let mut img = Image {
            insns: Vec::new(),
            index: BTreeMap::new(),
            func: Vec::new(),
            starts: Vec::new(),
            returns_to: Vec::new(),
            whole,
            survival: Default::default(),
            may_return: Vec::new(),
            callable: Default::default(),
            leaders: Default::default(),
        };
        for (f, insns) in functions.iter().enumerate() {
            img.starts.push(img.insns.len());
            for x in insns.iter() {
                img.index.insert(x.addr, img.insns.len());
                img.func.push(f);
                img.insns.push(x.clone());
            }
        }
        img.leaders = img
            .insns
            .iter()
            .filter_map(|x| match flow(x) {
                Flow::Jump(t) | Flow::Cond(t) => img.index.get(&t).copied(),
                _ => None,
            })
            .collect();
        img.may_return = img.returning();
        // Where each function returns to: after every direct call into it,
        // and after every indirect call (which may have called anything).
        // Control that enters F from G without a call (a jump, or G running
        // into F) returns to wherever G does (re-check of the 1d9a091
        // fixes: a function entered through a veneer returned nowhere).
        let n = functions.len();
        let mut sites = vec![std::collections::BTreeSet::new(); n];
        let mut enters: Vec<(usize, usize)> = Vec::new();
        for (i, x) in img.insns.iter().enumerate() {
            let g = img.func[i];
            let after = img.next(i);
            let into = |t: u64| img.index.get(&t).map(|&k| img.func[k]);
            match flow(x) {
                Flow::Call => {
                    let Some(after) = after else { continue };
                    match call_target(x) {
                        Some(t) => {
                            if let Some(f) = into(t) {
                                sites[f].insert(after);
                            }
                        }
                        None => sites.iter_mut().for_each(|s| {
                            s.insert(after);
                        }),
                    }
                }
                Flow::Jump(t) | Flow::Cond(t) => {
                    if let Some(f) = into(t).filter(|f| *f != g) {
                        enters.push((g, f));
                    }
                }
                // An indirect jump (a veneer's `br x16`, a tail call), or a
                // branch this decoder does not model, may enter any
                // function: each then returns to wherever G does.
                Flow::Unmodeled if !ends_path(x) && x.mnem != "hlt" => enters.extend((0..functions.len()).filter(|f| *f != g).map(|f| (g, f))),
                _ => {}
            }
            // The last instruction of G running into the next function.
            if let Some(a) = after.filter(|a| img.func[*a] != g) {
                let returns = call_target(x).and_then(|t| img.index.get(&t)).is_none_or(|&k| img.may_return[k]);
                if !matches!(flow(x), Flow::Jump(_) | Flow::Return) && !ends_path(x) && returns {
                    enters.push((g, img.func[a]));
                }
            }
        }
        loop {
            let mut grew = false;
            for &(g, f) in &enters {
                let add: Vec<usize> = sites[g].difference(&sites[f]).copied().collect();
                grew |= !add.is_empty();
                sites[f].extend(add);
            }
            if !grew {
                break;
            }
        }
        img.returns_to = sites;
        img.callable = img.taken();
        img.callable.extend(img.starts.iter().copied());
        img.callable.extend(pointers.iter().filter_map(|a| img.index.get(a)));
        img
    }

    /// Whether control starting at each instruction may come to a return.
    /// Nothing does until shown: a return does; a direct call does when
    /// its callee and its continuation both do. So a function that only
    /// ends in a call that never returns (`panic` calling an exit that
    /// loops) does not run on into whatever follows it. Anything unknown
    /// (an indirect jump, a target or continuation outside the code) may.
    fn returning(&self) -> Vec<bool> {
        let n = self.insns.len();
        let mut may = vec![false; n + 1];
        may[n] = true;
        let at = |t: u64| self.index.get(&t).copied().unwrap_or(n);
        loop {
            let mut grew = false;
            for (j, y) in self.insns.iter().enumerate().rev() {
                let nx = self.next(j).unwrap_or(n);
                let now = match flow(y) {
                    Flow::Next => may[nx],
                    Flow::Jump(t) => may[at(t)],
                    Flow::Cond(t) => may[at(t)] || may[nx],
                    Flow::Call => call_target(y).is_none_or(|t| may[at(t)]) && may[nx],
                    Flow::Return => true,
                    Flow::Unmodeled if ends_path(y) => false,
                    Flow::Unmodeled if y.mnem == "hlt" => may[nx],
                    Flow::Unmodeled => true,
                };
                grew |= now && !may[j];
                may[j] |= now;
            }
            if !grew {
                return may;
            }
        }
    }

    /// May the incoming value survive a return from each instruction?
    /// Start at "may survive" and prove entries false. A direct call must
    /// preserve the value through both the callee and its continuation.
    /// Recursion and unknown transfers cannot establish a kill by themselves.
    fn return_survival(&self, what: Tracked) -> Vec<bool> {
        let n = self.insns.len();
        // n is an unknown successor, permanently true.
        let mut dependencies = Vec::with_capacity(n);
        let mut parents = vec![Vec::new(); n + 1];
        let mut work = Vec::new();
        let mut may = vec![true; n + 1];
        for (j, y) in self.insns.iter().enumerate() {
            let replaced = match what {
                Tracked::Flags => flag_use(y).sets,
                Tracked::Reg(r) => reg_use(y, r).1,
            };
            let target = |addr: u64| self.index.get(&addr).copied().unwrap_or(n);
            let f = flow(y);
            let nx = self.next(j).unwrap_or(n);
            // Branch joins use OR; call/continuation uses AND. A single
            // successor can be represented by repeating its index.
            let (a, b) = match f {
                Flow::Jump(t) => (target(t), target(t)),
                Flow::Cond(t) => (target(t), nx),
                Flow::Call => (call_target(y).map_or(n, target), nx),
                Flow::Next => (nx, nx),
                Flow::Unmodeled if y.mnem == "hlt" => (nx, nx),
                Flow::Return | Flow::Unmodeled => (n, n),
            };
            dependencies.push((a, b, f == Flow::Call));
            if replaced || ends_path(y) {
                may[j] = false;
                work.push(j);
            } else {
                parents[a].push(j);
                if a != b {
                    parents[b].push(j);
                }
            }
        }
        while let Some(changed) = work.pop() {
            for &j in &parents[changed] {
                let (a, b, call) = dependencies[j];
                let survives = if call { may[a] && may[b] } else { may[a] || may[b] };
                if may[j] && !survives {
                    may[j] = false;
                    work.push(j);
                }
            }
        }
        may
    }

    fn survives(&self, from: usize, what: Tracked) -> bool {
        self.survival.borrow_mut().entry(what).or_insert_with(|| self.return_survival(what))[from]
    }

    /// `readers`, those in the function of `insns[of]` first: the use to
    /// name when there are several.
    fn nearest_first(&self, of: usize, readers: &std::collections::BTreeSet<usize>) -> Vec<usize> {
        let mut out: Vec<usize> = readers.iter().copied().collect();
        out.sort_by_key(|&j| self.func[j] != self.func[of]);
        out
    }

    /// Follow what `insns[from]` leaves in `what`, on every path, until it is
    /// replaced (reviews of 51360f8, d5cef97 and 1d9a091). Every path the
    /// code shows is taken:
    /// - a branch goes to its target, wherever in the code that is;
    /// - a direct call goes into its callee, which may read the value, and
    ///   on to the instruction after it, since a callee may keep it. The
    ///   callee may be a label of the calling function itself;
    /// - a return goes to every instruction its function may return to: after
    ///   each direct call into it, and after each indirect call in the code;
    /// - an indirect call goes to the start of every function, and to every
    ///   other instruction whose address the image takes (a private label);
    /// - a value a direct callee replaces on every path back is not
    ///   followed past the call.
    ///
    /// Two things are taken from AAPCS64: x0–x8 may be arguments of a call
    /// whose callee is not in view (a supervisor call, or a callee outside
    /// a single function's listing) and x0–x7 at a return may be results
    /// (uses), and `bl`/`blr` replace x30. A value in place at a jump or call out of the code, at its end,
    /// or at an indirect jump cannot be followed: `lost` says where.
    fn reach(&self, from: usize, what: Tracked) -> Reach {
        let mut out = Reach::default();
        let mut seen = std::collections::BTreeSet::new();
        let mut work = Vec::new();
        let lose = |out: &mut Reach, why: String| {
            out.lost.get_or_insert(why);
        };
        match self.next(from) {
            Some(k) => work.push(k),
            None => lose(&mut out, format!("the end of the code after {:#x}", self.insns[from].addr)),
        }
        while let Some(j) = work.pop() {
            if !seen.insert(j) {
                continue;
            }
            let y = &self.insns[j];
            let (reads, replaced) = match what {
                Tracked::Flags => {
                    let u = flag_use(y);
                    (u.reads, u.sets)
                }
                Tracked::Reg(r) => reg_use(y, r),
            };
            if reads {
                out.readers.insert(j);
            }
            if replaced {
                continue;
            }
            let f = flow(y);
            if let Tracked::Reg(r) = what {
                // A callee in view is followed, and reads its arguments
                // there; one that is not may take x0-x8.
                let seen = f == Flow::Call && call_target(y).map_or(self.whole, |t| self.index.contains_key(&t));
                if r <= 8 && !seen && (f == Flow::Call || matches!(y.mnem.as_str(), "svc" | "hvc" | "smc")) {
                    lose(&mut out, format!("the call at {:#x}, where it may be an argument", y.addr));
                    continue;
                }
                if r <= 7 && f == Flow::Return {
                    lose(&mut out, format!("the return at {:#x}, where it may be a result", y.addr));
                    continue;
                }
            }
            let next = |out: &mut Reach, work: &mut Vec<usize>| match self.next(j) {
                Some(k) => work.push(k),
                None => lose(out, format!("the end of the code after {:#x}", y.addr)),
            };
            let goes = |out: &mut Reach, work: &mut Vec<usize>, t: u64| match self.index.get(&t) {
                Some(&k) => work.push(k),
                None => lose(out, format!("the branch at {:#x}, which leaves the code in view for {t:#x}", y.addr)),
            };
            match f {
                Flow::Next => next(&mut out, &mut work),
                Flow::Jump(t) => goes(&mut out, &mut work, t),
                Flow::Cond(t) => {
                    goes(&mut out, &mut work, t);
                    next(&mut out, &mut work);
                }
                Flow::Call => {
                    let mut kept = true;
                    match call_target(y).map(|t| (t, self.index.get(&t))) {
                        Some((_, Some(&k))) => {
                            work.push(k);
                            // A callee that replaces the value on every
                            // path back keeps nothing of it for the caller.
                            // One that never returns has no continuation.
                            kept = self.may_return[k] && self.survives(k, what);
                        }
                        Some((t, None)) if self.whole => lose(&mut out, format!("the call at {:#x}, which leaves .text for {t:#x}", y.addr)),
                        // One function in view: its callees are not.
                        Some((_, None)) => {}
                        // An indirect call: to any function's start, or to
                        // any other code address the image takes.
                        None => work.extend(self.callable.iter().copied()),
                    }
                    if kept {
                        next(&mut out, &mut work);
                    }
                }
                Flow::Return => work.extend(self.returns_to[self.func[j]].iter().copied()),
                Flow::Unmodeled if ends_path(y) => {}
                Flow::Unmodeled if y.mnem == "hlt" => next(&mut out, &mut work),
                // An indirect jump: to any callable address (a veneer, a
                // tail call), or within its own function (a jump table).
                // Every executed one is checked against exactly these.
                Flow::Unmodeled if self.whole && y.mnem.starts_with("br") => {
                    work.extend(self.callable.iter().copied());
                    work.extend(self.blocks(j));
                }
                Flow::Unmodeled => lose(&mut out, format!("{} at {:#x}, a transfer whose target is not known", y.mnem, y.addr)),
            }
        }
        out
    }
}

/// Instructions after which nothing of the interrupted code runs on: a trap
/// (`udf`, `brk`) or an exception return. Exceptions are taken to be
/// transparent to the code they interrupt.
fn ends_path(x: &Insn) -> bool {
    let m = x.mnem.as_str();
    matches!(m, "udf" | "brk" | "drps") || m.starts_with("eret")
}

/// Every use of the value `img.insns[g]` writes to its destination
/// register, on every path until it is overwritten ([`Image::reach`];
/// reviews of 51360f8, d5cef97 and 1d9a091: a branchless evaluation must not
/// vanish into a later copy that happens to read it). The value is
/// accounted for only when some reader is a mapped point of condition `c`
/// and every reader is either such a point or another instruction
/// attributed to `c` (which is checked in turn). Any other use (a store, a
/// copy-out, an argument, a return value, a point of another condition, a
/// read in a callee or a caller) is a separate use of the evaluation: `Err`
/// names it.
///
/// A mapped compare that also keeps its result (`subs w9, w0, #0`) is such
/// a value too: with `producer`, that register may be read by nothing but
/// the condition's own code, and need not be read at all.
fn account_value(img: &Image, g: usize, c: usize, point_cond: &BTreeMap<u64, usize>, attributed: &BTreeMap<u64, usize>, producer: bool) -> Result<(), String> {
    let x = &img.insns[g];
    let reg = match (dests(&x.mnem), gprs(&x.ops).first()) {
        (1, Some((regs, true))) => regs[0],
        // A compare that discards its result (`cmp`, or `subs wzr, …`).
        _ if producer => return Ok(()),
        _ => return Err("it is not a write of one general register".into()),
    };
    let reach = img.reach(g, Tracked::Reg(reg));
    let mut found = false;
    for j in img.nearest_first(g, &reach.readers) {
        let y = &img.insns[j];
        match (point_cond.get(&y.addr), attributed.get(&y.addr)) {
            (Some(&pc), _) if pc == c => found = true,
            (None, Some(&ac)) if ac == c => {}
            _ => return Err(format!("{} {} at {:#x} also reads it", y.mnem, y.ops, y.addr)),
        }
    }
    if let Some(at) = reach.lost {
        return Err(format!("it is still in place at {at}"));
    }
    if found || producer {
        Ok(())
    } else {
        Err("it feeds no mapped point of its condition".into())
    }
}

/// Mnemonics known neither to read nor to write NZCV (besides every
/// load and store).
const FLAG_NEUTRAL: &[&str] = &[
    "mov", "movz", "movn", "movk", "mvn", "add", "sub", "neg", "and", "orr", "orn", "eor", "eon", "bic", "lsl", "lsr", "asr", "ror", "ubfx", "sbfx", "ubfiz", "sbfiz", "bfi",
    "bfxil", "bfc", "ubfm", "sbfm", "bfm", "uxtb", "uxth", "sxtb", "sxth", "sxtw", "mul", "madd", "msub", "mneg", "sdiv", "udiv", "umull", "smull", "umulh", "smulh", "umaddl",
    "smaddl", "umsubl", "smsubl", "umnegl", "smnegl", "asrv", "lslv", "lsrv", "rorv", "adr", "adrp", "clz", "cls", "rev", "rev16", "rev32", "rbit", "extr", "nop", "b", "bl",
    "blr", "br", "ret", "cbz", "cbnz", "tbz", "tbnz", "wfe", "wfi", "yield", "isb", "dsb", "dmb", "svc", "hvc", "smc", "prfm", "prfum", "bti", "udf", "brk", "hlt",
    // Scalar floating point that leaves NZCV alone (`fcmp` and `fccmp` set it).
    "fmov", "fadd", "fsub", "fmul", "fdiv", "fneg", "fabs", "fsqrt", "fmadd", "fmsub", "fnmadd", "fnmsub", "fnmul", "scvtf", "ucvtf", "fcvtzs", "fcvtzu", "fcvt", "fmax", "fmin",
    "fmaxnm", "fminnm", // A vector register loaded with a constant (how a hard-float target
    // zeroes memory).
    "movi",
];

/// Plain loads and stores: one or two registers and an address.
const PLAIN_MEMORY: &[&str] = &[
    "ldr", "ldur", "ldrb", "ldurb", "ldrh", "ldurh", "ldrsb", "ldursb", "ldrsh", "ldursh", "ldrsw", "ldursw", "ldp", "ldpsw", "str", "stur", "strb", "sturb", "strh", "sturh",
    "stp",
];

/// Whether the general registers `x` reads and writes are exactly the ones
/// its operands name (calls and returns aside, which [`reg_use`] handles). Anything else may read registers it does not name (`st64b`
/// stores x8–x15 next to the one it names; pointer authentication reads
/// x16, x17 or x30), so it is taken to read every register.
fn explicit(x: &Insn) -> bool {
    let m = x.mnem.as_str();
    dests(m) > 0
        || FLAG_NEUTRAL.contains(&m)
        || FLAG_SETTERS.contains(&m)
        || FLAG_CONSUMERS.contains(&m)
        || PLAIN_MEMORY.contains(&m)
        || matches!(flow(x), Flow::Call | Flow::Return | Flow::Jump(_) | Flow::Cond(_))
}

/// How an instruction treats the condition flags (NZCV).
#[derive(Clone, Copy, PartialEq, Eq)]
struct FlagUse {
    reads: bool,
    sets: bool,
    /// The mnemonic is not one this decoder knows the flag behaviour of:
    /// it is assumed to read the flags, and not to replace them.
    unknown: bool,
}

fn flag_use(x: &Insn) -> FlagUse {
    let m = x.mnem.as_str();
    let nzcv = x.ops.to_ascii_lowercase().contains("nzcv");
    let reads = cc_of(m).is_some() || FLAG_CONSUMERS.contains(&m) || (m == "mrs" && nzcv);
    let sets = FLAG_SETTERS.contains(&m) || (m == "msr" && nzcv);
    // Calls, returns and jumps of every spelling (`blraa`, `retaa`, `b.al`)
    // transfer control without touching the flags.
    let transfer = matches!(flow(x), Flow::Call | Flow::Return | Flow::Jump(_));
    let neutral = transfer || FLAG_NEUTRAL.contains(&m) || m.starts_with("ld") || m.starts_with("st") || matches!(m, "mrs" | "msr" | "tbl" | "tbx");
    let unknown = !(reads || sets || neutral);
    FlagUse { reads: reads || unknown, sets, unknown }
}

/// Instructions that set NZCV.
const FLAG_SETTERS: &[&str] = &["cmp", "cmn", "subs", "adds", "ands", "tst", "bics", "negs", "ngcs", "adcs", "sbcs", "ccmp", "ccmn", "fcmp", "fcmpe", "fccmp", "fccmpe"];

/// Instructions other than `b.cc` that read NZCV.
const FLAG_CONSUMERS: &[&str] =
    &["cset", "csetm", "csel", "csinc", "csinv", "csneg", "cinc", "cinv", "cneg", "ccmp", "ccmn", "fcsel", "fccmp", "fccmpe", "adc", "adcs", "sbc", "sbcs", "ngc", "ngcs"];

/// Instructions that write their first operand, a general register, in full.
/// Anything else naming the tested register first is refused.
const FULL_GPR_WRITES: &[&str] = &[
    "ldr", "ldur", "ldrb", "ldurb", "ldrh", "ldurh", "ldrsb", "ldursb", "ldrsh", "ldursh", "ldrsw", "ldursw", "mov", "movz", "movn", "mvn", "add", "adds", "sub", "subs", "neg",
    "negs", "and", "ands", "orr", "orn", "eor", "eon", "bic", "bics", "lsl", "lsr", "asr", "ror", "ubfx", "sbfx", "ubfiz", "sbfiz", "uxtb", "uxth", "sxtb", "sxth", "sxtw", "mul",
    "madd", "msub", "sdiv", "udiv", "cset", "csetm", "csel", "csinc", "csinv", "csneg", "cinc", "cinv", "cneg", "adr", "adrp",
];

/// `cbz/cbnz wN|xN, target` and `tbz/tbnz wN|xN, #bit, target`: the test under
/// which the branch is taken, and the register number.
fn register_test(x: &Insn) -> Option<(ValueFn, u8)> {
    let mut ops = x.ops.split(',').map(str::trim);
    let r = ops.next()?;
    let (bits, num) = if let Some(n) = r.strip_prefix('w') { (32, n.parse::<u8>().ok()?) } else { (64, r.strip_prefix('x')?.parse::<u8>().ok()?) };
    if num > 30 {
        return None;
    }
    let taken = match x.mnem.as_str() {
        "cbz" => ValueFn::Zero { when_zero: true, bits },
        "cbnz" => ValueFn::Zero { when_zero: false, bits },
        "tbz" | "tbnz" => {
            let b = ops.next()?.strip_prefix('#')?;
            let bit = if let Some(h) = b.strip_prefix("0x") { u32::from_str_radix(h, 16).ok()? } else { b.parse().ok()? };
            ValueFn::Bit { bit, when_set: x.mnem == "tbnz" }
        }
        _ => return None,
    };
    Some((taken, num))
}

/// One copy's walk: condition → its point, and outcome block → outcome.
type CopyWalk = (BTreeMap<usize, u64>, BTreeMap<u64, bool>);

/// Walk one copy from `root` on every input: the point used for each
/// condition, and each outcome block with its outcome. The walk is the §5.4
/// translation validation.
/// - The conditions visited must be exactly those the source evaluates.
/// - One block may never mean both outcomes.
/// - A condition reached at two different points within one copy refuses.
fn walk_copy(d: &Decision, insns: &[Insn], index: &BTreeMap<u64, usize>, points: &BTreeMap<u64, Point>, root: u64) -> Result<CopyWalk, Refused> {
    let mut used: BTreeMap<usize, u64> = BTreeMap::new();
    let mut outcome_at: BTreeMap<u64, bool> = BTreeMap::new();
    for bits in 0..(1u32 << d.conditions) {
        let inputs: Vec<bool> = (0..d.conditions).map(|i| bits >> i & 1 == 1).collect();
        let src = d.walk_inputs(&inputs).expect("full inputs");
        let evaluated: Vec<bool> = src.values.iter().map(|v| v.value().is_some()).collect();
        let mut visited = vec![false; d.conditions];
        let mut at = root;
        let mut steps = 0;
        let landing = loop {
            steps += 1;
            if steps > insns.len() * 4 {
                return refuse("shape-differs", "the walk does not leave the decision (a cycle in its region)");
            }
            let pt = points.get(&at).expect("at a point");
            let cond = pt.cond;
            if visited[cond] {
                return refuse("shape-differs", format!("condition {cond} reached twice in one evaluation"));
            }
            visited[cond] = true;
            if let Some(prev) = used.insert(cond, at) {
                if prev != at {
                    return refuse("shape-differs", format!("condition {cond} has two points ({prev:#x}, {at:#x}) in the copy at {root:#x}"));
                }
            }
            let v = inputs[cond];
            // Taken iff the branch's own test holds; the condition is true iff
            // its value function holds.
            let taken = if pt.value == pt.taken { v } else { !v };
            let i = index[&at];
            let next = if taken {
                target(&insns[i].ops).ok_or_else(|| Refused { code: "indirect-jump", detail: format!("no target at {at:#x}") })?
            } else {
                insns.get(i + 1).map(|x| x.addr).ok_or_else(|| Refused { code: "shape-differs", detail: "falls off the function".into() })?
            };
            // Scan straight-line code (following jumps) to the next conditional branch or return.
            let mut j = *index.get(&next).ok_or_else(|| Refused { code: "shape-differs", detail: format!("edge to {next:#x} leaves the function") })?;
            let mut hops = 0;
            let stop = loop {
                hops += 1;
                if hops > insns.len() {
                    return refuse("shape-differs", "a straight-line cycle after a condition");
                }
                let x = &insns[j];
                match flow(x) {
                    Flow::Cond(_) | Flow::Return | Flow::Unmodeled => break x.addr,
                    Flow::Jump(t) => {
                        j = *index.get(&t).ok_or_else(|| Refused { code: "shape-differs", detail: format!("jump to {t:#x} leaves the function") })?;
                    }
                    Flow::Next | Flow::Call => {
                        j += 1;
                        if j >= insns.len() {
                            return refuse("shape-differs", "falls off the function");
                        }
                    }
                }
            };
            // Once every condition the source evaluates has been visited,
            // the evaluation is over. A point of condition 0 reached next
            // begins another: this copy's own in the next iteration of a
            // loop, or the next copy's where the decision is inlined twice
            // in a row. (Condition 0 is the first evaluated and is never
            // evaluated twice in one evaluation.) Any other point reached
            // is still part of this evaluation, and is checked as before.
            let over = visited == evaluated && points.get(&stop).is_some_and(|p| p.cond == 0);
            if points.contains_key(&stop) && !over {
                at = stop;
            } else {
                // The outcome block's entry, through any jumps, so that every
                // edge into one block names the same address.
                let mut o = next;
                for _ in 0..insns.len() {
                    let x = &insns[index[&o]];
                    match flow(x) {
                        Flow::Jump(t) if index.contains_key(&t) => o = t,
                        _ => break,
                    }
                }
                break o;
            }
        };
        if visited != evaluated {
            return refuse("shape-differs", format!("at inputs {inputs:?} the object code evaluates {visited:?}, the source {evaluated:?}"));
        }
        match outcome_at.insert(landing, src.outcome) {
            Some(prev) if prev != src.outcome => {
                return refuse("shape-differs", format!("block {landing:#x} is reached for both outcomes"));
            }
            _ => {}
        }
    }
    Ok((used, outcome_at))
}

/// Map `spec` onto `insns` (one function). `col_of(addr)` returns the DWARF
/// (line, column) of an address, or `None`.
///
/// Only this function is in view: what an evaluation leaves behind is
/// followed inside it, and a callee outside it is not seen. [`map_elf`]
/// maps a function with the whole of `.text` in view.
pub fn map<F>(spec: &DecisionSpec, insns: &[Insn], col_of: F) -> Result<Plan, Refused>
where
    F: Fn(u64) -> Option<(u32, u32)>,
{
    map_in(spec, &Image::new(&[insns], false, &Default::default()), 0, col_of)
}

/// Map `spec` onto function `f` of `img`.
fn map_in<F>(spec: &DecisionSpec, img: &Image, f: usize, col_of: F) -> Result<Plan, Refused>
where
    F: Fn(u64) -> Option<(u32, u32)>,
{
    // The function's instructions, and their place in the image.
    let g0 = img.starts[f];
    let insns = &img.insns[g0..img.starts.get(f + 1).copied().unwrap_or(img.insns.len())];
    let d: Decision = parse(&spec.text).map_err(|e| Refused { code: "inventory-disagreement", detail: e })?;
    if d.conditions != spec.conds.len() {
        return refuse("inventory-disagreement", format!("tree has {} conditions, spec {}", d.conditions, spec.conds.len()));
    }
    let index: BTreeMap<u64, usize> = insns.iter().enumerate().map(|(i, x)| (x.addr, i)).collect();
    // Indirect branches (jump tables, computed jumps) and any other control
    // transfer the decoder does not model: joins would be unknown (re-review
    // N3, review of d75bb85).
    if let Some(x) = insns.iter().find(|x| flow(x) == Flow::Unmodeled) {
        return refuse("indirect-jump", format!("{} {} at {:#x}: control transfer not modelled", x.mnem, x.ops, x.addr));
    }

    // 1–2: points, by producer column and typed value function. Each point
    // keeps `taken`, the value function under which the branch is taken, and
    // the register the plugin must capture (register tests).
    // Every direct branch target in the function: a point whose consumer is
    // one can be reached without passing through its producer (re-review
    // P1-2), so its flags or register may belong to another condition.
    let targets: std::collections::BTreeSet<u64> = insns
        .iter()
        .filter_map(|x| match flow(x) {
            Flow::Jump(t) | Flow::Cond(t) => Some(t),
            // A call to the function's own start is recursion: an entry
            // like any other.
            _ => call_target(x).filter(|t| *t != insns[0].addr),
        })
        .collect();
    let mut points: BTreeMap<u64, Point> = BTreeMap::new();
    // Each point's lead: what must run just before it (see [`Lead`]).
    let mut leads: BTreeMap<u64, Lead> = BTreeMap::new();
    let mut captures: BTreeMap<u64, u8> = BTreeMap::new();
    for (i, x) in insns.iter().enumerate() {
        // (producer, the taken-condition and its inverse as rewrites and as value
        // functions, the register to capture)
        let shape = if let Some(bcc) = cc_of(&x.mnem) {
            let Some(prod) = i.checked_sub(1).map(|j| &insns[j]) else { continue };
            match (producer_rewrite(prod, bcc), producer_rewrite(prod, bcc.invert())) {
                (Some(rw), Some(rw_inv)) => Some((prod, rw, rw_inv, ValueFn::Flags(bcc), ValueFn::Flags(bcc.invert()), None)),
                _ => {
                    // A branch whose producer is not an immediate compare: it
                    // belongs to no condition unless its column says so.
                    if let Some(c) = owner(spec, col_of(prod.addr))? {
                        return refuse("slice-unknown", format!("condition {c}: producer {} {} at {:#x} is not an immediate compare", prod.mnem, prod.ops, prod.addr));
                    }
                    None
                }
            }
        } else if let Some((taken, reg)) = register_test(x) {
            // cbz/cbnz/tbz/tbnz test their own register: the instruction is
            // its own producer.
            let inv = match taken {
                ValueFn::Zero { when_zero, bits } => ValueFn::Zero { when_zero: !when_zero, bits },
                ValueFn::Bit { bit, when_set } => ValueFn::Bit { bit, when_set: !when_set },
                other => other,
            };
            Some((x, Rewrite::Test(taken), Rewrite::Test(inv), taken, inv, Some(reg)))
        } else {
            None
        };
        let Some((prod, rw, rw_inv, taken, inv, capture)) = shape else { continue };
        let Some(cond) = owner(spec, col_of(prod.addr))? else { continue };
        // The producer must be on every path into the consumer: the consumer
        // is no branch target, and (register tests) the instruction just
        // before it defines the tested register.
        if targets.contains(&x.addr) {
            return refuse("slice-unknown", format!("condition {cond}: {:#x} is a branch target, so its producer does not dominate it", x.addr));
        }
        let lead = match capture {
            Some(reg) => {
                let Some(from) = register_dominated(insns, i, reg, &targets) else {
                    return refuse("slice-unknown", format!("condition {cond}: no definition of x{reg} dominates {:#x}", x.addr));
                };
                Lead { addrs: insns[from..i].iter().map(|y| y.addr).collect(), compare: None }
            }
            None => {
                // The compare records the register it compares: the branch's
                // flags are checked against it in the trace.
                let (Some(reg), Rewrite::CmpImm { imm, width, .. } | Rewrite::CmnImm { imm, width, .. }) = (compared(prod), rw) else {
                    return refuse(
                        "slice-unknown",
                        format!("condition {cond}: `{} {}` at {:#x} compares no general register the trace can record", prod.mnem, prod.ops, prod.addr),
                    );
                };
                captures.insert(prod.addr, reg);
                Lead { addrs: vec![prod.addr], compare: Some(Compare { add: matches!(rw, Rewrite::CmnImm { .. }), imm, bits: width }) }
            }
        };
        leads.insert(x.addr, lead);
        let c = &spec.conds[cond];
        let value = if check_rewrite(c.ty, c.rel, c.k, rw).is_ok() {
            taken
        } else if check_rewrite(c.ty, c.rel, c.k, rw_inv).is_ok() {
            inv
        } else {
            return refuse("slice-unknown", format!("condition {cond}: `{} {}` / `{} {}` is not `{:?} {} ({:?})`", prod.mnem, prod.ops, x.mnem, x.ops, c.rel, c.k as i64, c.ty));
        };
        points.insert(x.addr, Point { cond, value, taken, capture });
    }
    for c in 0..spec.conds.len() {
        if !points.values().any(|p| p.cond == c) {
            return refuse("not-branch-observable", format!("condition {c} has no conditional branch whose producer lies in its span"));
        }
    }
    // The copy inventory must be complete (reviews of 3910721, 1c56452 and
    // d5cef97). Candidates are found separately from proving they can be
    // traced. Flags are followed on every path from each flag setter to
    // whatever may read them ([`flag_readers`]):
    // - a mapped compare's flags may be read by its own branch only: a
    //   second reader (`cset` after the branch) is another evaluation;
    // - every other flag setter, flag reader (`b.cc`, `cset`, `csel`, …) and
    //   register test must be attributable to other source: neither it nor
    //   any setter whose flags reach it may lie in a condition's span (that
    //   would be a copy this prototype cannot map, such as `cmp; cset`,
    //   BF-OMCDC-012);
    // - a reader or register test must carry a source column, on itself or
    //   on a setter that reaches it: without one its copy ownership cannot
    //   be established.
    let known = |a: u64| matches!(col_of(a), Some((l, c)) if l != 0 && c != 0);
    // Each point and its flag producer, with the point's condition.
    let mut point_cond: BTreeMap<u64, usize> = BTreeMap::new();
    for (&a, p) in &points {
        point_cond.insert(a, p.cond);
        let i = index[&a];
        if cc_of(&insns[i].mnem).is_some() && i > 0 {
            point_cond.insert(insns[i - 1].addr, p.cond);
        }
    }
    let in_points: std::collections::BTreeSet<u64> = point_cond.keys().copied().collect();
    // Where each flag setter of the function's flags go, through the whole
    // of the code in view.
    let readers: BTreeMap<usize, Reach> = insns.iter().enumerate().filter(|(_, x)| flag_use(x).sets).map(|(i, _)| (i, img.reach(g0 + i, Tracked::Flags))).collect();
    for (&a, p) in &points {
        let i = index[&a];
        if cc_of(&insns[i].mnem).is_none() {
            continue;
        }
        let reach = &readers[&(i - 1)];
        if let Some(j) = img.nearest_first(g0 + i, &reach.readers).into_iter().find(|&j| j != g0 + i) {
            let y = &img.insns[j];
            let how = if flag_use(y).unknown { "is not known to leave the flags alone, and they reach it from" } else { "also reads the flags of" };
            return refuse(
                "copy-unattributed",
                format!("{} {} at {:#x} {how} condition {}'s compare at {:#x}: a second use of that evaluation", y.mnem, y.ops, y.addr, p.cond, insns[i - 1].addr),
            );
        }
        if let Some(at) = &reach.lost {
            return refuse(
                "copy-unattributed",
                format!("the flags of condition {}'s compare at {:#x} are still in place at {at}: a reader beyond could use that evaluation again", p.cond, insns[i - 1].addr),
            );
        }
    }
    // Reader (of this function) → the setters of it whose flags reach it.
    let mut setters_of: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (&s, rs) in &readers {
        for r in rs.readers.iter().filter_map(|r| r.checked_sub(g0).filter(|r| *r < insns.len())) {
            setters_of.entry(r).or_default().push(s);
        }
    }
    for (i, x) in insns.iter().enumerate() {
        let m = x.mnem.as_str();
        let u = flag_use(x);
        let setter = u.sets;
        let consumer = u.reads && !u.unknown;
        let regtest = matches!(m, "cbz" | "cbnz" | "tbz" | "tbnz");
        if !(setter || consumer || regtest) || in_points.contains(&x.addr) {
            continue;
        }
        let prods: Vec<u64> = setters_of.get(&i).into_iter().flatten().map(|&s| insns[s].addr).collect();
        for a in std::iter::once(x.addr).chain(prods.iter().copied()) {
            if let Some(c) = owner(spec, col_of(a))? {
                return refuse(
                    "copy-unattributed",
                    format!("{m} at {:#x}: {a:#x} lies in condition {c}'s span, but is part of no mapped point (an unmapped or unsupported copy)", x.addr),
                );
            }
        }
        if (consumer || regtest) && !known(x.addr) && !prods.iter().any(|&p| known(p)) {
            return refuse("copy-unattributed", format!("{m} at {:#x} and its producer carry no source column: its copy ownership cannot be established", x.addr));
        }
    }
    // Candidates by attribution (review of 1c56452, item 3; review of
    // 51360f8): every other instruction attributed to a condition must be
    // control glue, or write a value that is accounted for: read by a mapped
    // point of that condition, and used nowhere else ([`account_value`]). A
    // value computed in a condition's span that is also stored, returned or
    // read by another copy (`lsr w8, w0, #31` storing `x < 0` and feeding a
    // later copy's compare) is an evaluation this prototype does not trace:
    // its ownership is ambiguous, so the decision is refused.
    let mut attributed: BTreeMap<u64, usize> = BTreeMap::new();
    for x in insns {
        if let Some(c) = owner(spec, col_of(x.addr))? {
            attributed.insert(x.addr, c);
        }
    }
    for (i, x) in insns.iter().enumerate() {
        // A point's own compare: its flags are accounted above; the register
        // it may also write is accounted here.
        if let Some(&c) = point_cond.get(&x.addr).filter(|_| flag_use(x).sets) {
            if let Err(why) = account_value(img, g0 + i, c, &point_cond, &attributed, true) {
                return refuse(
                    "copy-unattributed",
                    format!("{} {} at {:#x} is condition {c}'s compare, and its result is kept, but {why}: a second use of that evaluation", x.mnem, x.ops, x.addr),
                );
            }
        }
        if in_points.contains(&x.addr) || matches!(flow(x), Flow::Jump(_)) || x.mnem == "nop" {
            continue;
        }
        let Some(&c) = attributed.get(&x.addr) else { continue };
        if let Err(why) = account_value(img, g0 + i, c, &point_cond, &attributed, false) {
            return refuse("copy-unattributed", format!("{} {} at {:#x} is attributed to condition {c}, but {why}: an untraced or shared evaluation of it", x.mnem, x.ops, x.addr));
        }
    }
    // The walk below, the dominance checks above and the frame tracking of
    // the trace all take a call to return to the next instruction and a
    // return to leave the function. A call to a label of the function
    // itself fits none of them (review of 1d9a091).
    if let Some((x, t)) = insns.iter().find_map(|x| Some((x, call_target(x).filter(|t| index.contains_key(t) && *t != insns[0].addr)?))) {
        return refuse("slice-unknown", format!("bl at {:#x} calls {t:#x}, a label of this function: its paths are not those of one function", x.addr));
    }
    // 3: copies. Every candidate point of condition 0 is the root of one
    // compiled copy (H38: a match guard compiled once per alternative). Each
    // copy is walked on every input. It must visit exactly one point per
    // condition. Copies must be disjoint (a shared point is
    // `ambiguous-copy`), and every candidate must belong to some copy.
    let roots: Vec<u64> = points.iter().filter(|(_, p)| p.cond == 0).map(|(a, _)| *a).collect();
    let mut copies: Vec<(u64, CopyWalk)> = Vec::new();
    for &root in &roots {
        let (used, outcomes) = walk_copy(&d, insns, &index, &points, root)?;
        if outcomes.values().filter(|&&v| v).count() != 1 || outcomes.values().filter(|&&v| !v).count() != 1 {
            return refuse("outcome-unobservable", format!("copy at {root:#x}: outcome blocks {outcomes:x?}, need exactly one per outcome"));
        }
        copies.push((root, (used, outcomes)));
    }
    // An outcome block that begins at a condition point (a loop whose
    // test is the first instruction of its body) would give one record
    // both roles, and no order of them is right for both the evaluation
    // that ends and the one that begins.
    if let Some((root, o)) = copies.iter().find_map(|(root, (_, outcomes))| Some((root, outcomes.keys().find(|o| points.contains_key(o))?))) {
        return refuse("shape-differs", format!("copy at {root:#x}: its outcome block {o:#x} begins at a condition point"));
    }
    let mut owner_of: BTreeMap<u64, u64> = BTreeMap::new();
    for (root, (used, _)) in &copies {
        for &a in used.values() {
            if let Some(other) = owner_of.insert(a, *root) {
                return refuse("ambiguous-copy", format!("point {a:#x} belongs to the copies at {other:#x} and {root:#x}"));
            }
        }
    }
    if let Some(a) = points.keys().find(|a| !owner_of.contains_key(a)) {
        return refuse("slice-unknown", format!("point {a:#x} is reached from no copy of the decision"));
    }
    let base = insns.first().map(|x| x.addr).unwrap_or(0);
    let copy_id = |root: u64| if copies.len() == 1 { spec.copy.clone() } else { format!("{}@{:#x}", spec.copy, root - base) };

    let mut plan = Plan::default();
    let ids: Vec<String> = copies.iter().map(|(root, _)| copy_id(*root)).collect();
    plan.copies.insert(spec.copy.clone(), ids.clone());
    for ((_, (used, outcomes)), id) in copies.iter().zip(&ids) {
        plan.decisions.insert(id.clone(), d.clone());
        for &addr in used.values() {
            let pt = &points[&addr];
            plan.add(addr, Role::Condition { copy: id.clone(), cond: pt.cond, value: pt.value, reg: 0, control_dependent: true });
            if let Some(r) = pt.capture {
                plan.capture.insert(addr, r);
            }
            let lead = &leads[&addr];
            if let Some(&p) = lead.addrs.last().filter(|_| lead.compare.is_some()) {
                plan.capture.insert(p, captures[&p]);
            }
            plan.leads.insert(addr, lead.clone());
        }
        for (&addr, &v) in outcomes {
            // A then/else entry runs in the decision's own frame: no SP offset.
            plan.add(addr, Role::Outcome { copy: id.clone(), value: ValueFn::Const(v), reg: 0, sp_delta: 0 });
        }
    }
    let frameless = !insns.iter().any(writes_sp);
    for x in insns.iter().filter(|x| flow(x) == Flow::Return) {
        plan.add(x.addr, Role::Return { copies: ids.clone(), frameless });
    }
    Ok(plan)
}

/// A compiled copy's identity within its image (BF-OMCDC-025): what the
/// test-to-flight matcher compares. Offsets are from the symbol start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopyIdentity {
    /// The `.text` digest of the image the copy is in.
    pub image: String,
    /// The source decision.
    pub decision: String,
    /// The copy's id in that image's plan.
    pub copy: String,
    pub symbol: String,
    /// Inline chain, outermost first (empty when not inlined).
    pub inline_chain: Vec<String>,
    /// Each point and producer: offset → instruction, branch targets
    /// rewritten as symbol offsets.
    pub insns: BTreeMap<u64, String>,
    /// The region's control-flow edges: each point's taken and fall-through
    /// successor.
    pub edges: std::collections::BTreeSet<(u64, u64)>,
    /// Each outcome block's offset and outcome.
    pub outcomes: BTreeMap<u64, bool>,
}

impl CopyIdentity {
    /// Identity up to the image and the copy's own name.
    pub fn same_code(&self, other: &CopyIdentity) -> bool {
        (&self.decision, &self.symbol, &self.inline_chain, &self.insns, &self.edges, &self.outcomes)
            == (&other.decision, &other.symbol, &other.inline_chain, &other.insns, &other.edges, &other.outcomes)
    }
}

/// The identities of `decision`'s copies in `plan`, mapped from `insns` (one
/// function, `symbol`). The relocation-aware word comparison of BF-OMCDC-031
/// is not implemented: instructions compare as text, so a moved callee
/// breaks the match (conservative: no credit).
pub fn copy_identities(plan: &Plan, decision: &str, insns: &[Insn], symbol: &str, inline_chain: &[String]) -> Result<Vec<CopyIdentity>, Refused> {
    let image = plan.image.as_ref().map(|i| i.sha256.clone()).ok_or_else(|| Refused { code: "not-flight-code", detail: "the plan names no image".into() })?;
    let copies = plan.copies.get(decision).ok_or_else(|| Refused { code: "inventory-disagreement", detail: format!("{decision} is not in the plan") })?;
    let index: BTreeMap<u64, usize> = insns.iter().enumerate().map(|(i, x)| (x.addr, i)).collect();
    let base = insns.first().map(|x| x.addr).unwrap_or(0);
    let rel = |a: u64| a.wrapping_sub(base);
    let text = |x: &Insn| match target(&x.ops) {
        Some(t) => {
            let head = x.ops.split('<').next().unwrap_or("").trim_end();
            let head = head.rsplit_once(", ").map(|(h, _)| format!("{h}, ")).unwrap_or_default();
            format!("{} {head}+{:#x}", x.mnem, rel(t))
        }
        None => format!("{} {}", x.mnem, x.ops),
    };
    let mut out = Vec::new();
    for copy in copies {
        let mut id = CopyIdentity {
            image: image.clone(),
            decision: decision.to_string(),
            copy: copy.clone(),
            symbol: symbol.to_string(),
            inline_chain: inline_chain.to_vec(),
            insns: BTreeMap::new(),
            edges: Default::default(),
            outcomes: BTreeMap::new(),
        };
        for (&addr, roles) in &plan.roles {
            for r in roles {
                match r {
                    Role::Condition { copy: c, .. } if c == copy => {
                        let i = *index.get(&addr).ok_or_else(|| Refused { code: "shape-differs", detail: format!("{addr:#x} is not in the function") })?;
                        let x = &insns[i];
                        id.insns.insert(rel(addr), text(x));
                        if cc_of(&x.mnem).is_some() && i > 0 {
                            id.insns.insert(rel(insns[i - 1].addr), text(&insns[i - 1]));
                        }
                        if let Flow::Cond(t) = flow(x) {
                            id.edges.insert((rel(addr), rel(t)));
                        }
                        if let Some(n) = insns.get(i + 1) {
                            id.edges.insert((rel(addr), rel(n.addr)));
                        }
                    }
                    Role::Outcome { copy: c, value: ValueFn::Const(v), .. } if c == copy => {
                        id.outcomes.insert(rel(addr), *v);
                    }
                    _ => {}
                }
            }
        }
        out.push(id);
    }
    Ok(out)
}

/// Whether `x` produces nothing that depends on a computation over program
/// data: it only moves data, or forms an address from constants.
/// - `nop`, `udf` (a trap; zero padding), and a direct `b`;
/// - `mov`, `movz`, `movn`, `movk`: a register or constant copied;
/// - a plain load or store whose address is a base register with at most
///   a constant offset, or a literal. An address indexed by a register is
///   not: a table lookup can evaluate a condition;
/// - `adr`, `adrp`, and `add`/`sub` of a constant to `sp`: the address of
///   a symbol or of a stack slot.
///
/// Compilers give such instructions line 0 (a stack reload, a constant or
/// a slot's address at the head of a block, even unoptimised). The mapper
/// tolerates them without an established source on one stated assumption:
/// evaluating a condition takes at least one instruction that computes on
/// data, compares, selects or branches conditionally, and the line table
/// either places that instruction or leaves it unknown.
fn inert(x: &Insn) -> bool {
    let m = x.mnem.as_str();
    let ops = x.ops.split("//").next().unwrap_or("");
    match m {
        // `udf`: a trap, and what zero padding between functions decodes to.
        "nop" | "udf" => true,
        "b" => matches!(flow(x), Flow::Jump(_)),
        // A general register (or sp) as the destination: not a vector or
        // matrix `mov`.
        "mov" | "movz" | "movn" | "movk" | "adr" | "adrp" => {
            let first = ops.split(',').next().unwrap_or("").trim();
            matches!(first, "sp" | "wsp") || gprs(first).first().is_some_and(|(_, bare)| *bare)
        }
        "add" | "sub" => matches!(ops.split(',').map(str::trim).collect::<Vec<_>>().as_slice(), [_, "sp", imm] if imm.starts_with('#')),
        _ if PLAIN_MEMORY.contains(&m) => match ops.split_once('[') {
            // Inside the brackets: a base, then nothing or `#offset`.
            Some((_, mem)) => mem.split(']').next().unwrap_or("").split(',').skip(1).all(|o| o.trim().starts_with('#')),
            None => true,
        },
        _ => false,
    }
}

/// A justification that a range of `.text` whose source the line table
/// does not establish holds no copy of any decision (assembly start-up
/// code, a library object built without debug information). In the terms of
/// BF-OMCDC-072 it is bound to the artifact (the range and the digest of
/// its bytes), and names its text, evidence, author, a distinct reviewer
/// and date.
///
/// The tool checks the binding and that the fields are present. It cannot
/// check that the review happened or was independent, so a justification
/// never turns into evidence: a verdict that rests on one reports its
/// credit separately ([`crate::verdict::FlightVerdict::proven_if_accepted`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exclusion {
    /// The range of `.text` it covers.
    pub addr: u64,
    pub len: u64,
    /// The digest of that range's bytes ([`FlightElf::code_digest`]).
    pub sha256: String,
    pub reason: String,
    pub evidence: String,
    pub author: String,
    pub reviewer: String,
    pub date: String,
}

impl Exclusion {
    /// Refuses a justification with a blank field, with one person as author
    /// and reviewer, or not bound to `elf`'s bytes.
    fn check(&self, elf: &FlightElf) -> Result<(), String> {
        let at = format!("the justification for {:#x}+{}", self.addr, self.len);
        for (name, v) in [("reason", &self.reason), ("evidence", &self.evidence), ("author", &self.author), ("reviewer", &self.reviewer), ("date", &self.date)] {
            if v.trim().is_empty() {
                return Err(format!("{at} has no {name}"));
            }
        }
        if self.author.trim().eq_ignore_ascii_case(self.reviewer.trim()) {
            return Err(format!("{at} is reviewed by its author"));
        }
        if self.addr % 4 != 0 || self.len % 4 != 0 {
            return Err(format!("{at} is not a range of whole instructions"));
        }
        match elf.code_digest(self.addr, self.len) {
            None => Err(format!("{at} is not a range of .text")),
            Some(d) if d != self.sha256 => Err(format!("{at} is of other bytes: this ELF's digest there is {d}")),
            Some(_) => Ok(()),
        }
    }
    fn covers(&self, addr: u64) -> bool {
        addr >= self.addr && addr - self.addr < self.len
    }
}

/// What the configuration record says of how the flight ELF was built
/// (§4.6). The ELF does not carry it, so the tool cannot check it: it is
/// recorded with the mapping and every flight verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildRecord {
    /// The optimisation level (`-C opt-level`): "0", "1", "2", "3", "s", "z".
    pub opt_level: String,
}

/// One ELF's mapping of one source decision: every compiled copy in every
/// function that holds code of it (review of 1c56452, item 2), the plan,
/// bound to the ELF's `.text`, and each copy's identity. Built only by
/// [`map_elf`].
#[derive(Clone, Debug)]
pub struct ElfMapping {
    decision: String,
    elf: String,
    source: String,
    build: BuildRecord,
    decoder: String,
    excluded: Vec<Exclusion>,
    /// The exclusions the inventory relied on: each covered code that the
    /// inventory would otherwise have refused, as code of unknown source or
    /// an instance with no readable declaration (plan §4.5).
    relied_on: Vec<Exclusion>,
    plan: Plan,
    identities: Vec<CopyIdentity>,
}

impl ElfMapping {
    pub fn decision(&self) -> &str {
        &self.decision
    }
    /// The digest of the ELF it was mapped from.
    pub fn elf_digest(&self) -> &str {
        &self.elf
    }
    /// The source file, as the line table names it.
    pub fn source(&self) -> &str {
        &self.source
    }
    /// The build record the mapping was made under.
    pub fn build(&self) -> &BuildRecord {
        &self.build
    }
    /// The disassembler that decoded the ELF.
    pub fn decoder(&self) -> &str {
        &self.decoder
    }
    /// The justifications the inventory rests on (none: it rests on the
    /// line table alone).
    pub fn excluded(&self) -> &[Exclusion] {
        &self.excluded
    }
    /// The exclusions the inventory relied on: a subset of [`Self::excluded`]
    /// in the order given. Credit that rests on any of them is conditional.
    /// The inventory examines the whole image, so an exclusion over code of
    /// unknown source is relied on by every decision mapped from it; only
    /// one covering nothing the check examines (inert code) is not.
    pub fn relied_on(&self) -> &[Exclusion] {
        &self.relied_on
    }
    pub fn plan(&self) -> &Plan {
        &self.plan
    }
    pub fn identities(&self) -> &[CopyIdentity] {
        &self.identities
    }
    /// The function a copy is in.
    pub fn symbol_of(&self, copy: &str) -> Option<&str> {
        self.identities.iter().find(|i| i.copy == copy).map(|i| i.symbol.as_str())
    }
}

/// Map the source decision `spec` in source file `file` across the whole
/// ELF. `.text` is decoded from the ELF's own bytes with `objdump`; source
/// positions come from the ELF's own line table.
/// - `file` must name exactly one source file of the line table: a suffix,
///   on a component boundary, of its path resolved against its compilation
///   unit's directory. Several matches are `ambiguous-source` (reviews of
///   51360f8 and d5cef97).
/// - The source of every instruction of `.text` that does more than move
///   data ([`inert`]) must be established: a row with a file and a nonzero
///   line, and a column wherever the line is one of the decision's. An
///   instruction with no row, line 0, an unreadable file, or no column on
///   a condition's line could belong to an unfound copy, so it refuses the
///   decision (`inventory-incomplete`) unless a justification in
///   `excluded` covers it (reviews of 51360f8 and d5cef97). A justification
///   may cover only code of unknown source, and is checked ([`Exclusion`]):
///   `justification-invalid` otherwise.
/// - What each evaluation leaves behind (its flags, a register) is followed
///   through all of `.text` ([`Image::reach`]): a use in a callee, or in a
///   caller after the function returns, refuses the decision like one in
///   the function itself.
/// - Every function holding an instruction attributed to one of the
///   decision's conditions is a candidate. Each is mapped, and its copies
///   join one inventory, named `<decision>@<symbol>[@<offset>]`.
/// - Any candidate that does not map refuses the whole decision: its
///   uncertainty is never dropped.
///
/// An inlined copy is identified by its containing symbol and offsets, and
/// by its inline chain: every function instance the debug information says
/// holds it, outermost first.
pub fn map_elf(elf: &FlightElf, objdump: &std::path::Path, build: &BuildRecord, file: &str, spec: &DecisionSpec, excluded: &[Exclusion]) -> Result<ElfMapping, Refused> {
    map_elf_with(elf, objdump, build, file, spec, excluded, None)
}

/// [`map_elf`], with the tests in a separately loaded `harness` image that
/// calls the unmodified flight image at its existing entry points
/// (TOR-MON-new-3; review of 52918a7).
///
/// The harness is not flight code: it holds no copy and needs no debug
/// information. Its `.text` is in view, though: what an evaluation leaves
/// is followed into it and back, its calls into the flight image give the
/// flight functions their return destinations, and the pointers its data
/// holds are callable addresses. The plan binds its identity, and a run
/// that loaded another harness, or none, is not reconstructed.
pub fn map_elf_with(
    elf: &FlightElf,
    objdump: &std::path::Path,
    build: &BuildRecord,
    file: &str,
    spec: &DecisionSpec,
    excluded: &[Exclusion],
    harness: Option<&FlightElf>,
) -> Result<ElfMapping, Refused> {
    // Copies are found by where the line table places code. An optimising
    // compiler may place a whole evaluation on another line (rustc at
    // opt-level 1 puts an inlined `x < 0`, lowered to `cmp; csel`, on the
    // function's closing brace), where no rule here can find it.
    if build.opt_level.trim() != "0" {
        return refuse(
            "optimised-build",
            format!("the build record gives opt-level {:?}: the line table of an optimised build does not place every evaluation at its condition, so its copy inventory cannot be shown complete", build.opt_level.trim()),
        );
    }
    // Code outside `.text` (a `.ramfunc` or ITCM section) is flight code the
    // decode, the plan's image region and the plugin's watched region do not
    // cover: a copy there would be invisible (re-check of 0d502f1).
    if let Some((name, size)) = elf.exec_outside_text().first() {
        return refuse("inventory-disagreement", format!("executable section {name} ({size} bytes) lies outside .text: the copy inventory cannot cover it"));
    }
    // Where an indirect call can go is read from the pointers the file's
    // data holds; relocations applied at load would put others there.
    if let Some(name) = elf.load_relocations().first() {
        return refuse("inventory-disagreement", format!("cannot establish fixed load-time pointers from the ELF ({name})"));
    }
    let decoded = elf.decode(objdump).map_err(|e| Refused { code: "inventory-disagreement", detail: format!("the decode is not of this ELF: {e}") })?;
    let functions = decoded.functions;
    for e in excluded {
        e.check(elf).map_err(|detail| Refused { code: "justification-invalid", detail })?;
    }
    const LINE_0: &str = "line 0";
    // Why an instruction's source is not established (`None`: it is).
    // `source` is the decision's file once it is known.
    let unresolved = |a: u64, source: Option<&str>| match elf.line_of(a) {
        None => Some("no line row"),
        Some(p) if p.file == crate::elf::CONFLICTING_ROWS => Some("two line sequences place it differently"),
        Some(p) if p.file.is_empty() => Some("unreadable line file"),
        // Line 0 in a compilation unit that does not name the decision's
        // source file at all (a precompiled library's `memcpy`, `core`'s
        // formatting code): no code of that file is compiled there, so no
        // copy of the decision is.
        Some(p) if p.line == 0 && source.is_some_and(|s| elf.unit_names(a, s) == Some(false)) => None,
        Some(p) if p.line == 0 => Some(LINE_0),
        Some(p) if p.col == 0 && source == Some(p.file.as_str()) && spec.conds.iter().any(|c| c.line == p.line) => Some("no column on a condition's line"),
        Some(_) => None,
    };
    // The exclusions the inventory relied on: each one that covered code the
    // inventory would otherwise have refused (plan §4.5). Only these make the
    // decision's credit conditional.
    let relied = std::cell::RefCell::new(std::collections::BTreeSet::<usize>::new());
    let rely = |addr: u64| -> bool {
        let covering: Vec<usize> = excluded.iter().enumerate().filter(|(_, e)| e.covers(addr)).map(|(i, _)| i).collect();
        relied.borrow_mut().extend(covering.iter().copied());
        !covering.is_empty()
    };
    let complete = |source: Option<&str>| -> Result<(), Refused> {
        let mut unknown = Vec::new();
        for f in &functions {
            let open: Vec<(&Insn, &str)> = f
                .insns
                .iter()
                .filter_map(|x| Some((x, unresolved(x.addr, source)?)))
                .filter(|(x, why)| !inert(x) && (source.is_some() || *why != LINE_0) && !rely(x.addr))
                .collect();
            if let Some((x, why)) = open.first() {
                unknown.push(format!("{} ({} of {} instructions; {:#x}: {why})", f.symbol, open.len(), f.insns.len(), x.addr));
            }
            // Before the decision's source is known, a columnless row reads
            // as established, though on a condition's line it is not; a
            // justification covering one is judged on the second pass
            // (review of cb634ae).
            let maybe_unknown = |a: u64| source.is_none() && elf.line_of(a).is_some_and(|p| p.col == 0);
            if let Some((x, e)) =
                f.insns.iter().find_map(|x| Some((x, excluded.iter().find(|e| e.covers(x.addr) && unresolved(x.addr, source).is_none() && !maybe_unknown(x.addr))?)))
            {
                return refuse(
                    "justification-invalid",
                    format!(
                        "the justification for {:#x}+{} covers {:#x} in {}, whose source the line table establishes: only code of unknown source can be excluded",
                        e.addr, e.len, x.addr, f.symbol
                    ),
                );
            }
        }
        if unknown.is_empty() {
            Ok(())
        } else {
            refuse(
                "inventory-incomplete",
                format!("the line table does not establish the source of {}: a copy there could not be found, so the inventory is not complete", unknown.join(", ")),
            )
        }
    };
    // Whatever the decision: rows that are missing or in conflict. (Line 0
    // is judged once the decision's source is known.)
    complete(None)?;
    let ours = |f: &str| f == file || f.ends_with(&format!("/{file}"));
    let files = elf.source_files();
    let matches: Vec<&str> = files.iter().copied().filter(|f| ours(f)).collect();
    // Even an exact query cannot rule out a compatible DWARF filename
    // whose compilation directory is unknown.
    let selected_file = matches.first().copied().unwrap_or(file);
    if matches.len() <= 1 {
        if let Some(other) = files.iter().copied().find(|&f| f != selected_file && crate::elf::possible_source_alias(f, selected_file)) {
            return refuse("inventory-incomplete", format!("cannot establish whether {other} and {selected_file} identify the same source file"));
        }
    }
    let source = match matches.as_slice() {
        [one] => one.to_string(),
        [] => return refuse("not-branch-observable", format!("no source file of the ELF's line table is {file}")),
        many => return refuse("ambiguous-source", format!("{file} names several source files: {}", many.join(", "))),
    };
    // Rows that are missing or in conflict; line 0 in a unit that compiles
    // the decision's source; columnless rows on the decision's lines.
    complete(Some(&source))?;
    let unresolved = |a: u64| unresolved(a, Some(&source));
    // Positions the mapper sees: code in other files, on other lines'
    // columnless rows, and justified code is attributed elsewhere (a nonzero
    // line no span can hold).
    let col_of = |a: u64| match (elf.line_of(a), unresolved(a)) {
        (Some(p), None) if p.file == source && p.col != 0 => Some((p.line, p.col)),
        _ => Some((u32::MAX, 1)),
    };
    let region = elf.text_region();
    let mut plan = Plan::default();
    let mut identities = Vec::new();
    let mut ids = Vec::new();
    // Each copy's point and producer addresses.
    let mut placed: Vec<(String, Vec<u64>)> = Vec::new();
    // The harness's code follows the flight image's in the code in view.
    let mut outside = Vec::new();
    let mut pointers = elf.code_pointers();
    let mut bound = None;
    if let Some(h) = harness {
        let no = |detail: String| Refused { code: "inventory-disagreement", detail: format!("the harness: {detail}") };
        if let Some(name) = h.load_relocations().first() {
            return Err(no(format!("cannot establish fixed load-time pointers from it ({name})")));
        }
        // Its ranges are hashed where they are loaded: one that runs
        // elsewhere would run bytes no digest covers (review of 7eb46a8).
        if let Some((load, run)) = h.moved_segment() {
            return Err(no(format!("a segment loaded at {load:#x} runs at {run:#x}: the bytes that run are not the ones a run verifies")));
        }
        // And its code must be in them: instructions the loader got from
        // anywhere else are covered by no digest (review of 438783d).
        if !h.text_is_loaded() {
            return Err(no("its .text is not, at the address it runs at, the file-backed bytes of one loadable range: a run would not verify the code that runs".into()));
        }
        if let Some((name, size)) = h.exec_outside_text().first() {
            return Err(no(format!("executable section {name} ({size} bytes) lies outside its .text")));
        }
        let (mine, theirs) = (elf.segments(), h.segments());
        if let Some(s) = theirs.iter().find(|s| mine.iter().any(|m| s.addr < m.addr + m.len && m.addr < s.addr + s.len)) {
            return Err(no(format!("its range {:#x}+{} overlaps the flight image: the flight image would not be unmodified", s.addr, s.len)));
        }
        outside = h.decode(objdump).map_err(|e| no(format!("the decode is not of it: {e}")))?.functions;
        let (flight_text, harness_text) = (elf.text_region(), h.text_region());
        pointers.extend(h.pointers_into(&flight_text));
        pointers.extend(h.pointers_into(&harness_text));
        pointers.extend(elf.pointers_into(&harness_text));
        bound = Some(Harness { text: harness_text, segments: theirs });
    }
    let img = Image::new(&functions.iter().chain(&outside).map(|f| f.insns.as_slice()).collect::<Vec<_>>(), true, &pointers);
    for (n, f) in functions.iter().enumerate() {
        let mut held = false;
        for x in &f.insns {
            held |= owner(spec, col_of(x.addr))?.is_some();
        }
        if !held {
            continue;
        }
        // The mapper reasons about one function at a time: its paths must be
        // its own. Code elsewhere that branches or calls into the middle of
        // it (a label that splits one function into two symbols) adds paths
        // it does not see.
        let (lo, hi) = (f.insns[0].addr, f.insns[f.insns.len() - 1].addr);
        for g in functions.iter().chain(&outside).filter(|g| !std::ptr::eq(*g, f)) {
            // A transfer only: an instruction that takes such an address as
            // data (`adr`) enters nothing (review of 1d9a091).
            let goes = |x: &Insn| match flow(x) {
                Flow::Jump(t) | Flow::Cond(t) => Some(t),
                // A branch family the decoder does not model, whose
                // target it can still read (`cbge w1, w2, 0x…`).
                Flow::Unmodeled => target(&x.ops),
                _ => call_target(x),
            };
            if let Some((x, t)) = g.insns.iter().find_map(|x| Some((x, goes(x).filter(|t| *t > lo && *t <= hi)?))) {
                return refuse("slice-unknown", format!("{}: {} at {:#x} in {} enters it at {t:#x}, not at its start", f.symbol, x.mnem, x.addr, g.symbol));
            }
        }
        let sub = DecisionSpec { copy: format!("{}@{}", spec.copy, f.symbol), ..spec.clone() };
        let at = |e: Refused| Refused { code: e.code, detail: format!("{}: {}", f.symbol, e.detail) };
        let mut p = map_in(&sub, &img, n, col_of).map_err(at)?;
        p.image = Some(region.clone());
        let mut found = copy_identities(&p, &sub.copy, &f.insns, &f.symbol, &[]).map_err(at)?;
        let base = f.insns.first().map_or(0, |x| x.addr);
        for i in &mut found {
            i.decision = spec.copy.clone();
            let addrs: Vec<u64> = i.insns.keys().map(|o| base + o).collect();
            // The inline chain: every instance holding the copy, outermost
            // first.
            let mut chain: Vec<&crate::elf::Instance> = elf.instances().iter().filter(|n| addrs.iter().all(|&a| n.contains(a))).collect();
            chain.sort_by_key(|n| std::cmp::Reverse(n.size()));
            i.inline_chain = chain.iter().map(|n| n.name.clone()).collect();
            placed.push((i.copy.clone(), addrs));
        }
        ids.extend(p.copies.remove(&sub.copy).unwrap_or_default());
        identities.extend(found);
        plan.merge(p).map_err(|r| Refused { code: "inventory-disagreement", detail: r.0 })?;
    }
    if ids.is_empty() {
        return refuse("not-branch-observable", format!("no function of the ELF holds code of {}", spec.copy));
    }
    // A second inventory, independent of the line rows (re-check of the
    // d5cef97 fixes): the debug information lists every piece of code the
    // decision's source function was compiled into, as a function of its own
    // or inlined. Each must hold a mapped copy. One that holds none has its
    // evaluation somewhere the rows did not show, or compiled away.
    let line = spec.conds.iter().map(|c| c.line).min().unwrap_or(0);
    // A source function: where it is declared, and its name without
    // generic arguments (two functions can be declared on one line).
    let key = |n: &'_ crate::elf::Instance| (n.file.clone(), n.line, n.name.split('<').next().unwrap_or("").to_string());
    let mut home: Option<(String, u32, String)> = None;
    // The instance each copy is in: the innermost that holds it. A function
    // inlined into itself holds its inner copy's code too, but not its own
    // evaluation; of two the same size, the inner comes later in the debug
    // information's order (review of cb634ae).
    let mut holding = std::collections::BTreeSet::new();
    for (copy, addrs) in &placed {
        let at = elf
            .instances()
            .iter()
            .enumerate()
            .filter(|(_, n)| n.file == source && n.line <= line && addrs.iter().all(|&a| n.contains(a)))
            .min_by_key(|&(i, n)| (n.size(), std::cmp::Reverse(i)));
        let Some((i, at)) = at else {
            return refuse(
                "inventory-incomplete",
                format!("the debug information names no function of {source} holding copy {copy}: the other places that function was compiled into cannot be listed"),
            );
        };
        match &home {
            Some(h) if *h != key(at) => {
                return refuse("inventory-disagreement", format!("copy {copy} is in {} (line {}), other copies in {} (line {})", at.name, at.line, h.2, h.1));
            }
            _ => home = Some(key(at)),
        }
        holding.insert(i);
    }
    let symbol_at = |a: u64| functions.iter().find(|f| f.insns.iter().any(|x| x.addr == (a & !3))).map_or("?", |f| f.symbol.as_str());
    for (i, n) in elf.instances().iter().enumerate() {
        let start = n.ranges[0].0;
        // An instance whose declaration cannot be read, in a unit that does
        // not name the decision's source, is no instance of its function.
        // Its unit is judged at every instruction of every range, not its
        // start alone, and so is the unit a declaration in another unit is
        // in (review of cb634ae). A justification at its start excuses one
        // that could be, and is relied on: the decision's credit is then
        // conditional on it (plan §4.5), never proven by it.
        let text = elf.text_region();
        let in_text = |&(a, b): &(u64, u64)| (a.max(text.addr) & !3..b.min(text.addr + text.len)).step_by(4);
        // The range's start too, where its own unit is recorded, though it
        // may lie before `.text`.
        let elsewhere = n.ranges.iter().any(|r| in_text(r).chain([r.0 & !3]).any(|x| elf.unit_names(x, &source) != Some(false)))
            || n.declared_in.is_some_and(|o| elf.declaring_unit_names(o, &source) != Some(false));
        if n.file.is_empty() && elsewhere && !rely(start) {
            return refuse(
                "inventory-incomplete",
                format!(
                    "the debug information does not say which source function the code at {start:#x} in {} was compiled from: it could be one holding the decision",
                    symbol_at(start)
                ),
            );
        }
        if home.as_ref() == Some(&key(n)) && !holding.contains(&i) {
            return refuse(
                "copy-unattributed",
                format!("{} (line {}) was also compiled into {} at {start:#x}, and no mapped copy of the decision is there: its evaluation is not where the line table places the condition", n.name, n.line, symbol_at(start)),
            );
        }
    }
    plan.merge(img.indirect_call_plan(region, bound.as_ref().map(|h: &Harness| &h.text))).map_err(|r| Refused { code: "inventory-disagreement", detail: r.0 })?;
    plan.harness = bound;
    // The test boundary: the one function of that name in the image that
    // holds the tests.
    // A declared harness holds the tests: its boundary is the one, and a
    // flight image's own is then just another function. A harness without
    // one drives tests whose boundary is in the flight image.
    let no = |detail: String| Refused { code: "inventory-disagreement", detail: format!("the test boundary is not one function: {detail}") };
    let mut found = None;
    for image in harness.into_iter().chain([elf]) {
        if found.is_none() {
            found = image.boundary().map_err(no)?;
        }
    }
    plan.boundary = Some(found.unwrap_or(NO_BOUNDARY));
    plan.copies.insert(spec.copy.clone(), ids);
    Ok(ElfMapping {
        decision: spec.copy.clone(),
        elf: elf.digest().to_string(),
        source,
        build: build.clone(),
        decoder: decoded.decoder,
        excluded: excluded.to_vec(),
        relied_on: relied.into_inner().into_iter().map(|i| excluded[i].clone()).collect(),
        plan,
        identities,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reconstruct::ImageRegion;

    #[test]
    fn only_a_plain_ret_without_an_operand_defaults_to_x30() {
        let insns = parse_objdump("10: ret\n14: ret x17\n18: ret x0\n1c: ret xzr\n20: retaa\n24: br x10\n28: blr x19");
        let image = Image::new(&[&insns], true, &Default::default());
        let plan = image.indirect_call_plan(ImageRegion { addr: 0x10, len: 28, sha256: "00".repeat(32) }, None);
        let calls = plan.indirect_calls.as_ref().unwrap();
        for (addr, reg) in [(0x10, Some(30)), (0x14, Some(17)), (0x18, Some(0)), (0x1c, None), (0x20, None), (0x24, Some(10))] {
            assert_eq!(calls.transfers[&addr].0, reg, "target register at {addr:#x}");
            assert_eq!(plan.capture.get(&addr).copied(), reg);
        }
        assert_eq!(calls.sites[&0x28], Some(19));
        plan.validate().unwrap();
    }

    /// Found on a real image with precompiled library code: an `adrp` is of
    /// a page, and its base is a code address the image takes only when
    /// the register is used as a value; an indirect jump lands on the start
    /// of a block of its function, not anywhere in it.
    #[test]
    fn a_page_base_and_a_jump_table_do_not_reach_into_the_middle_of_code() {
        let taken = |body: &str| {
            let insns = parse_objdump(&format!("1000: nop\n1004: cmp w1, #0\n1008: csel w0, w1, w2, lt\n100c: ret\n2000: {body}\n2010: ret"));
            let image = Image::new(&[&insns[..4], &insns[4..]], true, &Default::default());
            image.taken().iter().map(|&j| image.insns[j].addr).collect::<Vec<u64>>()
        };
        // The page of data at 0x1000+: loaded from, or offset to data.
        assert!(taken("adrp x8, 0x1000 <f>\n2004: ldr x9, [x8, #0x800]\n2008: ldrb w10, [x8]\n200c: nop").is_empty());
        // Offset to an instruction: that instruction, not the page base.
        assert_eq!(taken("adrp x8, 0x1000 <f>\n2004: add x8, x8, #0x8\n2008: nop\n200c: nop"), [0x1008]);
        // Used as it is (called, copied, stored as a value, passed): taken.
        for bare in ["blr x8", "mov x9, x8", "str x8, [sp, #8]", "bl 0x1000 <f>"] {
            let reg = if bare.starts_with("bl ") { "x0" } else { "x8" };
            assert_eq!(taken(&format!("adrp {reg}, 0x1000 <f>\n2004: {bare}\n2008: nop\n200c: nop")), [0x1000], "{bare}");
        }
        // An `adr` is the address itself.
        assert_eq!(taken("adr x8, 0x1008 <f+0x8>\n2004: nop\n2008: nop\n200c: nop"), [0x1008]);

        // A jump table: `br` may land on a block's start, not between a
        // compare and the select that reads it.
        let f = parse_objdump("0: br x9\n4: cmp w1, #0\n8: csel w0, w1, w2, lt\nc: ret\n10: mov w0, #1\n14: b 0x1c <f+0x1c>\n18: mov w0, #2\n1c: ret");
        let image = Image::new(&[&f], true, &Default::default());
        let blocks: Vec<u64> = image.blocks(0).iter().map(|&j| image.insns[j].addr).collect();
        assert_eq!(blocks, [0x0, 0x4, 0x10, 0x18, 0x1c]);
    }

    /// Review of 7eb46a8: a call that is the last instruction of one range
    /// of code continues at the next address, not at whatever code comes
    /// next in the list (a harness loaded elsewhere).
    #[test]
    fn nothing_follows_across_a_gap_between_ranges_of_code() {
        let flight = parse_objdump("100: mov x11, x30\n104: bl 0x200 <leaf>\n200: ret");
        let harness = parse_objdump("9000: cset w10, lt\n9004: ret");
        let image = Image::new(&[&flight[..2], &flight[2..], &harness], true, &Default::default());
        assert_eq!(image.next(0), Some(1));
        assert_eq!(image.next(1), None, "0x108 is not decoded: 0x200 does not follow 0x104");
        assert_eq!(image.next(2), None, "nor 0x9000 the leaf's return");
        // The leaf returns to no decoded instruction, and never into the harness.
        assert!(image.returns_to[1].is_empty(), "{:?}", image.returns_to[1]);
        let plan = image.indirect_call_plan(ImageRegion { addr: 0x100, len: 0x104, sha256: "00".repeat(32) }, None);
        assert!(plan.indirect_calls.unwrap().groups.iter().all(|g| !g.contains(&0x9000)));
        // In one listing given in order, the next line follows.
        assert_eq!(Image::new(&[&flight], false, &Default::default()).next(1), Some(2));
        // Two ranges that touch, the later one listed first: the call at
        // the end of one continues at the start of the other.
        let low = parse_objdump("ff8: mov x11, x30\nffc: bl 0x1004 <leaf>");
        let high = parse_objdump("1000: ret\n1004: ret");
        let image = Image::new(&[&high[..1], &high[1..], &low], true, &Default::default());
        assert_eq!(image.next(3), Some(0), "0x1000 follows 0xffc");
        assert_eq!(image.returns_to[1], [0].into(), "the leaf returns to 0x1000");
    }
}

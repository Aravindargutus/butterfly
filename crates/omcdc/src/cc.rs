//! AArch64 condition codes and compare semantics (BF-OMCDC-013, §5.3.2).
//!
//! A condition's value is computed from the flags *before* the consuming
//! instruction (P4), so this module turns NZCV plus a condition code into a
//! boolean, and models the compare instructions that set NZCV, so that a
//! proposed rewrite can be checked against the source relation it claims to
//! implement.

/// The 14 AArch64 condition codes that test flags (`al`/`nv` excluded).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cc {
    Eq,
    Ne,
    Hs,
    Lo,
    Mi,
    Pl,
    Vs,
    Vc,
    Hi,
    Ls,
    Ge,
    Lt,
    Gt,
    Le,
}

impl Cc {
    pub const ALL: [Cc; 14] = [Cc::Eq, Cc::Ne, Cc::Hs, Cc::Lo, Cc::Mi, Cc::Pl, Cc::Vs, Cc::Vc, Cc::Hi, Cc::Ls, Cc::Ge, Cc::Lt, Cc::Gt, Cc::Le];

    /// Decode the 4-bit encoding (0b0000 = eq … 0b1101 = le).
    pub fn from_bits(b: u8) -> Option<Cc> {
        Cc::ALL.get(b as usize).copied()
    }

    /// The condition's truth on these flags (Arm ARM, ConditionHolds).
    pub fn holds(self, f: Nzcv) -> bool {
        let Nzcv { n, z, c, v } = f;
        match self {
            Cc::Eq => z,
            Cc::Ne => !z,
            Cc::Hs => c,
            Cc::Lo => !c,
            Cc::Mi => n,
            Cc::Pl => !n,
            Cc::Vs => v,
            Cc::Vc => !v,
            Cc::Hi => c && !z,
            Cc::Ls => !c || z,
            Cc::Ge => n == v,
            Cc::Lt => n != v,
            Cc::Gt => !z && n == v,
            Cc::Le => z || n != v,
        }
    }

    /// The negated condition (the encoding's low bit flipped).
    pub fn invert(self) -> Cc {
        Cc::ALL[(self as usize) ^ 1]
    }
}

/// The four flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Nzcv {
    pub n: bool,
    pub z: bool,
    pub c: bool,
    pub v: bool,
}

impl Nzcv {
    /// From a `cpsr`/`pstate` value as the QEMU plugin reads it (bits 31:28).
    pub fn from_cpsr(cpsr: u64) -> Nzcv {
        Nzcv { n: cpsr >> 31 & 1 == 1, z: cpsr >> 30 & 1 == 1, c: cpsr >> 29 & 1 == 1, v: cpsr >> 28 & 1 == 1 }
    }

    /// The flags `fcmp` sets for an unordered result (a NaN operand).
    pub const UNORDERED: Nzcv = Nzcv { n: false, z: false, c: true, v: true };

    /// `subs xzr, a, b` (`cmp a, b`) on `bits`-wide operands (32 or 64).
    ///
    /// # Panics
    /// When `bits` is neither 32 nor 64: AArch64 compares only at those widths.
    pub fn cmp(a: u64, b: u64, bits: u32) -> Nzcv {
        assert!(bits == 32 || bits == 64, "cmp width {bits}: AArch64 compares 32 or 64 bits");
        let mask = if bits == 64 { u64::MAX } else { (1u64 << bits) - 1 };
        let (a, b) = (a & mask, b & mask);
        let r = a.wrapping_sub(b) & mask;
        let sign = 1u64 << (bits - 1);
        Nzcv {
            n: r & sign != 0,
            z: r == 0,
            c: a >= b, // no borrow
            v: ((a ^ b) & (a ^ r) & sign) != 0,
        }
    }

    /// `adds xzr, a, #b` (`cmn a, #b`) on `bits`-wide operands: the flags of
    /// an *addition*. C is the carry out and V the signed overflow of `a + b`,
    /// which differ from those of `cmp a, #-b` (fuzz finding: rustc compares
    /// with a negative constant this way).
    pub fn cmn(a: u64, b: u64, bits: u32) -> Nzcv {
        assert!(bits == 32 || bits == 64, "cmn width {bits}: AArch64 compares 32 or 64 bits");
        let mask = if bits == 64 { u64::MAX } else { (1u64 << bits) - 1 };
        let (a, b) = (a & mask, b & mask);
        let wide = a as u128 + b as u128;
        let r = (wide as u64) & mask;
        let sign = 1u64 << (bits - 1);
        Nzcv { n: r & sign != 0, z: r == 0, c: wide > mask as u128, v: ((a ^ r) & (b ^ r) & sign) != 0 }
    }

    /// `fcmp a, b` on `f64`.
    pub fn fcmp(a: f64, b: f64) -> Nzcv {
        if a.is_nan() || b.is_nan() {
            Nzcv::UNORDERED
        } else if a == b {
            Nzcv { n: false, z: true, c: true, v: false }
        } else if a < b {
            Nzcv { n: true, z: false, c: false, v: false }
        } else {
            Nzcv { n: false, z: false, c: true, v: false }
        }
    }
}

/// An operand's integer type, which decides which rewrites are valid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IntTy {
    pub bits: u32,
    pub signed: bool,
}

impl IntTy {
    pub const I32: IntTy = IntTy { bits: 32, signed: true };
    pub const U32: IntTy = IntTy { bits: 32, signed: false };
    pub const I64: IntTy = IntTy { bits: 64, signed: true };
    pub const U64: IntTy = IntTy { bits: 64, signed: false };
    /// A Rust `bool`: values 0 and 1 only. Only bit 0 of its register is
    /// specified, so the only provable test of it is `tbz`/`tbnz #0`.
    pub const BOOL: IntTy = IntTy { bits: 1, signed: false };
}

/// A source relation between an operand and a constant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rel {
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
}

/// The source value of `x <rel> k` for `x` of type `ty`, where `x` and `k` are
/// given as their raw bit patterns.
pub fn source_rel(ty: IntTy, x: u64, rel: Rel, k: u64) -> bool {
    use std::cmp::Ordering::*;
    let ord = if ty.signed { sext(x, ty.bits).cmp(&sext(k, ty.bits)) } else { trunc(x, ty.bits).cmp(&trunc(k, ty.bits)) };
    match rel {
        Rel::Lt => ord == Less,
        Rel::Le => ord != Greater,
        Rel::Gt => ord == Greater,
        Rel::Ge => ord != Less,
        Rel::Eq => ord == Equal,
        Rel::Ne => ord != Equal,
    }
}

fn trunc(x: u64, bits: u32) -> u64 {
    if bits == 64 {
        x
    } else {
        x & ((1u64 << bits) - 1)
    }
}

fn sext(x: u64, bits: u32) -> i64 {
    let s = 64 - bits;
    ((x << s) as i64) >> s
}

/// The value function of a point: how to read a condition's value from the
/// state before the consuming instruction (§5.3.1, the kinds v1 needs first).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ValueFn {
    /// Flag consumer: `b.cc`, `cset`, `csel`, ….
    Flags(Cc),
    /// `cbz`/`cbnz` on a `bits`-wide register: true when (zero == `when_zero`).
    Zero { when_zero: bool, bits: u32 },
    /// `tbz`/`tbnz` on bit `bit`: true when the bit equals `when_set`.
    Bit { bit: u32, when_set: bool },
    /// An outcome block's entry: reaching it *is* the outcome (§4.2,
    /// BF-OMCDC-017, then/else entry of an `if`).
    Const(bool),
}

impl ValueFn {
    /// Evaluate on the flags and the tested register's value.
    pub fn eval(self, flags: Nzcv, reg: u64) -> bool {
        match self {
            ValueFn::Flags(cc) => cc.holds(flags),
            ValueFn::Zero { when_zero, bits } => (trunc(reg, bits) == 0) == when_zero,
            // A bit past the register is never set (no panic on shift, M3).
            ValueFn::Bit { bit, when_set } => (reg.checked_shr(bit).unwrap_or(0) & 1 == 1) == when_set,
            ValueFn::Const(v) => v,
        }
    }
}

/// A compare-and-consume rewrite proposed for the source condition
/// `x <rel> k`: compare `x` with `imm` at the decoded register `width`
/// (`cmp wN`/`cmp xN`: 32 or 64), then read `cc`; or a `tbz`/`tbnz`/`cbz`
/// test with no compare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rewrite {
    CmpImm {
        imm: u64,
        cc: Cc,
        width: u32,
    },
    /// `cmn x, #imm` / `adds wd, x, #imm`, then read `cc`.
    CmnImm {
        imm: u64,
        cc: Cc,
        width: u32,
    },
    Test(ValueFn),
}

/// Why a rewrite is not this condition's value function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RewriteError {
    /// At this operand value (and some register upper half) the rewrite and
    /// the source relation disagree.
    Counterexample(u64),
    /// No `cmp` encodes this immediate at this width: a 12-bit value,
    /// optionally shifted left by 12, that fits the operand.
    NotEncodable,
    /// The decoded register width is not the operand type's: a 32-bit
    /// `cmp w0` cannot decide a 64-bit condition, nor a 64-bit test a 32-bit
    /// one whose upper half is unspecified (prototype review 2).
    WidthMismatch,
    /// No proof is available for this shape: an operand type other than
    /// 32 or 64 bits, or a bit test other than the sign bit.
    NotProvable,
}

/// The register's upper 32 bits are unspecified for a 32-bit operand
/// (AAPCS64), so a rewrite of a narrow condition must hold whatever they are
/// (D1): zero-extended, sign-extended, and an arbitrary pattern.
const UPPER_GARBAGE: u64 = 0xA5A5_5A5A_0000_0000;

impl Rewrite {
    /// The rewrite's value for operand `x`, with the register's upper half
    /// (for 32-bit and narrower types) set by `upper`: 0 zero, 1 sign, 2 garbage.
    pub fn eval_with(self, ty: IntTy, x: u64, upper: u8) -> bool {
        let low = if ty.signed { sext(x, ty.bits) as u64 } else { trunc(x, ty.bits) };
        let reg = if ty.bits > 32 {
            low
        } else {
            let low32 = low & 0xFFFF_FFFF;
            match upper {
                0 => low32,
                1 => sext(low32, 32) as u64,
                _ => low32 | UPPER_GARBAGE,
            }
        };
        match self {
            Rewrite::CmpImm { imm, cc, width } => cc.holds(Nzcv::cmp(reg, imm, width)),
            Rewrite::CmnImm { imm, cc, width } => cc.holds(Nzcv::cmn(reg, imm, width)),
            Rewrite::Test(f) => f.eval(Nzcv { n: false, z: false, c: false, v: false }, reg),
        }
    }

    /// The rewrite's value for operand `x` with a clean (extended) register.
    pub fn eval(self, ty: IntTy, x: u64) -> bool {
        self.eval_with(ty, x, if ty.signed { 1 } else { 0 })
    }

    fn encodable(self) -> bool {
        match self {
            Rewrite::CmpImm { imm, width, .. } | Rewrite::CmnImm { imm, width, .. } => {
                let fits = width >= 64 || imm < (1u64 << width);
                let enc = imm <= 0xFFF || (imm & 0xFFF == 0 && imm >> 12 <= 0xFFF);
                fits && enc
            }
            Rewrite::Test(_) => true,
        }
    }

    /// The operand patterns at which the rewrite's predicate, or the source
    /// relation, can change value. Between two consecutive patterns of the
    /// returned set both are constant, so agreement at every pattern (each
    /// breakpoint with its neighbours) proves agreement everywhere.
    ///
    /// - `x <rel> k`: signed or unsigned order on the pattern changes only at
    ///   `k`, and the signed order's wrap only at the sign boundary `h`.
    /// - `cmp x, #imm` computes `r = x - imm`:
    ///   - Z and C change only at `x = imm`;
    ///   - N changes where `r` crosses `h`, at `x = imm + h`, and where `r`
    ///     wraps, at `x = imm`;
    ///   - V changes where `x` or `r` crosses `h`.
    /// - `cmn x, #imm` computes `r = x + imm`: Z and C at `x = -imm`, N at
    ///   `x = h - imm` and `x = -imm`, V where `x` or `r` crosses `h`.
    /// - `cbz` changes only at 0; a sign-bit test only at `h`.
    fn breakpoints(self, k: u64, w: u32) -> Vec<u64> {
        let m = if w == 64 { u64::MAX } else { (1u64 << w) - 1 };
        let h = 1u64 << (w - 1);
        let mut base = vec![0, m, k & m, h];
        if let Rewrite::CmpImm { imm, .. } | Rewrite::CmnImm { imm, .. } = self {
            for b in [imm, imm.wrapping_neg(), imm.wrapping_add(h), h.wrapping_sub(imm)] {
                base.push(b & m);
            }
        }
        let mut out: Vec<u64> = base.iter().flat_map(|&b| [b.wrapping_sub(1) & m, b, b.wrapping_add(1) & m]).collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// Values at which every rewrite is checked: the type's boundaries, small
/// numbers around zero and around `k`, and every single-bit pattern. Not a
/// proof for wide types; the table of BF-OMCDC-013 proves each entry by
/// exhaustive check at 16 bits or fewer, or by argument plus these
/// boundary fixtures.
pub fn boundary_values(ty: IntTy, k: u64) -> Vec<u64> {
    let mut v = vec![0u64, 1, 2, 3, u64::MAX, u64::MAX - 1, k, k.wrapping_add(1), k.wrapping_sub(1)];
    for b in 0..ty.bits {
        v.push(1u64 << b);
        v.push((1u64 << b).wrapping_sub(1));
        v.push((1u64 << b).wrapping_add(1));
    }
    let mask = if ty.bits == 64 { u64::MAX } else { (1u64 << ty.bits) - 1 };
    let mut out: Vec<u64> = v.into_iter().map(|x| x & mask).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Prove that `rw` gives the source value of `x <rel> k` for **every**
/// operand value of `ty`, and every value of an unspecified register upper
/// half, or return why not (BF-OMCDC-013).
///
/// The proof is by breakpoints: both predicates are piecewise constant, and
/// [`Rewrite::breakpoints`] lists every place either can change. Agreement at
/// each breakpoint and its neighbours is therefore agreement everywhere.
/// Shapes without that structure are refused (`NotProvable`), not sampled
/// (prototype review 2: sampling accepted `cmn #21; ne` for an always-true
/// `u32 >= 0`, which fails only at `x = 2^32 - 21`). The sampled boundary
/// values are checked too, as a regression net.
pub fn check_rewrite(ty: IntTy, rel: Rel, k: u64, rw: Rewrite) -> Result<(), RewriteError> {
    if ty == IntTy::BOOL {
        // Exhaustive: the value is 0 or 1, and every other register bit is
        // unspecified, so only a test of bit 0 can decide it.
        if !matches!(rw, Rewrite::Test(ValueFn::Bit { bit: 0, .. })) {
            return Err(RewriteError::NotProvable);
        }
        for x in [0u64, 1] {
            let src = source_rel(IntTy::U32, x, rel, k);
            for upper in [0u64, 0xFFFF_FFFF_FFFF_FFFE, 0xA5A5_5A5A_A5A5_5A5A & !1] {
                if let Rewrite::Test(f) = rw {
                    if f.eval(Nzcv { n: false, z: false, c: false, v: false }, x | upper) != src {
                        return Err(RewriteError::Counterexample(x));
                    }
                }
            }
        }
        return Ok(());
    }
    if ty.bits != 32 && ty.bits != 64 {
        return Err(RewriteError::NotProvable);
    }
    match rw {
        Rewrite::CmpImm { width, .. } | Rewrite::CmnImm { width, .. } if width != ty.bits => return Err(RewriteError::WidthMismatch),
        Rewrite::Test(ValueFn::Zero { bits, .. }) if bits != ty.bits => return Err(RewriteError::WidthMismatch),
        Rewrite::Test(ValueFn::Bit { bit, .. }) if bit != ty.bits - 1 => return Err(RewriteError::NotProvable),
        Rewrite::Test(ValueFn::Flags(_) | ValueFn::Const(_)) => return Err(RewriteError::NotProvable),
        _ => {}
    }
    if !rw.encodable() {
        return Err(RewriteError::NotEncodable);
    }
    let mut points = rw.breakpoints(k, ty.bits);
    points.extend(boundary_values(ty, k));
    points.sort_unstable();
    points.dedup();
    for x in points {
        let src = source_rel(ty, x, rel, k);
        if (0..3).any(|upper| rw.eval_with(ty, x, upper) != src) {
            return Err(RewriteError::Counterexample(x));
        }
    }
    Ok(())
}

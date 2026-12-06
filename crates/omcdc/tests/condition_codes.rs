//! M3: condition codes and typed rewrites (design §5.3.2, BF-OMCDC-013; H30,
//! H72, H87). Each expectation is computed independently of the table under
//! test: from Rust's own comparison operators on the same values.

// The negated comparisons are the point: on f64, `!(a < b)` is "greater,
// equal or unordered", which is exactly what several condition codes mean.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use butterfly_omcdc::cc::{check_rewrite, source_rel, Cc, IntTy, Nzcv, Rel, Rewrite, RewriteError, ValueFn};

/// A condition code and the f64 predicate it implements after `fcmp a, b`.
type FpRow = (Cc, fn(f64, f64) -> bool);

#[test]
fn unordered_row_matches_section_5_3_2() {
    // True on unordered: ne, hs, pl, vs, hi, lt, le. False: eq, lo, mi, vc, ls, ge, gt.
    let truthy = [Cc::Ne, Cc::Hs, Cc::Pl, Cc::Vs, Cc::Hi, Cc::Lt, Cc::Le];
    for cc in Cc::ALL {
        assert_eq!(cc.holds(Nzcv::UNORDERED), truthy.contains(&cc), "{cc:?} on unordered");
    }
}

#[test]
fn h30_every_code_against_every_fp_relation() {
    // For fcmp a, b: which source predicate each code implements, on
    // less/equal/greater/unordered. Reference from Rust's f64 operators.
    let cases = [(1.0, 2.0), (2.0, 2.0), (3.0, 2.0), (f64::NAN, 2.0), (2.0, f64::NAN)];
    // (code, reference predicate) per the Arm FP mapping.
    let reference: [FpRow; 14] = [
        (Cc::Eq, |a, b| a == b),
        (Cc::Ne, |a, b| !(a == b)), // true on unordered
        (Cc::Hs, |a, b| !(a < b)),  // >= or unordered
        (Cc::Lo, |a, b| a < b),
        (Cc::Mi, |a, b| a < b),
        (Cc::Pl, |a, b| !(a < b)),
        (Cc::Vs, |a, b| a.is_nan() || b.is_nan()),
        (Cc::Vc, |a, b| !(a.is_nan() || b.is_nan())),
        (Cc::Hi, |a, b| !(a <= b)), // > or unordered
        (Cc::Ls, |a, b| a <= b),
        (Cc::Ge, |a, b| a >= b),
        (Cc::Lt, |a, b| !(a >= b)), // < or unordered
        (Cc::Gt, |a, b| a > b),
        (Cc::Le, |a, b| !(a > b)), // <= or unordered
    ];
    for (cc, pred) in reference {
        for &(a, b) in &cases {
            assert_eq!(cc.holds(Nzcv::fcmp(a, b)), pred(a, b), "{cc:?} on fcmp({a}, {b})");
        }
    }
}

#[test]
fn integer_codes_against_signed_and_unsigned_relations() {
    // cmp a, b on 32 bits: signed codes follow i32 order, unsigned codes u32 order.
    let vals: [u32; 8] = [0, 1, 2, 0x7fff_ffff, 0x8000_0000, 0x8000_0001, 0xffff_fffe, 0xffff_ffff];
    for &a in &vals {
        for &b in &vals {
            let f = Nzcv::cmp(a as u64, b as u64, 32);
            let (sa, sb) = (a as i32, b as i32);
            assert_eq!(Cc::Eq.holds(f), a == b);
            assert_eq!(Cc::Lt.holds(f), sa < sb, "lt {a:#x} {b:#x}");
            assert_eq!(Cc::Le.holds(f), sa <= sb);
            assert_eq!(Cc::Gt.holds(f), sa > sb);
            assert_eq!(Cc::Ge.holds(f), sa >= sb);
            assert_eq!(Cc::Lo.holds(f), a < b, "lo {a:#x} {b:#x}");
            assert_eq!(Cc::Ls.holds(f), a <= b);
            assert_eq!(Cc::Hi.holds(f), a > b);
            assert_eq!(Cc::Hs.holds(f), a >= b);
        }
    }
}

#[test]
fn inversion_and_cpsr_decoding() {
    for cc in Cc::ALL {
        for bits in 0..16u64 {
            let f = Nzcv::from_cpsr(bits << 28);
            assert_eq!(cc.invert().holds(f), !cc.holds(f));
        }
    }
    // cpsr = 0x6000_03c5: N=0 Z=1 C=1 V=0 (the round-2 plugin's sample).
    assert_eq!(Nzcv::from_cpsr(0x6000_03c5), Nzcv { n: false, z: true, c: true, v: false });
    assert_eq!(Cc::from_bits(0b1101), Some(Cc::Le));
    assert_eq!(Cc::from_bits(14), None);
}

#[test]
fn h87_signed_ge_is_not_unsigned_greater_than_zero() {
    // 0x80000001u32 > 0 is true; cmp w0,#1 then signed ge is false.
    let x = 0x8000_0001;
    assert!(source_rel(IntTy::U32, x, Rel::Gt, 0));
    let ge = Rewrite::CmpImm { imm: 1, cc: Cc::Ge, width: 32 };
    let hs = Rewrite::CmpImm { imm: 1, cc: Cc::Hs, width: 32 };
    assert!(!ge.eval(IntTy::U32, x));
    assert!(hs.eval(IntTy::U32, x));
    assert_eq!(check_rewrite(IntTy::U32, Rel::Gt, 0, ge), Err(RewriteError::Counterexample(0x8000_0000)));
    assert_eq!(check_rewrite(IntTy::U32, Rel::Gt, 0, hs), Ok(()));
    assert_eq!(check_rewrite(IntTy::U32, Rel::Gt, 0, Rewrite::CmpImm { imm: 0, cc: Cc::Ne, width: 32 }), Ok(()));
    // The signed entries of the table hold for i32.
    assert_eq!(check_rewrite(IntTy::I32, Rel::Gt, 0, ge), Ok(()));
    assert_eq!(check_rewrite(IntTy::I32, Rel::Gt, 0, Rewrite::CmpImm { imm: 0, cc: Cc::Gt, width: 32 }), Ok(()));
}

#[test]
fn h72_sign_test_bit_follows_width() {
    let neg_i32 = Rewrite::Test(ValueFn::Bit { bit: 31, when_set: true });
    let neg_i64 = Rewrite::Test(ValueFn::Bit { bit: 63, when_set: true });
    assert_eq!(check_rewrite(IntTy::I32, Rel::Lt, 0, neg_i32), Ok(()));
    assert_eq!(check_rewrite(IntTy::I64, Rel::Lt, 0, neg_i64), Ok(()));
    // Positive i64 0x80000000 has bit 31 set: bit 31 is not its sign test.
    assert!(!source_rel(IntTy::I64, 0x8000_0000, Rel::Lt, 0));
    assert!(neg_i32.eval(IntTy::I64, 0x8000_0000));
    assert!(check_rewrite(IntTy::I64, Rel::Lt, 0, neg_i32).is_err());
}

#[test]
fn zero_and_parity_tests() {
    // x == 0 as cbz; x % 2 == 0 as tbz #0, for signed and unsigned widths.
    let cbz = Rewrite::Test(ValueFn::Zero { when_zero: true, bits: 32 });
    assert_eq!(check_rewrite(IntTy::U32, Rel::Eq, 0, cbz), Ok(()));
    assert_eq!(check_rewrite(IntTy::I32, Rel::Eq, 0, cbz), Ok(()));
    let even = ValueFn::Bit { bit: 0, when_set: false };
    for ty in [IntTy::I32, IntTy::U32, IntTy::I64, IntTy::U64] {
        for x in [0u64, 1, 2, 3, u64::MAX, 0x8000_0000, 0x8000_0001] {
            let r = Rewrite::Test(even).eval(ty, x);
            let src = if ty.signed {
                let s = 64 - ty.bits;
                (((x << s) as i64) >> s) % 2 == 0
            } else {
                (if ty.bits == 64 { x } else { x & ((1u64 << ty.bits) - 1) }) % 2 == 0
            };
            assert_eq!(r, src, "{ty:?} {x:#x}");
        }
    }
}

#[test]
fn cmn_flags_and_negative_constant_rewrites() {
    // Reference: carry and signed overflow of a 32-bit addition.
    let vals: [u32; 6] = [0, 1, 0x7fff_fffe, 0x7fff_ffff, 0x8000_0000, 0xffff_fff8];
    for &a in &vals {
        for &b in &[1u32, 2, 8, 0xfff] {
            let f = Nzcv::cmn(a as u64, b as u64, 32);
            let (sum, carry) = a.overflowing_add(b);
            assert_eq!((f.n, f.z, f.c, f.v), (sum >> 31 == 1, sum == 0, carry, (a as i32).checked_add(b as i32).is_none()), "{a:#x} + {b:#x}");
        }
    }
    // rustc's forms (fuzz finding, rustc 1.97.1 -O0 aarch64):
    // `p == -8` as `adds w8, w0, #8; b.eq`; `p >= -1` as `adds w8, w8, #2; b.gt`.
    assert_eq!(check_rewrite(IntTy::I32, Rel::Eq, (-8i64) as u64, Rewrite::CmnImm { imm: 8, cc: Cc::Eq, width: 32 }), Ok(()));
    assert_eq!(check_rewrite(IntTy::I32, Rel::Ge, (-1i64) as u64, Rewrite::CmnImm { imm: 2, cc: Cc::Gt, width: 32 }), Ok(()));
    // The old model, `cmp` with a negated immediate, cannot even be encoded.
    assert_eq!(check_rewrite(IntTy::I32, Rel::Eq, (-8i64) as u64, Rewrite::CmpImm { imm: (-8i64) as u64, cc: Cc::Eq, width: 32 }), Err(RewriteError::NotEncodable));
    // An addition's carry is not a subtraction's borrow, but for unsigned
    // x, "x + 8 carries" is exactly `x >= 0xfffffff8`: `cmn x, #8; hs` is
    // that compare, and not its negation.
    assert!(check_rewrite(IntTy::U32, Rel::Ge, 0xffff_fff8, Rewrite::CmnImm { imm: 8, cc: Cc::Hs, width: 32 }).is_ok());
    assert!(check_rewrite(IntTy::U32, Rel::Lt, 0xffff_fff8, Rewrite::CmnImm { imm: 8, cc: Cc::Hs, width: 32 }).is_err());
}

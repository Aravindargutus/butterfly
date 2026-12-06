//! One decision, two compiled copies (BF-OMCDC-025, 032; H38, H68, H85).
//!
//! examples/object-mcdc/copies/src/main.rs: the guard `c && d > 3` on an
//! or-pattern is compiled once per alternative (rustc 1.97.1 -O0,
//! aarch64-unknown-none-softfloat). The fixtures there were read by hand:
//! - copy 1: `tbnz w8, #0` at 0x400803e0 (c), `subs #4; b.lt` at 0x40080400
//!   (d > 3, false when taken);
//! - copy 2: `tbnz` at 0x40080418 (c), `subs #3; b.gt` at 0x40080434 (true
//!   when taken);
//! - both copies' true edges reach one block, 0x40080408.
//!
//! The QEMU test runs image A, which exercises only copy 1 (H68: the
//! decision stays unproven), and image B, which exercises both (proven).

use butterfly_omcdc::cc::{Cc, IntTy, Rel, ValueFn};
use butterfly_omcdc::elf::FlightElf;
use butterfly_omcdc::map::{copy_identities, map, map_elf, map_elf_with, parse_objdump, BuildRecord, CondSpec, DecisionSpec, ElfMapping, Exclusion};
use butterfly_omcdc::pairs::Form;
use butterfly_omcdc::reconstruct::{reconstruct, ImageRegion, Plan, Reconstruction, Role};
use butterfly_omcdc::trace::{bind, sha256_hex, Manifest, ResultRecord, Results};
use butterfly_omcdc::verdict::{flight_verdict, match_copies, CopyMatch, CopyStatus, FlightVerdict};
use std::collections::BTreeMap;

mod common;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn sample() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/object-mcdc/copies")
}

fn spec() -> DecisionSpec {
    // Line 20: `        (1, _) | (_, 7) if c && d > 3 => 1,`: c at column 28,
    // d > 3 at 33..=37.
    DecisionSpec {
        copy: "guarded#guard".into(),
        text: "a && b".into(),
        conds: vec![CondSpec { line: 20, cols: (28, 28), ty: IntTy::BOOL, rel: Rel::Ne, k: 0 }, CondSpec { line: 20, cols: (33, 37), ty: IntTy::I32, rel: Rel::Gt, k: 3 }],
    }
}

fn fixture(img: &str) -> (String, BTreeMap<u64, (u32, u32)>) {
    let objdump = std::fs::read_to_string(sample().join(format!("expected/{img}.objdump"))).unwrap();
    let lines = std::fs::read_to_string(sample().join(format!("expected/{img}.lines")))
        .unwrap()
        .lines()
        .map(|l| {
            let v: Vec<&str> = l.split_whitespace().collect();
            (u64::from_str_radix(v[0], 16).unwrap(), (v[1].parse().unwrap(), v[2].parse().unwrap()))
        })
        .collect();
    (objdump, lines)
}

fn mapped(img: &str) -> Plan {
    let (objdump, lines) = fixture(img);
    map(&spec(), &parse_objdump(&objdump), |a| lines.get(&a).copied()).expect("both copies map")
}

#[test]
fn both_copies_of_the_guard_are_mapped() {
    let p = mapped("A");
    let copies = &p.copies["guarded#guard"];
    assert_eq!(copies.len(), 2, "{copies:?}");
    let cond = |addr: u64| -> Vec<(String, usize, ValueFn)> {
        p.roles[&addr]
            .iter()
            .filter_map(|r| match r {
                Role::Condition { copy, cond, value, .. } => Some((copy.clone(), *cond, *value)),
                _ => None,
            })
            .collect()
    };
    let (c1, c2) = (&copies[0], &copies[1]);
    assert_eq!(cond(0x400803e0), vec![(c1.clone(), 0, ValueFn::Bit { bit: 0, when_set: true })]);
    assert_eq!(cond(0x40080400), vec![(c1.clone(), 1, ValueFn::Flags(Cc::Ge))], "subs #4; b.lt is false when taken");
    assert_eq!(cond(0x40080418), vec![(c2.clone(), 0, ValueFn::Bit { bit: 0, when_set: true })]);
    assert_eq!(cond(0x40080434), vec![(c2.clone(), 1, ValueFn::Flags(Cc::Gt))]);
    // The shared true block serves both copies.
    let shared: Vec<&String> = p.roles[&0x40080408]
        .iter()
        .filter_map(|r| match r {
            Role::Outcome { copy, value: ValueFn::Const(true), .. } => Some(copy),
            _ => None,
        })
        .collect();
    assert_eq!(shared, vec![c1, c2]);
    // The tested register (w8) is captured at both c points.
    assert_eq!((p.capture.get(&0x400803e0), p.capture.get(&0x40080418)), (Some(&8), Some(&8)));
}

#[test]
fn h85_a_point_two_copies_claim_is_ambiguous() {
    // Two roots for condition 0 whose walks both reach the one point of
    // condition 1 at 0x20: which copy it belongs to is ambiguous.
    let asm = "\
           0: subs\tw8, w0, #0x0
           4: b.gt\t0x1c <f+0x1c>
           8: b\t0x30 <f+0x30>
           c: subs\tw8, w2, #0x0
          10: b.gt\t0x1c <f+0x1c>
          14: b\t0x30 <f+0x30>
          18: nop
          1c: subs\tw8, w1, #0x9
          20: b.gt\t0x30 <f+0x30>
          24: mov\tw0, #0x1
          28: ret
          30: mov\tw0, #0x7
          34: ret";
    let spec = DecisionSpec {
        copy: "f".into(),
        text: "a && b".into(),
        conds: vec![CondSpec { line: 1, cols: (1, 5), ty: IntTy::I32, rel: Rel::Gt, k: 0 }, CondSpec { line: 1, cols: (10, 15), ty: IntTy::I32, rel: Rel::Lt, k: 10 }],
    };
    let col = |a: u64| match a {
        0x0 | 0xc => Some((1, 1)),
        0x1c => Some((1, 10)),
        _ => None,
    };
    let e = map(&spec, &parse_objdump(asm), col).unwrap_err();
    assert_eq!(e.code, "ambiguous-copy", "{e:?}");
}

/// Image A's fixture with `drop` addresses' columns removed (`zero`: set to
/// 0:0; otherwise the entries are missing).
fn mapped_without(drop: &[u64], zero: bool) -> Result<Plan, butterfly_omcdc::map::Refused> {
    let (objdump, mut lines) = fixture("A");
    for a in drop {
        if zero {
            lines.insert(*a, (0, 0));
        } else {
            lines.remove(a);
        }
    }
    map(&spec(), &parse_objdump(&objdump), |a| lines.get(&a).copied())
}

#[test]
fn missing_columns_cannot_hide_a_copy() {
    // The review's case: the second copy's two producers (tbnz at 0x40080418
    // is its own producer; subs at 0x40080430) lose their columns. Same
    // executable, same tests: the copy must not silently vanish.
    for zero in [true, false] {
        for drop in [&[0x40080418, 0x40080430][..], &[0x40080418, 0x40080430, 0x40080434], &[0x40080418]] {
            let e = mapped_without(drop, zero).unwrap_err();
            assert_eq!(e.code, "copy-unattributed", "{drop:x?} zero={zero}: {e:?}");
        }
    }
    // Columns removed from instructions that are not conditional branches or
    // producers change nothing.
    assert_eq!(mapped_without(&[0x400803dc, 0x40080414], true).unwrap().copies["guarded#guard"].len(), 2);
}

#[test]
fn copies_match_one_to_one_across_images() {
    let with_image = |img: &str, sha: &str| {
        let mut p = mapped(img);
        p.image = Some(ImageRegion { sha256: sha.into(), addr: 0, len: 1 });
        let (objdump, _) = fixture(img);
        copy_identities(&p, "guarded#guard", &parse_objdump(&objdump), "guarded", &[]).unwrap()
    };
    let (a, b) = (with_image("A", "aa"), with_image("B", "bb"));
    assert_eq!(a.len(), 2);
    // Image B's `guarded` is the same code at another address.
    let m = match_copies(&b, &a);
    for t in &b {
        assert_eq!(m[&t.copy], CopyMatch::Unique(t.copy.clone()), "{m:?}");
    }
    // Two indistinguishable flight candidates: ambiguous.
    let mut twin = a[0].clone();
    twin.copy = "twin".into();
    let m = match_copies(&b, &[a[0].clone(), a[1].clone(), twin]);
    assert_eq!(m[&b[0].copy], CopyMatch::Ambiguous(vec![a[0].copy.clone(), "twin".into()]));
    assert_eq!(m[&b[1].copy], CopyMatch::Unique(a[1].copy.clone()));
    // Two traced copies claiming one flight copy: neither is unique.
    let mut dup = b[0].clone();
    dup.copy = "dup".into();
    let m = match_copies(&[b[0].clone(), dup], &a[..1]);
    assert!(m.values().all(|x| matches!(x, CopyMatch::Ambiguous(_))), "{m:?}");
    // A different symbol, inline chain or instruction breaks the match.
    let mut other = a[0].clone();
    other.symbol = "elsewhere".into();
    assert_eq!(match_copies(&b[..1], &[other])[&b[0].copy], CopyMatch::Unmatched);
    let mut other = a[0].clone();
    other.inline_chain = vec!["caller".into()];
    assert_eq!(match_copies(&b[..1], &[other])[&b[0].copy], CopyMatch::Unmatched);
    let mut other = a[0].clone();
    if let Some(v) = other.insns.values_mut().next() {
        v.push_str(" changed");
    }
    assert_eq!(match_copies(&b[..1], &[other])[&b[0].copy], CopyMatch::Unmatched);
}

/// `x > 0` compiled twice: copy 1 as `cmp; b.gt`, copy 2 branchless as
/// `cmp; cset` (review of 1c56452). `copy2_line` is the line DWARF gives copy 2.
fn mixed(copy2_line: u32) -> Result<Plan, butterfly_omcdc::map::Refused> {
    let asm = "\
           0: cmp\tw0, #0x0
           4: b.gt\t0x10 <f+0x10>
           8: mov\tw0, #0x7
           c: ret
          10: cmp\tw1, #0x0
          14: cset\tw0, gt
          18: ret";
    let spec = DecisionSpec { copy: "f#x".into(), text: "a".into(), conds: vec![CondSpec { line: 1, cols: (4, 8), ty: IntTy::I32, rel: Rel::Gt, k: 0 }] };
    map(&spec, &parse_objdump(asm), |a| match a {
        0x0 | 0x4 => Some((1, 4)),
        0x10 | 0x14 => Some((copy2_line, 4)),
        _ => Some((3, 1)),
    })
}

#[test]
fn a_branchless_copy_is_never_left_out_of_the_inventory() {
    let e = mixed(1).unwrap_err();
    assert_eq!(e.code, "copy-unattributed", "{e:?}");
    // The same `cset` attributed to other source: one copy, correctly.
    assert_eq!(mixed(2).unwrap().copies["f#x"].len(), 1);
}

/// `x < 0` compiled twice: copy 1 as `cmp; b.lt`, copy 2 as `lsr w0, w1,
/// #31` returning the sign bit, with no flags at all (review of 30cafa7).
/// `lsr_line` is the line DWARF gives the shift.
fn signbit(lsr_line: u32) -> Result<Plan, butterfly_omcdc::map::Refused> {
    let asm = "\
           0: cmp\tw0, #0x0
           4: b.lt\t0x10 <f+0x10>
           8: mov\tw0, #0x7
           c: ret
          10: mov\tw0, #0x1
          14: ret
          18: lsr\tw0, w1, #0x1f
          1c: ret";
    let spec = DecisionSpec { copy: "f#neg".into(), text: "a".into(), conds: vec![CondSpec { line: 1, cols: (4, 8), ty: IntTy::I32, rel: Rel::Lt, k: 0 }] };
    map(&spec, &parse_objdump(asm), |a| match a {
        0x0 | 0x4 => Some((1, 4)),
        0x18 => Some((lsr_line, 4)),
        _ => Some((3, 1)),
    })
}

#[test]
fn a_flagless_copy_is_never_left_out_of_the_inventory() {
    let e = signbit(1).unwrap_err();
    assert_eq!(e.code, "copy-unattributed", "{e:?}");
    assert!(e.detail.contains("lsr"), "{e:?}");
    // An unrelated shift attributed to other source: the decision maps.
    assert_eq!(signbit(2).unwrap().copies["f#neg"].len(), 1);
}

/// `x < 0` evaluated branchless as `lsr w8, w0, #31` whose Boolean is
/// stored, and that same register read by a later compare at the same
/// source position (review of 51360f8). `store` is where DWARF puts the
/// `strb` (`None`: there is no store).
fn shared(store: Option<(u32, u32)>) -> Result<Plan, butterfly_omcdc::map::Refused> {
    let head = if store.is_some() { "           0: lsr\tw8, w0, #0x1f\n           4: strb\tw8, [x1]\n" } else { "           0: lsr\tw8, w0, #0x1f\n           4: nop\n" };
    let asm = format!(
        "{head}           8: cmp\tw8, #0x0
           c: b.lt\t0x18 <f+0x18>
          10: mov\tw0, #0x7
          14: ret
          18: mov\tw0, #0x1
          1c: ret"
    );
    let spec = DecisionSpec { copy: "f#neg".into(), text: "a".into(), conds: vec![CondSpec { line: 1, cols: (4, 8), ty: IntTy::I32, rel: Rel::Lt, k: 0 }] };
    map(&spec, &parse_objdump(&asm), |a| match a {
        0x0 | 0x8 | 0xc => Some((1, 4)),
        0x4 => store.or(Some((3, 1))),
        _ => Some((3, 1)),
    })
}

#[test]
fn a_value_used_by_two_evaluations_is_never_given_to_one() {
    // The stored Boolean is a separate use of the shift: refused, whether
    // the store is attributed elsewhere or to the condition itself.
    for at in [(3, 1), (1, 4)] {
        let e = shared(Some(at)).unwrap_err();
        assert_eq!(e.code, "copy-unattributed", "{e:?}");
        assert!(e.detail.contains("lsr") || e.detail.contains("strb"), "{e:?}");
    }
    // Read only by the compare: one copy, as before.
    assert_eq!(shared(None).unwrap().copies["f#neg"].len(), 1);
}

/// `x < 0` as `lsr w9` feeding `cmp; b.lt`, with two more instructions on
/// the false path (review of d5cef97).
fn second_use(t1: &str, t2: &str) -> Result<Plan, butterfly_omcdc::map::Refused> {
    let asm = format!(
        "           0: lsr\tw9, w0, #0x1f
           4: cmp\tw9, #0x0
           8: b.lt\t0x1c <f+0x1c>
           c: mov\tw0, #0x7
          10: {t1}
          14: {t2}
          18: ret
          1c: mov\tw0, #0x1
          20: ret"
    );
    let spec = DecisionSpec { copy: "f#neg".into(), text: "a".into(), conds: vec![CondSpec { line: 1, cols: (4, 8), ty: IntTy::I32, rel: Rel::Lt, k: 0 }] };
    map(&spec, &parse_objdump(&asm), |a| if a <= 0x8 { Some((1, 4)) } else { Some((3, 1)) })
}

#[test]
fn a_second_use_survives_a_call_or_passes_through_the_flags() {
    // Used by the compare alone: one copy.
    assert_eq!(second_use("nop", "nop").unwrap().copies["f#neg"].len(), 1);
    // w9 is caller-saved, but a callee may preserve it: the store after the
    // call is a second use of the shift.
    let e = second_use("bl\t0x100 <leaf>", "str\tw9, [x3]").unwrap_err();
    assert_eq!(e.code, "copy-unattributed", "{e:?}");
    assert!(e.detail.contains("str w9"), "{e:?}");
    // An instruction that names the shift's register reads it.
    let e = second_use("mov\tw9, w9", "nop").unwrap_err();
    assert_eq!(e.code, "copy-unattributed", "{e:?}");
    // A `cset` after the branch reads the mapped compare's flags: a second
    // Boolean from the same evaluation.
    let e = second_use("cset\tw10, ne", "str\tw10, [x3]").unwrap_err();
    assert_eq!(e.code, "copy-unattributed", "{e:?}");
    assert!(e.detail.contains("cset"), "{e:?}");
    // A compare that keeps its result (`subs w9`): a second Boolean made
    // from that register is refused like one made from the flags.
    let kept = |reg: &str, t1: &str, t2: &str| {
        let asm = format!(
            "           0: subs\t{reg}, w0, #0x0
           4: b.lt\t0x1c <f+0x1c>
           8: mov\tw0, #0x7
           c: {t1}
          10: {t2}
          14: ret
          1c: mov\tw0, #0x1
          20: ret"
        );
        let spec = DecisionSpec { copy: "f#neg".into(), text: "a".into(), conds: vec![CondSpec { line: 1, cols: (4, 8), ty: IntTy::I32, rel: Rel::Lt, k: 0 }] };
        map(&spec, &parse_objdump(&asm), |a| if a <= 0x4 { Some((1, 4)) } else { Some((3, 1)) })
    };
    assert_eq!(kept("w9", "nop", "nop").unwrap().copies["f#neg"].len(), 1);
    let e = kept("w9", "lsr\tw10, w9, #0x1f", "str\tw10, [x3]").unwrap_err();
    assert_eq!(e.code, "copy-unattributed", "{e:?}");
    assert!(e.detail.contains("lsr w10"), "{e:?}");
    // A supervisor call may take x0-x8 as arguments, without naming them
    // (review of cb634ae: the case meant to show this named w9 instead).
    let e = kept("w8", "svc\t#0x0", "nop").unwrap_err();
    assert_eq!(e.code, "copy-unattributed", "{e:?}");
    assert!(e.detail.contains("at the call at 0xc"), "{e:?}");
    assert_eq!(kept("w9", "svc\t#0x0", "nop").unwrap().copies["f#neg"].len(), 1, "x9 is no argument");
    // Kept in x30, the result is read by the return itself.
    let e = kept("w30", "nop", "nop").unwrap_err();
    assert_eq!(e.code, "copy-unattributed", "{e:?}");
    // An instruction that reads registers it does not name (`st64b` stores
    // x8-x15) reads the shift's w9.
    let e = second_use("st64b\tx8, [x3]", "nop").unwrap_err();
    assert_eq!(e.code, "copy-unattributed", "{e:?}");
    // Flags still in place where control leaves the function: a reader
    // beyond it is not seen, so the decision is refused.
    let e = second_use("b\t0x200 <elsewhere>", "nop").unwrap_err();
    assert_eq!(e.code, "copy-unattributed", "{e:?}");
    assert!(e.detail.contains("leaves the code in view"), "{e:?}");
    // A register named inside another operand (an SME slice index) is read.
    let e = second_use("mov\tza0h.b[w9, 0], p0/m, z0.b", "nop").unwrap_err();
    assert_eq!(e.code, "copy-unattributed", "{e:?}");
    // So does anything whose flag behaviour the decoder does not know.
    let e = second_use("frobnicate\tw10", "nop").unwrap_err();
    assert_eq!(e.code, "copy-unattributed", "{e:?}");
    // Flags replaced before the next reader are another evaluation's.
    assert_eq!(second_use("cmp\tw1, #0x0", "cset\tw10, ne").unwrap().copies["f#neg"].len(), 1);
}

// ---- QEMU (local only) ----------------------------------------------------------

fn tool_ok(cmd: &str, args: &[&str]) -> bool {
    Command::new(cmd).args(args).output().map(|o| o.status.success()).unwrap_or(false)
}

fn llvm(tool: &str) -> PathBuf {
    let sysroot = String::from_utf8(Command::new("rustc").args(["--print", "sysroot"]).output().unwrap().stdout).unwrap();
    let vv = String::from_utf8(Command::new("rustc").arg("-vV").output().unwrap().stdout).unwrap();
    let host = vv.lines().find_map(|l| l.strip_prefix("host: ")).unwrap().to_string();
    PathBuf::from(sysroot.trim()).join("lib/rustlib").join(host).join("bin").join(tool)
}

fn prerequisites() -> Result<(), String> {
    if !tool_ok("qemu-system-aarch64", &["--version"]) {
        return Err("qemu-system-aarch64 not found".into());
    }
    if !tool_ok("pkg-config", &["--exists", "glib-2.0"]) {
        return Err("pkg-config with glib-2.0 not found".into());
    }
    if !tool_ok("llvm-dwarfdump", &["--version"]) && !tool_ok("xcrun", &["llvm-dwarfdump", "--version"]) {
        return Err("llvm-dwarfdump not found".into());
    }
    let sysroot = String::from_utf8(Command::new("rustc").args(["--print", "sysroot"]).output().unwrap().stdout).unwrap();
    if !Path::new(sysroot.trim()).join("lib/rustlib/aarch64-unknown-none-softfloat/lib").is_dir() {
        return Err("rust target aarch64-unknown-none-softfloat not installed".into());
    }
    Ok(())
}

fn build_plugin(dir: &Path) -> PathBuf {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("plugin/butterfly_cond_trace.c");
    build_plugin_from(&src, &dir.join(if cfg!(target_os = "macos") { "bct.dylib" } else { "bct.so" }))
}

/// Build the plugin source `src` as the shared object `out`.
fn build_plugin_from(src: &Path, out: &Path) -> PathBuf {
    let (src, out) = (src.to_path_buf(), out.to_path_buf());
    let flags = |a: &str| String::from_utf8(Command::new("pkg-config").args([a, "glib-2.0"]).output().unwrap().stdout).unwrap();
    let mut cc = Command::new("cc");
    cc.args(["-shared", "-fPIC", "-O2"]).args(flags("--cflags").split_whitespace());
    for inc in ["/opt/homebrew/include", "/usr/local/include", "/usr/include/qemu"] {
        cc.arg(format!("-I{inc}"));
    }
    cc.arg(&src).arg("-o").arg(&out).args(flags("--libs").split_whitespace());
    if cfg!(target_os = "macos") {
        cc.args(["-undefined", "dynamic_lookup"]);
    }
    assert!(cc.status().unwrap().success());
    out
}

fn elf_of(img: &str) -> (Vec<u8>, FlightElf) {
    let bytes = std::fs::read(sample().join(format!("build/copies-{img}.elf"))).unwrap();
    let elf = FlightElf::parse(&bytes).unwrap();
    (bytes, elf)
}

/// The guard's decision in `file`, on whichever line holds it there (the
/// columns are the same in both sources).
fn spec_in(file: &str) -> DecisionSpec {
    let src = std::fs::read_to_string(sample().join("src").join(file)).unwrap();
    let line = src.lines().position(|l| l.contains("if c && d > 3")).unwrap() as u32 + 1;
    let mut s = spec();
    for c in &mut s.conds {
        c.line = line;
    }
    s
}

/// The samples' build record: every image is built with `-Copt-level=0`.
fn o0() -> BuildRecord {
    BuildRecord { opt_level: "0".into() }
}

/// Map the decision across the whole ELF at `path`.
fn elf_mapping(path: &Path, file: &str) -> (FlightElf, ElfMapping) {
    let elf = FlightElf::parse(&std::fs::read(path).unwrap()).unwrap();
    let m = map_elf(&elf, &llvm("llvm-objdump"), &o0(), file, &spec_in(file), &[]).expect("maps");
    (elf, m)
}

/// Run image `img` under QEMU with the plugin as run `run`, traced with
/// `mapping`'s plan; `tests` gives each ordinal's test and status. With
/// `segs`, the plugin also hashes `elf`'s loadable segments.
#[allow(clippy::too_many_arguments)]
fn run_image(img: &str, elf: &FlightElf, mapping: &ElfMapping, segs: bool, run: &str, tests: &[(u32, &str, &str)], dir: &Path, plugin: &Path) -> Reconstruction {
    run_image_with(img, elf, mapping, segs, run, tests, dir, plugin, &[])
}

/// [`run_image`], with extra QEMU arguments.
#[allow(clippy::too_many_arguments)]
fn run_image_with(
    img: &str,
    elf: &FlightElf,
    mapping: &ElfMapping,
    segs: bool,
    run: &str,
    tests: &[(u32, &str, &str)],
    dir: &Path,
    plugin: &Path,
    extra: &[String],
) -> Reconstruction {
    let rec = run_unchecked(img, elf, mapping, segs, run, tests, dir, plugin, extra);
    assert!(rec.contradicted.is_empty(), "{:?}", rec.contradicted);
    assert!(rec.incomplete.is_empty(), "{:?}", rec.incomplete);
    rec
}

/// [`run_image_with`], whatever the trace says of the mapping.
#[allow(clippy::too_many_arguments)]
fn run_unchecked(
    img: &str,
    elf: &FlightElf,
    mapping: &ElfMapping,
    segs: bool,
    run: &str,
    tests: &[(u32, &str, &str)],
    dir: &Path,
    plugin: &Path,
    extra: &[String],
) -> Reconstruction {
    try_run_image(img, elf, mapping, segs, run, tests, dir, plugin, extra).expect("reconstructs")
}

#[allow(clippy::too_many_arguments)]
fn try_run_image(
    img: &str,
    elf: &FlightElf,
    mapping: &ElfMapping,
    segs: bool,
    run: &str,
    tests: &[(u32, &str, &str)],
    dir: &Path,
    plugin: &Path,
    extra: &[String],
) -> Result<Reconstruction, butterfly_omcdc::reconstruct::Refusal> {
    let path = sample().join(format!("build/copies-{img}.elf"));
    let segments = if segs { elf.segments() } else { Vec::new() };
    run_qemu(&path, &path, extra, mapping, &segments, run, tests, dir, plugin, "").expect("the plugin wrote a trace")
}

/// Run `kernel` under QEMU with the plugin, traced with `mapping`'s plan.
/// The test boundary is the `monarch_test_boundary` of `tests_in` (the
/// kernel itself, or a harness loaded beside it); the plugin hashes
/// `segments` and takes `plugin_extra` after its other arguments.
/// `None`: the firmware's tests passed and the plugin wrote no trace.
#[allow(clippy::too_many_arguments)]
fn run_qemu(
    kernel: &Path,
    tests_in: &Path,
    extra: &[String],
    mapping: &ElfMapping,
    segments: &[butterfly_omcdc::trace::Segment],
    run: &str,
    tests: &[(u32, &str, &str)],
    dir: &Path,
    plugin: &Path,
    plugin_extra: &str,
) -> Option<Result<Reconstruction, butterfly_omcdc::reconstruct::Refusal>> {
    let boundary = symbol(tests_in, "monarch_test_boundary");
    run_qemu_at(kernel, boundary, extra, mapping, segments, run, tests, dir, plugin, plugin_extra, None)
}

/// The address of `name` in the ELF at `path`.
fn symbol(path: &Path, name: &str) -> u64 {
    let syms = String::from_utf8(Command::new(llvm("llvm-objdump")).arg("-t").arg(path).output().unwrap().stdout).unwrap();
    syms.lines().find(|l| l.split_whitespace().last() == Some(name)).and_then(|l| u64::from_str_radix(l.split_whitespace().next()?, 16).ok()).unwrap()
}

/// [`run_qemu`], with the plugin told that the test boundary is at
/// `boundary`, and with `limit` as QEMU's `BUTTERFLY_MAX_TRACE_MB`.
#[allow(clippy::too_many_arguments)]
fn run_qemu_at(
    kernel: &Path,
    boundary: u64,
    extra: &[String],
    mapping: &ElfMapping,
    segments: &[butterfly_omcdc::trace::Segment],
    run: &str,
    tests: &[(u32, &str, &str)],
    dir: &Path,
    plugin: &Path,
    plugin_extra: &str,
    limit: Option<&str>,
) -> Option<Result<Reconstruction, butterfly_omcdc::reconstruct::Refusal>> {
    let bound = run_bound(kernel, boundary, extra, mapping, segments, run, tests, dir, plugin, plugin_extra, limit)?;
    let options = common::options_of(&[launch_args(extra, false), extra.to_vec()].concat());
    Some(reconstruct(mapping.plan(), &bound, &[common::qualified_with(plugin, &options)]))
}

/// QEMU's options for a run with `extra` (which comes after these): the
/// machine and CPU model unless `extra` gives its own, and
/// [`common::LAUNCH`]; `paused`, with the monitor on the standard streams
/// and the CPU stopped (the configuration then records both).
fn launch_args(extra: &[String], paused: bool) -> Vec<String> {
    let mut args = Vec::new();
    for (option, value) in [("-M", common::MACHINE), ("-cpu", common::CPU)] {
        if !extra.iter().any(|a| a == option || (option == "-M" && a == "-machine")) {
            args.extend([option.to_string(), value.to_string()]);
        }
    }
    let keep_user_config = WITHOUT_NO_USER_CONFIG.with(|w| w.replace(false));
    // An option `extra` gives itself replaces the base one, so that it is
    // given once.
    let mut base = common::LAUNCH.iter().copied().filter(|a| !(keep_user_config && *a == "-no-user-config")).peekable();
    let mut kept = Vec::new();
    while let Some(a) = base.next() {
        let valued = matches!(a, "-display" | "-monitor" | "-serial");
        // -nographic sets the display too, so it replaces -display.
        let replaced = extra.iter().any(|e| e == a) || (a == "-display" && extra.iter().any(|e| e == "-nographic"));
        if valued && replaced {
            base.next();
            continue;
        }
        kept.push(a);
    }
    for a in kept {
        args.push(if paused && a == "none" && args.last().is_some_and(|l| l == "-monitor") { "stdio".to_string() } else { a.to_string() });
    }
    if paused {
        args.push("-S".to_string());
    }
    args
}

/// An edit of a run's plan file ([`PLAN_EDIT`]).
type PlanEdit = Box<dyn Fn(String) -> String>;

thread_local! {
    /// Set by a test to have its next launch leave out -no-user-config.
    static WITHOUT_NO_USER_CONFIG: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// What QEMU wrote to its standard error in the last plain run.
    static LAST_STDERR: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    /// Set by a test to have its next run started with the CPU stopped, and
    /// this run before the CPU is let go.
    static WHILE_PAUSED: std::cell::RefCell<Option<Box<dyn Fn()>>> = const { std::cell::RefCell::new(None) };
    /// Set by a test to have its next run's plan file edited.
    static PLAN_EDIT: std::cell::RefCell<Option<PlanEdit>> = const { std::cell::RefCell::new(None) };
}

/// The run itself: QEMU with the plugin, and the trace bound to its
/// results. `None` when the plugin wrote no trace.
#[allow(clippy::too_many_arguments)]
fn run_bound(
    kernel: &Path,
    boundary: u64,
    extra: &[String],
    mapping: &ElfMapping,
    segments: &[butterfly_omcdc::trace::Segment],
    run: &str,
    tests: &[(u32, &str, &str)],
    dir: &Path,
    plugin: &Path,
    plugin_extra: &str,
    limit: Option<&str>,
) -> Option<butterfly_omcdc::trace::Bound> {
    let plan = mapping.plan();
    let region = plan.image.clone().unwrap();
    let plan_file = dir.join(format!("{run}.plan"));
    let text = PLAN_EDIT.with(|e| e.borrow_mut().take()).map_or_else(|| plan.file_text(), |edit| edit(plan.file_text()));
    std::fs::write(&plan_file, text).unwrap();
    let out = dir.join(format!("{run}.trace"));
    let _ = std::fs::remove_file(&out);
    let mut args = format!("{},plan={},boundary={boundary:x},text={:x}:{},out={},run={run}", plugin.display(), plan_file.display(), region.addr, region.len, out.display());
    for sg in segments {
        args.push_str(&format!(",seg={:x}:{}", sg.addr, sg.len));
    }
    args.push_str(plugin_extra);
    let mut qemu = Command::new("qemu-system-aarch64");
    if let Some(mb) = limit {
        qemu.env("BUTTERFLY_MAX_TRACE_MB", mb);
    }
    let paused = WHILE_PAUSED.with(|hook| hook.borrow_mut().take());
    qemu.args(launch_args(extra, paused.is_some())).arg("-kernel").arg(kernel).args(extra).arg("-plugin").arg(args);
    let st = match paused {
        None => {
            let out = qemu.stderr(Stdio::piped()).output().unwrap();
            let text = String::from_utf8_lossy(&out.stderr).into_owned();
            eprint!("{text}");
            LAST_STDERR.with(|e| *e.borrow_mut() = text);
            out.status
        }
        // Start with the CPU stopped and the monitor on the standard
        // streams; once its prompt shows (the plugin is loaded by then),
        // run the hook, then let the CPU go.
        Some(hook) => {
            use std::io::{Read, Write};
            let mut child = qemu.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
            let (mut seen, mut stdout) = (Vec::new(), child.stdout.take().unwrap());
            let mut byte = [0u8];
            while !seen.ends_with(b"(qemu) ") {
                assert_eq!(stdout.read(&mut byte).unwrap(), 1, "QEMU ended before its monitor prompt");
                seen.push(byte[0]);
            }
            hook();
            child.stdin.take().unwrap().write_all(b"cont\n").unwrap();
            let mut rest = Vec::new();
            let _ = stdout.read_to_end(&mut rest);
            child.wait().unwrap()
        }
    };
    // A launch the plugin refuses ends QEMU with an error and no trace.
    if !st.success() {
        assert!(!out.exists(), "{}'s own tests failed", kernel.display());
        return None;
    }
    let trace = std::fs::read(&out).ok()?;
    let results = Results {
        run_id: run.to_string(),
        records: tests.iter().map(|&(o, t, st)| ResultRecord { ordinal: o, test: t.into(), status: st.into(), requirements: vec!["LLR-COPY".into()] }).collect(),
    };
    let rb = serde_json::to_vec(&results).unwrap();
    let m = Manifest {
        run_id: run.to_string(),
        trace_sha256: sha256_hex(&trace),
        results_sha256: sha256_hex(&rb),
        plan_digest: plan.digest(),
        map: tests.iter().map(|&(o, t, _)| (o, t.to_string())).collect(),
        seal: String::new(),
    }
    .sealed();
    Some(bind(&trace, &rb, Some(&m)).expect("binds"))
}

fn a_tests(t3: &'static str) -> Vec<(u32, &'static str, &'static str)> {
    vec![(1, "c_d_true", "pass"), (2, "d_false", "pass"), (3, "c_false", t3)]
}

fn b_tests(alt1: &'static str, alt2: &'static str) -> Vec<(u32, &'static str, &'static str)> {
    vec![(1, "c_d_true", alt1), (2, "d_false", alt1), (3, "c_false", alt1), (4, "alt2_true", alt2), (5, "alt2_d_false", alt2), (6, "alt2_c_false", alt2)]
}

fn status_of(fv: &FlightVerdict) -> Vec<Option<CopyStatus>> {
    fv.copies.values().map(|c| c.status).collect()
}

fn setup(tag: &str) -> Option<(PathBuf, PathBuf)> {
    if let Err(why) = prerequisites() {
        eprintln!("SKIPPED: {tag}: {why}");
        return None;
    }
    // One build per test process: the QEMU tests run in parallel.
    static BUILT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    assert!(*BUILT.get_or_init(|| Command::new("sh").arg(sample().join("build.sh")).status().unwrap().success()));
    let dir = std::env::temp_dir().join(format!("omcdc-copies-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let plugin = build_plugin(&dir);
    Some((dir, plugin))
}

#[test]
fn h68_copies_and_run_binding_under_qemu() {
    let Some((dir, plugin)) = setup("h68") else { return };
    let uc = Form::UniqueCause;
    let path = |i: &str| sample().join(format!("build/copies-{i}.elf"));
    let ((_, elf_a), (_, elf_b)) = (elf_of("A"), elf_of("B"));
    let ((_, map_a), (_, map_b)) = (elf_mapping(&path("A"), "main.rs"), elf_mapping(&path("B"), "main.rs"));

    // H68 through the public flight path. Image A: only copy 1 runs.
    let rec_a = run_image("A", &elf_a, &map_a, true, "copies-A", &a_tests("pass"), &dir, &plugin);
    let fa = flight_verdict(&rec_a, &map_a, &elf_a, uc).unwrap();
    assert_eq!(fa.copies.len(), 2);
    let names: Vec<String> = fa.copies.keys().cloned().collect();
    let (first, second) = (&names[0], &names[1]);
    assert!(fa.copies[first].pairs.iter().all(Option::is_some), "copy 1 keeps its witnesses");
    for p in fa.copies[first].pairs.iter().flatten() {
        assert_eq!((&p.halves.0.copy, &p.halves.1.copy, p.halves.0.run.as_str()), (first, first, "copies-A"));
    }
    assert_eq!(fa.copies[second].status, Some(CopyStatus::NotExecuted));
    assert_eq!(fa.proven, vec![false, false], "H68");

    // Image B, every test passing: proven.
    let rec_b = run_image("B", &elf_b, &map_b, true, "copies-B", &b_tests("pass", "pass"), &dir, &plugin);
    assert_eq!(flight_verdict(&rec_b, &map_b, &elf_b, uc).unwrap().proven, vec![true, true]);

    // The three kinds of zero credit are told apart.
    let rec_b1 = run_image("B", &elf_b, &map_b, true, "copies-B1", &b_tests("pass", "fail"), &dir, &plugin);
    assert_eq!(status_of(&flight_verdict(&rec_b1, &map_b, &elf_b, uc).unwrap()), vec![Some(CopyStatus::Proven), Some(CopyStatus::Ineligible)]);
    let rec_a3 = run_image("A", &elf_a, &map_a, true, "copies-A3", &a_tests("fail"), &dir, &plugin);
    assert_eq!(status_of(&flight_verdict(&rec_a3, &map_a, &elf_a, uc).unwrap()), vec![Some(CopyStatus::NoPair), Some(CopyStatus::NotExecuted)]);

    // Run binding: another image's run, pooled runs, changed evaluations,
    // an unbound reconstruction.
    assert!(flight_verdict(&rec_b, &map_a, &elf_a, uc).is_err());
    let rec_b2 = run_image("B", &elf_b, &map_b, true, "copies-B2", &b_tests("fail", "pass"), &dir, &plugin);
    let mut pooled = rec_b1.clone();
    pooled.evaluations.extend(rec_b2.evaluations.iter().cloned());
    assert!(flight_verdict(&pooled, &map_b, &elf_b, uc).is_err());
    let mut relabelled = rec_b1.clone();
    relabelled.evaluations.iter_mut().for_each(|e| e.passed = true);
    assert!(flight_verdict(&relabelled, &map_b, &elf_b, uc).is_err());
    assert!(flight_verdict(&Reconstruction::default(), &map_b, &elf_b, uc).is_err());
    // A mapping of one ELF with another ELF as the flight ELF.
    assert!(flight_verdict(&rec_b, &map_b, &elf_a, uc).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn whole_elf_inventory_and_loaded_segments_under_qemu() {
    let Some((dir, plugin)) = setup("elf") else { return };
    let uc = Form::UniqueCause;
    let path = |i: &str| sample().join(format!("build/copies-{i}.elf"));
    let tests_hot = b_tests("pass", "pass");
    let mut tests_all = tests_hot.clone();
    tests_all.extend([
        (7, "cold_c_d_true", "pass"),
        (8, "cold_d_false", "pass"),
        (9, "cold_c_false", "pass"),
        (10, "cold_alt2_true", "pass"),
        (11, "cold_alt2_d_false", "pass"),
        (12, "cold_alt2_c_false", "pass"),
    ]);

    // Item 2: image C exercises `guarded` only. The inventory spans the
    // whole ELF: four copies, two in each function.
    let (elf_c, map_c) = elf_mapping(&path("C"), "cold.rs");
    let rec_c = run_image("C", &elf_c, &map_c, true, "copies-C", &tests_hot, &dir, &plugin);
    let fc = flight_verdict(&rec_c, &map_c, &elf_c, uc).unwrap();
    assert_eq!(fc.copies.len(), 4, "{:?}", fc.copies.keys().collect::<Vec<_>>());
    let by = |sym: &str| fc.copies.values().filter(|c| c.symbol == sym).map(|c| c.status).collect::<Vec<_>>();
    assert_eq!(by("guarded"), vec![Some(CopyStatus::Proven); 2], "the exercised copies keep their witnesses");
    assert_eq!(by("guarded_cold"), vec![Some(CopyStatus::NotExecuted); 2]);
    assert_eq!(fc.proven, vec![false, false], "two copies never ran");
    // The local view of `guarded` shows its own coverage and no verdict.
    let local = fc.local("guarded");
    assert_eq!(local.len(), 2);
    assert!(local.values().all(|c| c.pairs.iter().all(Option::is_some)));

    // Re-check of 0d502f1: image E puts guarded_cold in `.ramfunc`, outside
    // .text. The inventory cannot cover it, so the decision is refused
    // rather than proven from guarded's copies alone.
    let elf_e = FlightElf::parse(&std::fs::read(path("E")).unwrap()).unwrap();
    assert!(elf_e.exec_outside_text().iter().any(|(n, _)| n == ".ramfunc"), "{:?}", elf_e.exec_outside_text());
    let e = map_elf(&elf_e, &llvm("llvm-objdump"), &o0(), "cold.rs", &spec_in("cold.rs"), &[]).unwrap_err();
    assert_eq!(e.code, "inventory-disagreement", "{e:?}");

    // Item 1: image D exercises all four copies; its loaded segments were
    // verified, so it earns flight credit.
    let (elf_d, map_d) = elf_mapping(&path("D"), "cold.rs");
    let rec_d = run_image("D", &elf_d, &map_d, true, "copies-D", &tests_all, &dir, &plugin);
    let fd = flight_verdict(&rec_d, &map_d, &elf_d, uc).unwrap();
    assert_eq!(fd.proven, vec![true, true], "{fd:?}");
    // The same run without segment hashing has only .text evidence.
    let rec_t = run_image("D", &elf_d, &map_d, false, "copies-D-text", &tests_all, &dir, &plugin);
    let e = flight_verdict(&rec_t, &map_d, &elf_d, uc).unwrap_err();
    assert!(e.contains("only .text evidence"), "{e}");

    // The zero-filled tail (.bss) is loaded state too, and is hashed with
    // the rest. No launch the plugin allows can preload it any more (review
    // of 76574bc): a loader that writes a byte itself (`data=`) is refused
    // by the plugin, and one that loads a file there is refused by QEMU, as
    // it overlaps the kernel's segment. Neither leaves a trace. (A changed
    // loaded byte is refused at the verdict: the .rodata case below.)
    let zeros = elf_d.segments().into_iter().find(|s| s.sha256 == sha256_hex(&vec![0u8; s.len as usize])).expect("a zero-filled range");
    let boundary_d = symbol(&path("D"), "monarch_test_boundary");
    let byte = dir.join("bss-byte.bin");
    std::fs::write(&byte, [0x5au8]).unwrap();
    for (name, device) in
        [("data", format!("loader,addr={:#x},data=0x5a,data-len=1", zeros.addr)), ("file", format!("loader,file={},addr={:#x},force-raw=on", byte.display(), zeros.addr))]
    {
        let extra = ["-device".to_string(), device];
        let none = run_bound(&path("D"), boundary_d, &extra, &map_d, &elf_d.segments(), &format!("copies-D-bss-{name}"), &tests_all, &dir, &plugin, "", None);
        assert!(none.is_none(), "a .bss preload by {name} left a trace");
    }

    // One .rodata byte (ENABLE) changed from 1 to 0: .text is identical,
    // and the changed ELF fails its own tests, but the run of D must not
    // credit it.
    let (mut bytes, _) = elf_of("D");
    let obj = {
        use object::{Object, ObjectSection, ObjectSymbol};
        let f = object::File::parse(&*bytes).unwrap();
        let sym = f.symbols().find(|s| s.name() == Ok("ENABLE")).unwrap();
        let sec = f.section_by_index(sym.section_index().unwrap()).unwrap();
        (sec.file_range().unwrap().0 + (sym.address() - sec.address())) as usize
    };
    assert_eq!(bytes[obj], 1);
    bytes[obj] = 0;
    let patched = dir.join("copies-D-rodata.elf");
    std::fs::write(&patched, &bytes).unwrap();
    let st = Command::new("qemu-system-aarch64").args(["-M", "virt", "-cpu", "cortex-a57", "-nographic", "-semihosting", "-kernel"]).arg(&patched).status().unwrap();
    assert!(!st.success(), "the changed ELF fails its own tests");
    let (elf_p, map_p) = elf_mapping(&patched, "cold.rs");
    assert_eq!(elf_p.text_region(), elf_d.text_region(), ".text is identical");
    assert_eq!(map_p.plan().digest(), map_d.plan().digest(), "so is the plan");
    let e = flight_verdict(&rec_d, &map_p, &elf_p, uc).unwrap_err();
    assert!(e.contains("not the flight ELF's"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The decision of src/signs.rs: `x < 0` at line 10, columns 4-8.
fn sign_spec() -> DecisionSpec {
    DecisionSpec { copy: "sign".into(), text: "a".into(), conds: vec![CondSpec { line: 10, cols: (4, 8), ty: IntTy::I32, rel: Rel::Lt, k: 0 }] }
}

/// A complete justification bound to `symbol`'s bytes in `elf`.
fn justification(elf: &FlightElf, symbol: &str) -> Exclusion {
    let f = elf.decode(&llvm("llvm-objdump")).unwrap().functions.into_iter().find(|f| f.symbol == symbol).unwrap();
    let (addr, len) = (f.insns[0].addr, 4 * f.insns.len() as u64);
    Exclusion {
        addr,
        len,
        sha256: elf.code_digest(addr, len).unwrap(),
        reason: "library object without debug information; holds no decision".into(),
        evidence: "REVIEW-0042".into(),
        author: "an author".into(),
        reviewer: "a reviewer".into(),
        date: "2026-12-02".into(),
    }
}

/// Reviews of 51360f8 and d5cef97: code whose source the line table does
/// not establish, justifications, uses of an evaluation, and source names.
#[test]
fn inventory_needs_established_sources_and_one_source_file() {
    let Some((dir, plugin)) = setup("inv") else { return };
    let (od, uc) = (llvm("llvm-objdump"), Form::UniqueCause);
    let elf = |i: &str| FlightElf::parse(&std::fs::read(sample().join(format!("build/copies-{i}.elf"))).unwrap()).unwrap();
    let copies = |m: &ElfMapping| m.plan().copies[m.decision()].clone();
    let cold = |e: &FlightElf, ex: &[Exclusion]| map_elf(e, &od, &o0(), "cold.rs", &spec_in("cold.rs"), ex);
    let sign = |e: &FlightElf| map_elf(e, &od, &o0(), "signs.rs", &sign_spec(), &[]);

    // Image G: guarded_cold, with the guard, has no line rows. Skipping it
    // would leave two copies and prove the decision; it is refused instead.
    let g = elf("G");
    let e = cold(&g, &[]).unwrap_err();
    assert_eq!(e.code, "inventory-incomplete", "{e:?}");
    assert!(e.detail.contains("guarded_cold"), "{e:?}");
    // A justification must be complete, reviewed by someone else, bound to
    // the bytes it covers, and cover only code of unknown source.
    let good = justification(&g, "guarded_cold");
    let bad = [
        Exclusion { reason: "  ".into(), ..good.clone() },
        Exclusion { evidence: String::new(), ..good.clone() },
        Exclusion { reviewer: " An Author ".into(), ..good.clone() },
        Exclusion { sha256: "0".repeat(64), ..good.clone() },
        Exclusion { len: good.len + 2, ..good.clone() },
        justification(&g, "guarded"),
    ];
    for b in bad {
        let e = cold(&g, std::slice::from_ref(&b)).unwrap_err();
        assert_eq!(e.code, "justification-invalid", "{b:?}: {e:?}");
    }
    // A complete one maps guarded's two copies. The tool cannot know that
    // this justification is false (guarded_cold does hold the guard), so
    // its credit is never `proven`: it is reported apart.
    let m = cold(&g, std::slice::from_ref(&good)).unwrap();
    assert_eq!(copies(&m).len(), 2);
    // It is recorded as relied on: it covered the code of unknown source the
    // inventory would otherwise have refused (plan §4.5).
    assert_eq!(m.relied_on(), std::slice::from_ref(&good));
    let rec = run_image("G", &g, &m, true, "copies-G", &b_tests("pass", "pass"), &dir, &plugin);
    let fv = flight_verdict(&rec, &m, &g, uc).unwrap();
    assert_eq!((fv.proven.clone(), fv.proven_if_accepted.clone()), (vec![false, false], vec![true, true]), "{fv:?}");
    assert_eq!(fv.exclusions, vec![good]);
    assert!(m.decoder().contains("LLVM"), "{}", m.decoder());

    // src/signs.rs. One clean lowering: one copy. A second whose shift
    // feeds only its own compare: two.
    let s = sign(&elf("S")).unwrap();
    assert_eq!(copies(&s).iter().map(|c| s.symbol_of(c)).collect::<Vec<_>>(), vec![Some("sign_hot")]);
    assert_eq!(copies(&sign(&elf("S-pair")).unwrap()).len(), 2);
    // The shift's value stored after a call that preserved w9, and a second
    // Boolean made from the mapped compare's flags: refused.
    for (img, reader) in [("S-call", "str w9"), ("S-flags", "cset w10")] {
        let e = sign(&elf(img)).unwrap_err();
        assert_eq!(e.code, "copy-unattributed", "{img}: {e:?}");
        assert!(e.detail.contains("shared_sign") && e.detail.contains(reader), "{img}: {e:?}");
    }
    // A branchless copy at line 0, or on the condition's line with no
    // column: its source is not established, so the inventory is refused.
    for img in ["S-line0", "S-col0"] {
        let e = sign(&elf(img)).unwrap_err();
        assert_eq!(e.code, "inventory-incomplete", "{img}: {e:?}");
        assert!(e.detail.contains("sign_cold"), "{img}: {e:?}");
    }
    // Columnless code on a condition's line is of unknown source, which a
    // justification may cover, though the first pass, before the source is
    // known, reads it as established (review of cb634ae).
    let i = elf("S-col0");
    let whole = justification(&i, "sign_cold");
    // sign_cold's first instruction is the columnless one; its `ret` has a
    // column, so it is not covered
    let j = Exclusion { len: 4, sha256: i.code_digest(whole.addr, 4).unwrap(), ..whole };
    // The justification is accepted; the copy inventory then finds the
    // copy inlined there that no mapped evaluation accounts for.
    let e = map_elf(&i, &od, &o0(), "signs.rs", &sign_spec(), std::slice::from_ref(&j)).unwrap_err();
    assert_eq!(e.code, "copy-unattributed", "{e:?}");
    // A branchless copy the rows place on another line: the debug
    // information still lists sign_cold as a place `sign` was compiled into.
    let e = sign(&elf("S-moved")).unwrap_err();
    assert_eq!(e.code, "copy-unattributed", "{e:?}");
    assert!(e.detail.contains("sign_cold"), "{e:?}");
    // One function split in two by a label: the `cset` reading the mapped
    // compare's flags sits under the second symbol.
    let e = sign(&elf("S-split")).unwrap_err();
    assert_eq!(e.code, "copy-unattributed", "{e:?}");
    assert!(e.detail.contains("cset w10") && e.detail.contains("second use"), "{e:?}");
    // For a decision in cold.rs, both are elsewhere: sign_cold is in a
    // compilation unit that names signs.rs alone, so no code of cold.rs
    // is compiled there, whatever its rows say.
    assert_eq!(copies(&cold(&elf("S-line0"), &[]).unwrap()).len(), 4);
    assert_eq!(copies(&cold(&elf("S-col0"), &[]).unwrap()).len(), 4);

    // Image M links precompiled `memcpy` and `core` formatting code, with
    // line-0 instructions that are no data moves. Their units were built
    // before libs.rs existed and name no file of it: the decision maps
    // with no justification.
    let m_elf = elf("M");
    let src = std::fs::read_to_string(sample().join("src/libs.rs")).unwrap();
    let line = src.lines().position(|l| l.contains("if x < 5")).unwrap() as u32 + 1;
    let pick = DecisionSpec { copy: "pick#if".into(), text: "a".into(), conds: vec![CondSpec { line, cols: (21, 25), ty: IntTy::I32, rel: Rel::Lt, k: 5 }] };
    let m = map_elf(&m_elf, &od, &o0(), "libs.rs", &pick, &[]).unwrap();
    assert_eq!((copies(&m).len(), m.excluded().len()), (1, 0));
    let decoded = m_elf.decode(&od).unwrap();
    let foreign = decoded
        .functions
        .iter()
        .flat_map(|f| &f.insns)
        .filter(|x| m_elf.line_of(x.addr).is_some_and(|p| p.line == 0) && m_elf.unit_names(x.addr, m.source()) == Some(false))
        .count();
    assert!(foreign > 0, "image M holds no line-0 library code");
    // The same instructions are unknown to a decision of a file their
    // own unit does name: one with rows in the same library function.
    let zero = |x: &&butterfly_omcdc::map::Insn| m_elf.line_of(x.addr).is_some_and(|p| p.line == 0) && m_elf.unit_names(x.addr, m.source()) == Some(false);
    let holder = decoded.functions.iter().find(|f| f.symbol == "memcpy" && f.insns.iter().any(|x| zero(&x))).expect("memcpy has line-0 code");
    let lib_file = holder.insns.iter().find_map(|x| m_elf.line_of(x.addr).filter(|p| p.line != 0)).unwrap().file;
    let e = map_elf(&m_elf, &od, &o0(), &lib_file, &pick, &[]).unwrap_err();
    assert_eq!(e.code, "inventory-incomplete", "{lib_file}: {e:?}");

    // Image T: two objects record `src/guard.rs`, compiled in /pkg/left and
    // /pkg/right. They are two files.
    let t = elf("T");
    let pkg = |file: &str| map_elf(&t, &od, &o0(), file, &sign_spec(), &[]);
    let e = pkg("src/guard.rs").unwrap_err();
    assert_eq!(e.code, "ambiguous-source", "{e:?}");
    assert!(e.detail.contains("/pkg/left/src/guard.rs") && e.detail.contains("/pkg/right/src/guard.rs"), "{e:?}");
    for side in ["left", "right"] {
        let m = pkg(&format!("{side}/src/guard.rs")).unwrap();
        assert_eq!(m.source(), format!("/pkg/{side}/src/guard.rs"));
        assert_eq!(copies(&m).iter().map(|c| m.symbol_of(c).unwrap().to_string()).collect::<Vec<_>>(), vec![format!("sign_{side}")]);
    }

    // The same objects with identical code folded: one body, two sources.
    // Neither file's decision can be mapped, nor any other decision's.
    let icf = elf("T-icf");
    for file in ["left/src/guard.rs", "right/src/guard.rs"] {
        let e = map_elf(&icf, &od, &o0(), file, &sign_spec(), &[]).unwrap_err();
        assert_eq!(e.code, "inventory-incomplete", "{e:?}");
        assert!(e.detail.contains("two line sequences"), "{e:?}");
    }

    // Image Z, built at opt-level 1: refused by its build record. Were the
    // record wrong, the copy rustc placed on another line (`cmp; csel` in
    // `flat`) is still found missing through the debug information.
    let z = elf("Z");
    let src = std::fs::read_to_string(sample().join("src/hide.rs")).unwrap();
    let line = src.lines().position(|l| l.contains("if x < 0")).unwrap() as u32 + 1;
    let pick = DecisionSpec { copy: "pick#if".into(), text: "a".into(), conds: vec![CondSpec { line, cols: (8, 12), ty: IntTy::I32, rel: Rel::Lt, k: 0 }] };
    let e = map_elf(&z, &od, &BuildRecord { opt_level: "1".into() }, "hide.rs", &pick, &[]).unwrap_err();
    assert_eq!(e.code, "optimised-build", "{e:?}");
    let e = map_elf(&z, &od, &o0(), "hide.rs", &pick, &[]).unwrap_err();
    assert_eq!(e.code, "copy-unattributed", "{e:?}");
    assert!(e.detail.contains("flat"), "{e:?}");

    // Image F: src/left/guard.rs and src/right/guard.rs in one package,
    // guards at the same coordinates. `guard.rs` names both.
    let f = elf("F");
    let e = map_elf(&f, &od, &o0(), "guard.rs", &spec_in("left/guard.rs"), &[]).unwrap_err();
    assert_eq!(e.code, "ambiguous-source", "{e:?}");
    assert!(e.detail.contains("left/guard.rs") && e.detail.contains("right/guard.rs"), "{e:?}");
    for side in ["left", "right"] {
        let m = map_elf(&f, &od, &o0(), &format!("{side}/guard.rs"), &spec_in(&format!("{side}/guard.rs")), &[]).unwrap();
        assert!(m.source().ends_with(&format!("src/{side}/guard.rs")), "{}", m.source());
        assert_eq!(copies(&m).len(), 2);
        assert!(copies(&m).iter().all(|c| m.symbol_of(c) == Some(format!("twin_{side}").as_str())), "{:?}", copies(&m));
    }
    assert_eq!(copies(&cold(&f, &[]).unwrap()).len(), 4);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `x < 0` as `cmp; b.lt` (rows 1:4), `tail` standing where the false path
/// would return, and `sub` after the function's two returns.
fn with_tail(first: &str, tail: &str, sub: &str) -> Result<Plan, butterfly_omcdc::map::Refused> {
    let asm = format!(
        "           0: {first}
           4: b.lt\t0x1c <f+0x1c>
           8: mov\tw0, #0x0
           c: {tail}
          14: ret
          1c: mov\tw0, #0x1
          20: ret
          24: {sub}
          28: str\tw10, [x3]
          2c: ret"
    );
    let spec = DecisionSpec { copy: "f#neg".into(), text: "a".into(), conds: vec![CondSpec { line: 1, cols: (4, 8), ty: IntTy::I32, rel: Rel::Lt, k: 0 }] };
    map(&spec, &parse_objdump(&asm), |a| if a <= 0x4 { Some((1, 4)) } else { Some((3, 1)) })
}

/// Review of 1d9a091, in one function: a use reached by a call to a label
/// of the function itself, and returns that read x30.
#[test]
fn a_local_call_and_an_authenticated_return_hide_no_use() {
    let cmp = "cmp\tw0, #0x0";
    assert_eq!(with_tail(cmp, "nop", "nop").unwrap().copies["f#neg"].len(), 1);
    // The `cset` reads the compare's flags, in line or behind a local call.
    for tail in ["cset\tw10, lt", "bl\t0x24 <f+0x24>"] {
        let e = with_tail(cmp, tail, "cset\tw10, lt").unwrap_err();
        assert_eq!(e.code, "copy-unattributed", "{tail}: {e:?}");
        assert!(e.detail.contains("cset w10") && e.detail.contains("second use"), "{tail}: {e:?}");
    }
    // So with a kept result (`subs w9`) read behind the call.
    let e = with_tail("subs\tw9, w0, #0x0", "bl\t0x24 <f+0x24>", "mov\tw10, w9").unwrap_err();
    assert_eq!(e.code, "copy-unattributed", "{e:?}");
    assert!(e.detail.contains("mov w10, w9"), "{e:?}");
    // A local call that uses nothing still gives the function paths that
    // are not one function's.
    let e = with_tail(cmp, "bl\t0x24 <f+0x24>", "nop").unwrap_err();
    assert_eq!(e.code, "slice-unknown", "{e:?}");
    assert!(e.detail.contains("a label of this function"), "{e:?}");
    // A local call straight to the conditional branch passes the compare.
    let e = with_tail(cmp, "bl\t0x4 <f+0x4>", "nop").unwrap_err();
    assert_eq!(e.code, "slice-unknown", "{e:?}");

    // The compare's result kept in x30: every return that reads x30 uses
    // it; `ret x17` does not; a return this decoder does not know is refused.
    let ret = |m: &str| {
        let asm = format!("0: subs\tw30, w0, #0x0\n4: b.lt\t0x14 <f+0x14>\n8: mov\tw0, #0\nc: {m}\n14: mov\tw0, #1\n18: {m}");
        let spec = DecisionSpec { copy: "f#neg".into(), text: "a".into(), conds: vec![CondSpec { line: 1, cols: (4, 8), ty: IntTy::I32, rel: Rel::Lt, k: 0 }] };
        map(&spec, &parse_objdump(&asm), |a| if a <= 0x4 { Some((1, 4)) } else { Some((3, 1)) })
    };
    for m in ["ret", "retaa", "retab", "retaasppc\t0x0 <f>", "retabsppc\t0x0 <f>", "retaasppcr\tx17", "retabsppcr\tx17", "ret\tx30"] {
        let e = ret(m).unwrap_err();
        assert_eq!(e.code, "copy-unattributed", "{m}: {e:?}");
        assert!(e.detail.contains("also reads it"), "{m}: {e:?}");
    }
    assert_eq!(ret("ret\tx17").unwrap().copies["f#neg"].len(), 1);
    // Kept in x16: an authenticated return may read it (FEAT_PAuth_LR with
    // PSTATE.PACM set); a plain `ret` does not.
    let ret16 = |m: &str| {
        let asm = format!("0: subs\tw16, w0, #0x0\n4: b.lt\t0x14 <f+0x14>\n8: mov\tw0, #0\nc: {m}\n14: mov\tw0, #1\n18: {m}");
        let spec = DecisionSpec { copy: "f#neg".into(), text: "a".into(), conds: vec![CondSpec { line: 1, cols: (4, 8), ty: IntTy::I32, rel: Rel::Lt, k: 0 }] };
        map(&spec, &parse_objdump(&asm), |a| if a <= 0x4 { Some((1, 4)) } else { Some((3, 1)) })
    };
    for m in ["retaa", "retab", "retaasppcr\tx16", "retabsppcr\tx16"] {
        let e = ret16(m).unwrap_err();
        assert_eq!(e.code, "copy-unattributed", "{m}: {e:?}");
    }
    for m in ["ret", "retaasppc\t0x0 <f>", "retabsppc\t0x0 <f>", "retaasppcr\tx17", "retabsppcr\tx17"] {
        assert_eq!(ret16(m).unwrap().copies["f#neg"].len(), 1, "{m}");
    }
    assert_eq!(ret("retfuture\tx17").unwrap_err().code, "indirect-jump");
}

/// Review of 1d9a091, across the image: uses in a callee and in a caller,
/// authenticated returns, and entries past a compare. A computed entry is
/// seen only in the trace: it earns nothing.
#[test]
fn entries_calls_and_returns_across_the_image() {
    let Some((dir, plugin)) = setup("entry") else { return };
    let od = llvm("llvm-objdump");
    let sign = |i: &str| {
        let (_, elf) = elf_of(i);
        let m = map_elf(&elf, &od, &o0(), "signs.rs", &sign_spec(), &[]);
        (elf, m)
    };
    // A `cset` reading the compare's flags again: behind a call to a label
    // of the function, in another function it calls, and in its caller
    // after it returns.
    // (`read_flags` reads the flags it is entered with, so it is a second
    // use for sign_hot's copy too: the image's one indirect call could go
    // there with them in place.)
    // Last, `sign_hot` reached through a veneer that jumps to it by `br`:
    // it returns to the veneer's caller, which reads the flags.
    // And behind an indirect call to that label, its address formed by
    // `adr` or held in a table of the image's data (review of 7367d6a).
    for img in ["S-local", "S-inside", "S-diamond", "S-table", "S-packed", "S-callee", "S-caller", "S-veneer"] {
        let e = sign(img).1.unwrap_err();
        assert_eq!(e.code, "copy-unattributed", "{img}: {e:?}");
        assert!(e.detail.contains("cset w10, lt") && e.detail.contains("second use"), "{img}: {e:?}");
    }
    // A compare's result kept in w12 and read after a call: a second use
    // when the callee leaves w12 alone, none when it overwrites it on its
    // way back.
    let e = sign("S-keeps").1.unwrap_err();
    assert_eq!(e.code, "copy-unattributed", "{e:?}");
    assert!(e.detail.contains("sign_kept") && e.detail.contains("mov w15, w12"), "{e:?}");
    for img in ["S-kills", "S-nested_kill"] {
        assert_eq!(sign(img).1.unwrap().plan().copies["sign"].len(), 2);
    }
    let e = sign("S-nested_keep").1.unwrap_err();
    assert!(e.code == "copy-unattributed" && e.detail.contains("mov w15, w12"), "{e:?}");
    for img in ["S-relocated", "S-renamed"] {
        let (elf, result) = sign(img);
        assert!(elf.load_relocations().iter().any(|r| r.contains("PT_DYNAMIC")));
        let e = result.unwrap_err();
        assert!(e.code == "inventory-disagreement" && e.detail.contains("PT_DYNAMIC"), "{e:?}");
    }
    // The compare's result in x30, read by an authenticated return.
    for img in ["S-auth", "S-authb"] {
        let e = sign(img).1.unwrap_err();
        assert_eq!(e.code, "copy-unattributed", "{img}: {e:?}");
        assert!(e.detail.contains("sign_auth") && e.detail.contains("sppcr x17") && e.detail.contains("also reads it"), "{img}: {e:?}");
    }
    // A branch to the conditional branch, past the compare, is refused. An
    // `adr` of that address enters nothing: the copy maps.
    let e = sign("S-skip").1.unwrap_err();
    assert_eq!(e.code, "slice-unknown", "{e:?}");
    assert!(e.detail.contains("skip_in") && e.detail.contains("not at its start"), "{e:?}");
    let peek = sign("S-peek").1.unwrap();
    assert_eq!(peek.plan().copies["sign"].len(), 1);
    // Image P, compiled code: a compare's dead result (`subs w8`) still in
    // place at a call, and a recursive function. Both map.
    let (_, p) = elf_of("P");
    let src = std::fs::read_to_string(sample().join("src/plain.rs")).unwrap();
    for (n, line) in src.lines().enumerate().filter(|(_, l)| l.contains("if x < 5")) {
        let spec = DecisionSpec { copy: "lt5".into(), text: "a".into(), conds: vec![CondSpec { line: n as u32 + 1, cols: (8, 12), ty: IntTy::I32, rel: Rel::Lt, k: 5 }] };
        let m = map_elf(&p, &od, &o0(), "plain.rs", &spec, &[]).unwrap_or_else(|e| panic!("{line}: {e:?}"));
        assert_eq!(m.plan().copies["lt5"].len(), 1, "{line}");
    }

    // Run through `dispatch`. Entered at its start (with or without a data
    // reference into it), the two tests prove the decision.
    let tests = [(1, "negative", "pass"), (2, "positive", "pass")];
    for v in ["front", "data", "known_blr"] {
        let img = format!("J-{v}");
        let (elf, m) = sign(&img);
        let m = m.unwrap();
        let rec = run_image(&img, &elf, &m, true, &format!("copies-{img}"), &tests, &dir, &plugin);
        for form in [Form::UniqueCause, Form::Masking] {
            let fv = flight_verdict(&rec, &m, &elf, form).unwrap();
            assert_eq!((fv.proven.clone(), fv.exclusions.len()), (vec![true], 0), "{img} {form:?}: {fv:?}");
        }
    }
    // Entered at the conditional branch by a computed branch: x is 5 in
    // both tests and the branch follows another compare's flags. The trace
    // shows the point without its compare, so the copy earns nothing.
    let (elf, m) = sign("J-computed");
    let m = m.unwrap();
    let rec = run_unchecked("J-computed", &elf, &m, true, "copies-J-computed", &tests, &dir, &plugin, &[]);
    let why = rec.contradicted.values().next().expect("the trace contradicts the mapping");
    assert!(why.contains("entry check") && why.contains("control entered past them"), "{why}");
    assert!(rec.evaluations.is_empty(), "{:?}", rec.evaluations);
    for form in [Form::UniqueCause, Form::Masking] {
        let fv = flight_verdict(&rec, &m, &elf, form).unwrap();
        assert_eq!((fv.proven.clone(), fv.proven_if_accepted.clone()), (vec![false], vec![false]), "{form:?}: {fv:?}");
    }
    let (elf, m) = sign("J-runtime_blr");
    let err = try_run_image("J-runtime_blr", &elf, &m.unwrap(), true, "unknown-blr", &tests, &dir, &plugin, &[]).unwrap_err();
    assert!(err.0.contains("indirect call") && err.0.contains("x10"), "{err:?}");
    // A return to an address no call left behind, and an indirect jump
    // into the middle of sign_hot: the firmware's tests pass, and the run
    // is refused, since neither went where the analysis lets it.
    for (v, reg) in [("forged_ret", "x30"), ("runtime_br", "x10")] {
        let img = format!("J-{v}");
        let (elf, m) = sign(&img);
        let err = try_run_image(&img, &elf, &m.unwrap(), true, &format!("copies-{img}"), &tests, &dir, &plugin, &[]).unwrap_err();
        assert!(err.0.contains("return or indirect jump") && err.0.contains(reg), "{img}: {err:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Review of 52918a7 (TOR-MON-new-3): the tests in a harness image of
/// their own, loaded beside the unmodified flight image S and calling its
/// `sign_hot`. Also the trace limit of BF-OMCDC-044.
#[test]
fn a_separately_loaded_harness_and_the_trace_limit() {
    let Some((dir, plugin)) = setup("harness") else { return };
    let od = llvm("llvm-objdump");
    let (_, flight) = elf_of("S");
    let (_, harness) = elf_of("H");
    // QEMU loads the flight image as its kernel and starts at the
    // harness's entry: the flight image's own start-up code never runs.
    let (kernel, tests_in) = (sample().join("build/copies-S.elf"), sample().join("build/copies-H.elf"));
    let loader = vec!["-device".to_string(), format!("loader,file={},cpu-num=0", tests_in.display())];
    let tests = [(1, "negative", "pass"), (2, "positive", "pass")];
    let both: Vec<_> = flight.segments().into_iter().chain(harness.segments()).collect();
    // The plugin lets no store touch the harness's code.
    let guard = format!(",guard={:x}:{}", harness.text_region().addr, harness.text_region().len);

    // Mapped with the harness in view: sign_hot returns into it, the
    // boundary is in it, and the two tests prove the decision.
    let m = map_elf_with(&flight, &od, &o0(), "signs.rs", &sign_spec(), &[], Some(&harness)).unwrap();
    assert_eq!(m.plan().harness.as_ref().unwrap().text, harness.text_region());
    // The harness's own returns and indirect transfers are checked as the
    // flight image's are (review of a454349).
    let text = harness.text_region();
    let calls = m.plan().indirect_calls.as_ref().unwrap();
    assert!(calls.transfers.keys().any(|a| (text.addr..text.addr + text.len).contains(a)), "no harness transfer is checked");
    let rec = run_qemu(&kernel, &tests_in, &loader, &m, &both, "harness", &tests, &dir, &plugin, &guard).unwrap().unwrap();
    assert!(rec.contradicted.is_empty() && rec.incomplete.is_empty(), "{rec:?}");
    for form in [Form::UniqueCause, Form::Masking] {
        let fv = flight_verdict(&rec, &m, &flight, form).unwrap();
        assert_eq!((fv.proven.clone(), fv.exclusions.len()), (vec![true], 0), "{form:?}: {fv:?}");
    }
    // The boundary is bound: the harness's `monarch_test_boundary`. The
    // same binaries and plan with another of its functions named as the
    // boundary (review of 7eb46a8) are refused.
    assert_eq!(m.plan().boundary, Some(symbol(&tests_in, "monarch_test_boundary")));
    let other = symbol(&tests_in, "kmain");
    let e = run_qemu_at(&kernel, other, &loader, &m, &both, "harness-boundary", &tests, &dir, &plugin, &guard, None).unwrap().unwrap_err();
    assert!(e.0.contains("the plan binds monarch_test_boundary"), "{e:?}");
    // Only verified code may run. Without the guard the harness's code is
    // not that: the plugin writes no trace (so no third image, and no code
    // copied elsewhere, can drive the flight functions). With the guard,
    // a harness that stores into its own code (H-selfmod writes one
    // instruction back in place) leaves no trace either.
    assert!(run_qemu(&kernel, &tests_in, &loader, &m, &both, "harness-unguarded", &tests, &dir, &plugin, "").is_none());
    // That is the check of the code that runs, not of the arguments (review
    // of cb634ae): a plan and a guard that agree, and leave out the first
    // word of the harness's code, where it starts, are refused when that
    // word runs.
    let (whole, narrow) = (format!("# harness-text {:x}:{}", text.addr, text.len), format!("{:x}:{}", text.addr + 4, text.len - 4));
    assert_eq!(symbol(&tests_in, "_start"), text.addr, "the harness starts at its first word");
    let edit = format!("# harness-text {narrow}");
    PLAN_EDIT.with(|e| *e.borrow_mut() = Some(Box::new(move |t: String| t.replace(&whole, &edit))));
    assert!(run_qemu(&kernel, &tests_in, &loader, &m, &both, "harness-narrowed", &tests, &dir, &plugin, &format!(",guard={narrow}")).is_none());
    assert!(LAST_STDERR.with(|e| e.borrow().contains("is outside the verified code")), "refused for another reason");
    // This campaign executes only verified code. The writer must refuse a
    // mismatched configuration even when its excess permission is unused.
    let text = harness.text_region();
    for (name, option) in [
        ("extra", format!("{guard},guard=40200000:4")),
        ("repeated", format!("{guard}{guard}")),
        ("larger", format!(",guard={:x}:{}", text.addr, text.len + 4)),
        ("shorter", format!(",guard={:x}:{}", text.addr, text.len - 4)),
        ("repeated-flight", format!("{guard},text=40200000:4")),
    ] {
        assert!(run_qemu(&kernel, &tests_in, &loader, &m, &both, name, &tests, &dir, &plugin, &option).is_none(), "{name}");
        assert!(LAST_STDERR.with(|e| e.borrow().contains("the executable ranges differ from the plan")), "{name}: refused for another reason");
    }
    let (selfmod_path, selfmod) = (sample().join("build/copies-H-selfmod.elf"), elf_of("H-selfmod").1);
    let ms = map_elf_with(&flight, &od, &o0(), "signs.rs", &sign_spec(), &[], Some(&selfmod)).unwrap();
    let load = vec!["-device".to_string(), format!("loader,file={},cpu-num=0", selfmod_path.display())];
    let segs: Vec<_> = flight.segments().into_iter().chain(selfmod.segments()).collect();
    let g = format!(",guard={:x}:{}", selfmod.text_region().addr, selfmod.text_region().len);
    assert!(run_qemu(&kernel, &selfmod_path, &load, &ms, &segs, "harness-selfmod", &tests, &dir, &plugin, &g).is_none(), "a trace of a harness that rewrote its code");
    // The same run without the harness's ranges hashed: it is not shown
    // to be the harness the mapping had in view.
    let e = run_qemu(&kernel, &tests_in, &loader, &m, &flight.segments(), "harness-unhashed", &tests, &dir, &plugin, &guard).unwrap().unwrap_err();
    assert!(e.0.contains("did not load the harness"), "{e:?}");
    // Mapped without it, the same run is refused: its boundary, and the
    // place sign_hot returns to, are no code the mapping knows.
    let alone = map_elf(&flight, &od, &o0(), "signs.rs", &sign_spec(), &[]).unwrap();
    assert_ne!(alone.plan().digest(), m.plan().digest(), "the harness is part of the plan's meaning");
    assert!(run_qemu(&kernel, &tests_in, &loader, &alone, &both, "harness-undeclared", &tests, &dir, &plugin, &guard).is_none());
    // A harness may not overlap the flight image.
    let e = map_elf_with(&flight, &od, &o0(), "signs.rs", &sign_spec(), &[], Some(&flight)).unwrap_err();
    assert!(e.code == "inventory-disagreement" && e.detail.contains("overlaps the flight image"), "{e:?}");
    // Nor run at another address than it is loaded at: the ranges a run
    // hashes would not be the code that runs.
    let (_, away) = elf_of("H-away");
    assert!(away.moved_segment().is_some());
    let e = map_elf_with(&flight, &od, &o0(), "signs.rs", &sign_spec(), &[], Some(&away)).unwrap_err();
    assert!(e.code == "inventory-disagreement" && e.detail.contains("runs at"), "{e:?}");
    // Nor have its code in no loadable range: the loader would get those
    // instructions from somewhere no digest covers (review of 438783d).
    let (_, split) = elf_of("H-split");
    assert!(!split.text_is_loaded() && harness.text_is_loaded());
    let e = map_elf_with(&flight, &od, &o0(), "signs.rs", &sign_spec(), &[], Some(&split)).unwrap_err();
    assert!(e.code == "inventory-disagreement" && e.detail.contains("would not verify the code that runs"), "{e:?}");
    // Nor give the boundary's address to a second function: calls of
    // `progress_event` would open and close the test windows.
    let (_, alias) = elf_of("H-alias");
    let e = map_elf_with(&flight, &od, &o0(), "signs.rs", &sign_spec(), &[], Some(&alias)).unwrap_err();
    assert!(e.code == "inventory-disagreement" && e.detail.contains("shares its address") && e.detail.contains("progress_event"), "{e:?}");
    // So is any other symbol at the boundary's address, whatever its type.
    let (_, label) = elf_of("H-label");
    let e = map_elf_with(&flight, &od, &o0(), "signs.rs", &sign_spec(), &[], Some(&label)).unwrap_err();
    assert!(e.code == "inventory-disagreement" && e.detail.contains("shares its address") && e.detail.contains("progress_label"), "{e:?}");
    // The flight image S has a boundary function of its own (it is image
    // C's code); with the harness declared, the harness's is the one bound.
    assert_ne!(m.plan().boundary, alone.plan().boundary);
    assert_eq!(alone.plan().boundary, flight.function("monarch_test_boundary").unwrap());
    // An image with no boundary function binds none: no trace can name one.
    let line = std::fs::read_to_string(sample().join("src/plain.rs")).unwrap().lines().position(|l| l.contains("if x < 5")).unwrap() as u32 + 1;
    let lt5 = DecisionSpec { copy: "lt5".into(), text: "a".into(), conds: vec![CondSpec { line, cols: (8, 12), ty: IntTy::I32, rel: Rel::Lt, k: 5 }] };
    let p = map_elf(&elf_of("P").1, &od, &o0(), "plain.rs", &lt5, &[]).unwrap();
    assert_eq!(p.plan().boundary, Some(butterfly_omcdc::reconstruct::NO_BOUNDARY));

    // BF-OMCDC-044. Image J-volume makes 20,000 traced calls: over a
    // megabyte of records. Under a limit of 1 MiB the plugin writes no
    // trace; under 2 it does, and the run proves the decision.
    let (elf, m) = (elf_of("J-volume").1, map_elf(&elf_of("J-volume").1, &od, &o0(), "signs.rs", &sign_spec(), &[]).unwrap());
    let image = sample().join("build/copies-J-volume.elf");
    assert!(run_qemu(&image, &image, &[], &m, &elf.segments(), "volume-1", &tests, &dir, &plugin, ",max_mb=1").is_none(), "a trace over the limit was written");
    let rec = run_qemu(&image, &image, &[], &m, &elf.segments(), "volume-2", &tests, &dir, &plugin, ",max_mb=2").unwrap().unwrap();
    // One limit at both ends: with the environment at 1 MiB, `max_mb=2`
    // does not raise the writer's above what the ingest would refuse.
    assert!(run_qemu_at(&image, symbol(&image, "monarch_test_boundary"), &[], &m, &elf.segments(), "volume-1-2", &tests, &dir, &plugin, ",max_mb=2", Some("1")).is_none());
    // Every max_mb= lowers the limit, not the last alone; a limit is a
    // plain decimal number, never a signed one that wraps; and segments are
    // complete, representable ranges (review of cb634ae).
    assert!(run_qemu(&image, &image, &[], &m, &elf.segments(), "volume-1-then-2", &tests, &dir, &plugin, ",max_mb=1,max_mb=2").is_none(), "an earlier, lower limit was ignored");
    for (n, extra) in [",max_mb=-18446744073709551615", ",max_mb=+2", ",seg=40000000:-18446744073709551615", ",seg=40000000:4096x"].iter().enumerate() {
        assert!(run_qemu(&image, &image, &[], &m, &elf.segments(), &format!("bad-arg-{n}"), &tests, &dir, &plugin, extra).is_none(), "{extra}");
        let refused = if extra.contains("max_mb") { "bad trace limit" } else { "seg=HEX:LEN" };
        assert!(LAST_STDERR.with(|e| e.borrow().contains(refused)), "{extra}: refused for another reason");
    }
    let size = std::fs::metadata(dir.join("volume-2.trace")).unwrap().len();
    assert!(size > 1 << 20 && size <= 2 << 20, "{size}");
    assert_eq!(flight_verdict(&rec, &m, &elf, Form::Masking).unwrap().proven, vec![true]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Image L: a decision evaluated again right after an evaluation ends: in
/// the next iteration of a loop, or in the next of two copies inlined in a
/// row. Each iteration and each copy is its own evaluation, with the values
/// the source gives for it.
#[test]
fn a_decision_in_a_loop_or_inlined_twice_in_a_row() {
    let Some((dir, plugin)) = setup("loops") else { return };
    let od = llvm("llvm-objdump");
    let (_, elf) = elf_of("L");
    let src = std::fs::read_to_string(sample().join("src/loops.rs")).unwrap();
    let line = |text: &str| src.lines().position(|l| l == text).unwrap_or_else(|| panic!("{text}")) as u32 + 1;
    let lt = |line: u32, cols: (u32, u32), k: u64| CondSpec { line, cols, ty: IntTy::I32, rel: Rel::Lt, k };
    let tests = [(1, "spin_11", "pass"), (2, "spin_3", "pass"), (3, "spin2_8_9", "pass"), (4, "twice_1_9", "pass"), (5, "twice_9_1", "pass")];
    // Every evaluation of a run, in order: (test, copy number, values, outcome).
    let seen = |name: &str, spec: &DecisionSpec| {
        let m = map_elf(&elf, &od, &o0(), "loops.rs", spec, &[]).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let rec = run_image("L", &elf, &m, true, &format!("copies-L-{name}"), &tests, &dir, &plugin);
        let copies = m.plan().copies[m.decision()].clone();
        let evals: Vec<(u32, usize, String, bool)> = rec
            .evaluations
            .iter()
            .map(|e| {
                let values = e.values.iter().map(|v| v.value().map_or('-', |b| if b { 'T' } else { 'F' })).collect();
                (e.id.ordinal, copies.iter().position(|c| *c == e.id.copy).unwrap(), values, e.outcome)
            })
            .collect();
        let proven: Vec<Vec<bool>> = [Form::UniqueCause, Form::Masking].iter().map(|f| flight_verdict(&rec, &m, &elf, *f).unwrap().proven).collect();
        (copies.len(), evals, proven)
    };
    let ev = |t: u32, c: usize, v: &str, o: bool| (t, c, v.to_string(), o);

    // spin(11) evaluates x < 5 at 11, 8, 5 and 2; spin(3) once.
    let spin = DecisionSpec { copy: "spin#if".into(), text: "a".into(), conds: vec![lt(line("        if x < 5 {"), (12, 16), 5)] };
    let (copies, evals, proven) = seen("spin", &spin);
    assert_eq!(copies, 1);
    assert_eq!(evals, vec![ev(1, 0, "F", false), ev(1, 0, "F", false), ev(1, 0, "F", false), ev(1, 0, "T", true), ev(2, 0, "T", true)]);
    assert_eq!(proven, vec![vec![true], vec![true]]);

    // spin2(8, 9): x false twice (y not evaluated), then y false, then both.
    let l2 = line("        if x < 5 && y < 7 {");
    let spin2 = DecisionSpec { copy: "spin2#if".into(), text: "a && b".into(), conds: vec![lt(l2, (12, 16), 5), lt(l2, (21, 25), 7)] };
    let (copies, evals, proven) = seen("spin2", &spin2);
    assert_eq!(copies, 1);
    assert_eq!(evals, vec![ev(3, 0, "F-", false), ev(3, 0, "F-", false), ev(3, 0, "TF", false), ev(3, 0, "TT", true)]);
    assert_eq!(proven, vec![vec![true, true], vec![true, true]]);

    // twice(1, 9) and twice(9, 1): clampz's two copies, one after the other.
    let clampz = DecisionSpec { copy: "clampz#if".into(), text: "a".into(), conds: vec![lt(line("    if x < 5 { 0 } else { x }"), (8, 12), 5)] };
    let (copies, evals, proven) = seen("clampz", &clampz);
    assert_eq!(copies, 2);
    assert_eq!(evals, vec![ev(4, 0, "T", true), ev(4, 1, "F", false), ev(5, 0, "F", false), ev(5, 1, "T", true)]);
    assert_eq!(proven, vec![vec![true], vec![true]]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two copies back to back with nothing between them. As compares, the
/// first copy's false edge lands on the second's compare, which is then
/// both that outcome block and the second copy's lead: two copies. As
/// register tests, the edge would land on the second copy's point itself,
/// and one record would be both an outcome and a condition: refused.
#[test]
fn two_copies_back_to_back() {
    let spec = DecisionSpec { copy: "f#neg".into(), text: "a".into(), conds: vec![CondSpec { line: 1, cols: (4, 8), ty: IntTy::I32, rel: Rel::Lt, k: 0 }] };
    let compares = "0: cmp\tw0, #0x0\n4: b.lt\t0x18 <f+0x18>\n8: cmp\tw1, #0x0\nc: b.lt\t0x18 <f+0x18>\n10: mov\tw0, #0x0\n14: ret\n18: mov\tw0, #0x1\n1c: ret";
    let plan = map(&spec, &parse_objdump(compares), |a| if a <= 0xc { Some((1, 4)) } else { Some((3, 1)) }).unwrap();
    assert_eq!(plan.copies["f#neg"].len(), 2);
    // The second compare is the first copy's false outcome, and a lead.
    assert!(plan.roles[&0x8].iter().any(|r| matches!(r, Role::Outcome { value: ValueFn::Const(false), .. })), "{:?}", plan.roles[&0x8]);
    assert_eq!(plan.leads[&0xc].addrs, vec![0x8]);
    let tests = "0: tbnz\tw0, #0x1f, 0x10 <f+0x10>\n4: tbnz\tw1, #0x1f, 0x10 <f+0x10>\n8: mov\tw0, #0x0\nc: ret\n10: mov\tw0, #0x1\n14: ret";
    let e = map(&spec, &parse_objdump(tests), |a| if a <= 0x4 { Some((1, 4)) } else { Some((3, 1)) }).unwrap_err();
    assert!(matches!(e.code, "slice-unknown" | "shape-differs"), "{e:?}");
}

#[test]
fn dwarf_file_encodings_preserve_per_copy_witnesses() {
    let Some((dir, plugin)) = setup("line-files") else { return };
    let source = "/fixture/signs.rs";
    let objdump = llvm("llvm-objdump");
    for (suffix, exercise_both) in [("", false), ("-both", true)] {
        let mut control = None;
        for encoding in ["header", "dynamic"] {
            let image = format!("files-{encoding}{suffix}");
            let (_, elf) = elf_of(&image);
            let cold = elf.function("sign_cold").unwrap().unwrap();
            let row = elf.line_of(cold).unwrap();
            assert_eq!((row.file.as_str(), row.line, row.col), (source, 10, 4));
            assert_eq!(elf.unit_names(cold, source), Some(true));
            assert!(elf.instances().iter().any(|i| i.contains(cold) && i.name == "sign" && i.line == 9 && i.file == source));
            let m = map_elf(&elf, &objdump, &o0(), source, &sign_spec(), &[]).unwrap();
            let r = run_image(&image, &elf, &m, true, &image, &[(1, "negative", "pass"), (2, "positive", "pass")], &dir, &plugin);
            let mut evidence = Vec::new();
            for form in [Form::UniqueCause, Form::Masking] {
                let v = flight_verdict(&r, &m, &elf, form).unwrap();
                assert_eq!(v.proven, [exercise_both]);
                assert_eq!(v.copies.len(), 2);
                for (symbol, ran) in [("sign_hot", true), ("sign_cold", exercise_both)] {
                    let copy = v.copies.values().find(|c| c.symbol == symbol).unwrap();
                    assert_eq!(copy.status, Some(if ran { CopyStatus::Proven } else { CopyStatus::NotExecuted }));
                    let witnesses = copy.pairs[0].as_ref().map(|pair| {
                        assert_eq!((pair.cond, pair.form), (0, form));
                        let witness = |id: &butterfly_omcdc::pairs::EvalId| {
                            assert_eq!(id.run, image);
                            (id.ordinal, id.test.clone(), id.copy.clone(), id.records)
                        };
                        (witness(&pair.halves.0), witness(&pair.halves.1))
                    });
                    assert_eq!(witnesses.is_some(), ran);
                    evidence.push((form, symbol, copy.status, witnesses));
                }
            }
            let observed = (elf.text_region(), evidence);
            if let Some(expected) = &control {
                assert_eq!(&observed, expected, "identical code must give identical per-copy evidence");
            } else {
                control = Some(observed);
            }
        }
    }
    for encoding in ["bad_row", "bad_decl", "bad_dir", "bad_form", "late"] {
        let (_, elf) = elf_of(&format!("files-{encoding}"));
        let cold = elf.function("sign_cold").unwrap().unwrap();
        if encoding != "late" {
            assert_eq!(elf.unit_names(cold, source), None, "{encoding}");
        }
        let err = map_elf(&elf, &objdump, &o0(), source, &sign_spec(), &[]).unwrap_err();
        assert_eq!(err.code, "inventory-incomplete", "{encoding}: {err:?}");
    }
    let (_, elf) = elf_of("files-decl_only");
    let cold = elf.function("sign_cold").unwrap().unwrap();
    assert!(elf.instances().iter().any(|i| i.contains(cold) && i.file == source));
    assert_eq!(map_elf(&elf, &objdump, &o0(), source, &sign_spec(), &[]).unwrap_err().code, "copy-unattributed");
}

#[test]
fn plan_guards_cannot_authorize_board_startup_code() {
    let Some((dir, plugin)) = setup("board-guard") else { return };
    let kernel = sample().join("build/copies-S.elf");
    let tests_in = sample().join("build/copies-H-board.elf");
    let flight = elf_of("S").1;
    let harness = elf_of("H-board").1;
    let m = map_elf_with(&flight, &llvm("llvm-objdump"), &o0(), "signs.rs", &sign_spec(), &[], Some(&harness)).unwrap();
    // Board code cannot be loaded beside the images at all: a second device,
    // and a raw blob at an address, are refused at launch, before any guard
    // is read, so no guard can make room for it. (That a guard which is not the plan's harness
    // range is refused is shown with harness H, whose runs end without board
    // code; review of cb634ae.)
    let board = dir.join("board-log.bin");
    std::fs::write(&board, 0xd65f03c0u32.to_le_bytes()).unwrap(); // ret
    let loader =
        ["-device".into(), format!("loader,file={},cpu-num=0", tests_in.display()), "-device".into(), format!("loader,file={},addr=0x40200000,force-raw=on", board.display())];
    let segments: Vec<_> = flight.segments().into_iter().chain(harness.segments()).collect();
    let text = harness.text_region();
    let exact = format!(",guard={:x}:{}", text.addr, text.len);
    let enlarged = format!(",guard={:x}:{}", text.addr, 0x4020_0004 - text.addr);
    for (label, guards) in [("exact", exact.clone()), ("extra", format!("{exact},guard=40200000:4")), ("larger", enlarged), ("duplicate", format!("{exact}{exact}"))] {
        assert!(run_qemu(&kernel, &tests_in, &loader, &m, &segments, label, &[(1, "negative", "pass"), (2, "positive", "pass")], &dir, &plugin, &guards).is_none(), "{label}");
        assert!(LAST_STDERR.with(|e| e.borrow().contains("the configuration cannot be established")), "{label}: refused for another reason");
    }
}

#[test]
fn only_aarch64_mapping_symbols_are_exempt_from_boundary_identity() {
    use object::{Object, ObjectSymbol};
    let Some((dir, _)) = setup("boundary-symbols") else { return };
    let input = sample().join("build/copies-H.elf");
    let harness = elf_of("H").1;
    let boundary = harness.function("monarch_test_boundary").unwrap().unwrap();
    let offset = boundary - harness.text_region().addr;
    for (name, flags, metadata) in [
        ("$monitor", "global,function", false),
        ("$x.progress", "global", false),
        ("$d.progress", "weak", false),
        ("$x.local_function", "local,function", false),
        ("$xtra", "local", false),
        ("$x", "local", true),
        ("$d", "local", true),
        ("$x.17", "local", true),
        ("$d.mark", "local", true),
    ] {
        let output = dir.join("symbol.elf");
        let add = format!("{name}=.text:0x{offset:x},{flags}");
        assert!(Command::new(llvm("llvm-objcopy")).arg("--add-symbol").arg(add).arg(&input).arg(&output).status().unwrap().success());
        let bytes = std::fs::read(output).unwrap();
        let raw = object::File::parse(&*bytes).unwrap();
        assert!(raw.symbols().any(|s| s.address() == boundary && s.name() == Ok(name)));
        let elf = FlightElf::parse(&bytes).unwrap();
        let entry = elf.function("monarch_test_boundary");
        if metadata {
            assert_eq!(entry.unwrap(), Some(boundary), "{name}");
        } else {
            assert!(entry.unwrap_err().contains(name), "{name}");
        }
    }
    let output = dir.join("duplicate.elf");
    let add = format!("monarch_test_boundary=.text:0x{:x},local,function", offset + 4);
    assert!(Command::new(llvm("llvm-objcopy")).arg("--add-symbol").arg(add).arg(&input).arg(&output).status().unwrap().success());
    let elf = FlightElf::parse(&std::fs::read(output).unwrap()).unwrap();
    assert!(elf.function("monarch_test_boundary").unwrap_err().contains("2 function symbols"));
}

#[test]
fn a_harness_can_call_the_flight_images_own_boundary() {
    let Some((dir, plugin)) = setup("boundary-fallback") else { return };
    let kernel = sample().join("build/copies-S.elf");
    let tests_in = sample().join("build/copies-H-fallback.elf");
    let flight = elf_of("S").1;
    let harness = elf_of("H-fallback").1;
    assert_eq!(harness.function("monarch_test_boundary").unwrap(), None);
    let m = map_elf_with(&flight, &llvm("llvm-objdump"), &o0(), "signs.rs", &sign_spec(), &[], Some(&harness)).unwrap();
    let boundary = flight.function("monarch_test_boundary").unwrap().unwrap();
    assert_eq!(m.plan().boundary, Some(boundary));
    let loader = ["-device".into(), format!("loader,file={},cpu-num=0", tests_in.display())];
    let segments: Vec<_> = flight.segments().into_iter().chain(harness.segments()).collect();
    let guard = format!(",guard={:x}:{}", harness.text_region().addr, harness.text_region().len);
    let tests = [(1, "negative", "pass"), (2, "positive", "pass")];
    let r = run_qemu_at(&kernel, boundary, &loader, &m, &segments, "fallback", &tests, &dir, &plugin, &guard, None).unwrap().unwrap();
    for form in [Form::UniqueCause, Form::Masking] {
        assert_eq!(flight_verdict(&r, &m, &flight, form).unwrap().proven, [true]);
    }
}

#[test]
fn a_progress_only_campaign_cannot_open_test_windows() {
    let Some((dir, plugin)) = setup("folded-boundary") else { return };
    let kernel = sample().join("build/copies-S.elf");
    let flight = elf_of("S").1;
    for folded in [false, true] {
        let image = if folded { "H-fold-all" } else { "H-fold-none" };
        let tests_in = sample().join(format!("build/copies-{image}.elf"));
        let harness = elf_of(image).1;
        assert_eq!(symbol(&tests_in, "monarch_test_boundary") == symbol(&tests_in, "$monitor"), folded);
        let mapping = map_elf_with(&flight, &llvm("llvm-objdump"), &o0(), "signs.rs", &sign_spec(), &[], Some(&harness));
        if folded {
            let e = mapping.unwrap_err();
            assert!(e.code == "inventory-disagreement" && e.detail.contains("$monitor"), "{e:?}");
        } else {
            let m = mapping.unwrap();
            let loader = ["-device".into(), format!("loader,file={},cpu-num=0", tests_in.display())];
            let segments: Vec<_> = flight.segments().into_iter().chain(harness.segments()).collect();
            let guard = format!(",guard={:x}:{}", harness.text_region().addr, harness.text_region().len);
            let tests = [(1, "negative", "pass"), (2, "positive", "pass")];
            let e = run_qemu(&kernel, &tests_in, &loader, &m, &segments, "progress-only", &tests, &dir, &plugin, &guard).unwrap().unwrap_err();
            assert!(e.0.contains("no run-end boundary"), "{e:?}");
        }
    }
}

#[test]
fn short_source_names_include_line_zero_and_declaration_only_files() {
    let Some((dir, plugin)) = setup("source-selection") else { return };
    let objdump = llvm("llvm-objdump");
    let tests = [(1, "negative", "pass"), (2, "positive", "pass")];
    let mut text = None;
    for variant in ["vendor", "vendor_zero", "vendor_decl"] {
        let image = format!("files-{variant}");
        let elf = elf_of(&image).1;
        assert_eq!(*text.get_or_insert_with(|| elf.text_region()), elf.text_region());
        let err = map_elf(&elf, &objdump, &o0(), "signs.rs", &sign_spec(), &[]).unwrap_err();
        assert_eq!(err.code, "ambiguous-source", "{variant}: {err:?}");
        assert!(err.detail.contains("/vendor/signs.rs") && err.detail.contains("/fixture/signs.rs"));
        let m = map_elf(&elf, &objdump, &o0(), "/fixture/signs.rs", &sign_spec(), &[]).unwrap();
        let r = run_image(&image, &elf, &m, true, &image, &tests, &dir, &plugin);
        for form in [Form::UniqueCause, Form::Masking] {
            assert_eq!(flight_verdict(&r, &m, &elf, form).unwrap().proven, [true]);
        }
    }
}

#[test]
fn dropping_a_compilation_directory_cannot_improve_credit() {
    let Some((dir, plugin)) = setup("source-root") else { return };
    let objdump = llvm("llvm-objdump");
    let source = "/fixture/signs.rs";
    let rooted = elf_of("files-rooted").1;
    let relative = elf_of("files-relative").1;
    assert_eq!(rooted.text_region(), relative.text_region());
    let m = map_elf(&rooted, &objdump, &o0(), source, &sign_spec(), &[]).unwrap();
    let r = run_image("files-rooted", &rooted, &m, true, "rooted", &[(1, "negative", "pass"), (2, "positive", "pass")], &dir, &plugin);
    for form in [Form::UniqueCause, Form::Masking] {
        let v = flight_verdict(&r, &m, &rooted, form).unwrap();
        assert_eq!(v.copies.len(), 2);
        assert_eq!(v.proven, [false]);
        assert_eq!(v.copies["sign@sign_cold"].status, Some(CopyStatus::NotExecuted));
    }
    for query in [source, "fixture/signs.rs"] {
        let e = map_elf(&relative, &objdump, &o0(), query, &sign_spec(), &[]).unwrap_err();
        assert_eq!(e.code, "inventory-incomplete", "{query}: {e:?}");
    }
    assert_eq!(map_elf(&relative, &objdump, &o0(), "signs.rs", &sign_spec(), &[]).unwrap_err().code, "ambiguous-source");
}

#[test]
fn boundary_must_be_an_instruction_owned_by_the_defining_image() {
    let Some((dir, plugin)) = setup("boundary-owner") else { return };
    let kernel = sample().join("build/copies-S-progress.elf");
    let tests_in = sample().join("build/copies-H-progress.elf");
    let flight = elf_of("S-progress").1;
    let harness = elf_of("H-progress").1;
    let objdump = llvm("llvm-objdump");
    let map = |h: &FlightElf| map_elf_with(&flight, &objdump, &o0(), "signs.rs", &sign_spec(), &[], Some(h));
    let m = map(&harness).unwrap();
    let real = symbol(&kernel, "monarch_test_boundary");
    let progress = symbol(&kernel, "progress_tick");
    assert_ne!(real, progress);
    assert_eq!(m.plan().boundary, Some(real));
    let loader = ["-device".into(), format!("loader,file={},cpu-num=0", tests_in.display())];
    let segments: Vec<_> = flight.segments().into_iter().chain(harness.segments()).collect();
    let text = harness.text_region();
    let guard = format!(",guard={:x}:{}", text.addr, text.len);
    let tests = [(1, "negative", "pass"), (2, "positive", "pass")];
    let e = run_qemu_at(&kernel, real, &loader, &m, &segments, "progress", &tests, &dir, &plugin, &guard, None).unwrap().unwrap_err();
    assert!(e.0.contains("no run-end boundary"), "{e:?}");

    // An absolute import is still not an owned instruction when its numeric
    // value is inside .text. Also check a one-past-end and an unaligned entry.
    for loc in [format!("0x{progress:x}"), format!("0x{:x}", text.addr + 4), format!(".text:0x{:x}", text.len), ".text:1".to_string()] {
        let output = dir.join("boundary.elf");
        let add = format!("monarch_test_boundary={loc},global,function");
        assert!(Command::new(llvm("llvm-objcopy")).arg("--add-symbol").arg(add).arg(&tests_in).arg(&output).status().unwrap().success());
        let modified = FlightElf::parse(&std::fs::read(output).unwrap()).unwrap();
        assert_eq!(modified.text_region(), text);
        let e = map(&modified).unwrap_err();
        assert_eq!(e.code, "inventory-disagreement", "{loc}: {e:?}");
        if loc.starts_with("0x") {
            assert!(e.detail.contains("executable .text"), "{loc}: {e:?}");
        }
    }
}

/// BF-OMCDC-041, 060: a run earns credit only in a qualified configuration,
/// as the plugin measured it in the QEMU process: the QEMU executable, the
/// plugin binary actually loaded, the plugin API, the machine and the CPU.
#[test]
fn only_a_qualified_configuration_is_reconstructed() {
    use butterfly_omcdc::trace::Qualified;
    let Some((dir, plugin)) = setup("qualified") else { return };
    let od = llvm("llvm-objdump");
    let (_, elf) = elf_of("J-front");
    let m = map_elf(&elf, &od, &o0(), "signs.rs", &sign_spec(), &[]).unwrap();
    let image = sample().join("build/copies-J-front.elf");
    let boundary = symbol(&image, "monarch_test_boundary");
    let tests = [(1, "negative", "pass"), (2, "positive", "pass")];
    let run = |name: &str, plugin: &Path, extra: &[String]| run_bound(&image, boundary, extra, &m, &elf.segments(), name, &tests, &dir, plugin, "", None).expect("a trace");
    let good = common::qualified(&plugin);

    // The configuration the run was made in is on the list: its witnesses
    // stand, under both forms, and the verdict names the configuration.
    let bound = run("qualified", &plugin, &[]);
    let header = &bound.trace().header;
    assert_eq!((header.machine.as_str(), header.cpu.as_str(), header.plugin_api), (common::MACHINE, common::CPU, good.plugin_api));
    assert_eq!((&header.qemu_sha256, &header.plugin_sha256), (&good.qemu_sha256, &good.plugin_sha256), "the plugin measured the files that ran");
    let other = Qualified { name: "another board".into(), machine: "raspi3b".into(), ..good.clone() };
    let rec = reconstruct(m.plan(), &bound, &[other.clone(), good.clone()]).unwrap();
    for form in [Form::UniqueCause, Form::Masking] {
        let fv = flight_verdict(&rec, &m, &elf, form).unwrap();
        assert_eq!((fv.proven.clone(), fv.configuration.as_str()), (vec![true], "omcdc tests"), "{form:?}");
    }

    // No list, a list without it, and each part of the identity changed in
    // turn: the same run is refused before any evaluation is formed.
    let refused = |list: &[Qualified]| reconstruct(m.plan(), &bound, list).unwrap_err().0;
    assert!(refused(&[]).contains("no qualified one"));
    assert!(refused(&[other]).contains("no qualified one"));
    let changed = [
        Qualified { options: String::new(), ..good.clone() },
        Qualified { qemu_sha256: "0".repeat(64), ..good.clone() },
        Qualified { plugin_sha256: "0".repeat(64), ..good.clone() },
        Qualified { machine: "virt,gic-version=3".into(), ..good.clone() },
        Qualified { cpu: "cortex-a53".into(), ..good.clone() },
        Qualified { plugin_api: good.plugin_api + 1, ..good.clone() },
    ];
    for q in changed {
        let why = refused(std::slice::from_ref(&q));
        assert!(why.contains("no qualified one") && why.contains(&header.plugin_sha256), "{q:?}: {why}");
    }
    // An entry that identifies nothing is refused as such, whatever ran.
    for q in [Qualified { plugin_sha256: String::new(), ..good.clone() }, Qualified { qemu_sha256: "x".into(), ..good.clone() }, Qualified { plugin_api: 5, ..good.clone() }] {
        assert!(refused(&[good.clone(), q]).contains("is incomplete"));
    }

    // An entry must name the QEMU version it is of.
    assert!(refused(&[Qualified { qemu_version: " ".into(), ..good.clone() }]).contains("is incomplete"));

    // Another CPU model, passed to QEMU itself: the firmware's tests pass,
    // the plugin records what ran, and the run is refused.
    let args = |a: &[&str]| a.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let a53 = run("other-cpu", &plugin, &args(&["-cpu", "cortex-a53"]));
    assert_eq!(a53.trace().header.cpu, "cortex-a53");
    assert!(reconstruct(m.plan(), &a53, std::slice::from_ref(&good)).unwrap_err().0.contains("cpu cortex-a53"));
    // A machine property in the one machine option is recorded with it,
    // and is no approved machine (review of 5127752).
    let gic3 = run("machine-property", &plugin, &args(&["-M", "virt,gic-version=3"]));
    assert_eq!(gic3.trace().header.machine, "virt,gic-version=3");
    assert!(reconstruct(m.plan(), &gic3, std::slice::from_ref(&good)).unwrap_err().0.contains("machine virt,gic-version=3"));
    // QEMU merges the properties of repeated machine options, takes the
    // last `-cpu`, and can be given properties by other options: then the
    // settings in effect are not the two values a trace records. Such a
    // launch is refused by the plugin, and leaves no trace.
    let unestablished: [&[&str]; 5] = [
        &["-M", "virt", "-M", "gic-version=3"],
        &["-M", "virt", "-machine", "gic-version=3"],
        &["-M", "virt", "--machine", "virt"],
        &["-cpu", "cortex-a53", "-cpu", "cortex-a57"],
        &["-global", "virtio-mmio.force-legacy=false"],
    ];
    for (n, extra) in unestablished.iter().enumerate() {
        let none = run_bound(&image, boundary, &args(extra), &m, &elf.segments(), &format!("unestablished-{n}"), &tests, &dir, &plugin, "", None);
        assert!(none.is_none(), "{extra:?} left a trace");
    }

    // Only the options the plugin knows may be given (review of 76574bc:
    // `-usb` turns on the machine's `usb` property with `-M virt` and the
    // same CPU unchanged). Any other option, a device other than the
    // loader, a loader that writes data, a second plugin, or an argument
    // that is no option, is refused at launch and leaves no trace.
    // (The positional argument names a file that exists, so that QEMU
    // would attach it, and it is the plugin that refuses.)
    let disk = dir.join("disk.img");
    std::fs::write(&disk, [0u8; 512]).unwrap();
    // A loader may load a whole ELF file, and nothing else (review of
    // a454349): not a blob at an address, a start at an address, or bytes.
    let blob = format!("loader,file={},addr=0x44000000,force-raw=on", disk.display());
    let file = format!("loader,file={}", image.display());
    let refused_at_launch: [&[&str]; 11] = [
        &["-usb"],
        &["-m", "256M"],
        &["-device", "virtio-rng-device"],
        &["-device", "loader,data=0x1,data-len=4,addr=0x40000000"],
        &["-device", &format!("{file},file={}", image.display())],
        &["-device", &blob],
        &["-device", "loader,addr=0x40080000,cpu-num=0"],
        &["-plugin", plugin.to_str().unwrap()],
        &["-gdb", "tcp::1234"],
        &["-qmp", "stdio"],
        &[disk.to_str().unwrap()],
    ];
    for (n, extra) in refused_at_launch.iter().enumerate() {
        let none = run_bound(&image, boundary, &args(extra), &m, &elf.segments(), &format!("refused-{n}"), &tests, &dir, &plugin, "", None);
        assert!(none.is_none(), "{extra:?} left a trace");
        assert!(LAST_STDERR.with(|e| e.borrow().contains("butterfly-cond-trace: ")), "{extra:?}: refused by QEMU, not by the plugin");
        // A second plugin is refused as such, not for the arguments it
        // lacks (review of cb634ae).
        if extra[0] == "-plugin" {
            assert!(LAST_STDERR.with(|e| e.borrow().contains("more than one QEMU plugin")), "{extra:?}");
        }
    }
    // Without -no-user-config QEMU also reads a default configuration file,
    // which can add devices and write guest memory whatever the command
    // line says (review of a454349): such a launch is refused.
    WITHOUT_NO_USER_CONFIG.with(|w| w.set(true));
    assert!(run_bound(&image, boundary, &[], &m, &elf.segments(), "user-config", &tests, &dir, &plugin, "", None).is_none());
    assert!(LAST_STDERR.with(|e| e.borrow().contains("without -no-user-config")));

    // Every allowed option that can change what the guest sees, or give
    // access to it while it runs, is recorded with its value: a run is told
    // apart from one without it, and matches only an entry that names it.
    // (Review of a454349: a monitor can change the guest mid-run, and each
    // -serial adds a serial port.)
    assert_eq!(bound.trace().header.options, "M;cpu;nodefaults;display:none;monitor:none;serial:none;semihosting");
    for (extra, recorded) in
        [(&["-no-reboot"][..], "no-reboot"), (&["-monitor", "stdio"][..], "monitor:stdio"), (&["-serial", "null"][..], "serial:null"), (&["-serial", "stdio"][..], "serial:stdio")]
    {
        let launched = run(&format!("recorded-{recorded}"), &plugin, &args(extra));
        let options = launched.trace().header.options.clone();
        assert!(options.split(';').any(|o| o == recorded), "{extra:?}: {options}");
        assert_eq!(options, common::options_of(&[launch_args(&args(extra), false), args(extra)].concat()), "{extra:?}");
        assert!(reconstruct(m.plan(), &launched, std::slice::from_ref(&good)).unwrap_err().0.contains("no qualified one"), "{extra:?}");
        assert!(reconstruct(m.plan(), &launched, &[common::qualified_with(&plugin, &options)]).is_ok(), "{extra:?}");
    }
    // QEMU gives repeated options meaning by their order: the first -serial
    // is the first serial port. A record that lost the order would give two
    // assignments one approval (review of a126087), so a recorded option is
    // given at most once, and its value has no `;`. Each such launch is
    // refused at launch, in either order. QEMU opens a serial file before
    // the plugin refuses the launch, so that file is kept in the test's
    // own directory.
    let serial_file = format!("file:{}", dir.join("a;serial:b").display());
    for (n, extra) in [
        &["-serial", "null", "-serial", "stdio"][..],
        &["-serial", "stdio", "-serial", "null"][..],
        &["-monitor", "none", "-monitor", "stdio"][..],
        &["-nographic", "-nographic"][..],
        &["-serial", serial_file.as_str()][..],
    ]
    .iter()
    .enumerate()
    {
        let none = run_bound(&image, boundary, &args(extra), &m, &elf.segments(), &format!("repeated-{n}"), &tests, &dir, &plugin, "", None);
        assert!(none.is_none(), "{extra:?} left a trace");
        assert!(LAST_STDERR.with(|e| e.borrow().contains("more than once") || e.borrow().contains("cannot be recorded")), "{extra:?}");
    }
    // QEMU applies its options in order, and a later one can override a
    // machine property an earlier one set (review of 6961f01): with
    // `-M virt,graphics=on` then `-nographic`, QEMU's machine has graphics
    // off; the other way round, on (`item-p1-graphics.txt`). The record
    // keeps the order, so the two launches never share an approval.
    let on_then_off = args(&["-M", "virt,graphics=on", "-nographic"]);
    let off_then_on = args(&["-nographic", "-M", "virt,graphics=on"]);
    let first = run("graphics-on-then-nographic", &plugin, &on_then_off);
    let second = run("nographic-then-graphics-on", &plugin, &off_then_on);
    let (k1, k2) = (first.trace().header.options.clone(), second.trace().header.options.clone());
    assert_eq!(first.trace().header.machine, second.trace().header.machine);
    assert_ne!(k1, k2, "the two orders must be told apart");
    assert_eq!(k1, common::options_of(&[launch_args(&on_then_off, false), on_then_off.clone()].concat()));
    let approve_first = Qualified { machine: "virt,graphics=on".into(), ..common::qualified_with(&plugin, &k1) };
    assert!(reconstruct(m.plan(), &first, std::slice::from_ref(&approve_first)).is_ok());
    assert!(reconstruct(m.plan(), &second, std::slice::from_ref(&approve_first)).unwrap_err().0.contains("no qualified one"));
    // -display and -nographic both set the display, the later one winning
    // (review of ee1261e): given together they are refused, in either order.
    for (n, extra) in [&["-nographic", "-display", "none"][..], &["-display", "none", "-nographic"][..]].iter().enumerate() {
        assert!(run_bound(&image, boundary, &args(extra), &m, &elf.segments(), &format!("display-{n}"), &tests, &dir, &plugin, "", None).is_none());
        assert!(LAST_STDERR.with(|e| e.borrow().contains("given together")), "{extra:?}");
    }
    // A recorded value is written into the header escaped (review of
    // ee1261e): file names with a quote, a backslash and a tab come back
    // exactly, and stay distinct.
    let mut seen = std::collections::BTreeSet::new();
    for name in ["q\"uote.log", "back\\slash.log", "tab\there.log", "q\\\"uote.log"] {
        let value = format!("file:{}", dir.join(name).display());
        let launched = run(&format!("escaped-{}", seen.len()), &plugin, &args(&["-serial", &value]));
        let options = launched.trace().header.options.clone();
        assert!(options.split(';').any(|o| o == format!("serial:{value}")), "{name:?}: {options:?}");
        assert!(seen.insert(options), "{name:?}: not distinct");
    }
    // The loader takes a whole AArch64 ELF executable and nothing else
    // (review of a126087): not a truncated ELF, and not another format
    // QEMU's loader reads (here, Intel HEX and a raw file).
    let truncated = dir.join("truncated.elf");
    let whole = std::fs::read(&image).unwrap();
    std::fs::write(&truncated, &whole[..whole.len() / 2]).unwrap();
    let hex = dir.join("image.hex");
    std::fs::write(&hex, ":0400000000000000FC\n:00000001FF\n").unwrap();
    // An ELF whose sections and section headers are all in place but one
    // section's bytes run past the end of the file (review of ee1261e).
    let (h_path, h_bytes) = (sample().join("build/copies-H.elf"), std::fs::read(sample().join("build/copies-H.elf")).unwrap());
    // Section headers that the check could not read in full (review of
    // 6961f01): the extended numbering (a count of 0 with a table present,
    // or a string-table index of 0xffff), and a count or index without a
    // table. A genuinely sectionless ELF (offset, count and index all 0)
    // stays valid, below.
    let patched = |name: &str, edits: &[(usize, &[u8])]| {
        let mut b = h_bytes.clone();
        for (at, bytes) in edits {
            b[*at..*at + bytes.len()].copy_from_slice(bytes);
        }
        let path = dir.join(name);
        std::fs::write(&path, b).unwrap();
        path
    };
    let extended_count = patched("extended-count.elf", &[(60, &[0, 0])]);
    let extended_index = patched("extended-index.elf", &[(62, &[0xff, 0xff])]);
    let count_without_table = patched("count-without-table.elf", &[(40, &[0; 8])]);
    let sectionless = patched("sectionless.elf", &[(40, &[0; 8]), (60, &[0, 0]), (62, &[0, 0])]);
    // An ordinary section count is below 0xff00 (review of 1fdf9b0): a
    // table of 0xfeff empty sections loads; a full table of 0xff00, whose
    // count the ELF ABI would have in extended numbering, is refused.
    let with_table = |name: &str, count: u16| {
        let mut b = h_bytes.clone();
        while b.len() % 8 != 0 {
            b.push(0);
        }
        let shoff = b.len() as u64;
        b.resize(b.len() + usize::from(count) * 64, 0);
        b[40..48].copy_from_slice(&shoff.to_le_bytes());
        b[58..60].copy_from_slice(&64u16.to_le_bytes());
        b[60..62].copy_from_slice(&count.to_le_bytes());
        b[62..64].copy_from_slice(&0u16.to_le_bytes());
        let path = dir.join(name);
        std::fs::write(&path, b).unwrap();
        path
    };
    let largest_count = with_table("count-feff.elf", 0xfeff);
    let reserved_count = with_table("count-ff00.elf", 0xff00);
    let short_section = dir.join("short-section.elf");
    {
        let mut b = h_bytes.clone();
        let le = |b: &[u8], at: usize, n: usize| (0..n).fold(0u64, |v, i| v | u64::from(b[at + i]) << (8 * i));
        let (shoff, shnum) = (le(&b, 40, 8) as usize, le(&b, 60, 2) as usize);
        // The last section with file bytes (a debug section): its size made
        // to reach past the end of the file.
        let last = (0..shnum).rev().find(|i| le(&b, shoff + i * 64 + 4, 4) != 8 && le(&b, shoff + i * 64 + 32, 8) != 0).unwrap();
        let at = shoff + last * 64 + 32;
        let size = (b.len() as u64).to_le_bytes();
        b[at..at + 8].copy_from_slice(&size);
        std::fs::write(&short_section, b).unwrap();
    }
    for (what, path) in [
        ("truncated ELF", &truncated),
        ("Intel HEX", &hex),
        ("raw", &disk),
        ("a section past the end", &short_section),
        ("extended count", &extended_count),
        ("extended index", &extended_index),
        ("count without table", &count_without_table),
        ("count 0xff00", &reserved_count),
    ] {
        let extra = args(&["-device", &format!("loader,file={}", path.display())]);
        assert!(run_bound(&image, boundary, &extra, &m, &elf.segments(), &format!("loader-{what}"), &tests, &dir, &plugin, "", None).is_none(), "{what}");
        assert!(LAST_STDERR.with(|e| e.borrow().contains("whole AArch64 ELF")), "{what}");
    }
    // A whole ELF loads, stripped or not (a stripped image has no section
    // headers; .bss occupies no file bytes): the launch runs, and the
    // loader is recorded with the file's digest.
    let stripped = dir.join("stripped.elf");
    assert!(Command::new(llvm("llvm-objcopy")).arg("--strip-all").arg(&h_path).arg(&stripped).status().unwrap().success());
    for (what, path) in [("ELF", &h_path), ("stripped ELF", &stripped), ("sectionless ELF", &sectionless), ("0xfeff sections", &largest_count)] {
        let launched = run(&format!("loader-ok-{what}"), &plugin, &args(&["-device", &format!("loader,file={}", path.display())]));
        let digest = sha256_hex(&std::fs::read(path).unwrap());
        assert!(launched.trace().header.options.contains(&format!("loader:file=sha256:{digest}")), "{what}");
    }
    // The machine property of the review of 76574bc, set in -M: QEMU reads
    // it as usb = true; the recorded machine is no approved machine.
    let usb = run("usb-on", &plugin, &args(&["-M", "virt,usb=on"]));
    assert_eq!(usb.trace().header.machine, "virt,usb=on");
    assert!(reconstruct(m.plan(), &usb, std::slice::from_ref(&good)).unwrap_err().0.contains("machine virt,usb=on"));
    // QEMU's own log is not part of it.
    let host = run("host-side", &plugin, &args(&["-d", "guest_errors", "-D", dir.join("q.log").to_str().unwrap()]));
    assert_eq!(host.trace().header.options, bound.trace().header.options);
    assert!(reconstruct(m.plan(), &host, std::slice::from_ref(&good)).is_ok());

    // Another plugin: the same source with one more constant. Its code as
    // loaded differs, so the run is refused though it behaves the same.
    let source = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("plugin/butterfly_cond_trace.c")).unwrap();
    let variant_src = dir.join("variant.c");
    std::fs::write(&variant_src, format!("{source}\nQEMU_PLUGIN_EXPORT const char butterfly_variant[] = \"another build\";\n")).unwrap();
    let variant = build_plugin_from(&variant_src, &dir.join(format!("variant.{}", plugin.extension().unwrap().to_str().unwrap())));
    let other_plugin = run("other-plugin", &variant, &[]);
    assert_ne!(other_plugin.trace().header.plugin_sha256, good.plugin_sha256);
    assert!(reconstruct(m.plan(), &other_plugin, std::slice::from_ref(&good)).unwrap_err().0.contains("no qualified one"));
    assert!(reconstruct(m.plan(), &other_plugin, &[common::qualified(&variant)]).is_ok());

    // The identity is of the code loaded, not of the file at its path.
    // Bytes added to the file outside its code leave the identity alone.
    let padded = dir.join(format!("padded.{}", plugin.extension().unwrap().to_str().unwrap()));
    let mut bytes = std::fs::read(&plugin).unwrap();
    bytes.push(0);
    std::fs::write(&padded, bytes).unwrap();
    assert_eq!(run("padded-plugin", &padded, &[]).trace().header.plugin_sha256, good.plugin_sha256);
    // And a file replaced after the plugin was loaded changes nothing:
    // QEMU starts stopped with the approved plugin loaded, the file at
    // its path becomes the variant, and only then does the CPU run. The
    // trace names the plugin that ran.
    let swapped = dir.join(format!("swapped.{}", plugin.extension().unwrap().to_str().unwrap()));
    std::fs::copy(&plugin, &swapped).unwrap();
    let (from, to) = (variant.clone(), swapped.clone());
    WHILE_PAUSED.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move || {
            let staged = to.with_extension("staged");
            std::fs::copy(&from, &staged).unwrap();
            std::fs::rename(&staged, &to).unwrap();
        }))
    });
    let after = run("swapped-plugin", &swapped, &[]);
    assert_eq!(butterfly_omcdc::trace::loaded_code_sha256(&swapped).unwrap(), common::qualified(&variant).plugin_sha256, "the file at the path is the variant now");
    assert_eq!(after.trace().header.plugin_sha256, good.plugin_sha256, "the trace names the plugin that was loaded");
    // (This launch has a monitor and starts stopped, which its entry names.)
    let paused = common::qualified_with(&plugin, &common::options_of(&launch_args(&[], true)));
    assert!(reconstruct(m.plan(), &after, &[paused]).is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The declaration path alone (review of 8c0fbef, A8.6). In
/// `files-decl_relied` the cold function's declaration is unreadable and its
/// first instruction is a `nop` on line 0; the rest of its code is placed in
/// library.rs. Without an exclusion the inventory is refused for the
/// declaration. An exclusion of just that `nop` covers only inert code, so
/// the instruction path never consults it; only the declaration path does,
/// and the decision's credit becomes conditional. `files-decl_inert` is the
/// same code with a readable declaration naming library.rs: no exclusion is
/// needed there (nor admissible: the nop's source is established) and the
/// decision is proven.
#[test]
fn an_exclusion_relied_on_only_for_an_unreadable_declaration_stays_conditional() {
    let Some((dir, plugin)) = setup("decl-relied") else { return };
    let source = "/fixture/signs.rs";
    let objdump = llvm("llvm-objdump");
    let nop_exclusion = |elf: &FlightElf| {
        let cold = elf.function("sign_cold").unwrap().unwrap();
        let first = elf.decode(&objdump).unwrap().functions.into_iter().find(|f| f.symbol == "sign_cold").unwrap().insns[0].clone();
        assert_eq!((first.addr, first.mnem.as_str()), (cold, "nop"), "the fixture's cold function starts with a nop");
        assert_eq!(elf.line_of(cold).map(|p| p.line), Some(0), "on line 0");
        Exclusion {
            addr: cold,
            len: 4,
            sha256: elf.code_digest(cold, 4).unwrap(),
            reason: "start-up padding of a library function without a readable declaration".into(),
            evidence: "REVIEW-0086".into(),
            author: "an author".into(),
            reviewer: "a reviewer".into(),
            date: "2026-12-03".into(),
        }
    };
    let tests = [(1, "negative", "pass"), (2, "positive", "pass")];

    // The unreadable declaration: refused without the exclusion, for it.
    let (_, elf) = elf_of("files-decl_relied");
    let cold = elf.function("sign_cold").unwrap().unwrap();
    assert!(elf.instances().iter().any(|i| i.contains(cold) && i.file.is_empty()), "its declaration is unreadable");
    let e = map_elf(&elf, &objdump, &o0(), source, &sign_spec(), &[]).unwrap_err();
    assert_eq!(e.code, "inventory-incomplete", "{e:?}");
    assert!(e.detail.contains("does not say which source function"), "the declaration path refuses it: {e:?}");
    // With the exclusion of the nop: mapped, and the exclusion relied on.
    let ex = nop_exclusion(&elf);
    let m = map_elf(&elf, &objdump, &o0(), source, &sign_spec(), std::slice::from_ref(&ex)).unwrap();
    assert_eq!(m.relied_on(), std::slice::from_ref(&ex));
    assert_eq!(m.plan().copies[m.decision()].iter().map(|c| m.symbol_of(c)).collect::<Vec<_>>(), vec![Some("sign_hot")]);
    let r = run_image("files-decl_relied", &elf, &m, true, "files-decl_relied", &tests, &dir, &plugin);
    for form in [Form::UniqueCause, Form::Masking] {
        let v = flight_verdict(&r, &m, &elf, form).unwrap();
        // Witnessed, yet conditional: zero deciding credit.
        assert_eq!((v.proven.clone(), v.proven_if_accepted.clone()), (vec![false], vec![true]), "{form:?}: {v:?}");
        assert_eq!(v.exclusions, vec![ex.clone()]);
    }

    // The control: a readable declaration; the same code and exclusion.
    let (_, elf) = elf_of("files-decl_inert");
    let cold = elf.function("sign_cold").unwrap().unwrap();
    assert!(elf.instances().iter().any(|i| i.contains(cold) && i.file == "/fixture/library.rs"));
    // Its unit names only library.rs, so the nop's line 0 is established as
    // not the decision's source: no exclusion of it is admissible, and none
    // is needed.
    let ex = nop_exclusion(&elf);
    let e = map_elf(&elf, &objdump, &o0(), source, &sign_spec(), std::slice::from_ref(&ex)).unwrap_err();
    assert_eq!(e.code, "justification-invalid", "{e:?}");
    let m = map_elf(&elf, &objdump, &o0(), source, &sign_spec(), &[]).unwrap();
    assert!(m.relied_on().is_empty());
    let r = run_image("files-decl_inert", &elf, &m, true, "files-decl_inert", &tests, &dir, &plugin);
    for form in [Form::UniqueCause, Form::Masking] {
        let v = flight_verdict(&r, &m, &elf, form).unwrap();
        assert_eq!(v.proven, vec![true], "{form:?}: {v:?}");
        assert!(v.exclusions.is_empty());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A real capture conflict between two declared decisions (review of
/// 8c0fbef, A3.4): image K's `conflict`, where `x < 0`'s false outcome
/// block is `y < 0`'s `tbnz w1` (see src/conflict.rs).
#[test]
fn two_decisions_needing_different_captures_at_one_address() {
    use butterfly_omcdc::campaign::{CampaignMapping, Declared, Outcome};
    if setup("capture-conflict").is_none() {
        return;
    }
    let objdump = llvm("llvm-objdump");
    let (_, elf) = elf_of("K");
    let at = elf.function("conflict").unwrap().unwrap();
    let spec =
        |copy: &str, line: u32, reg_ty: IntTy| DecisionSpec { copy: copy.into(), text: "a".into(), conds: vec![CondSpec { line, cols: (4, 8), ty: reg_ty, rel: Rel::Lt, k: 0 }] };
    let x = Declared { file: "conflict.rs".into(), spec: spec("conflict#x", 10, IntTy::I32) };
    let y = Declared { file: "conflict.rs".into(), spec: spec("conflict#y", 11, IntTy::I32) };
    // Each maps on its own: the conflict is only in the merge.
    let alone = |d: &Declared| butterfly_omcdc::map::map_elf(&elf, &objdump, &o0(), &d.file, &d.spec, &[]);
    let (mx, my) = (alone(&x).unwrap(), alone(&y).unwrap());
    let point = at + 8; // cmp w1, #0
    assert_eq!(my.plan().capture.get(&point), Some(&1), "y < 0 captures x1 at its compare: {:?}", my.plan().capture);
    assert!(mx.plan().traced().contains(&point) && !mx.plan().capture.contains_key(&point), "x < 0's false outcome traces it with no register");
    // Merged in id order whatever the declaration order: x first, y refused.
    for declared in [vec![x.clone(), y.clone()], vec![y.clone(), x.clone()]] {
        let c = CampaignMapping::map(&elf, &objdump, &o0(), &declared, &[]).unwrap();
        let got: Vec<(&str, usize, Option<&str>)> = c
            .decisions()
            .map(|(id, n, o)| {
                (
                    id,
                    n,
                    match o {
                        Outcome::Mapped(_) => None,
                        Outcome::Refused(r) => Some(r.code),
                    },
                )
            })
            .collect();
        assert_eq!(got, vec![("conflict#x", 1, None), ("conflict#y", 1, Some("capture-conflict"))]);
        let Outcome::Refused(r) = c.decisions().nth(1).unwrap().2 else { unreachable!() };
        assert!(r.detail.contains(&format!("{point:#x} captures x0 in one plan and x1 in the other")), "{r:?}");
        // The accepted plan is x's own: its captures, image and copies.
        assert_eq!(c.plan().digest(), mx.plan().digest());
        assert!(!c.plan().capture.contains_key(&point));
        assert!(c.mapping("conflict#y").is_none());
    }
    // In the other id order, y is accepted and x refused.
    let x2 = Declared { spec: DecisionSpec { copy: "conflict#z".into(), ..x.spec.clone() }, ..x.clone() };
    let c = CampaignMapping::map(&elf, &objdump, &o0(), &[x2, y.clone()], &[]).unwrap();
    let codes: Vec<Option<&str>> = c.decisions().map(|(_, _, o)| if let Outcome::Refused(r) = o { Some(r.code) } else { None }).collect();
    assert_eq!(codes, vec![None, Some("capture-conflict")], "conflict#y, then conflict#z");
    assert_eq!(c.plan().capture.get(&point), Some(&1));
}

// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! An unlinked ELF object (`.o`) that the object-code analyses would read
//! wrong is refused, saying why and what to pass instead (review of
//! 30e4bed). Until an object is linked each of its sections starts at
//! address 0: code in more than one section shared addresses, and an
//! instruction of a function never run took a covered line of another. A
//! 64-bit PowerPC ELFv1 function symbol names a descriptor in `.opd`, whose
//! address was read as other code. And a line-table relocation that is not
//! applied -- RISC-V's and LoongArch's linker relaxation -- moved every later
//! row onto other instructions.
//!
//! The objects are committed, built by `tests/data/unlinked_elf/build.sh` from
//! the sources beside them, so the suite runs on any host without a cross
//! compiler. Every refusal comes before llvm-objdump is looked for.

use butterfly_ingest::objectcode::{self, Binary};
use std::path::PathBuf;

fn object(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/unlinked_elf").join(name)
}

fn load(name: &str) -> anyhow::Result<Binary> {
    objectcode::load(&object(name), None, &butterfly_model::limits::Limits::from_env())
}

/// The refusal of the object `name`, which must not be analysed.
fn refusal(name: &str) -> String {
    match load(name) {
        Ok(_) => panic!("{name} was analysed; it must be refused"),
        Err(e) => format!("{e:#}"),
    }
}

/// A control: `name` is not refused. Where the llvm-objdump found here has
/// no disassembler for the target it still fails to load, for that reason,
/// which is not this suite's business; never for being unlinked.
fn not_refused(name: &str) -> Option<Binary> {
    match load(name) {
        Ok(bin) => Some(bin),
        Err(e) => {
            let e = format!("{e:#}");
            assert!(!e.contains("unlinked"), "{name} is refused: {e}");
            None
        }
    }
}

/// The line of the row that covers `addr`: the last row at or before it, in
/// the sequence that holds it.
fn line_at(bin: &Binary, addr: u64) -> Option<u32> {
    let i = bin.line_rows.partition_point(|r| r.address <= addr);
    bin.line_rows[..i].last().filter(|r| !r.end_sequence).map(|r| r.line)
}

#[test]
fn code_in_more_than_one_section_is_refused() {
    // -ffunction-sections: a() and b() each in a section of its own, and the
    // usual .text left empty, which is not counted.
    let e = refusal("x86_64-sections.o");
    assert!(e.contains("x86_64-sections.o is an unlinked object with 2 code sections (.text.a, .text.b)."), "{e}");
    assert!(e.contains("each section's code starts at address 0"), "{e}");
    assert!(e.contains("Link it, with its test harness or into the image, and pass that binary"), "{e}");
    assert!(e.contains("no -ffunction-sections"), "{e}");
    // C++ with no flags at all: the inline function h() is in a section of
    // its own, a COMDAT group.
    let e = refusal("aarch64-inline.o");
    assert!(e.contains("aarch64-inline.o is an unlinked object with 2 code sections (.text, .text._Z1hi)."), "{e}");
    assert!(e.contains("a C++ inline function or template emitted out of line takes a section of its own"), "{e}");
}

#[test]
fn code_in_one_section_is_analysed_on_its_own_lines() {
    // The same source as x86_64-sections.o, compiled with its code in one
    // section: a() is lines 3-7 and b() lines 8-11.
    let Some(bin) = not_refused("x86_64.o") else {
        butterfly_testsupport::fixture_missing("an llvm-objdump that disassembles x86_64");
        return;
    };
    for (name, lines) in [("a", 3..=7), ("b", 8..=11)] {
        let s = bin.symbols.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("no symbol {name}"));
        let instrs: Vec<u64> = bin.instrs.iter().map(|i| i.addr).filter(|a| (s.address..s.address + s.size).contains(a)).collect();
        assert!(!instrs.is_empty(), "{name} has no instructions");
        for a in instrs {
            let line = line_at(&bin, a);
            assert!(line.is_some_and(|l| lines.contains(&l)), "{name}'s instruction at {a:#x} is on line {line:?}, not {lines:?}");
        }
    }
}

#[test]
fn line_tables_with_relocations_not_applied_are_refused() {
    use object::elf::{R_LARCH_ADD16, R_LARCH_SUB16, R_RISCV_ADD16, R_RISCV_SUB16};
    // RISC-V with linker relaxation, clang's default there: every row after
    // the call advances by an ADD16/SUB16 pair, four of each.
    let e = refusal("riscv64-relax.o");
    assert!(e.contains("riscv64-relax.o is an unlinked object whose line tables hold 8 relocation(s) of a kind not applied here"), "{e}");
    assert!(e.contains(&format!("(ELF type {R_RISCV_ADD16} in .debug_line, ELF type {R_RISCV_SUB16} in .debug_line)")), "{e}");
    assert!(e.contains("Link it and pass that binary; or compile it with -mno-relax"), "{e}");
    let e = refusal("loongarch64-relax.o");
    assert!(e.contains(&format!("(ELF type {R_LARCH_ADD16} in .debug_line, ELF type {R_LARCH_SUB16} in .debug_line)")), "{e}");
    assert!(e.contains("-mno-relax"), "{e}");
    // The same source with -mno-relax: every line-table relocation is one
    // that is applied.
    not_refused("riscv64-norelax.o");
    // A target whose relocations are not known here (Lanai): none in its
    // line tables is applied, the file names' among them, and there is no
    // relaxation to turn off. It read `unknown`, with the producer's name
    // taken for a file (review of 30e4bed).
    let e = refusal("lanai.o");
    assert!(e.contains("lanai.o is an unlinked object whose line tables hold"), "{e}");
    assert!(e.contains("Link it and pass that binary") && !e.contains("-mno-relax"), "{e}");
}

#[test]
fn ppc64_elfv1_function_descriptors_are_refused() {
    let e = refusal("ppc64-elfv1.o");
    assert!(e.contains("ppc64-elfv1.o is an unlinked 64-bit PowerPC ELFv1 object. Its function symbols (a, b) name each function's descriptor in .opd, not its code"), "{e}");
    assert!(e.contains("ELFv1 descriptors are not followed"), "{e}");
    // ELFv2, little-endian: the symbols are the code's.
    not_refused("ppc64le.o");
}

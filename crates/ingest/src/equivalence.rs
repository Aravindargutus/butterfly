// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Build equivalence of an analysis build and Butterfly's coverage build
//! (BF-SETUP-010, -023, -047; Module 03, cases B05, B06 and B07).
//!
//! Coverage measured on the instrumented coverage build is transferred to
//! the engineer's analysis executable -- projected onto its object code --
//! only when a chain of artifact-bound facts holds, each from bytes, never
//! from what a build folder says now:
//!
//! 1. **The analysis executable is the reference build's program.**
//!    `butterfly prepare` builds the analysis build's settings again,
//!    uninstrumented, in a reference build of its own. The analysis
//!    executable's loaded sections (every allocated section: its name,
//!    address, size and bytes) and entry point must equal the reference
//!    executable's. A build folder reconfigured without being rebuilt, a
//!    header changed since it was built, another compiler: each shows here,
//!    whatever its files say now.
//! 2. **The reference and coverage builds made the same program apart from
//!    the instrumentation.** Both were built in full by `prepare` under
//!    Butterfly's compiler and linker launchers, which recorded each step
//!    as it ran ([`Steps`]): its arguments, every input it read with its
//!    SHA-256 at that moment, and its output's SHA-256. The two records are
//!    compared step by step: the same objects compiled with the same
//!    arguments (once [`INSTRUMENTATION`] is removed from the coverage
//!    build's, and each build's folder is written `<build>` in the
//!    arguments that name a path, and nowhere else: a `-D` value is
//!    compared byte for byte), reading the same inputs with the same bytes;
//!    and every link with the same arguments and inputs: the objects it
//!    links are the ones recorded as compiled, an archive the project built
//!    holds the recorded objects, and any other input has the same bytes in
//!    both.
//! 3. **The records are the run's.** `butterfly collect` copies both records
//!    and the reference executable into the run, where its closure digest
//!    covers them, and the coverage executable the tests ran is the output
//!    of the coverage record's link. Nothing read here can be changed after
//!    the run without the run being refused.
//!
//! A difference is a mismatch. What the records cannot show (a step not
//! recorded, an input that could not be read or resolved, an argument that
//! names a build folder where this version does not relocate it, a shared
//! library the project builds, a generator other than Unix Makefiles) is
//! proof unavailable. Either way the coverage stays on the coverage build's
//! object code.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The arguments the coverage build may add, and nothing else.
pub const INSTRUMENTATION: [&str; 2] = ["-fprofile-instr-generate", "-fcoverage-mapping"];

/// Whether an executable carries LLVM's coverage instrumentation: the
/// profile counters and the coverage mapping its compiler writes into it;
/// `None` if it is not an executable this reads.
pub fn instrumented_executable(bytes: &[u8]) -> Option<bool> {
    use object::{Object, ObjectSection};
    let file = object::File::parse(bytes).ok()?;
    let has = |n: &str| file.sections().any(|s| s.name().is_ok_and(|x| x.trim_start_matches('.').trim_start_matches("__").starts_with(n)));
    Some(has("llvm_prf_cnts") && has("llvm_covmap"))
}

/// What a step lacks of what makes it measured: of the coverage options it
/// must carry, those not in effect (an option counts when it is given and
/// no `-fno-` form follows it: a source's own COMPILE_OPTIONS come after the
/// cached flags); and for a compile, whatever its arguments say, what its
/// object shows (review of 52dc4e1, P1 B; review of f687ced, P1 B):
///
/// - a unit with no code, compiled without the coverage options (no
///   executable bytes, no function), needs nothing more: positive evidence;
/// - a unit with code needs coverage records in its object, and a profile
///   counter for every function it defines: a function left out (by
///   `no_profile_instrument_function`, a profile list, another option) is
///   not measured, and this version supports no exclusion;
/// - a record that does not say which it is, is not measured.
pub fn missing_instrumentation(step: &Step) -> Vec<String> {
    let want: &[&'static str] = if step.kind == "compile" { &INSTRUMENTATION } else { &INSTRUMENTATION[..1] };
    let last = |p: &dyn Fn(&str) -> bool| step.argv.iter().rposition(|a| p(a));
    let mut missing: Vec<String> = want
        .iter()
        .copied()
        .filter(|f| {
            let on = last(&|a: &str| a == *f || a.starts_with(&format!("{f}=")));
            let off = last(&|a: &str| a == format!("-fno-{}", &f[2..]));
            !matches!((on, off), (Some(on), off) if off.is_none_or(|off| off < on))
        })
        .map(String::from)
        .collect();
    if step.kind == "compile" && missing.is_empty() {
        match step.has_code {
            Some(false) => {}
            Some(true) => {
                if step.coverage_mapped != Some(true) {
                    missing.push("coverage records in its object".into());
                }
                if !step.unmeasured_functions.is_empty() {
                    missing.push(format!("measurement of {}, left out of it", step.unmeasured_functions.join(", ")));
                }
            }
            // a step already unresolved (a precompiled header) is withheld
            // at ingest by that, with its own reason (review of 72971a3, P2 C)
            None if !step.unresolved.is_empty() => {}
            None => missing.push("a record of whether its object has code".into()),
        }
    }
    missing
}

/// Whether an object file has code: an executable section with bytes, or a
/// function defined. Read from the object compiled without the coverage
/// options, which add a function of their own.
pub fn has_code(bytes: &[u8]) -> Result<bool, String> {
    use object::{Object, ObjectSection, SectionKind};
    let file = object::File::parse(bytes).map_err(|e| format!("it is not an object file this reads ({e})"))?;
    Ok(file.sections().any(|s| (s.kind() == SectionKind::Text || executable(&s)) && s.size() > 0) || code_symbols(&file).iter().any(|s| s.class != Class::Label))
}

/// The names of the symbols an object defines in its code that may be
/// functions, as the object writes them: what the same compile without the
/// coverage options defines, to tell the instrumentation's own code from the
/// program's.
pub fn code_names(bytes: &[u8]) -> Result<Vec<String>, String> {
    let file = object::File::parse(bytes).map_err(|e| format!("it is not an object file this reads ({e})"))?;
    Ok(code_symbols(&file).into_iter().filter(|s| s.class != Class::Label).map(|s| s.name).collect())
}

/// What a symbol defined in an object's code is, by the format's own
/// description of it, never by its spelling alone (review of 72971a3, P1 B;
/// review of d43d765, 03-B).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    /// A function: on ELF a `STT_FUNC` (or `STT_GNU_IFUNC`); on Mach-O, where
    /// a symbol's kind is its section's, an external or private-external
    /// code symbol, or a local one with the C prefix `_`.
    Function,
    /// The assembler's own: an ELF mapping symbol (`$x`, `$d`, `$t`, `$a`,
    /// optionally `.<suffix>`: local, without a type); a Mach-O `ltmp<N>` at
    /// the start of its section.
    Label,
    /// Another local Mach-O code symbol: measured if it alone owns a
    /// counter, otherwise not known to be a function.
    Unidentified,
    /// Any other symbol in code (an ELF symbol in code without a type that
    /// is not a mapping symbol, such as a top-level assembler label).
    Unexplained,
}

/// A symbol defined in an object's code, kept as the object writes it.
#[derive(Debug, Clone)]
struct CodeSymbol {
    name: String,
    section: object::SectionIndex,
    address: u64,
    local: bool,
    weak: bool,
    class: Class,
}

fn code_symbols(file: &object::File) -> Vec<CodeSymbol> {
    use object::{Object, ObjectSection, ObjectSymbol, SectionKind, SymbolKind, SymbolScope};
    let macho = matches!(file.format(), object::BinaryFormat::MachO);
    let mut out = Vec::new();
    for s in file.symbols() {
        let Some(i) = s.section_index() else { continue };
        let Ok(section) = file.section_by_index(i) else { continue };
        // code is any section of instructions, not only the main one: a C++
        // global's initialiser (Mach-O `__StaticInit`), a function placed in
        // a section of its own
        if !(section.kind() == SectionKind::Text || executable(&section)) || matches!(s.kind(), SymbolKind::Section | SymbolKind::File) {
            continue;
        }
        let name = s.name().unwrap_or_default().to_string();
        let local = matches!(s.scope(), SymbolScope::Compilation | SymbolScope::Unknown);
        let class = if macho {
            let label = name.strip_prefix("ltmp").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) && s.address() == section.address();
            match () {
                _ if !local => Class::Function,
                _ if name.starts_with('_') => Class::Function,
                _ if label => Class::Label,
                _ => Class::Unidentified,
            }
        } else {
            let mapping = {
                let base = name.split('.').next().unwrap_or_default();
                ["$x", "$d", "$t", "$a"].contains(&base) && (name == base || name.len() > base.len() + 1)
            };
            match s.kind() {
                SymbolKind::Text => Class::Function,
                SymbolKind::Unknown if local && mapping => Class::Label,
                _ => Class::Unexplained,
            }
        };
        out.push(CodeSymbol { name, section: i, address: s.address(), local, weak: s.is_weak(), class });
    }
    out
}

/// Whether a section holds instructions, by its flags: Mach-O's
/// `S_ATTR_PURE_INSTRUCTIONS` or `S_ATTR_SOME_INSTRUCTIONS`, ELF's
/// `SHF_EXECINSTR`.
fn executable(section: &object::Section) -> bool {
    use object::{ObjectSection, SectionFlags};
    match section.flags() {
        SectionFlags::MachO { flags } => flags & (object::macho::S_ATTR_PURE_INSTRUCTIONS | object::macho::S_ATTR_SOME_INSTRUCTIONS) != 0,
        SectionFlags::Elf { sh_flags } => sh_flags & u64::from(object::elf::SHF_EXECINSTR) != 0,
        _ => false,
    }
}

/// The profile names a symbol may be the owner of: on ELF its name; on
/// Mach-O its name without the C prefix `_`, or as written (an explicit
/// assembler name has no prefix).
fn may_own(macho: bool, s: &CodeSymbol, profile: &str) -> bool {
    let mut names = vec![s.name.as_str()];
    if macho {
        names.extend(s.name.strip_prefix('_'));
    }
    names.iter().any(|n| {
        // a function local to its unit is named `<source>:<name>` (or `;`)
        profile == *n || (s.local && profile.strip_suffix(n).is_some_and(|p| p.len() > 1 && (p.ends_with(':') || p.ends_with(';'))))
    })
}

/// A function's name as the compiler gave it: on Mach-O without the C
/// prefix `_`.
fn shown(macho: bool, s: &CodeSymbol) -> String {
    if macho && s.class == Class::Function {
        s.name.strip_prefix('_').unwrap_or(&s.name).to_string()
    } else {
        s.name.clone()
    }
}

/// Every name a C++ constructor or destructor entry point (`C1`, `C3`, `D1`,
/// `D0`, followed by `E`, `I` or an ABI tag `B`) would have as its base
/// variant (`C2`, `D2`), whatever its form: only an exact name with a
/// counter is ever matched against these.
fn forwarded_bases(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    if !name.starts_with("_Z") {
        return out;
    }
    for (code, base) in [("C1", "C2"), ("C3", "C2"), ("D1", "D2"), ("D0", "D2")] {
        for (k, _) in name.match_indices(code) {
            if matches!(name.as_bytes().get(k + 2), Some(b'E' | b'I' | b'B')) {
                out.push(format!("{}{base}{}", &name[..k], &name[k + 2..]));
            }
        }
    }
    out
}

/// For a C++ constructor or destructor entry point other than the base one
/// (Itanium `C1`, `C3`; `D1`, `D0`), the base one's name: Clang instruments
/// only the base variant when the others forward to it, so the entry point
/// is measured through it (review of 72971a3, P2 D). Read only from a plain
/// nested name -- `_ZN`, qualifiers, `St`, length-prefixed names, the code,
/// `E`; any other form (a template, an inheriting constructor) is `None`.
fn base_variant(name: &str) -> Option<String> {
    let rest = name.strip_prefix("_ZN")?;
    let b = rest.as_bytes();
    let mut i = 0;
    while i < b.len() && b"rVKRO".contains(&b[i]) {
        i += 1;
    }
    if rest[i..].starts_with("St") {
        i += 2;
    }
    let mut names = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        let len: usize = rest[start..i].parse().ok()?;
        i = i.checked_add(len).filter(|e| *e <= b.len())?;
        names += 1;
    }
    if names == 0 {
        return None;
    }
    let code = &rest[i..];
    [("C1", "C2"), ("C3", "C2"), ("D1", "D2"), ("D0", "D2")]
        .iter()
        .find(|(from, _)| code.starts_with(from) && code[2..].starts_with('E'))
        .map(|(_, to)| format!("_ZN{}{}{}", &rest[..i], to, &code[2..]))
}

/// A profile name an object gives counters, and whether every function that
/// may own it is a weak definition (a C++ inline function or template, which
/// every unit using it defines alike and the linker keeps once).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileName {
    pub name: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shared: bool,
}

/// What a unit compiled with the coverage options measures.
#[derive(Debug, Clone, Default)]
pub struct Measured {
    /// Whether its object carries coverage records.
    pub mapped: bool,
    /// The functions it defines that have no profile counter: left out of
    /// measurement by an attribute, a profile list or another option.
    pub unmeasured: Vec<String>,
    /// What it defines whose measurement is not shown, each with why: a
    /// counter two of its functions may own, a C++ entry point or a helper
    /// of the compiler's with no counter, a symbol in its code not known to
    /// be a function, code only the coverage options' compile defines.
    pub unaccounted: Vec<String>,
    /// The profile names it gives counters.
    pub names: Vec<ProfileName>,
}

/// For a unit compiled with the coverage options, what it measures, each
/// function it defines on its own (review of d43d765, 03-B):
///
/// - a function that alone may own a profile counter is measured; so is an
///   alias of one (the same address in the same section), and a C++
///   constructor or destructor entry point whose base variant is;
/// - a counter two distinct functions may own (on Mach-O `_sensor` and an
///   explicit assembler name `sensor`) shows neither measured: both are
///   unaccounted;
/// - a function with no counter is left out of measurement, unless it is a
///   C++ entry point this version cannot account for (a thunk, a constructor
///   of a template) or a helper with a name reserved to the implementation
///   (a C++ initialiser of a global, `__clang_call_terminate`), which Clang
///   does not instrument: those are unaccounted;
/// - code only the coverage options' compile defines is theirs (the profile
///   runtime's hook) only when it refers to nothing but the profile
///   runtime; otherwise it is unaccounted, as is a symbol in code not known
///   to be a function.
///
/// `named` is the same compile made with the profile names uncompressed
/// (`-mllvm -enable-name-compression=false`), whose `__llvm_prf_names` lists
/// every function given counters. `system` is that compile made with
/// `-mllvm -system-headers-coverage` too: Clang gives a function from a
/// system header no counter, and one that has a counter only there (or a
/// constructor entry point whose base variant does) is the system's, not
/// one left out. `shadow` is [`code_names`] of the same compile without the
/// coverage options.
pub fn measurement(object: &[u8], named: &[u8], system: &[u8], shadow: &[String]) -> Result<Measured, String> {
    use object::{Object, ObjectSection};
    let file = object::File::parse(object).map_err(|e| format!("it is not an object file this reads ({e})"))?;
    let macho = matches!(file.format(), object::BinaryFormat::MachO);
    let mapped = file.sections().any(|s| s.name().is_ok_and(|n| n.contains("llvm_covfun") || n.contains("lcovfun")) && s.size() > 0);
    let names = profile_names(named)?;
    // the same compile with functions from system headers given counters
    // (`-mllvm -system-headers-coverage`): Clang gives them none otherwise
    let system_names = profile_names(system)?;
    let symbols = code_symbols(&file);
    let candidates: Vec<&CodeSymbol> = symbols.iter().filter(|s| matches!(s.class, Class::Function | Class::Unidentified)).collect();
    // each profile name's possible owners, by body: aliases are one body
    let owners = |n: &str| -> Vec<&CodeSymbol> { candidates.iter().copied().filter(|s| may_own(macho, s, n)).collect() };
    let bodies = |of: &[&CodeSymbol]| of.iter().map(|s| (s.section.0, s.address)).collect::<std::collections::BTreeSet<_>>().len();
    let mut m = Measured { mapped, ..Default::default() };
    for n in &names {
        let of = owners(n);
        m.names.push(ProfileName { name: n.clone(), shared: !of.is_empty() && of.iter().all(|s| s.weak) });
    }
    let counted = |s: &CodeSymbol| names.iter().any(|n| may_own(macho, s, n));
    let measured_body = |s: &CodeSymbol| candidates.iter().any(|o| o.section == s.section && o.address == s.address && counted(o));
    for s in &symbols {
        let name = shown(macho, s);
        match s.class {
            Class::Label => continue,
            Class::Unexplained => {
                m.unaccounted.push(format!("{name} (a symbol in its code that its type does not say is a function)"));
                continue;
            }
            Class::Function | Class::Unidentified => {}
        }
        // a counter two distinct functions may own measures neither
        let shared: Vec<String> = names
            .iter()
            .filter(|n| may_own(macho, s, n))
            .filter_map(|n| {
                let of = owners(n);
                (bodies(&of) > 1).then(|| format!("{} share the profile counter {n}", of.iter().map(|o| o.name.as_str()).collect::<Vec<_>>().join(" and ")))
            })
            .collect();
        if let Some(why) = shared.first() {
            m.unaccounted.push(format!("{name} ({why}: which of them is measured is not shown)"));
            continue;
        }
        if counted(s) || measured_body(s) {
            continue;
        }
        // a function of a system header: not measured, by Clang's design,
        // and not one the project left out (matrix I10); and a constructor
        // or destructor entry point of one, whose base variant is
        if system_names.iter().any(|n| may_own(macho, s, n)) || forwarded_bases(&name).iter().any(|b| system_names.contains(b) && !names.contains(b)) {
            continue;
        }
        if let Some(base) = base_variant(&name) {
            if names.contains(&base) {
                continue;
            }
            // its base has no counter either: see the base variant below
            m.unaccounted.push(format!("{name} ({SPECIAL})"));
            continue;
        }
        if !shadow.contains(&s.name) {
            if runtime_hook(&file, s, &symbols) {
                continue;
            }
            m.unaccounted.push(format!("{name} (defined only when compiled with the coverage options, and not the profile runtime's hook)"));
            continue;
        }
        if s.class == Class::Unidentified {
            m.unaccounted.push(format!("{name} (a local symbol in its code with no counter, not known to be a function)"));
            continue;
        }
        // a constructor or destructor entry point in a form not read here (a
        // template's `C1I...`, an inheriting one's `CI1`): it only withholds,
        // so reading too much into a name proves nothing
        let variant_like = name.starts_with("_Z")
            && (name.contains("CI1") || ["C1", "C3", "D1", "D0"].iter().any(|c| name.match_indices(c).any(|(k, _)| matches!(name.as_bytes().get(k + 2), Some(b'E' | b'I')))));
        // a constructor or destructor with no counter: one the compiler
        // defines implicitly (a polymorphic class's), which Clang does not
        // instrument, cannot be told by its name from one left out of
        // measurement; either withholds (review of the matrix r2: helpers
        // without counters are unavailable, named). A name in namespace
        // `std` is no exception: a project's own `std::hash<Sensor>` is
        // named like the library's (review of 41ef1d9)
        let special = name.starts_with("_Z") && ["C2", "D2"].iter().any(|c| name.match_indices(c).any(|(k, _)| matches!(name.as_bytes().get(k + 2), Some(b'E' | b'I'))));
        if name.starts_with("_ZTh") || name.starts_with("_ZTv") || name.starts_with("_ZTc") || variant_like {
            m.unaccounted.push(format!("{name} (a C++ entry point with no counter of its own that this version cannot account for)"));
        } else if special {
            m.unaccounted.push(format!("{name} ({SPECIAL})"));
        } else if name.starts_with("__") || name.starts_with("_GLOBAL__") {
            m.unaccounted.push(format!("{name} (a helper the compiler makes, which Clang does not instrument)"));
        } else {
            m.unmeasured.push(name);
        }
    }
    Ok(m)
}

/// Why a C++ constructor or destructor with no counter is not shown measured.
const SPECIAL: &str = "a C++ constructor or destructor with no counter: one the compiler defines implicitly, which Clang does not instrument, or one left out of measurement";

/// Whether `s`, defined only when compiled with the coverage options, is the
/// profile runtime's hook: code whose every relocation refers to
/// `__llvm_profile_runtime`, and at least one does.
fn runtime_hook(file: &object::File, s: &CodeSymbol, all: &[CodeSymbol]) -> bool {
    use object::{Object, ObjectSection, ObjectSymbol, RelocationTarget};
    let Ok(section) = file.section_by_index(s.section) else { return false };
    let end = all.iter().filter(|o| o.section == s.section && o.address > s.address).map(|o| o.address).min().unwrap_or(section.address() + section.size());
    let mut any = false;
    for (offset, r) in section.relocations() {
        let at = section.address() + offset;
        if at < s.address || at >= end {
            continue;
        }
        let RelocationTarget::Symbol(i) = r.target() else { return false };
        let Ok(t) = file.symbol_by_index(i) else { return false };
        if t.name().unwrap_or_default().trim_start_matches('_') != "llvm_profile_runtime" {
            return false;
        }
        any = true;
    }
    any
}

/// The names of the functions an object gives profile counters, from its
/// uncompressed `__llvm_prf_names`: blobs of the uncompressed length, the
/// compressed length (0), and the names joined by `\x01`.
fn profile_names(bytes: &[u8]) -> Result<Vec<String>, String> {
    use object::{Object, ObjectSection};
    let file = object::File::parse(bytes).map_err(|e| format!("it is not an object file this reads ({e})"))?;
    let uleb = |data: &[u8], at: &mut usize| -> Result<usize, String> {
        let (mut v, mut shift) = (0usize, 0u32);
        loop {
            let b = *data.get(*at).ok_or("a profile name record is cut short")?;
            *at += 1;
            v |= ((b & 0x7f) as usize).checked_shl(shift).ok_or("a profile name length is out of range")?;
            if b & 0x80 == 0 {
                return Ok(v);
            }
            shift += 7;
            if shift > 63 {
                return Err("a profile name length is out of range".into());
            }
        }
    };
    let mut names = Vec::new();
    for s in file.sections().filter(|s| s.name().is_ok_and(|n| n.contains("llvm_prf_names") || n.contains("lprfn"))) {
        let data = s.data().map_err(|e| format!("its profile names cannot be read ({e})"))?;
        let mut at = 0;
        while at < data.len() {
            if data[at..].iter().all(|b| *b == 0) {
                break; // padding
            }
            let len = uleb(data, &mut at)?;
            if uleb(data, &mut at)? != 0 {
                return Err("its profile names are compressed".into());
            }
            let end = at.checked_add(len).filter(|e| *e <= data.len()).ok_or("a profile name record is out of range")?;
            names.extend(data[at..end].split(|b| *b == 1).map(|n| String::from_utf8_lossy(n).into_owned()));
            at = end;
        }
    }
    Ok(names)
}

/// The symbols of LLVM's profile runtime an object refers to: present in
/// the coverage build only, a reference to one makes the program behave
/// otherwise there.
pub fn profile_runtime_references(bytes: &[u8]) -> Result<Vec<String>, String> {
    use object::{Object, ObjectSymbol};
    let file = object::File::parse(bytes).map_err(|e| format!("it is not an object file this reads ({e})"))?;
    Ok(file
        .symbols()
        .filter(|s| s.is_undefined())
        .filter_map(|s| s.name().ok().map(|n| n.trim_start_matches('_').to_string()))
        .filter(|n| n.starts_with("llvm_profile") || n.starts_with("llvm_prf") || n.starts_with("_llvm_profile"))
        .collect())
}

/// The schema of a build's record of its steps.
pub const STEPS_SCHEMA: &str = "butterfly-build-steps/2";

/// What the proof a record of steps supports means, raised whenever the
/// check changes what it establishes from a record: a record of another
/// revision, older or newer, proves nothing here (review of d43d765, 03-A).
pub const PROOF_REVISION: u64 = 1;

/// A file, by its path and its SHA-256.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDigest {
    pub path: String,
    pub sha256: String,
}

/// One compile or link, as Butterfly's launcher saw it run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Step {
    /// `compile` or `link`.
    pub kind: String,
    /// The folder it ran in.
    pub cwd: String,
    /// What ran, response files read in place.
    pub argv: Vec<String>,
    /// What it wrote, canonical, with its digest once it had.
    pub output: FileDigest,
    /// What it read: for a compile, every input its dependency file lists;
    /// for a link, every file its arguments name and each `-l` resolved.
    /// Canonical paths, digests taken when the step ended.
    #[serde(default)]
    pub inputs: Vec<FileDigest>,
    /// For a link: each archive input's members, by their digests.
    #[serde(default)]
    pub members: BTreeMap<String, Vec<String>>,
    /// What the launcher could not establish: an input it could not read, a
    /// library it could not resolve, a dependency file it could not find.
    #[serde(default)]
    pub unresolved: Vec<String>,
    /// For a compile of the reference build: the digest of its object code
    /// ([`object_code_digest`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_sha256: Option<String>,
    /// For a compile of the coverage build: the digest of the object code
    /// the same compile makes without the coverage options, in the same
    /// folder from the same files, compiled right after it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_code_sha256: Option<String>,
    /// For a compile of the coverage build: whether its source, preprocessed
    /// with and without the coverage options, reads the same (Clang defines
    /// `__LLVM_INSTR_PROFILE_GENERATE` under them).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preprocessed_equal: Option<bool>,
    /// For a compile of the coverage build: whether the same compile without
    /// the coverage options makes code ([`has_code`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_code: Option<bool>,
    /// For a compile of the coverage build: whether its object carries
    /// coverage records ([`measurement`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage_mapped: Option<bool>,
    /// For a compile of the coverage build: the functions its object defines
    /// that have no profile counter ([`measurement`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unmeasured_functions: Vec<String>,
    /// For a compile of the coverage build: what its object defines whose
    /// measurement is not shown, each with why ([`Measured::unaccounted`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unaccounted_functions: Vec<String>,
    /// For a compile of the reference build: the profile runtime's symbols
    /// its object refers to.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profile_references: Vec<String>,
    /// For a compile of the coverage build: the profile names its object
    /// gives counters ([`measurement`]), to find two units of one program
    /// giving one name to two functions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profile_names: Vec<ProfileName>,
    /// The compiler or linker driver that ran: its path as the file system
    /// resolves it, and its SHA-256.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<FileDigest>,
}

/// The digest of an object file's code: every section but its debug
/// information, by name, size, alignment and bytes; every relocation of
/// those, by offset, kind and target name; and every symbol outside the
/// debug information, by name, kind, scope, section and offset in it.
/// Where the object was written, and the build folder its debug
/// information names, are not part of it.
pub fn object_code_digest(bytes: &[u8]) -> Result<String, String> {
    use object::{Object, ObjectSection, ObjectSymbol, RelocationTarget, SectionIndex};
    let file = object::File::parse(bytes).map_err(|e| format!("it is not an object file this reads ({e})"))?;
    let skipped = |s: &object::Section| {
        let name = s.name().unwrap_or_default();
        s.segment_name().ok().flatten() == Some("__DWARF")
            || [".debug", ".rela", ".rel.", ".symtab", ".strtab", ".shstrtab", ".llvm_addrsig", ".group"].iter().any(|p| name.starts_with(p))
    };
    let section_name = |i: SectionIndex| file.section_by_index(i).ok().map(|s| s.name().unwrap_or_default().to_string()).unwrap_or_default();
    let mut h = Sha256::new();
    for s in file.sections().filter(|s| !skipped(s)) {
        h.update(format!("section {} {:?} {} {}\n", s.name().unwrap_or_default(), s.segment_name().ok().flatten(), s.size(), s.align()).as_bytes());
        h.update(s.data().map_err(|e| format!("section {} cannot be read ({e})", s.name().unwrap_or_default()))?);
        for (offset, r) in s.relocations() {
            let target = match r.target() {
                RelocationTarget::Symbol(i) => file
                    .symbol_by_index(i)
                    .map(|x| format!("symbol {} in {}", x.name().unwrap_or_default(), x.section_index().map(section_name).unwrap_or_default()))
                    .unwrap_or_default(),
                RelocationTarget::Section(i) => format!("section {}", section_name(i)),
                other => format!("{other:?}"),
            };
            h.update(format!("reloc {offset} {:?} {:?} {} {} {} {target}\n", r.kind(), r.encoding(), r.size(), r.addend(), r.has_implicit_addend()).as_bytes());
        }
    }
    for x in file.symbols() {
        let Some(i) = x.section_index() else {
            h.update(format!("symbol {} {:?} {:?} undefined\n", x.name().unwrap_or_default(), x.kind(), x.scope()).as_bytes());
            continue;
        };
        let Ok(s) = file.section_by_index(i) else { continue };
        if skipped(&s) {
            continue;
        }
        h.update(
            format!(
                "symbol {} {:?} {:?} {} {} {}\n",
                x.name().unwrap_or_default(),
                x.kind(),
                x.scope(),
                s.name().unwrap_or_default(),
                x.address().wrapping_sub(s.address()),
                x.size()
            )
            .as_bytes(),
        );
    }
    Ok(format!("{:x}", h.finalize()))
}

/// A build's record of every compile and link of one full build.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Steps {
    pub schema: String,
    /// [`PROOF_REVISION`] when the record was made.
    #[serde(default)]
    pub proof_revision: Option<u64>,
    /// The build folder, canonical.
    pub root: String,
    /// Every spelling of the build folder its steps may use.
    pub roots: Vec<String>,
    pub generator: String,
    pub steps: Vec<Step>,
}

/// What was shown of the two builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Equal in every respect checked: the transfer may be made.
    Proven,
    /// A difference was found.
    Mismatch,
    /// Something the proof needs cannot be established.
    Unavailable,
}

impl Status {
    pub fn word(self) -> &'static str {
        match self {
            Status::Proven => "proven",
            Status::Mismatch => "mismatch",
            Status::Unavailable => "unavailable",
        }
    }
}

/// The outcome, with what it rests on.
#[derive(Debug, Clone)]
pub struct Equivalence {
    pub status: Status,
    /// Each difference, and each thing that could not be established.
    pub findings: Vec<String>,
    /// The compiles compared.
    pub units: usize,
    /// The libraries the executable links, in order: reference (the
    /// analysis build's settings), coverage.
    pub libraries: (Vec<String>, Vec<String>),
    /// The profile names two units of the tested program share: what is
    /// counted under them is not shown measured ([`shared_profile_names`]).
    pub shared_names: Vec<String>,
    /// For each of those names, the sources whose functions give it, as
    /// the compiles recorded them: who owns the counter, recorded, never
    /// guessed from a name (review of 9b767ed, P2).
    pub shared_sources: BTreeMap<String, Vec<String>>,
}

/// The files the proof reads: all of them the run's, digest-checked by the
/// run's verification before this is called.
pub struct Inputs<'a> {
    pub reference_steps: &'a Path,
    pub coverage_steps: &'a Path,
    /// The run's copy of the reference build's executable.
    pub reference_executable: &'a Path,
    /// The analysis build, and its executable with the digest the run
    /// recorded of it.
    pub analysis_build: &'a Path,
    pub analysis_executable: &'a Path,
    pub analysis_executable_sha256: Option<&'a str>,
    /// The executable the tests ran, and its digest.
    pub coverage_executable: &'a Path,
    pub coverage_executable_sha256: &'a str,
}

/// A record of steps as this version reads it; or why not, and whether
/// that is its proof format: a record of another schema or proof revision,
/// of which nothing is read (review of d43d765, 03-A).
fn read_steps(p: &Path, which: &str) -> Result<Steps, (bool, String)> {
    let bytes = std::fs::read(p).map_err(|err| (false, format!("the {which} build's record of its steps cannot be read ({err})")))?;
    let v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|err| (false, format!("the {which} build's record of its steps is not JSON ({err})")))?;
    let schema = v["schema"].as_str().unwrap_or_default();
    if schema != STEPS_SCHEMA {
        return Err((true, format!("the {which} build's record of its steps is a {schema:?} record, made before this version's check")));
    }
    match v["proof_revision"].as_u64() {
        Some(PROOF_REVISION) => {}
        None => return Err((true, format!("the {which} build's record of its steps names no proof revision"))),
        Some(n) if n < PROOF_REVISION => return Err((true, format!("the {which} build's record of its steps is of proof revision {n}, made by an earlier check"))),
        Some(n) => {
            return Err((
                true,
                format!("the {which} build's record of its steps is of proof revision {n}, made by a later version of Butterfly than this one (revision {PROOF_REVISION})"),
            ))
        }
    }
    serde_json::from_value(v).map_err(|err| (false, format!("the {which} build's record of its steps is not one this reads ({err})")))
}

/// Whether the analysis executable is the coverage build's program apart
/// from the instrumentation.
pub fn check(i: &Inputs) -> Equivalence {
    let mut f = Findings::default();
    let mut e =
        Equivalence { status: Status::Proven, findings: Vec::new(), units: 0, libraries: (Vec::new(), Vec::new()), shared_names: Vec::new(), shared_sources: BTreeMap::new() };
    let (r, c) = (read_steps(i.reference_steps, "reference"), read_steps(i.coverage_steps, "coverage"));
    // a record of another proof format proves nothing, and no other finding
    // is made from it: the one finding says to prepare again
    let format: Vec<&str> = [&r, &c].into_iter().filter_map(|x| x.as_ref().err().filter(|(format, _)| *format).map(|(_, why)| why.as_str())).collect();
    if !format.is_empty() {
        e.status = Status::Unavailable;
        e.findings = vec![format!(
            "{}: the builds were prepared by another check than this version's (proof revision {PROOF_REVISION}), so their records prove nothing here. Prepare both builds again (butterfly prepare --analysis-build {}), then collect again",
            format.join("; "),
            i.analysis_build.display()
        )];
        return e;
    }
    match (r, c) {
        (Ok(r), Ok(c)) => {
            let (r, c) = (Side::new("reference", &r), Side::new("coverage", &c));
            for s in [&r, &c] {
                if s.doc.generator != "Unix Makefiles" {
                    f.unavailable.push(format!("the {} build uses the {:?} generator: this version shows equivalence for Unix Makefiles builds only", s.which, s.doc.generator));
                }
            }
            executables(i, &r, &c, &mut f);
            compare_compiles(&r, &c, &mut e, &mut f);
            compare_links(i, &r, &c, &mut e, &mut f);
            shared_profile_names(i, &c, &mut e, &mut f);
            // a documented limit (decision D1 of the Module 03 matrix): the
            // line tables of C++ on macOS are not read in this version
            if cfg!(target_os = "macos") && c.doc.steps.iter().any(|s| s.kind == "compile" && is_cxx(s)) {
                f.unavailable.push(
                    "the program has C++ units, and C++ on macOS is not proven in this version (a documented limit): the coverage stays on the coverage build. C++ is proven on Linux".into(),
                );
            }
        }
        (r, c) => {
            f.unavailable.extend(r.err().map(|x| x.1));
            f.unavailable.extend(c.err().map(|x| x.1));
        }
    }
    e.status = if !f.mismatch.is_empty() {
        Status::Mismatch
    } else if !f.unavailable.is_empty() {
        Status::Unavailable
    } else {
        Status::Proven
    };
    e.findings = f.mismatch.into_iter().chain(f.unavailable).collect();
    e
}

/// The profile names two units of the tested program give their functions
/// alike (review of the matrix r2, P1): LLVM keeps one record of a name, so
/// the two functions' counts are one, put on one of them. A name every unit
/// gives a weak definition (a C++ inline function, which the linker keeps
/// once) is the same function's.
fn shared_profile_names(i: &Inputs, c: &Side, e: &mut Equivalence, f: &mut Findings) {
    let exe = c.path(&canonical(i.coverage_executable));
    let Some(link) = c.doc.steps.iter().find(|s| s.kind == "link" && c.path(&s.output.path) == exe) else { return };
    // the units it links: its objects, and its archives' members; equal
    // objects are one unit
    let mut units: BTreeMap<&str, &Step> = BTreeMap::new();
    for x in c.doc.steps.iter().filter(|x| x.kind == "compile") {
        let linked = link.inputs.iter().any(|d| d.path == x.output.path) || link.members.values().any(|m| m.contains(&x.output.sha256));
        if linked {
            units.entry(x.output.sha256.as_str()).or_insert(x);
        }
    }
    let mut by: BTreeMap<&str, Vec<(&Step, bool)>> = BTreeMap::new();
    for u in units.values() {
        for n in &u.profile_names {
            by.entry(n.name.as_str()).or_default().push((u, n.shared));
        }
    }
    for (n, of) in by {
        if of.len() > 1 && !of.iter().all(|(_, shared)| *shared) {
            let sources: Vec<String> = of
                .iter()
                .map(|(u, _)| {
                    let src = u.argv.iter().position(|a| a == "-c").and_then(|k| u.argv.get(k + 1)).map(|a| c.path(&Path::new(&u.cwd).join(a).display().to_string()));
                    src.unwrap_or_else(|| c.path(&u.output.path))
                })
                .collect();
            f.unavailable.push(format!(
                "two functions of the program share the profile name {n} ({}): LLVM's profile counts them as one and puts the count on one of them, so neither is shown measured, and the run credits no requirement, claim or MC/DC witness",
                sources.join(", ")
            ));
            e.shared_names.push(n.to_string());
            // recorded only when every unit names its source: a partial list
            // is no record of the owners (review of a147880, P2-6)
            let owners: Vec<String> = of
                .iter()
                .filter_map(|(u, _)| u.argv.iter().position(|a| a == "-c").and_then(|k| u.argv.get(k + 1)).map(|a| crate::objectcode::normalize(&Path::new(&u.cwd).join(a))))
                .collect();
            if owners.len() == of.len() {
                e.shared_sources.insert(n.to_string(), owners);
            }
        }
    }
}

#[derive(Default)]
struct Findings {
    mismatch: Vec<String>,
    unavailable: Vec<String>,
}

/// One build's record, with the spellings of its folder.
struct Side<'a> {
    which: &'static str,
    doc: &'a Steps,
    /// Absolute spellings of the folder, longest first.
    roots: Vec<String>,
}

impl<'a> Side<'a> {
    fn new(which: &'static str, doc: &'a Steps) -> Self {
        let mut roots: Vec<String> = doc.roots.iter().chain([&doc.root]).filter(|r| Path::new(r).is_absolute() && r.len() > 1).cloned().collect();
        with_link_spellings(&mut roots);
        roots.sort_by_key(|r| std::cmp::Reverse(r.len()));
        roots.dedup();
        Side { which, doc, roots }
    }

    /// A path with this build's folder written as `<build>`, when it is in
    /// it; any other path as it is.
    fn path(&self, p: &str) -> String {
        for r in &self.roots {
            if p == r {
                return "<build>".into();
            }
            if let Some(rest) = p.strip_prefix(r.as_str()).filter(|rest| rest.starts_with('/')) {
                return format!("<build>{rest}");
            }
        }
        p.to_string()
    }

    /// Whether `s` names this build's folder anywhere in it.
    fn names_root(&self, s: &str) -> bool {
        self.roots.iter().any(|r| s.contains(r.as_str()))
    }

    fn steps(&self, kind: &str) -> BTreeMap<String, &'a Step> {
        self.doc.steps.iter().filter(|s| s.kind == kind).map(|s| (self.path(&s.output.path), s)).collect()
    }
}

/// Options whose next argument is a path.
pub const PATH_NEXT: [&str; 15] =
    ["-o", "-MF", "-MT", "-MQ", "-I", "-isystem", "-iquote", "-idirafter", "-include", "-imacros", "-F", "-iframework", "-L", "-isysroot", "--sysroot"];
/// Options a path is written onto, longest first.
const PATH_JOINED: [&str; 10] = ["-iframework", "-idirafter", "-isystem", "--sysroot=", "-include", "-iquote", "-MF", "-I", "-F", "-L"];
/// Options whose next argument is a value compared as written.
pub const VALUE_NEXT: [&str; 16] = [
    "-D",
    "-U",
    "-arch",
    "-x",
    "-target",
    "-Xclang",
    "-Xlinker",
    "-Xassembler",
    "-Xpreprocessor",
    "-mllvm",
    "-framework",
    "-install_name",
    "-current_version",
    "-compatibility_version",
    "-rpath",
    "-e",
];

/// A step's arguments as compared: the instrumentation removed from the
/// coverage build's, and the build folder relocated in path arguments only.
fn normalise(side: &Side, argv: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(argv.len());
    let mut next: Option<bool> = None; // Some(true): a path follows; Some(false): a value
    for (k, a) in argv.iter().enumerate() {
        if side.which == "coverage" && INSTRUMENTATION.contains(&a.as_str()) && next.is_none() {
            continue;
        }
        match next.take() {
            Some(true) => out.push(side.path(a)),
            Some(false) => out.push(a.clone()),
            None if PATH_NEXT.contains(&a.as_str()) => {
                next = Some(true);
                out.push(a.clone());
            }
            None if VALUE_NEXT.contains(&a.as_str()) => {
                next = Some(false);
                out.push(a.clone());
            }
            None => match PATH_JOINED.iter().find(|j| a.len() > j.len() && a.starts_with(**j)) {
                Some(j) => out.push(format!("{j}{}", side.path(&a[j.len()..]))),
                // a positional argument (a source, an object, a library) is a
                // path; the program is compared as written
                None if k > 0 && !a.starts_with('-') => out.push(side.path(a)),
                None => out.push(a.clone()),
            },
        }
    }
    out
}

/// Where two compared argument lists first differ, and whether that is a
/// difference of the program or only of where each build is: an argument
/// that names each build's own folder in a form not relocated is not
/// compared, which is proof unavailable. A definition is the program's.
fn differ(r: &Side, c: &Side, ra: &[String], ca: &[String]) -> Option<(bool, String)> {
    if ra == ca {
        return None;
    }
    let at = |v: Option<&String>| v.map_or("nothing".to_string(), |s| format!("{s:?}"));
    let words = |k: usize| format!("at argument {}, the reference build has {} and the coverage build {}", k + 1, at(ra.get(k)), at(ca.get(k)));
    if ra.len() != ca.len() {
        let k = ra.iter().zip(ca).position(|(x, y)| x != y).unwrap_or(ra.len().min(ca.len()));
        return Some((true, words(k)));
    }
    let definition = |k: usize, v: &[String]| v[k].starts_with("-D") || v[k].starts_with("-U") || (k > 0 && (v[k - 1] == "-D" || v[k - 1] == "-U"));
    let anywhere = |side: &Side, s: &str| {
        let mut t = s.to_string();
        for root in &side.roots {
            t = t.replace(root.as_str(), "<build>");
        }
        t
    };
    let mut place = None;
    for k in (0..ra.len()).filter(|k| ra[*k] != ca[*k]) {
        let only_place = (r.names_root(&ra[k]) || c.names_root(&ca[k])) && anywhere(r, &ra[k]) == anywhere(c, &ca[k]);
        if !only_place || definition(k, ra) || definition(k, ca) {
            // a difference of the program: a definition is the program's
            // even where it names a build folder
            return Some((true, words(k)));
        }
        place.get_or_insert(k);
    }
    place.map(|k| (false, format!("{}: each names its own build folder in a form this version does not relocate, so the two cannot be compared", words(k))))
}

/// Inputs by relocated path, with their digests; and what the step could
/// not establish.
fn inputs<'s>(side: &Side, s: &'s Step) -> BTreeMap<String, &'s str> {
    s.inputs.iter().map(|i| (side.path(&i.path), i.sha256.as_str())).collect()
}

/// The program two steps ran, compared by what it is when both records say
/// (its SHA-256: one compiler reached by two spellings, through a link, is
/// one), and as written otherwise (review of the matrix r1, B05.07).
fn same_tool(what: &str, x: &Step, y: &Step, ra: &mut [String], ca: &mut [String], f: &mut Findings) {
    let (Some(a), Some(b)) = (&x.tool, &y.tool) else { return };
    if a.sha256 != b.sha256 {
        f.mismatch.push(format!(
            "{what} is made by another program: {} (SHA-256 {}) in the reference build, {} (SHA-256 {}) in the coverage build",
            a.path,
            short(&a.sha256),
            b.path,
            short(&b.sha256)
        ));
    }
    for v in [ra, ca] {
        if let Some(p) = v.first_mut() {
            *p = "<the program recorded>".into();
        }
    }
}

fn compare_compiles(r: &Side, c: &Side, e: &mut Equivalence, f: &mut Findings) {
    let (rs, cs) = (r.steps("compile"), c.steps("compile"));
    for (obj, x) in &rs {
        let Some(y) = cs.get(obj) else {
            f.mismatch.push(format!("{obj} is compiled in the reference build only"));
            continue;
        };
        e.units += 1;
        for (side, s) in [(r, x), (c, y)] {
            for u in &s.unresolved {
                f.unavailable.push(format!("the {} build's compile of {obj}: {u}", side.which));
            }
        }
        // a unit the coverage build did not instrument is not measured: the
        // two builds agreeing on it shows nothing of its coverage
        let missing = missing_instrumentation(y);
        if !missing.is_empty() {
            f.unavailable.push(format!("{obj} is compiled without {} in the coverage build, so its coverage is not measured", missing.join(" ")));
        }
        if !y.unaccounted_functions.is_empty() {
            f.unavailable.push(format!("{obj} defines what is not shown to be measured: {}", y.unaccounted_functions.join(", ")));
        }
        let (mut ra, mut ca) = (normalise(r, &x.argv), normalise(c, &y.argv));
        same_tool(obj, x, y, &mut ra, &mut ca, f);
        match differ(r, c, &ra, &ca) {
            Some((true, d)) => f.mismatch.push(format!("{obj} is compiled with other arguments: {d}")),
            Some((false, d)) => f.unavailable.push(format!("{obj} is compiled with arguments that cannot be compared: {d}")),
            None => {}
        }
        // the coverage options change nothing the compiler sees, and the code
        // does not reach for the profile runtime the coverage build alone
        // links (review of 52dc4e1, P1 A)
        match y.preprocessed_equal {
            Some(true) => {}
            Some(false) => f.mismatch.push(format!(
                "{obj}: the coverage options change what the compiler sees in its sources (Clang defines __LLVM_INSTR_PROFILE_GENERATE under them): the measured program is not the analysis build's"
            )),
            None => f.unavailable.push(format!("{obj}: whether the coverage options change what the compiler sees in it is not recorded")),
        }
        if !x.profile_references.is_empty() {
            f.mismatch.push(format!(
                "{obj} refers to LLVM's profile runtime ({}), which the coverage build links and the analysis build does not: the two programs behave differently",
                x.profile_references.join(", ")
            ));
        }
        // the coverage build's compile, made again without the coverage
        // options, makes the reference build's object code: whatever the
        // compile read, listed in its dependency file or not (review of
        // 2492bfb, P1-C)
        match (&x.code_sha256, &y.shadow_code_sha256) {
            (Some(a), Some(b)) if a == b => {}
            (Some(_), Some(_)) => f.mismatch.push(format!(
                "{obj}: the coverage build's compile, made again without the coverage options, makes other object code than the reference build's (something it read differs, whether or not its dependency file lists it, or the unit holds its build folder's path, as __FILE__ in a source generated there does)"
            )),
            _ => f.unavailable.push(format!("{obj} has no digest of its object code in both records")),
        }
        let (ir, ic) = (inputs(r, x), inputs(c, y));
        for k in ir.keys().filter(|k| !ic.contains_key(*k)) {
            f.mismatch.push(format!("{obj} reads {k} in the reference build only"));
        }
        for k in ic.keys().filter(|k| !ir.contains_key(*k)) {
            f.mismatch.push(format!("{obj} reads {k} in the coverage build only"));
        }
        for (k, d) in ir.iter().filter(|(k, d)| ic.get(*k).is_some_and(|dc| dc != *d)) {
            f.mismatch.push(format!("{obj} reads {k} with other content: SHA-256 {} in the reference build, {} in the coverage build", short(d), short(ic[k])));
        }
    }
    for obj in cs.keys().filter(|o| !rs.contains_key(*o)) {
        f.mismatch.push(format!("{obj} is compiled in the coverage build only"));
    }
}

/// What a link input is, on its own side.
#[derive(PartialEq, Eq, Debug)]
enum Linked {
    /// An object this build's record compiled.
    Compiled,
    /// An archive holding only objects this build's record compiled: those
    /// objects, relocated, in order.
    Archive(Vec<String>),
    /// Anything else, by its bytes.
    Bytes(String),
    /// A shared library another of this build's links made.
    ProjectLibrary,
}

fn linked(side: &Side, s: &Step, input: &FileDigest) -> Linked {
    // every object of each digest: one source compiled in two targets makes
    // two equal objects (review of 52dc4e1, P2-2)
    let mut compiled: BTreeMap<&str, std::collections::BTreeSet<(&str, String)>> = BTreeMap::new();
    for x in side.doc.steps.iter().filter(|x| x.kind == "compile") {
        compiled.entry(x.output.sha256.as_str()).or_default().insert((x.output.path.as_str(), side.path(&x.output.path)));
    }
    if side.doc.steps.iter().any(|x| x.kind == "link" && x.output.path == input.path) {
        return Linked::ProjectLibrary;
    }
    if compiled.get(input.sha256.as_str()).is_some_and(|all| all.iter().any(|(p, _)| *p == input.path)) {
        return Linked::Compiled;
    }
    if let Some(members) = s.members.get(&input.path) {
        if !members.is_empty() && members.iter().all(|m| compiled.contains_key(m.as_str())) {
            // equal objects stand for each other: the first of them, as both
            // sides order them alike
            return Linked::Archive(members.iter().map(|m| compiled[m.as_str()].iter().next().expect("a compiled object").1.clone()).collect());
        }
    }
    Linked::Bytes(input.sha256.clone())
}

fn compare_links(i: &Inputs, r: &Side, c: &Side, e: &mut Equivalence, f: &mut Findings) {
    let (rs, cs) = (r.steps("link"), c.steps("link"));
    let exe = c.path(&canonical(i.coverage_executable));
    if !cs.contains_key(&exe) {
        f.unavailable.push(format!("the coverage build's record has no link of {exe}, the executable the tests ran"));
    }
    if !rs.contains_key(&exe) {
        f.unavailable.push(format!("the reference build's record has no link of {exe}"));
    }
    for (out, x) in &rs {
        let Some(y) = cs.get(out) else {
            f.mismatch.push(format!("{out} is linked in the reference build only"));
            continue;
        };
        for (side, s) in [(r, x), (c, y)] {
            for u in &s.unresolved {
                f.unavailable.push(format!("the {} build's link of {out}: {u}", side.which));
            }
        }
        if !missing_instrumentation(y).is_empty() {
            f.unavailable.push(format!("{out} is linked without {} in the coverage build", INSTRUMENTATION[0]));
        }
        let (mut ra, mut ca) = (normalise(r, &x.argv), normalise(c, &y.argv));
        same_tool(out, x, y, &mut ra, &mut ca, f);
        match differ(r, c, &ra, &ca) {
            Some((true, d)) => f.mismatch.push(format!("{out} is linked differently: {d}")),
            Some((false, d)) => f.unavailable.push(format!("{out} is linked with arguments that cannot be compared: {d}")),
            None => {}
        }
        let (ir, ic): (BTreeMap<String, &FileDigest>, BTreeMap<String, &FileDigest>) =
            (x.inputs.iter().map(|d| (r.path(&d.path), d)).collect(), y.inputs.iter().map(|d| (c.path(&d.path), d)).collect());
        for k in ir.keys().filter(|k| !ic.contains_key(*k)) {
            f.mismatch.push(format!("{out} links {k} in the reference build only"));
        }
        // the coverage build links LLVM's profile runtime: the
        // instrumentation's own
        for k in ic.keys().filter(|k| !ir.contains_key(*k) && !is_profile_runtime(k)) {
            f.mismatch.push(format!("{out} links {k} in the coverage build only"));
        }
        for (k, dr) in &ir {
            let Some(dc) = ic.get(k) else { continue };
            let (lr, lc) = (linked(r, x, dr), linked(c, y, dc));
            // made inside the build, but not by a compile either record
            // holds: a copy, or a compile outside the launcher, whose code
            // is not shown to be measured (review of 2492bfb, P1-D)
            if k.starts_with("<build>") && (matches!(lr, Linked::Bytes(_)) || matches!(lc, Linked::Bytes(_))) {
                f.unavailable.push(format!(
                    "{out} links {k}, which a step Butterfly did not record made inside the build (a copy, or a compile outside its launcher such as a project's own COMPILER_LAUNCHER): its code is not shown to be the measured code"
                ));
            }
            match (lr, lc) {
                (Linked::Compiled, Linked::Compiled) => {}
                (Linked::Archive(a), Linked::Archive(b)) if a == b => {}
                (Linked::Archive(a), Linked::Archive(b)) => {
                    f.mismatch.push(format!("{out} links the archive {k}, which holds {} in the reference build and {} in the coverage build", a.join(", "), b.join(", ")))
                }
                (Linked::Bytes(a), Linked::Bytes(b)) if a == b => {}
                (Linked::Bytes(a), Linked::Bytes(b)) => {
                    f.mismatch.push(format!("{out} links {k} with other content: SHA-256 {} in the reference build, {} in the coverage build", short(&a), short(&b)))
                }
                (Linked::ProjectLibrary, _) | (_, Linked::ProjectLibrary) => {
                    f.unavailable.push(format!("{out} links {k}, a shared library the project builds, which this version does not compare"))
                }
                (a, b) => f.mismatch.push(format!("{out} links {k} as {} in the reference build and as {} in the coverage build", kind(&a), kind(&b))),
            }
        }
    }
    for out in cs.keys().filter(|o| !rs.contains_key(*o)) {
        f.mismatch.push(format!("{out} is linked in the coverage build only"));
    }
    let libs =
        // the project's and the engineer's libraries: the system's stubs and
        // the compiler's runtimes are left out of the summary
        |side: &Side, s: Option<&&Step>| -> Vec<String> {
            s.map(|s| {
                s.inputs
                    .iter()
                    .filter(|d| is_library(&d.path) && !system_library(&d.path))
                    .map(|d| side.path(&d.path))
                    .collect()
            })
            .unwrap_or_default()
        };
    e.libraries = (libs(r, rs.get(&exe)), libs(c, cs.get(&exe)));
}

/// A library of the system or the compiler, left out of the summary of
/// what an executable links (it is still compared, file by file): an SDK
/// stub on macOS, a file of the system's library folders on Linux (libc,
/// libgcc, the loader; `/usr/local` is the engineer's), a GCC runtime
/// folder, or the profile runtime.
fn system_library(p: &str) -> bool {
    p.ends_with(".tbd")
        || p.contains("/SDKs/")
        || p.contains("libclang_rt.")
        || p.contains("/lib/gcc/")
        || ["/lib/", "/lib32/", "/lib64/", "/usr/lib/", "/usr/lib32/", "/usr/lib64/", "/usr/libx32/"].iter().any(|d| p.starts_with(d))
}

fn kind(l: &Linked) -> &'static str {
    match l {
        Linked::Compiled => "an object it compiled",
        Linked::Archive(_) => "an archive of objects it compiled",
        Linked::Bytes(_) => "a file it did not build",
        Linked::ProjectLibrary => "a shared library it built",
    }
}

/// The executables: the coverage one the run's, the reference one the run's
/// copy of the reference build's link, and the analysis one the reference
/// build's program by its loaded sections.
fn executables(i: &Inputs, r: &Side, c: &Side, f: &mut Findings) {
    let exe = c.path(&canonical(i.coverage_executable));
    match c.doc.steps.iter().find(|s| s.kind == "link" && c.path(&s.output.path) == exe) {
        Some(s) if s.output.sha256 == i.coverage_executable_sha256 => {}
        Some(s) => f.unavailable.push(format!(
            "the executable the tests ran (SHA-256 {}) is not the one the coverage build's record linked ({})",
            short(i.coverage_executable_sha256),
            short(&s.output.sha256)
        )),
        None => {}
    }
    let reference = match std::fs::read(i.reference_executable) {
        Ok(b) => b,
        Err(err) => {
            f.unavailable.push(format!("the run's copy of the reference executable cannot be read ({err})"));
            return;
        }
    };
    let reference_sha = sha(&reference);
    if let Some(s) = r.doc.steps.iter().find(|s| s.kind == "link" && r.path(&s.output.path) == exe) {
        if s.output.sha256 != reference_sha {
            f.unavailable.push(format!(
                "the run's copy of the reference executable (SHA-256 {}) is not the one the reference build linked ({})",
                short(&reference_sha),
                short(&s.output.sha256)
            ));
        }
    }
    let analysis = match std::fs::read(i.analysis_executable) {
        Ok(b) => b,
        Err(err) => {
            f.unavailable.push(format!("the analysis executable {} cannot be read ({err})", i.analysis_executable.display()));
            return;
        }
    };
    match i.analysis_executable_sha256 {
        Some(want) if sha(&analysis) == want => {}
        Some(want) => {
            f.unavailable.push(format!(
                "the analysis executable {} changed after the run (SHA-256 {}, recorded {})",
                i.analysis_executable.display(),
                short(&sha(&analysis)),
                short(want)
            ));
            return;
        }
        None => {
            f.unavailable.push("the run recorded no digest of the analysis executable".into());
            return;
        }
    }
    match (program(&analysis), program(&reference)) {
        (Ok(a), Ok(b)) => match first_difference(&a, &b) {
            None => {}
            Some((what, _, _)) => {
                // the build folder's own path in the program (where it is,
                // the layout after it shifts): no build elsewhere can equal
                // it, and building again changes nothing (review of 2492bfb,
                // P2-3)
                if holds_build_folder(&a, &b, &spellings(i.analysis_build), &r.roots) {
                    f.unavailable.push(format!(
                        "the analysis executable {} holds its build folder's path ({what}), so no build in another folder can be the same program: the coverage cannot be transferred to it; it stays on the coverage build",
                        i.analysis_executable.display()
                    ));
                } else {
                    f.mismatch.push(format!(
                        "the analysis executable {} is not the program its build's settings and sources make now: {what} differs. Build it again (cmake --build), then prepare and collect again",
                        i.analysis_executable.display()
                    ));
                }
            }
        },
        (a, b) => {
            f.unavailable.extend(a.err().map(|e| format!("the analysis executable: {e}")));
            f.unavailable.extend(b.err().map(|e| format!("the reference executable: {e}")));
        }
    }
}

/// A folder's spellings: as given, and as the file system resolves it.
fn spellings(p: &Path) -> Vec<String> {
    let mut v = vec![p.display().to_string()];
    if let Ok(c) = std::fs::canonicalize(p) {
        v.push(c.display().to_string());
    }
    with_link_spellings(&mut v);
    v
}

/// Each folder also as macOS spells it through its links: `/tmp`,
/// `/var` and `/etc` for `/private/...`, as CMake writes them (review of
/// 52dc4e1, P2-5).
fn with_link_spellings(v: &mut Vec<String>) {
    let more: Vec<String> =
        v.iter().filter_map(|r| ["/private/tmp/", "/private/var/", "/private/etc/"].iter().find(|x| r.starts_with(*x)).map(|_| r["/private".len()..].to_string())).collect();
    v.extend(more);
    v.retain(|r| r.len() > 1);
    v.sort();
    v.dedup();
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

/// A program as the loader sees it, part by part: what each part is, and
/// its bytes. Debug information, the Mach-O UUID and code signature, the
/// ELF build ID (each a digest of everything, debug information included)
/// and the local symbols are not part of it; everything the loader reads
/// is: on Mach-O every load command, every section outside `__DWARF`, the
/// fixup, bind, export and function-start tables, and the imported,
/// exported and indirect symbols by name; on ELF the entry point, every
/// program header and every allocated section (its dynamic symbols,
/// relocations and needed libraries among them). Little-endian 64-bit
/// executables only.
type Program<'a> = Vec<(String, std::borrow::Cow<'a, [u8]>)>;

fn program(b: &[u8]) -> Result<Program<'_>, String> {
    let u32_at = |o: usize| b.get(o..o + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()));
    match u32_at(0) {
        Some(0xfeed_facf) => macho(b),
        _ if b.starts_with(b"\x7fELF") => elf(b),
        _ => Err("it is not a little-endian 64-bit Mach-O or ELF executable, which this version compares".into()),
    }
}

fn macho(b: &[u8]) -> Result<Program<'_>, String> {
    use std::borrow::Cow;
    let bad = || "its load commands cannot be read".to_string();
    let u32_at = |o: usize| b.get(o..o + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap())).ok_or_else(bad);
    let u64_at = |o: usize| b.get(o..o + 8).map(|x| u64::from_le_bytes(x.try_into().unwrap())).ok_or_else(bad);
    let blob = |off: u32, size: u32| b.get(off as usize..off as usize + size as usize).ok_or_else(bad);
    let name16 = |o: usize| b.get(o..o + 16).map(|x| String::from_utf8_lossy(x).trim_end_matches('\0').to_string()).ok_or_else(bad);
    let mut out: Program = Vec::new();
    out.push(("the Mach-O header".into(), Cow::Borrowed(b.get(4..28).ok_or_else(bad)?)));
    let ncmds = u32_at(16)? as usize;
    let mut at = 32;
    let (mut symtab, mut dysymtab) = (None, None);
    for n in 0..ncmds {
        let (cmd, size) = (u32_at(at)?, u32_at(at + 4)? as usize);
        if size < 8 {
            return Err(bad());
        }
        let raw = b.get(at..at.checked_add(size).ok_or_else(bad)?).ok_or_else(bad)?;
        let label = |what: &str| format!("load command {n} ({what})");
        match cmd {
            // LC_SEGMENT_64
            0x19 => {
                let seg = name16(at + 8)?;
                if seg == "__LINKEDIT" {
                    // its size follows the symbol and string tables, which
                    // hold debug map entries; its contents are compared below
                    out.push((label("segment __LINKEDIT address"), Cow::Owned(u64_at(at + 24)?.to_le_bytes().to_vec())));
                } else if seg != "__DWARF" {
                    out.push((label(&format!("segment {seg}")), Cow::Borrowed(raw)));
                    for k in 0..u32_at(at + 64)? as usize {
                        let h = at + 72 + k * 80;
                        let (sect, size, offset, flags) = (name16(h)?, u64_at(h + 40)?, u32_at(h + 48)?, u32_at(h + 64)?);
                        let zerofill = matches!(flags & 0xff, 0x1 | 0xc | 0x12);
                        if !zerofill && size > 0 {
                            let end = (offset as usize).checked_add(usize::try_from(size).map_err(|_| bad())?).ok_or_else(bad)?;
                            out.push((format!("section {seg},{sect}"), Cow::Borrowed(b.get(offset as usize..end).ok_or_else(bad)?)));
                        }
                    }
                }
            }
            // LC_UUID, LC_CODE_SIGNATURE: digests of the whole file
            0x1b | 0x1d => {}
            // LC_SYMTAB, LC_DYSYMTAB: offsets into __LINKEDIT; the symbols
            // the loader uses are compared by name below
            0x2 => symtab = Some((u32_at(at + 8)?, u32_at(at + 12)?, u32_at(at + 16)?, u32_at(at + 20)?)),
            0xb => dysymtab = Some((u32_at(at + 56)?, u32_at(at + 60)?)),
            // LC_DYLD_INFO(_ONLY): rebase, bind, weak bind, lazy bind, export
            0x22 | 0x8000_0022 => {
                for (k, what) in ["rebase", "bind", "weak bind", "lazy bind", "export"].iter().enumerate() {
                    out.push((format!("the {what} table"), Cow::Borrowed(blob(u32_at(at + 8 + 8 * k)?, u32_at(at + 12 + 8 * k)?)?)));
                }
            }
            // a table in __LINKEDIT: its contents, not where it is
            // (segment split info, function starts, data in code, code
            // signing DRs, optimisation hints, exports trie, chained fixups,
            // atom info)
            0x1e | 0x26 | 0x29 | 0x2b | 0x2e | 0x36 | 0x8000_0033 | 0x8000_0034 => {
                out.push((label(&format!("table {cmd:#x}")), Cow::Borrowed(blob(u32_at(at + 8)?, u32_at(at + 12)?)?)));
            }
            _ => out.push((label(&format!("{cmd:#x}")), Cow::Borrowed(raw))),
        }
        at += size;
    }
    // the symbols the loader binds and exports, by name
    let (symoff, nsyms, stroff, strsize) = symtab.ok_or("it has no symbol table")?;
    let strings = blob(stroff, strsize)?;
    let name = |strx: u32| strings.get(strx as usize..).map(|s| &s[..s.iter().position(|&c| c == 0).unwrap_or(s.len())]).unwrap_or_default();
    let (mut imported, mut exported, mut names) = (Vec::new(), Vec::new(), Vec::new());
    for k in 0..nsyms as usize {
        let e = symoff as usize + k * 16;
        let (strx, ty, sect, desc, value) = (u32_at(e)?, *b.get(e + 4).ok_or_else(bad)?, *b.get(e + 5).ok_or_else(bad)?, b.get(e + 6..e + 8).ok_or_else(bad)?, u64_at(e + 8)?);
        names.push(name(strx));
        if ty & 0xe0 != 0 || ty & 0x01 == 0 {
            continue; // a debug map entry, or a local symbol
        }
        let mut line = name(strx).to_vec();
        if ty & 0x0e == 0 {
            line.extend(format!(" from library {}", desc[1]).as_bytes());
            imported.push(line);
        } else {
            line.extend(format!(" in section {sect} at {value:#x}").as_bytes());
            exported.push(line);
        }
    }
    let mut indirect = Vec::new();
    if let Some((off, n)) = dysymtab {
        for k in 0..n as usize {
            let x = u32_at(off as usize + k * 4)?;
            indirect.push(match x {
                0x8000_0000 => b"(local)".to_vec(),
                0x4000_0000 | 0xc000_0000 => b"(absolute)".to_vec(),
                x => names.get(x as usize).ok_or_else(bad)?.to_vec(),
            });
        }
    }
    for (what, v) in [("the imported symbols", imported), ("the exported symbols", exported), ("the indirect symbols", indirect)] {
        out.push((what.into(), Cow::Owned(v.join(&b'\n'))));
    }
    Ok(out)
}

fn elf(b: &[u8]) -> Result<Program<'_>, String> {
    use object::{Object, ObjectSection, SectionFlags};
    use std::borrow::Cow;
    let bad = || "its program headers cannot be read".to_string();
    if b.get(4..6) != Some(&[2, 1][..]) {
        return Err("it is not a little-endian 64-bit ELF executable, which this version compares".into());
    }
    let u16_at = |o: usize| b.get(o..o + 2).map(|x| u16::from_le_bytes(x.try_into().unwrap())).ok_or_else(bad);
    let u64_at = |o: usize| b.get(o..o + 8).map(|x| u64::from_le_bytes(x.try_into().unwrap())).ok_or_else(bad);
    let mut out: Program = vec![("the ELF header".into(), Cow::Borrowed(b.get(16..0x28).ok_or_else(bad)?))];
    let (phoff, phentsize, phnum) = (u64_at(0x20)? as usize, u16_at(0x36)? as usize, u16_at(0x38)? as usize);
    for k in 0..phnum {
        let start = k.checked_mul(phentsize).and_then(|x| x.checked_add(phoff)).ok_or_else(bad)?;
        out.push((format!("program header {k}"), Cow::Borrowed(b.get(start..start.checked_add(phentsize).ok_or_else(bad)?).ok_or_else(bad)?)));
    }
    let file = object::File::parse(b).map_err(|e| format!("it is not an executable this reads ({e})"))?;
    for s in file.sections() {
        let name = s.name().unwrap_or_default().to_string();
        let SectionFlags::Elf { sh_flags } = s.flags() else { continue };
        if sh_flags & u64::from(object::elf::SHF_ALLOC) == 0 || name == ".note.gnu.build-id" {
            continue;
        }
        let data = s.data().map_err(|e| format!("section {name} cannot be read ({e})"))?;
        out.push((format!("section {name} at {:#x}, {} bytes", s.address(), s.size()), Cow::Borrowed(data)));
    }
    Ok(out)
}

/// Whether two programs differ in a part that holds, in each, its own build
/// folder's path. Parts are paired by what they are, without where they are
/// or their size: an ELF section's label carries both, and a path of
/// another length moves and resizes it.
fn holds_build_folder(a: &Program, b: &Program, a_roots: &[String], b_roots: &[String]) -> bool {
    let part = |w: &str| w.split(" at 0x").next().unwrap_or(w).to_string();
    let embeds = |bytes: &[u8], roots: &[String]| roots.iter().any(|root| contains(bytes, root.as_bytes()));
    a.iter().zip(b).any(|((wx, x), (wy, y))| part(wx) == part(wy) && x != y && embeds(x, a_roots) && embeds(y, b_roots))
}

/// The first part in which two programs differ: what it is, and its bytes
/// in each.
fn first_difference<'a>(a: &'a Program, b: &'a Program) -> Option<(String, &'a [u8], &'a [u8])> {
    for k in 0..a.len().max(b.len()) {
        match (a.get(k), b.get(k)) {
            (Some((x, xb)), Some((y, yb))) if x == y && xb == yb => {}
            (Some((x, xb)), Some((y, yb))) if x == y => return Some((x.clone(), xb, yb)),
            (x, y) => {
                let what = |p: Option<&(String, std::borrow::Cow<[u8]>)>| p.map_or("nothing".to_string(), |p| p.0.clone());
                return Some((format!("its layout ({} where the reference executable has {})", what(x), what(y)), &[], &[]));
            }
        }
    }
    None
}

/// Whether a compile is of C++: by its driver (`clang++`), a `-x c++`, or its
/// source's extension.
fn is_cxx(s: &Step) -> bool {
    let driver = s.argv.first().and_then(|p| Path::new(p).file_name()).is_some_and(|n| n.to_string_lossy().contains("++"));
    let language = s.argv.windows(2).any(|w| w[0] == "-x" && w[1].starts_with("c++")) || s.argv.iter().any(|a| a.starts_with("-xc++"));
    let source = s.argv.iter().position(|a| a == "-c").and_then(|k| s.argv.get(k + 1)).is_some_and(|src| {
        let ext = Path::new(src).extension().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
        ["cpp", "cc", "cxx", "C", "c++", "cp", "CPP", "mm"].contains(&ext.as_str())
    });
    driver || language || source
}

/// Whether a link input is LLVM's profile runtime, which the coverage
/// options link.
fn is_profile_runtime(p: &str) -> bool {
    Path::new(p).file_name().is_some_and(|n| n.to_string_lossy().starts_with("libclang_rt.profile"))
}

/// Whether a link input is a library.
fn is_library(w: &str) -> bool {
    [".a", ".so", ".dylib", ".tbd"].iter().any(|x| w.ends_with(x)) || w.contains(".so.")
}

fn canonical(p: &Path) -> String {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()).display().to_string()
}

fn sha(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}

fn short(d: &str) -> &str {
    &d[..d.len().min(12)]
}

/// The members of an `ar` archive (System V/GNU or BSD form), by name and
/// bytes, symbol tables left out; `None` if `bytes` is not an archive.
pub fn archive_members(bytes: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let mut at = 8;
    if !bytes.starts_with(b"!<arch>\n") {
        return None;
    }
    let mut out = Vec::new();
    let mut long: &[u8] = &[];
    while at + 60 <= bytes.len() {
        let header = &bytes[at..at + 60];
        let field = |a: usize, b: usize| String::from_utf8_lossy(&header[a..b]).trim_end().to_string();
        let name = field(0, 16);
        let size: usize = field(48, 58).trim().parse().ok()?;
        let start = at + 60;
        let body = bytes.get(start..start + size)?;
        at = start + size + (size % 2);
        let (name, data) = if let Some(n) = name.strip_prefix("#1/") {
            let n: usize = n.parse().ok()?;
            let raw = body.get(..n)?;
            (String::from_utf8_lossy(raw).trim_end_matches('\0').to_string(), &body[n..])
        } else if name == "//" {
            long = body;
            continue;
        } else if let Some(off) = name.strip_prefix('/').and_then(|o| o.parse::<usize>().ok()) {
            let rest = long.get(off..)?;
            let end = rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len());
            (String::from_utf8_lossy(&rest[..end]).trim_end_matches('/').to_string(), body)
        } else {
            (name.trim_end_matches('/').to_string(), body)
        };
        if name.is_empty() || name == "/SYM64" || name.starts_with("__.SYMDEF") {
            continue;
        }
        out.push((name, data.to_vec()));
    }
    Some(out)
}

/// The arguments of `set(CMAKE_DEPENDS_DEPENDENCY_FILES ...)` in a
/// `DependInfo.cmake`: source, object, compiler kind, dependency file, for
/// each object. Objects and dependency files are relative to the top
/// build folder.
pub fn dependency_files(info: &str) -> Vec<String> {
    let Some(start) = info.find("set(CMAKE_DEPENDS_DEPENDENCY_FILES") else { return Vec::new() };
    let body = &info[start + "set(CMAKE_DEPENDS_DEPENDENCY_FILES".len()..];
    let body = &body[..body.find(')').unwrap_or(body.len())];
    let mut out = Vec::new();
    let mut chars = body.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            let mut s = String::new();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => s.extend(chars.next()),
                    '"' => break,
                    c => s.push(c),
                }
            }
            out.push(s);
        }
    }
    out
}

/// The inputs a make-style dependency file names after its target, with
/// `\ ` read as a space and line continuations joined. Only the first
/// rule's prerequisites: GNU ld's `--dependency-file` (and an `-MP`
/// compile) adds an empty rule for every input after it (`path:`), which
/// names no further input (Ubuntu CI of #44: each input was read again as
/// `path:`, a file that does not exist).
pub fn depfile_inputs(text: &str) -> Vec<String> {
    let body = text.split_once(": ").map(|(_, b)| b).or_else(|| text.split_once(":\n").map(|(_, b)| b)).or_else(|| text.split_once(':').map(|(_, b)| b)).unwrap_or("");
    let (mut out, mut cur) = (Vec::new(), String::new());
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&' ') => {
                cur.push(' ');
                chars.next();
            }
            // a continuation, `\r\n` included
            '\\' if matches!(chars.peek(), Some('\n') | Some('\r')) => {
                if chars.next() == Some('\r') && chars.peek() == Some(&'\n') {
                    chars.next();
                }
            }
            // an unescaped end of line ends the rule
            '\n' | '\r' => break,
            c if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// The words of a POSIX shell command line: quotes and backslashes
/// resolved, no expansion.
pub fn shell_words(s: &str) -> Vec<String> {
    let (mut out, mut cur, mut any) = (Vec::new(), String::new(), false);
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                any = true;
                for c in chars.by_ref() {
                    if c == '\'' {
                        break;
                    }
                    cur.push(c);
                }
            }
            '"' => {
                any = true;
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' if matches!(chars.peek(), Some('"') | Some('\\') | Some('$') | Some('`')) => cur.extend(chars.next()),
                        c => cur.push(c),
                    }
                }
            }
            '\\' => {
                any = true;
                cur.extend(chars.next());
            }
            c if c.is_whitespace() => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                any = false;
            }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GNU ld's `--dependency-file`, as Ubuntu 22.04's binutils 2.38 writes
    /// it: the rule, then an empty rule per input. Only the rule's inputs
    /// count; none is read with a trailing colon (Ubuntu CI of #44).
    #[test]
    fn a_gnu_ld_dependency_file_names_each_input_once() {
        let gnu = "m: /lib/x86_64-linux-gnu/Scrt1.o /lib/x86_64-linux-gnu/crti.o \\\n /usr/lib/gcc/x86_64-linux-gnu/14/crtbeginS.o m.o \\\n /usr/lib/gcc/x86_64-linux-gnu/14/libgcc.a\n\n/lib/x86_64-linux-gnu/Scrt1.o:\n\n/lib/x86_64-linux-gnu/crti.o:\n\n/usr/lib/gcc/x86_64-linux-gnu/14/crtbeginS.o:\n\nm.o:\n\n/usr/lib/gcc/x86_64-linux-gnu/14/libgcc.a:\n";
        let want =
            ["/lib/x86_64-linux-gnu/Scrt1.o", "/lib/x86_64-linux-gnu/crti.o", "/usr/lib/gcc/x86_64-linux-gnu/14/crtbeginS.o", "m.o", "/usr/lib/gcc/x86_64-linux-gnu/14/libgcc.a"];
        assert_eq!(depfile_inputs(gnu), want);
        // lld's form: the target alone on the first line
        let lld = "m2: \\\n /lib/x86_64-linux-gnu/Scrt1.o \\\n m.o\n\n/lib/x86_64-linux-gnu/Scrt1.o:\n\nm.o:\n";
        assert_eq!(depfile_inputs(lld), ["/lib/x86_64-linux-gnu/Scrt1.o", "m.o"]);
        // CRLF continuations, an escaped space, and a compile depfile as clang writes it
        assert_eq!(depfile_inputs("a.o: a\\ b.c \\\r\n c.h\r\n\r\nc.h:\r\n"), ["a b.c", "c.h"]);
        assert_eq!(depfile_inputs("CMakeFiles/s.dir/a.c.o: /src/a.c /src/a.h \\\n  /usr/include/stdio.h\n"), ["/src/a.c", "/src/a.h", "/usr/include/stdio.h"]);
    }

    /// A coverage compile by `argv`: whether it has code without the
    /// options, whether its object carries records, the functions none covers.
    fn compile(argv: &[&str], code: Option<bool>, mapped: Option<bool>, unmeasured: &[&str]) -> Step {
        Step {
            kind: "compile".into(),
            argv: argv.iter().map(|a| a.to_string()).collect(),
            has_code: code,
            coverage_mapped: mapped,
            unmeasured_functions: unmeasured.iter().map(|f| f.to_string()).collect(),
            ..serde_json::from_str(r#"{"kind":"compile","cwd":"/","argv":[],"output":{"path":"/a.o","sha256":""},"inputs":[]}"#).unwrap()
        }
    }

    /// Review of 52dc4e1, P1 B: the option that counts is the last one.
    /// Review of f687ced, P1 B: no code, measured code and code no record
    /// covers are told apart, and only positive evidence of no code needs
    /// no record.
    #[test]
    fn a_later_no_form_turns_the_coverage_options_off() {
        let on = ["cc", "-fprofile-instr-generate", "-fcoverage-mapping", "-c", "a.c"];
        assert!(missing_instrumentation(&compile(&on, Some(true), Some(true), &[])).is_empty(), "measured");
        assert!(missing_instrumentation(&compile(&on, Some(false), Some(false), &[])).is_empty(), "no code without the options");
        let off = ["cc", "-fprofile-instr-generate", "-fcoverage-mapping", "-c", "a.c", "-fno-profile-instr-generate", "-fno-coverage-mapping"];
        assert_eq!(missing_instrumentation(&compile(&off, Some(true), Some(false), &[])), INSTRUMENTATION.to_vec());
        let again = ["cc", "-fno-coverage-mapping", "-fprofile-instr-generate", "-fcoverage-mapping", "-c", "a.c"];
        assert!(missing_instrumentation(&compile(&again, Some(true), Some(true), &[])).is_empty());
        // the arguments say yes, the object says no
        assert_eq!(missing_instrumentation(&compile(&on, Some(true), Some(false), &[])), vec!["coverage records in its object"]);
        // a function left out: the unit's other records do not cover it
        assert_eq!(missing_instrumentation(&compile(&on, Some(true), Some(true), &["control"])), vec!["measurement of control, left out of it"]);
        // both, when an excluded function is the unit's only one
        assert_eq!(missing_instrumentation(&compile(&on, Some(true), Some(false), &["control"])).len(), 2);
        // a record that does not say is not measured
        assert_eq!(missing_instrumentation(&compile(&on, None, Some(true), &[])), vec!["a record of whether its object has code"]);
        // unless the step is already unresolved (a precompiled header): it is
        // withheld at ingest for that, and prepare does not refuse it
        // (review of 72971a3, P2 C)
        let mut pch = compile(&on, None, None, &[]);
        pch.unresolved.push("it makes a precompiled header, which this version does not compare".into());
        assert!(missing_instrumentation(&pch).is_empty());
    }

    /// Review of 72971a3, P2 D: a C++ constructor or destructor entry point
    /// forwards to the base variant; only a plain nested name is read.
    #[test]
    fn a_constructor_entry_point_is_measured_through_its_base_variant() {
        // a template constructor's entry point is not read: not shown
        // measured, never taken for its base variant (matrix U2)
        assert_eq!(base_variant("_ZN1GIiEC1IdEET_"), None);
        assert_eq!(base_variant("_ZN7ReadingC1Ei").as_deref(), Some("_ZN7ReadingC2Ei"));
        assert_eq!(base_variant("_ZN7ReadingC3Ev").as_deref(), Some("_ZN7ReadingC2Ev"));
        assert_eq!(base_variant("_ZN7ReadingD1Ev").as_deref(), Some("_ZN7ReadingD2Ev"));
        assert_eq!(base_variant("_ZN7ReadingD0Ev").as_deref(), Some("_ZN7ReadingD2Ev"));
        assert_eq!(base_variant("_ZN2ns7ReadingC1Ev").as_deref(), Some("_ZN2ns7ReadingC2Ev"));
        assert_eq!(base_variant("_ZNSt3fooC1Ev").as_deref(), Some("_ZNSt3fooC2Ev"));
        // the base variant itself, an ordinary method, a class named like a
        // code, a template: none
        for n in ["_ZN7ReadingC2Ev", "_ZN7ReadingD2Ev", "_ZNK5Plain2okEv", "_ZN3AC14callEv", "_ZN3FooIiEC1Ev", "_Z3usei", "main", "_ZN7Reading"] {
            assert_eq!(base_variant(n), None, "{n}");
        }
    }

    fn doc(root: &str) -> Steps {
        Steps {
            schema: STEPS_SCHEMA.into(),
            proof_revision: Some(PROOF_REVISION),
            root: root.into(),
            roots: vec![format!("/private{root}")],
            generator: "Unix Makefiles".into(),
            steps: Vec::new(),
        }
    }

    fn step(kind: &str, out: &str, argv: &str) -> Step {
        Step {
            kind: kind.into(),
            argv: words(argv),
            output: FileDigest { path: out.into(), sha256: format!("sha-of-{out}") },
            code_sha256: Some("code".into()),
            shadow_code_sha256: Some("code".into()),
            preprocessed_equal: Some(true),
            ..compile(&[], None, None, &[])
        }
    }

    /// The findings of [`check`] on two records written as given: `None`
    /// writes nothing in that record's place.
    fn checked(reference: &serde_json::Value, coverage: &serde_json::Value) -> Equivalence {
        let t = tempfile::tempdir().unwrap();
        let (r, c) = (t.path().join("r.json"), t.path().join("c.json"));
        std::fs::write(&r, serde_json::to_vec(reference).unwrap()).unwrap();
        std::fs::write(&c, serde_json::to_vec(coverage).unwrap()).unwrap();
        let nowhere = t.path().join("nothing");
        check(&Inputs {
            reference_steps: &r,
            coverage_steps: &c,
            reference_executable: &nowhere,
            analysis_build: Path::new("/b/analysis"),
            analysis_executable: &nowhere,
            analysis_executable_sha256: None,
            coverage_executable: &nowhere,
            coverage_executable_sha256: "",
        })
    }

    /// Matrix E3 and E7 (review of d43d765, 03-A): a record of another proof
    /// format -- the revision absent, older or newer, or another schema -- on
    /// either side or both, is the one finding, naming its side, and nothing
    /// else is derived from it, however the records differ.
    #[test]
    fn a_record_of_another_proof_format_is_the_one_finding() {
        let mut current = doc("/b/ref");
        current.steps.push(step("compile", "/b/ref/a.o", "/cc -O0 -c a.c"));
        let current = serde_json::to_value(&current).unwrap();
        let mut other = current.clone();
        other["steps"][0]["argv"] = serde_json::json!(["/cc", "-O2", "-c", "a.c"]);
        let with = |v: &serde_json::Value, edit: &dyn Fn(&mut serde_json::Value)| {
            let mut v = v.clone();
            edit(&mut v);
            v
        };
        let absent = |v: &mut serde_json::Value| {
            v.as_object_mut().unwrap().remove("proof_revision");
        };
        let older = |v: &mut serde_json::Value| v["proof_revision"] = 0.into();
        let newer = |v: &mut serde_json::Value| v["proof_revision"] = (PROOF_REVISION + 1).into();
        let schema = |v: &mut serde_json::Value| {
            v["schema"] = "butterfly-build-steps/1".into();
            v.as_object_mut().unwrap().remove("proof_revision");
        };
        type Edit<'a> = &'a dyn Fn(&mut serde_json::Value);
        let cases: [(Edit, &str); 4] = [
            (&absent, "names no proof revision"),
            (&older, "is of proof revision 0, made by an earlier check"),
            (&newer, "made by a later version of Butterfly"),
            (&schema, "is a \"butterfly-build-steps/1\" record"),
        ];
        for (edit, says) in cases {
            for (r, c, sides) in [
                (with(&current, edit), other.clone(), vec!["reference"]),
                (current.clone(), with(&other, edit), vec!["coverage"]),
                (with(&current, edit), with(&other, edit), vec!["reference", "coverage"]),
            ] {
                let e = checked(&r, &c);
                assert_eq!(e.status, Status::Unavailable, "{says}: {e:?}");
                assert_eq!(e.findings.len(), 1, "{says} {sides:?}: only the proof format, not the -O difference: {e:?}");
                let f = &e.findings[0];
                for side in &sides {
                    assert!(f.contains(&format!("the {side} build's record of its steps")) && f.contains(says), "{side}: {f}");
                }
                assert!(f.contains("Prepare both builds again (butterfly prepare --analysis-build /b/analysis), then collect again"), "{f}");
            }
        }
        // the current format is read, and the difference is found
        let e = checked(&current, &other);
        assert!(e.findings.iter().any(|f| f.contains("compiled with other arguments")), "{e:?}");
    }

    /// Matrix C3c (B05.07): a compile or link made by another program is a
    /// mismatch; the same program through another spelling is equal.
    #[test]
    fn a_step_made_by_another_program_is_a_mismatch_and_a_link_to_the_same_is_not() {
        let tool = |path: &str, sha: &str| Some(FileDigest { path: path.into(), sha256: sha.into() });
        let (rd, cd) = (doc("/b/ref"), doc("/b/cov"));
        let (r, c) = (Side::new("reference", &rd), Side::new("coverage", &cd));
        let compare = |x: &Step, y: &Step| {
            let mut f = Findings::default();
            let (mut ra, mut ca) = (normalise(&r, &x.argv), normalise(&c, &y.argv));
            same_tool("<build>/a.o", x, y, &mut ra, &mut ca, &mut f);
            (f.mismatch, differ(&r, &c, &ra, &ca))
        };
        let (mut x, mut y) = (step("compile", "/b/ref/a.o", "/usr/bin/cc -c a.c"), step("compile", "/b/cov/a.o", "/opt/llvm/bin/clang -c a.c"));
        x.tool = tool("/opt/llvm/bin/clang-21", "aaaa");
        y.tool = tool("/opt/llvm/bin/clang-21", "aaaa");
        assert_eq!(compare(&x, &y), (vec![], None), "one compiler, two spellings");
        y.tool = tool("/opt/other/bin/clang-21", "bbbb");
        let (m, d) = compare(&x, &y);
        assert!(m.len() == 1 && m[0].contains("<build>/a.o is made by another program") && m[0].contains("/opt/other/bin/clang-21"), "{m:?}");
        assert_eq!(d, None, "the program is compared once, by its digest");
        // a record without the program's identity compares it as written
        x.tool = None;
        assert!(compare(&x, &y).1.is_some());
    }

    /// Matrix S11 (B05.13, B06.3): a link record gone from one build, the
    /// others intact, is a mismatch; and the executable the tests ran with
    /// no link in a record is unavailable.
    #[test]
    fn a_link_in_one_record_only_is_a_mismatch() {
        let (mut rd, mut cd) = (doc("/b/ref"), doc("/b/cov"));
        rd.steps.push(step("compile", "/b/ref/a.o", "/cc -c a.c"));
        cd.steps.push(step("compile", "/b/cov/a.o", "/cc -c a.c"));
        rd.steps.push(step("link", "/b/ref/app", "/cc /b/ref/a.o -o /b/ref/app"));
        let e = checked(&serde_json::to_value(&rd).unwrap(), &serde_json::to_value(&cd).unwrap());
        assert_eq!(e.status, Status::Mismatch, "{e:?}");
        assert!(e.findings.iter().any(|f| f == "<build>/app is linked in the reference build only"), "{e:?}");
    }

    /// Matrix C13 (review of 52dc4e1, P1 A): a reference object that refers
    /// to LLVM's profile runtime behaves otherwise when the coverage build
    /// links it: a mismatch. Matrix S11 (B05.13): a compile with no record of
    /// what it read is unavailable.
    #[test]
    fn a_reference_object_reaching_for_the_profile_runtime_is_a_mismatch() {
        let (mut rd, mut cd) = (doc("/b/ref"), doc("/b/cov"));
        let mut x = step("compile", "/b/ref/a.o", "/cc -c a.c");
        x.profile_references = vec!["___llvm_profile_write_file".into()];
        rd.steps.push(x);
        let mut y = step("compile", "/b/cov/a.o", "/cc -fprofile-instr-generate -fcoverage-mapping -c a.c");
        y.coverage_mapped = Some(true);
        y.has_code = Some(true);
        y.unresolved = vec!["it writes no dependency file (-MF), so what it read is not known".into()];
        cd.steps.push(y);
        let (r, c) = (Side::new("reference", &rd), Side::new("coverage", &cd));
        let (mut e, mut f) = (
            Equivalence { status: Status::Proven, findings: vec![], units: 0, libraries: Default::default(), shared_names: vec![], shared_sources: BTreeMap::new() },
            Findings::default(),
        );
        compare_compiles(&r, &c, &mut e, &mut f);
        assert!(f.mismatch.iter().any(|m| m.contains("<build>/a.o refers to LLVM's profile runtime (___llvm_profile_write_file)")), "{:?}", f.mismatch);
        assert!(f.unavailable.iter().any(|m| m.contains("the coverage build's compile of <build>/a.o: it writes no dependency file")), "{:?}", f.unavailable);
    }

    /// Matrix N8b (review of the matrix r2, P1): one profile name two linked
    /// units give is shared, unless every one of them is weak; an object
    /// linked twice, or an archive member, is one unit.
    #[test]
    fn a_profile_name_two_linked_units_give_is_found() {
        let mut cd = doc("/b/cov");
        let unit = |out: &str, src: &str, sha: &str, names: &[(&str, bool)]| Step {
            output: FileDigest { path: out.into(), sha256: sha.into() },
            cwd: "/b/cov".into(),
            profile_names: names.iter().map(|(n, s)| ProfileName { name: n.to_string(), shared: *s }).collect(),
            ..step("compile", out, &format!("/cc -c {src}"))
        };
        cd.steps.push(unit("/b/cov/a.o", "/src/a/sensor.c", "1", &[("sensor.c:limit", false), ("inl", true), ("left", false)]));
        cd.steps.push(unit("/b/cov/b.o", "/src/b/sensor.c", "2", &[("sensor.c:limit", false), ("inl", true), ("right", false)]));
        cd.steps.push(unit("/b/cov/c.o", "/src/c.c", "3", &[("left", false)]));
        let mut link = step("link", "/b/cov/app", "/cc a.o lib.a -o app");
        link.inputs = vec![FileDigest { path: "/b/cov/a.o".into(), sha256: "1".into() }, FileDigest { path: "/b/cov/lib.a".into(), sha256: "L".into() }];
        link.members.insert("/b/cov/lib.a".into(), vec!["2".into(), "1".into()]);
        cd.steps.push(link);
        let c = Side::new("coverage", &cd);
        let t = tempfile::tempdir().unwrap();
        let nowhere = t.path().join("x");
        let i = Inputs {
            reference_steps: &nowhere,
            coverage_steps: &nowhere,
            reference_executable: &nowhere,
            analysis_build: &nowhere,
            analysis_executable: &nowhere,
            analysis_executable_sha256: None,
            coverage_executable: Path::new("/b/cov/app"),
            coverage_executable_sha256: "",
        };
        let (mut e, mut f) = (
            Equivalence { status: Status::Proven, findings: vec![], units: 0, libraries: Default::default(), shared_names: vec![], shared_sources: BTreeMap::new() },
            Findings::default(),
        );
        shared_profile_names(&i, &c, &mut e, &mut f);
        // c.o, not linked, gives `left` too: not the program's
        assert_eq!(e.shared_names, ["sensor.c:limit"], "{:?}", f.unavailable);
        assert!(f.unavailable[0].contains("(/src/a/sensor.c, /src/b/sensor.c)"), "{:?}", f.unavailable);
    }

    fn words(s: &str) -> Vec<String> {
        s.split(' ').map(str::to_string).collect()
    }

    #[test]
    fn only_path_arguments_are_relocated_and_a_definition_is_compared_as_written() {
        let (rd, cd) = (doc("/b/ref"), doc("/b/cov"));
        let (r, c) = (Side::new("reference", &rd), Side::new("coverage", &cd));
        let a = normalise(&r, &words("/cc -I/b/ref/gen -I /private/b/ref/x -isystem/b/ref/s -DP=\"/b/ref/data\" -D Q=/b/ref -o CMakeFiles/a.o -c /src/a.c /b/ref/lib.a"));
        assert_eq!(a, words("/cc -I<build>/gen -I <build>/x -isystem<build>/s -DP=\"/b/ref/data\" -D Q=/b/ref -o CMakeFiles/a.o -c /src/a.c <build>/lib.a"));
        // the joined form ending at the folder itself (review of dca5b00, P1.5)
        assert_eq!(normalise(&c, &words("/cc -I/b/cov -fprofile-instr-generate -fcoverage-mapping -c x.c")), words("/cc -I<build> -c x.c"));
        assert_eq!(normalise(&r, &words("/cc -I/b/ref -c x.c")), words("/cc -I<build> -c x.c"));
        // a definition naming each build's folder is a difference of the
        // program, not of where it is built
        let (x, y) = (normalise(&r, &words("/cc -DP=\"/b/ref/data\" -c x.c")), normalise(&c, &words("/cc -DP=\"/b/cov/data\" -c x.c")));
        assert_eq!(differ(&r, &c, &x, &y).map(|d| d.0), Some(true));
        let (x, y) = (normalise(&r, &words("/cc -D P=/b/ref -c x.c")), normalise(&c, &words("/cc -D P=/b/cov -c x.c")));
        assert_eq!(differ(&r, &c, &x, &y).map(|d| d.0), Some(true));
        // a folder in a form not relocated cannot be compared
        let (x, y) = (normalise(&r, &words("/cc -Wl,-rpath,/b/ref/lib x.o")), normalise(&c, &words("/cc -Wl,-rpath,/b/cov/lib x.o")));
        let d = differ(&r, &c, &x, &y).unwrap();
        assert!(!d.0 && d.1.contains("does not relocate"), "{d:?}");
        // and a real difference elsewhere outranks it
        let (x, y) = (normalise(&r, &words("/cc -Wl,-rpath,/b/ref/lib -O0 x.o")), normalise(&c, &words("/cc -Wl,-rpath,/b/cov/lib -O2 x.o")));
        assert_eq!(differ(&r, &c, &x, &y).map(|d| d.0), Some(true));
    }

    #[test]
    fn archive_members_are_read_in_both_forms_without_their_symbol_tables() {
        let header = |name: &str, size: usize| format!("{name:<16}{:<12}{:<6}{:<6}{:<8}{size:<10}`\n", 0, 0, 0, 644).into_bytes();
        // BSD: a long name written after the header, and a symbol table
        let mut bsd = b"!<arch>\n".to_vec();
        bsd.extend(header("#1/20", 20 + 4));
        bsd.extend(b"__.SYMDEF SORTED\0\0\0\0abcd");
        bsd.extend(header("#1/12", 12 + 3));
        bsd.extend(b"sensor.c.o\0\0xyz\n");
        assert_eq!(archive_members(&bsd), Some(vec![("sensor.c.o".to_string(), b"xyz".to_vec())]));
        // GNU: a symbol table, a long-name table and a short name
        let mut gnu = b"!<arch>\n".to_vec();
        gnu.extend(header("/", 2));
        gnu.extend(b"st");
        gnu.extend(header("//", 24));
        gnu.extend(b"a_rather_long_name.o/\n\n\n");
        gnu.extend(header("/0", 1));
        gnu.extend(b"L\n");
        gnu.extend(header("short.o/", 2));
        gnu.extend(b"Sh");
        assert_eq!(archive_members(&gnu), Some(vec![("a_rather_long_name.o".to_string(), b"L".to_vec()), ("short.o".to_string(), b"Sh".to_vec())]));
        assert_eq!(archive_members(b"not an archive"), None);
    }

    #[test]
    fn a_program_holding_its_build_folder_is_told_on_elf_where_the_path_resizes_a_section() {
        use std::borrow::Cow;
        let roots = |r: &str| vec![r.to_string()];
        let prog = |rodata: &[u8]| -> Program {
            let size = rodata.len();
            vec![
                ("program header 2".into(), Cow::Owned(size.to_le_bytes().to_vec())),
                (format!("section .rodata at {:#x}, {size} bytes", 0x1000), Cow::Owned(rodata.to_vec())),
                (format!("section .data at {:#x}, 8 bytes", 0x2000 + size), Cow::Owned(vec![0; 8])),
            ]
        };
        let analysis = prog(b"x\0/tmp/sensor project/build/data\0");
        let reference = prog(b"x\0/tmp/sensor project-builds/ref-0123/data\0");
        assert!(holds_build_folder(&analysis, &reference, &roots("/tmp/sensor project/build"), &roots("/tmp/sensor project-builds/ref-0123")));
        // the same sections differing without the paths: not the folder
        let other = prog(b"x\0something else of another length\0");
        assert!(!holds_build_folder(&analysis, &other, &roots("/tmp/sensor project/build"), &roots("/tmp/sensor project-builds/ref-0123")));
        // a folder named only in one of them: not the folder
        assert!(!holds_build_folder(&analysis, &reference, &roots("/tmp/sensor project/build"), &roots("/elsewhere")));
    }

    #[test]
    fn a_program_is_what_the_loader_reads_not_its_debug_information() {
        let me = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let p = program(&me).unwrap();
        assert!(p.iter().any(|(w, _)| w.contains("text")), "{:?}", p.iter().map(|x| &x.0).collect::<Vec<_>>());
        assert!(!cfg!(target_os = "macos") || p.iter().any(|(w, _)| w == "the imported symbols"));
        // `.debug_gdb_scripts` is loaded: rustc marks it so in an ELF image
        assert!(!p.iter().any(|(w, _)| w.contains("__DWARF") || (w.contains(".debug") && !w.contains(".debug_gdb_scripts"))));
        assert_eq!(first_difference(&p, &program(&me).unwrap()), None);
        assert!(program(b"not an executable").is_err());
    }

    #[test]
    fn shell_words_resolve_quotes_and_escapes_as_cmake_writes_them() {
        assert_eq!(shell_words(r#"clang -DNAME=\"x\" -I"/a b" 'c d' e\ f"#), ["clang", "-DNAME=\"x\"", "-I/a b", "c d", "e f"]);
        assert_eq!(shell_words("a  ''  b"), ["a", "", "b"]);
    }

    #[test]
    fn a_dependency_file_lists_its_inputs_with_escaped_spaces() {
        let d = "CMakeFiles/x.dir/a.c.o: \\\n  /p/my\\ dir/a.c \\\n  /p/h.h\n";
        assert_eq!(depfile_inputs(d), ["/p/my dir/a.c", "/p/h.h"]);
        assert!(depfile_inputs("x.o:\n").is_empty());
    }

    #[test]
    fn dependency_files_are_read_from_depend_info_in_fours() {
        let info = "set(CMAKE_DEPENDS_DEPENDENCY_FILES\n  \"/p/a.c\" \"sub/CMakeFiles/t.dir/a.c.o\" \"gcc\" \"sub/CMakeFiles/t.dir/a.c.o.d\"\n  )\n";
        assert_eq!(dependency_files(info), ["/p/a.c", "sub/CMakeFiles/t.dir/a.c.o", "gcc", "sub/CMakeFiles/t.dir/a.c.o.d"]);
    }

    #[test]
    fn the_summary_leaves_out_the_system_and_compiler_libraries_on_linux_and_macos() {
        for p in [
            "/usr/lib/gcc/x86_64-linux-gnu/14/libgcc.a",
            "/usr/lib/x86_64-linux-gnu/libc.so.6",
            "/lib64/ld-linux-x86-64.so.2",
            "/opt/gcc-14/lib/gcc/x86_64-linux-gnu/14/libgcc.a",
            "/usr/lib/llvm-18/lib/clang/18/lib/linux/libclang_rt.profile-x86_64.a",
            "/Library/Developer/CommandLineTools/SDKs/MacOSX.sdk/usr/lib/libSystem.tbd",
        ] {
            assert!(system_library(p), "{p}");
        }
        for p in ["/home/me/sensor/build/lib/libsensor_lib.a", "/usr/local/lib/libvendor.a", "/opt/vendor/lib/libdriver.so"] {
            assert!(!system_library(p), "{p}");
        }
    }
}

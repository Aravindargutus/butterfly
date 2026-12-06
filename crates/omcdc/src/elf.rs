//! The flight ELF (BF-OMCDC-030): its loadable segments, its `.text`, its
//! DWARF line table, and a disassembly listing checked against its bytes.
//!
//! - [`FlightElf::segments`] are every `PT_LOAD` segment at its physical
//!   load address: its file-backed bytes, and its zero-filled tail (`.bss`)
//!   as a range of zeros. The plugin hashes the same ranges in guest memory
//!   before the first guest instruction runs, so a run can be shown to have
//!   started from exactly this ELF's loaded state.
//! - [`FlightElf::decode`] disassembles the ELF's own bytes (review of
//!   51360f8: no separately supplied listing, whose mnemonics could differ
//!   from the bytes), splits the result into functions, and refuses it
//!   unless it covers `.text` word for word.
//! - [`FlightElf::line_of`] reads the DWARF line table of the ELF itself.
//!   A source file is identified by its path resolved against its
//!   compilation unit's directory (review of d5cef97): two packages that
//!   each record `src/guard.rs` are two files.
//!
//! What is trusted: the line table is the compiler's statement of where
//! code comes from, bound to the ELF by its digest. Missing, line-0 or
//! unreadable rows are treated as unknown by the mapper; a table forged to
//! say something plausible but false cannot be detected from the ELF.

use crate::map::Insn;
use crate::reconstruct::{ImageRegion, BOUNDARY_SYMBOL};
use crate::trace::{sha256_hex, Segment};
use object::{Object, ObjectSection};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Where an address's code comes from in the source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourcePos {
    /// The file's path, resolved against its compilation unit's directory
    /// and normalised. A relative path no directory resolves is qualified
    /// by its unit (`<unit 0x…>/…`). Its absolute identity is unknown.
    pub file: String,
    /// 0 when the row names no line (or its file cannot be read).
    pub line: u32,
    /// 0 when the row has no column.
    pub col: u32,
}

/// A parsed flight ELF.
#[derive(Clone, Debug)]
pub struct FlightElf {
    bytes: Vec<u8>,
    digest: String,
    segments: Vec<(Segment, Vec<u8>)>,
    text: (u64, Vec<u8>),
    /// Executable sections other than `.text` (name, size).
    other_exec: Vec<(String, u64)>,
    /// Evidence of load-time relocations or unsupported loader metadata.
    relocated: Vec<String>,
    /// A loadable segment that runs at another address than it loads at.
    moved: Option<(u64, u64)>,
    /// Function symbols by name.
    symbols: BTreeMap<String, Vec<FunctionSymbol>>,
    /// Every named symbol's address, whatever its type.
    named: Vec<(String, u64)>,
    /// The compilation units covering each instruction.
    units: Units,
    /// Row start → position (`None`: an end of sequence).
    rows: BTreeMap<u64, SourcePos>,
    instances: Vec<Instance>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FunctionSymbol {
    addr: u64,
    in_text: bool,
}

/// The ELF's `.text`, decoded from its own bytes.
#[derive(Clone, Debug)]
pub struct Decoded {
    /// The disassembler and its version (`llvm-objdump --version`'s first
    /// two lines), for the record: it is a tool whose output is trusted.
    pub decoder: String,
    pub functions: Vec<Function>,
}

/// The largest zero-filled segment tail verified (64 MiB).
const MAX_ZERO_FILL: u64 = 64 << 20;

/// One piece of code the debug information says a source function was
/// compiled into: a function of its own, or a body inlined into another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instance {
    /// Where the source function is declared (its file, resolved as in
    /// [`SourcePos`], and line). An empty file: the declaration could not
    /// be read.
    pub file: String,
    pub line: u32,
    pub name: String,
    /// The address ranges it occupies (start, end).
    pub ranges: Vec<(u64, u64)>,
    /// Whether it is inlined into another function.
    pub inlined: bool,
    /// Where in `.debug_info` the unit holding its declaration starts, when
    /// the declaration is reached through a reference into another unit (its
    /// file is then not resolved, and empty): whether that unit names a
    /// source file says whether the declaration can be in it. References
    /// are followed from unit to unit to the entry that carries the
    /// declaration. [`u64::MAX`] when that cannot be done: a reference into
    /// another section or past every unit, an entry that cannot be read, or
    /// a chain with no declaration (review of cb634ae).
    pub declared_in: Option<u64>,
}

impl Instance {
    pub fn contains(&self, addr: u64) -> bool {
        self.ranges.iter().any(|&(a, b)| a <= addr && addr < b)
    }
    /// The bytes it occupies.
    pub fn size(&self) -> u64 {
        self.ranges.iter().map(|&(a, b)| b - a).sum()
    }
}

/// The file name [`SourcePos`] gives an address two line sequences place
/// differently (code folded by the linker, or a discarded function's rows
/// left over live code).
pub const CONFLICTING_ROWS: &str = "<conflicting rows>";

/// One function of a listing.
#[derive(Clone, Debug)]
pub struct Function {
    pub symbol: String,
    pub insns: Vec<Insn>,
}

/// Identify relocation tables by loader metadata. Unknown extensions may
/// describe an encoding this mapper does not understand. The caller also
/// checks the allocated relocation sections for static images.
fn dynamic_relocation(entries: &[(u64, u64)]) -> Option<String> {
    use object::elf::*;
    // DT_RELR and friends are newer than the pinned object crate's constants.
    const DT_RELRSZ: u32 = 35;
    const DT_RELR: u32 = 36;
    const DT_RELRENT: u32 = 37;
    for &(tag, value) in entries {
        let reason = match u32::try_from(tag).ok() {
            Some(DT_REL | DT_RELA | DT_RELR | DT_JMPREL) => {
                let size_tag = match tag as u32 {
                    DT_REL => DT_RELSZ,
                    DT_RELA => DT_RELASZ,
                    DT_RELR => DT_RELRSZ,
                    _ => DT_PLTRELSZ,
                };
                if entries.contains(&(size_tag.into(), 0)) {
                    continue;
                }
                "relocation table"
            }
            Some(DT_RELSZ | DT_RELASZ | DT_RELRSZ | DT_PLTRELSZ | DT_RELCOUNT | DT_RELACOUNT) if value != 0 => "non-empty relocation table",
            Some(DT_TEXTREL) => "text relocations",
            Some(DT_FLAGS) if value & u64::from(DF_TEXTREL) != 0 => "text relocations",
            Some(
                DT_NEEDED..=DT_FLAGS
                | DT_PREINIT_ARRAY..=DT_SYMTAB_SHNDX
                | DT_RELRSZ
                | DT_RELRENT
                | DT_GNU_HASH
                | DT_VERSYM
                | DT_RELCOUNT
                | DT_RELACOUNT
                | DT_FLAGS_1
                | DT_VERDEF
                | DT_VERDEFNUM
                | DT_VERNEED
                | DT_VERNEEDNUM,
            ) => continue,
            _ => "unsupported dynamic tag",
        };
        return Some(format!("PT_DYNAMIC {reason} (tag {tag:#x})"));
    }
    None
}

impl FlightElf {
    pub fn parse(bytes: &[u8]) -> Result<FlightElf, String> {
        let file = object::File::parse(bytes).map_err(|e| format!("not an ELF: {e}"))?;
        if file.format() != object::BinaryFormat::Elf || !file.is_little_endian() || !file.is_64() {
            return Err("only little-endian ELF64 is supported".into());
        }
        let text = file.section_by_name(".text").ok_or("the ELF has no .text")?;
        let executable_flags = u64::from(object::elf::SHF_ALLOC | object::elf::SHF_EXECINSTR);
        let executable_text = matches!(text.flags(), object::SectionFlags::Elf { sh_flags } if sh_flags & executable_flags == executable_flags);
        let mut segments = Vec::new();
        let mut relocated = Vec::new();
        let mut moved = None;
        let mut symbols: BTreeMap<String, Vec<FunctionSymbol>> = BTreeMap::new();
        let mut named: Vec<(String, u64)> = Vec::new();
        {
            use object::ObjectSymbol;
            for dynamic in [false, true] {
                let table = if dynamic { file.dynamic_symbols() } else { file.symbols() };
                for sym in table {
                    if sym.is_undefined() || matches!(sym.kind(), object::SymbolKind::Section | object::SymbolKind::File) {
                        continue;
                    }
                    let name = String::from_utf8_lossy(sym.name_bytes().map_err(|e| e.to_string())?);
                    // AAELF64 §5.6.5. Ordinary functions and labels may also start with '$'.
                    let mapping_symbol = file.architecture() == object::Architecture::Aarch64
                        && matches!(name.split('.').next(), Some("$x" | "$d"))
                        && sym.section_index().is_some()
                        && sym.size() == 0
                        && matches!(sym.flags(), object::SymbolFlags::Elf { st_info, .. } if st_info == (object::elf::STB_LOCAL << 4 | object::elf::STT_NOTYPE));
                    if name.is_empty() || mapping_symbol {
                        continue;
                    }
                    named.push((name.to_string(), sym.address()));
                    if sym.kind() == object::SymbolKind::Text {
                        let definitions = symbols.entry(name.into_owned()).or_default();
                        // A public definition can appear in both .symtab and .dynsym.
                        let addr = sym.address();
                        let in_text = executable_text
                            && sym.section_index() == Some(text.index())
                            && addr % 4 == 0
                            && addr.checked_sub(text.address()).and_then(|off| off.checked_add(4)).is_some_and(|end| end <= text.size());
                        let definition = FunctionSymbol { addr, in_text };
                        if !dynamic || !definitions.contains(&definition) {
                            definitions.push(definition);
                        }
                    }
                }
            }
        }
        if let object::File::Elf64(elf) = &file {
            use object::read::elf::{Dyn, ProgramHeader, SectionHeader};
            let e = elf.endian();
            for ph in elf.elf_program_headers() {
                if let Some(dynamic) = ph.dynamic(e, bytes).map_err(|e| e.to_string())? {
                    let end = dynamic.iter().position(|d| d.d_tag(e) == u64::from(object::elf::DT_NULL)).ok_or("PT_DYNAMIC has no DT_NULL terminator")?;
                    let entries: Vec<_> = dynamic[..end].iter().map(|d| (d.d_tag(e), d.d_val(e))).collect();
                    relocated.extend(dynamic_relocation(&entries));
                }
                if ph.p_type(e) != object::elf::PT_LOAD {
                    continue;
                }
                let (filesz, memsz) = (ph.p_filesz(e), ph.p_memsz(e));
                if ph.p_vaddr(e) != ph.p_paddr(e) && memsz > 0 {
                    moved.get_or_insert((ph.p_paddr(e), ph.p_vaddr(e)));
                }
                if filesz > memsz || ph.p_paddr(e).checked_add(memsz).is_none() {
                    return Err("invalid PT_LOAD memory range".into());
                }
                if filesz > 0 {
                    let data = ph.data(e, bytes).map_err(|_| "a PT_LOAD segment lies outside the file")?.to_vec();
                    segments.push((Segment { addr: ph.p_paddr(e), len: filesz, sha256: sha256_hex(&data) }, data));
                }
                // The zero-filled tail (`.bss`): loaded state too. A run that
                // started with other bytes there did not start from this ELF.
                if memsz > filesz {
                    let tail = memsz - filesz;
                    if tail > MAX_ZERO_FILL {
                        return Err(format!("a PT_LOAD segment zero-fills {tail} bytes: more than this prototype verifies"));
                    }
                    let data = vec![0u8; tail as usize];
                    segments.push((Segment { addr: ph.p_paddr(e) + filesz, len: tail, sha256: sha256_hex(&data) }, data));
                }
            }
            for sec in elf.elf_section_table().iter() {
                if sec.sh_flags(e) & u64::from(object::elf::SHF_ALLOC) != 0
                    && sec.sh_size(e) != 0
                    && matches!(sec.sh_type(e), object::elf::SHT_REL | object::elf::SHT_RELA | object::elf::SHT_RELR)
                {
                    relocated.push("allocated ELF relocation section".into());
                }
            }
        }
        if segments.is_empty() {
            return Err("the ELF has no PT_LOAD segment".into());
        }
        let mut other_exec = Vec::new();
        for sec in file.sections() {
            let exec = matches!(sec.flags(), object::SectionFlags::Elf { sh_flags } if sh_flags & u64::from(object::elf::SHF_EXECINSTR) != 0);
            let name = sec.name().unwrap_or("?");
            if exec && name != ".text" && sec.size() > 0 {
                other_exec.push((name.to_string(), sec.size()));
            }
        }
        let text = (text.address(), text.data().map_err(|e| e.to_string())?.to_vec());
        let (rows, instances, units) = debug_info(&file, text.0, text.0 + text.1.len() as u64)?;
        Ok(FlightElf { bytes: bytes.to_vec(), digest: sha256_hex(bytes), segments, text, other_exec, relocated, moved, symbols, named, rows, units, instances })
    }

    /// Scan every byte offset, including packed data and literal pools. A
    /// pointer can straddle contiguous PT_LOAD ranges. Overlaps must agree
    /// in any credited run because every range is hashed independently.
    pub fn code_pointers(&self) -> BTreeSet<u64> {
        self.pointers_into(&self.text_region())
    }

    /// [`FlightElf::code_pointers`], for pointers into `region`, which may
    /// be another image's `.text` (a harness's table of flight entries).
    pub fn pointers_into(&self, region: &ImageRegion) -> BTreeSet<u64> {
        let mut out = BTreeSet::new();
        let mut ranges: Vec<_> = self.segments.iter().collect();
        ranges.sort_by_key(|(seg, _)| seg.addr);
        let mut end = 0;
        let mut filled = 0u8;
        let mut word = 0u64;
        for (seg, bytes) in ranges {
            if seg.addr > end {
                filled = 0;
                word = 0;
            }
            let overlap = end.saturating_sub(seg.addr).min(seg.len) as usize;
            for &byte in &bytes[overlap..] {
                word = (word >> 8) | (u64::from(byte) << 56);
                filled = (filled + 1).min(8);
                if filled == 8 && word % 4 == 0 && word.checked_sub(region.addr).is_some_and(|off| off < region.len) {
                    out.insert(word);
                }
            }
            end = end.max(seg.addr + seg.len);
        }
        out
    }

    /// A loadable segment that runs at another address than it is loaded
    /// at (load address, run address). The ranges a run hashes are the
    /// load addresses: for such a segment they are not the bytes that run.
    pub fn moved_segment(&self) -> Option<(u64, u64)> {
        self.moved
    }

    /// The address of the one function symbol called `name`. An error when
    /// there are several, or when any other symbol, of whatever type, has
    /// the same address (an alias, a bare label, or identical code folded
    /// by the linker): calls of that other name would be calls of this one
    /// (review of 438783d).
    pub fn function(&self, name: &str) -> Result<Option<u64>, String> {
        let at = match self.symbols.get(name).map(Vec::as_slice) {
            None | Some([]) => return Ok(None),
            Some([one]) => one.addr,
            Some(many) => return Err(format!("{} function symbols are called {name}", many.len())),
        };
        match self.named.iter().find(|(other, a)| other != name && *a == at) {
            Some((other, _)) => Err(format!("{name} shares its address {at:#x} with {other}")),
            None => Ok(Some(at)),
        }
    }

    /// A named boundary in this image must be an instruction in its own
    /// executable .text. An invalid definition must not trigger fallback.
    pub(crate) fn boundary(&self) -> Result<Option<u64>, String> {
        let addr = self.function(BOUNDARY_SYMBOL)?;
        if self.symbols.get(BOUNDARY_SYMBOL).is_some_and(|defs| defs.iter().any(|d| !d.in_text)) {
            return Err(format!("{BOUNDARY_SYMBOL} is not defined in this image's executable .text"));
        }
        Ok(addr)
    }

    /// Whether every byte of `.text` is, at the address it runs at, a
    /// file-backed byte of one loadable range with the same value: only
    /// then does hashing the loaded ranges verify the code that runs.
    pub fn text_is_loaded(&self) -> bool {
        let (addr, text) = (&self.text.0, &self.text.1);
        self.segments
            .iter()
            .any(|(s, data)| addr.checked_sub(s.addr).and_then(|off| data.get(off as usize..)).and_then(|d| d.get(..text.len())).is_some_and(|d| d == text.as_slice()))
    }

    /// Loader metadata that prevents establishing fixed pointers from the ELF.
    pub fn load_relocations(&self) -> &[String] {
        &self.relocated
    }

    /// Executable sections outside `.text` (name, size): code the
    /// inventory and the plugin's watched region do not cover yet.
    pub fn exec_outside_text(&self) -> &[(String, u64)] {
        &self.other_exec
    }

    /// The digest of the whole ELF file.
    pub fn digest(&self) -> &str {
        &self.digest
    }

    /// Every loadable range, by physical address: file-backed bytes and
    /// zero-filled tails.
    pub fn segments(&self) -> Vec<Segment> {
        let mut s: Vec<Segment> = self.segments.iter().map(|(s, _)| s.clone()).collect();
        s.sort_by_key(|s| s.addr);
        s
    }

    /// The `.text` region, as a plan names it.
    pub fn text_region(&self) -> ImageRegion {
        ImageRegion { sha256: sha256_hex(&self.text.1), addr: self.text.0, len: self.text.1.len() as u64 }
    }

    /// The source position of `addr`, from the ELF's own line table.
    pub fn line_of(&self, addr: u64) -> Option<SourcePos> {
        self.rows.get(&(addr & !3)).cloned()
    }

    /// Whether a CU covering this instruction with a line row, or declaring
    /// a function range starting here, names `file`. Absence requires complete file
    /// tables in all covering units. Otherwise membership is unknown.
    ///
    /// Code compiled from a source file is in a unit that names it: the
    /// crate it belongs to, or a crate that instantiates or inlines it. A
    /// precompiled library (`core`, `compiler_builtins`) was built before
    /// the file existed, and its units cannot name it.
    pub fn unit_names(&self, addr: u64, file: &str) -> Option<bool> {
        let units = self.units.at.get(&(addr & !3))?;
        if units.iter().any(|&u| self.units.files[u].names.contains(file)) {
            Some(true)
        } else if units.iter().any(|&u| {
            let files = &self.units.files[u];
            files.unresolved || files.names.iter().any(|name| possible_source_alias(name, file))
        }) {
            None
        } else {
            Some(false)
        }
    }

    /// [`Self::unit_names`] for the unit holding `.debug_info` offset
    /// `offset` ([`Instance::declared_in`]): `None` when no unit does.
    pub fn declaring_unit_names(&self, offset: u64, file: &str) -> Option<bool> {
        let u = self.units.starts.iter().zip(&self.units.ends).position(|(&s, &e)| s <= offset && offset < e)?;
        let files = &self.units.files[u];
        if files.names.contains(file) {
            Some(true)
        } else if files.unresolved || files.names.iter().any(|name| possible_source_alias(name, file)) {
            None
        } else {
            Some(false)
        }
    }

    /// The digest of `len` bytes of `.text` at `addr` (`None` outside it):
    /// what binds a justification to this code.
    pub fn code_digest(&self, addr: u64, len: u64) -> Option<String> {
        let off = addr.checked_sub(self.text.0)?;
        let end = off.checked_add(len)?;
        (len > 0 && end <= self.text.1.len() as u64).then(|| sha256_hex(&self.text.1[off as usize..end as usize]))
    }

    /// Completed file tables of the units contributing code to .text.
    pub fn source_files(&self) -> BTreeSet<&str> {
        self.units.files.iter().filter(|u| u.has_code).flat_map(|u| u.names.iter().map(String::as_str)).collect()
    }

    /// Every function instance the debug information describes in `.text`.
    pub fn instances(&self) -> &[Instance] {
        &self.instances
    }

    /// Disassemble this ELF's own bytes with `objdump` (`llvm-objdump`) and
    /// split `.text` into functions. The bytes are written to a private
    /// file, so the decode is of exactly the bytes parsed; the listing is
    /// then checked word for word against `.text` as well.
    pub fn decode(&self, objdump: &Path) -> Result<Decoded, String> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let version = std::process::Command::new(objdump).arg("--version").output().map_err(|e| format!("{}: {e}", objdump.display()))?;
        let decoder = String::from_utf8_lossy(&version.stdout).lines().filter(|l| !l.trim().is_empty()).take(2).map(str::trim).collect::<Vec<_>>().join("; ");
        let tmp = std::env::temp_dir().join(format!("omcdc-decode-{}-{}-{}.elf", &self.digest[..16], std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
            f.write_all(&self.bytes).map_err(|e| e.to_string())?;
        }
        let out = std::process::Command::new(objdump).args(["-d", "-z"]).arg(&tmp).output();
        let _ = std::fs::remove_file(&tmp);
        let out = out.map_err(|e| format!("{}: {e}", objdump.display()))?;
        if !out.status.success() {
            return Err(format!("{} failed: {}", objdump.display(), String::from_utf8_lossy(&out.stderr).trim()));
        }
        let listing = String::from_utf8(out.stdout).map_err(|_| "the disassembly is not UTF-8")?;
        Ok(Decoded { decoder, functions: self.functions(&listing)? })
    }

    /// Split `listing` (`llvm-objdump -d` of this ELF, raw words shown)
    /// into `.text` functions, after checking that it lists every word of
    /// `.text`, each equal to the ELF's bytes.
    fn functions(&self, listing: &str) -> Result<Vec<Function>, String> {
        let mut fns: Vec<Function> = Vec::new();
        let mut in_text = false;
        let (base, bytes) = (&self.text.0, &self.text.1);
        let mut seen = vec![false; bytes.len() / 4];
        for l in listing.lines() {
            if let Some(s) = l.strip_prefix("Disassembly of section ") {
                in_text = s.trim_end_matches(':') == ".text";
                continue;
            }
            if !in_text {
                continue;
            }
            if let Some(sym) = l.strip_suffix(">:").and_then(|h| h.split_once(" <")).map(|(_, s)| s) {
                fns.push(Function { symbol: sym.to_string(), insns: Vec::new() });
                continue;
            }
            let Some((a, rest)) = l.trim_start().split_once(": ") else { continue };
            let Ok(addr) = u64::from_str_radix(a, 16) else { continue };
            let rest = rest.trim_start();
            let (word, text) = rest.split_once(|c: char| c.is_whitespace()).unwrap_or((rest, ""));
            // An instruction is listed as one eight-digit word. Data in
            // `.text` (a literal pool) is listed byte by byte: it is no
            // instruction, and taking it for one would give the code a
            // fall-through that is not there.
            if word.len() != 8 {
                return Err(format!("{addr:#x}: data in .text (listed as `{}`): only instructions are supported there", rest.trim()));
            }
            let word = u32::from_str_radix(word, 16).map_err(|_| format!("{addr:#x}: no raw instruction word (list with raw words)"))?;
            let off = addr.checked_sub(*base).filter(|o| o % 4 == 0 && *o + 4 <= bytes.len() as u64).ok_or_else(|| format!("{addr:#x} is not a word of .text"))? as usize;
            if bytes[off..off + 4] != word.to_le_bytes() {
                return Err(format!("{addr:#x}: the listing's word {word:08x} is not the ELF's"));
            }
            if std::mem::replace(&mut seen[off / 4], true) {
                return Err(format!("{addr:#x} is listed twice"));
            }
            let text = text.trim();
            let (mnem, ops) = text.split_once('\t').unwrap_or((text, ""));
            let f = fns.last_mut().ok_or_else(|| format!("{addr:#x} is listed before any symbol"))?;
            f.insns.push(Insn { addr, mnem: mnem.trim().to_string(), ops: ops.trim().to_string() });
        }
        if let Some(i) = seen.iter().position(|s| !s) {
            return Err(format!("the listing leaves out {:#x} of .text", base + 4 * i as u64));
        }
        Ok(fns)
    }
}

/// A path with `.` and empty components dropped and `..` resolved.
fn normalise(path: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if out.last().is_some_and(|l| *l != "..") => {
                out.pop();
            }
            ".." if path.starts_with('/') => {}
            p => out.push(p),
        }
    }
    format!("{}{}", if path.starts_with('/') { "/" } else { "" }, out.join("/"))
}

/// A row's file: `name`, under `dir` when relative, under the unit's
/// `comp_dir` when still relative; qualified by the unit when nothing
/// makes it absolute.
fn resolve(name: &str, dir: Option<&str>, comp_dir: Option<&str>, unit: u64) -> String {
    let mut p = name.to_string();
    for base in [dir, comp_dir].into_iter().flatten() {
        if !p.starts_with('/') && !base.is_empty() {
            p = format!("{base}/{p}");
        }
    }
    let p = normalise(&p);
    if p.starts_with('/') {
        p
    } else {
        format!("<unit {unit:#x}>/{p}")
    }
}

/// Could an unknown compilation directory make two distinct spellings
/// identify the same file? Compare whole path components. Leading parents
/// constrain the unknown directory, but leave the remaining suffix intact.
pub(crate) fn possible_source_alias(left: &str, right: &str) -> bool {
    fn unrooted(name: &str) -> Option<(&str, usize, &Path)> {
        let (unit, relative) = name.strip_prefix("<unit ")?.split_once(">/")?;
        let mut tail = Path::new(relative);
        let mut parents = 0;
        while let Ok(rest) = tail.strip_prefix("..") {
            tail = rest;
            parents += 1;
        }
        Some((unit, parents, tail))
    }
    match (unrooted(left), unrooted(right)) {
        (None, None) => false,
        // Both paths start at the very same (unknown) directory.
        (Some((u, m, a)), Some((v, n, b))) if u == v && m == n => a == b,
        (Some((_, _, a)), Some((_, _, b))) => a.ends_with(b) || b.ends_with(a),
        (Some((_, _, tail)), None) => Path::new(right).ends_with(tail),
        (None, Some((_, _, tail))) => Path::new(left).ends_with(tail),
    }
}

type Slice<'a> = gimli::EndianSlice<'a, gimli::RunTimeEndian>;

/// The line rows of `.text` (`start..end`), one per instruction word, and
/// the function instances of the debug information.
///
/// Rows: each line sequence gives every word from one row to the next that
/// row's position. A word two sequences place differently gets
/// [`CONFLICTING_ROWS`] at line 0 (re-check of the d5cef97 fixes: the last
/// unit read must not win). Sequences outside `.text` (a discarded
/// function's, relocated to 0) are ignored.
/// Which compilation units' line sequences cover each instruction, and
/// every source file each unit's line table names.
#[derive(Clone, Debug, Default)]
struct Units {
    at: BTreeMap<u64, BTreeSet<usize>>,
    files: Vec<UnitFiles>,
    /// Where each unit of `files` starts and ends in `.debug_info`.
    starts: Vec<u64>,
    ends: Vec<u64>,
}

#[derive(Clone, Debug, Default)]
struct UnitFiles {
    has_code: bool,
    names: BTreeSet<String>,
    unresolved: bool,
}

/// What the debug information says of `.text`: each instruction's row, the
/// function instances, and the units covering each instruction.
type DebugInfo = (BTreeMap<u64, SourcePos>, Vec<Instance>, Units);

fn debug_info(file: &object::File, start: u64, end: u64) -> Result<DebugInfo, String> {
    let endian = gimli::RunTimeEndian::Little;
    let load = |id: gimli::SectionId| -> Result<Cow<[u8]>, gimli::Error> {
        Ok(match file.section_by_name(id.name()) {
            Some(s) => s.uncompressed_data().unwrap_or(Cow::Borrowed(&[][..])),
            None => Cow::Borrowed(&[][..]),
        })
    };
    let sections = gimli::DwarfSections::load(load).map_err(|e| e.to_string())?;
    let dwarf = sections.borrow(|s| gimli::EndianSlice::new(s, endian));
    let text = |v: gimli::AttributeValue<Slice>, unit: &gimli::Unit<Slice>| dwarf.attr_string(unit, v).ok()?.to_string().ok().map(str::to_owned);
    let mut rows: BTreeMap<u64, SourcePos> = BTreeMap::new();
    let mut instances = Vec::new();
    let mut covered = Units::default();
    // Every unit's span of `.debug_info`, to follow references between
    // units.
    let mut spans = Vec::new();
    let mut all = dwarf.units();
    while let Some(h) = all.next().map_err(|e| e.to_string())? {
        let from = h.offset().as_debug_info_offset().map_or(0, |o| o.0 as u64);
        spans.push((from, from + h.length_including_self() as u64, h));
    }
    // The start of the unit whose entry at `.debug_info` offset `off`, or
    // the entry it refers to, carries a declaration; `u64::MAX` if none can
    // be found.
    let declaring_unit = |mut off: u64| -> u64 {
        for _ in 0..8 {
            let Some((from, _, h)) = spans.iter().find(|(a, b, _)| *a <= off && off < *b) else { return u64::MAX };
            // The declaration's file, as a file of that unit's table: `Ok(None)`
            // when it says none (no attribute, or file 0 before DWARF 5),
            // `Err` when it cannot be read or names no file of the table.
            let Some(entry) = dwarf.unit(*h).ok().and_then(|u| {
                let o = gimli::DebugInfoOffset(off as usize).to_unit_offset(h)?;
                let e = u.entry(o).ok()?;
                let file = match e.attr_value(gimli::DW_AT_decl_file) {
                    Ok(None) => Ok(None),
                    Ok(Some(gimli::AttributeValue::FileIndex(i))) => match u.line_program.as_ref().map(|p| p.header()) {
                        Some(p) if !names_a_file(p.version(), i) => Ok(None),
                        Some(p) if p.file(i).is_some() => Ok(Some(())),
                        _ => Err(()),
                    },
                    _ => Err(()),
                };
                Some((file, e.attr_value(gimli::DW_AT_abstract_origin), e.attr_value(gimli::DW_AT_specification)))
            }) else {
                return u64::MAX;
            };
            let next = match entry {
                (Ok(Some(())), _, _) => return *from,
                (Ok(None), Ok(origin), Ok(spec)) => origin.or(spec),
                _ => return u64::MAX,
            };
            off = match next {
                Some(gimli::AttributeValue::UnitRef(o)) => match o.to_debug_info_offset(h) {
                    Some(d) => d.0 as u64,
                    None => return u64::MAX,
                },
                Some(gimli::AttributeValue::DebugInfoRef(o)) => o.0 as u64,
                _ => return u64::MAX,
            };
        }
        u64::MAX
    };
    let mut units = dwarf.units();
    while let Some(h) = units.next().map_err(|e| e.to_string())? {
        let tag = h.offset().as_debug_info_offset().map_or(0, |o| o.0 as u64);
        let h_len = h.length_including_self() as u64;
        let unit = dwarf.unit(h).map_err(|e| e.to_string())?;
        // A file of the unit's line table, resolved. Up to DWARF 4,
        // directory 0 is the unit's own directory.
        let path = |header: &gimli::LineProgramHeader<Slice>, fe: &gimli::FileEntry<Slice>| -> Option<String> {
            let name = text(fe.path_name(), &unit).filter(|n| !n.is_empty())?;
            if name.starts_with('/') {
                return Some(normalise(&name));
            }
            let dir = if header.version() <= 4 && fe.directory_index() == 0 { None } else { Some(fe.directory(header).and_then(|d| text(d, &unit))?) };
            let comp_dir = if dir.as_ref().is_some_and(|d| d.starts_with('/')) { None } else { unit.comp_dir.as_ref().map(|d| d.to_string()).transpose().ok()? };
            Some(resolve(&name, dir.as_deref(), comp_dir, tag))
        };
        let this = covered.files.len();
        let mut files = UnitFiles { unresolved: unit.line_program.is_none(), ..UnitFiles::default() };
        let mut program = unit.line_program.clone().map(|p| p.rows());
        if let Some(it) = &mut program {
            let mut seq: Vec<(u64, SourcePos)> = Vec::new();
            while let Some((header, row)) = it.next_row().map_err(|e| e.to_string())? {
                if !row.end_sequence() {
                    let col = match row.column() {
                        gimli::ColumnType::LeftEdge => 0,
                        gimli::ColumnType::Column(c) => c.get() as u32,
                    };
                    let line = row.line().map(|l| l.get() as u32).unwrap_or(0);
                    // A row whose file cannot be read places its code nowhere.
                    let pos = match row.file(header).filter(|_| names_a_file(header.version(), row.file_index())).and_then(|fe| path(header, fe)) {
                        Some(file) => SourcePos { file, line, col },
                        None => {
                            files.unresolved = true;
                            SourcePos { file: String::new(), line: 0, col: 0 }
                        }
                    };
                    seq.push((row.address(), pos));
                    continue;
                }
                // One sequence: each row holds up to the next row's address.
                let ends = seq.iter().skip(1).map(|(a, _)| *a).chain([row.address()]);
                for ((from, pos), to) in seq.iter().zip(ends.collect::<Vec<_>>()) {
                    let mut a = (*from).max(start) & !3;
                    while a < to.min(end) {
                        files.has_code = true;
                        covered.at.entry(a).or_default().insert(this);
                        match rows.get(&a) {
                            Some(have) if have != pos => {
                                rows.insert(a, SourcePos { file: CONFLICTING_ROWS.into(), line: 0, col: 0 });
                            }
                            Some(_) => {}
                            None => {
                                rows.insert(a, pos.clone());
                            }
                        }
                        a += 4;
                    }
                }
                seq.clear();
            }
        }
        // DW_LNE_define_file extends the table as the program runs. A DIE
        // can refer to any entry in the completed table, including an entry
        // defined after the last row for that DIE.
        let header = program.as_ref().map(|it| it.header());
        if let Some(h) = header {
            let primary = h.file(0).filter(|_| h.version() <= 4);
            for fe in primary.into_iter().chain(h.file_names()) {
                match path(h, fe) {
                    Some(name) => {
                        files.names.insert(name);
                    }
                    None => files.unresolved = true,
                }
            }
        }
        // Function instances: every subprogram and inlined subroutine with
        // code in `.text`, and where its source function is declared.
        let mut entries = unit.entries();
        while let Some((_, entry)) = entries.next_dfs().map_err(|e| e.to_string())? {
            let inlined = entry.tag() == gimli::DW_TAG_inlined_subroutine;
            if !inlined && entry.tag() != gimli::DW_TAG_subprogram {
                continue;
            }
            let mut ranges = Vec::new();
            let mut it = dwarf.die_ranges(&unit, entry).map_err(|e| e.to_string())?;
            while let Some(r) = it.next().map_err(|e| e.to_string())? {
                if r.begin < r.end && r.begin < end && r.end > start {
                    ranges.push((r.begin, r.end));
                }
            }
            if ranges.is_empty() {
                continue;
            }
            files.has_code = true;
            // A declaration belongs to its own CU even when another CU
            // supplied the line rows at its entry address.
            for &(begin, _) in &ranges {
                covered.at.entry(begin & !3).or_default().insert(this);
            }
            // The declaration: on the entry, or through its abstract origin
            // or specification (within the unit).
            let mut decl = None;
            let mut declared_in = None;
            let mut name = None;
            let mut at = Some(entry.clone());
            for _ in 0..8 {
                let Some(e) = at.take() else { break };
                if name.is_none() {
                    name = e.attr_value(gimli::DW_AT_name).ok().flatten().and_then(|v| text(v, &unit));
                }
                let file = match e.attr_value(gimli::DW_AT_decl_file).map_err(|e| e.to_string())? {
                    // DW_AT_decl_file 0 before DWARF 5 says no file is
                    // specified: as if there were no attribute.
                    Some(gimli::AttributeValue::FileIndex(i)) if header.is_some_and(|h| !names_a_file(h.version(), i)) => None,
                    Some(gimli::AttributeValue::FileIndex(i)) => {
                        let file = header.and_then(|h| path(h, h.file(i)?));
                        if file.is_none() {
                            files.unresolved = true;
                        }
                        file
                    }
                    Some(_) => {
                        files.unresolved = true;
                        None
                    }
                    None => None,
                };
                let line = e.attr_value(gimli::DW_AT_decl_line).ok().flatten().and_then(|v| v.udata_value());
                if let (Some(file), Some(line)) = (file, line) {
                    decl = Some((file, line as u32));
                    break;
                }
                for a in [gimli::DW_AT_abstract_origin, gimli::DW_AT_specification] {
                    match e.attr_value(a) {
                        Ok(Some(gimli::AttributeValue::UnitRef(o))) => {
                            at = unit.entry(o).ok();
                            if at.is_none() {
                                declared_in = Some(u64::MAX);
                            }
                            break;
                        }
                        Ok(Some(gimli::AttributeValue::DebugInfoRef(o))) => {
                            declared_in = Some(declaring_unit(o.0 as u64));
                            break;
                        }
                        Ok(None) => {}
                        _ => {
                            declared_in = Some(u64::MAX);
                            break;
                        }
                    }
                }
            }
            // A chain still going after its last hop was not followed to its
            // end (review of cb634ae).
            if decl.is_none() && at.is_some() {
                declared_in = Some(u64::MAX);
            }
            let (file, line) = decl.unwrap_or_default();
            instances.push(Instance { declared_in: declared_in.filter(|_| file.is_empty()), file, line, name: name.unwrap_or_default(), ranges, inlined });
        }
        covered.files.push(files);
        covered.starts.push(tag);
        covered.ends.push(tag + h_len);
    }
    Ok((rows, instances, covered))
}

/// Whether file index `i` of a line program of DWARF `version` names a file.
/// Before DWARF 5 the file table counts from 1: a row's file 0 is invalid,
/// and a declaration's file 0 means no file is specified (DWARF 4 §2.14,
/// §6.2.2), though gimli's `file(0)` then answers with the unit's own name
/// (review of cb634ae).
fn names_a_file(version: u16, i: u64) -> bool {
    version >= 5 || i != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_zero_names_a_file_only_from_dwarf_5() {
        assert!(!names_a_file(2, 0) && !names_a_file(4, 0));
        assert!(names_a_file(4, 1) && names_a_file(5, 0) && names_a_file(5, 1));
    }

    #[test]
    fn source_aliases_respect_known_directories_and_path_components() {
        let local = |file, unit| resolve(file, None, None, unit);
        assert!(possible_source_alias(&local("../src/test.rs", 1), "/project/src/test.rs"));
        assert!(!possible_source_alias(&local("src/test.rs", 1), "/project/othersrc/test.rs"));
        assert!(!possible_source_alias(&local("test.rs", 1), &local("src/test.rs", 1)));
        assert!(possible_source_alias(&local("test.rs", 1), &local("src/test.rs", 2)));
        assert_eq!(normalise("/../project/src/../test.rs"), "/project/test.rs");
    }

    #[test]
    fn packed_pointer_can_cross_adjacent_load_ranges_but_not_a_gap() {
        let address = 0x1234_5678_4008_0010u64;
        let pointer = address.to_le_bytes();
        let range = |addr, bytes: &[u8]| (Segment { addr, len: bytes.len() as u64, sha256: sha256_hex(bytes) }, bytes.to_vec());
        let mut elf = FlightElf {
            bytes: vec![],
            digest: String::new(),
            text: (address, vec![0; 4]),
            segments: vec![range(0x108, &pointer[5..]), range(0x100, &[0, 0, 0, pointer[0], pointer[1], pointer[2], pointer[3], pointer[4]])],
            other_exec: vec![],
            relocated: vec![],
            moved: None,
            symbols: BTreeMap::new(),
            named: vec![],
            rows: BTreeMap::new(),
            units: Units::default(),
            instances: vec![],
        };
        assert_eq!(elf.code_pointers(), [address].into());
        elf.segments[0].0.addr += 1;
        assert!(elf.code_pointers().is_empty());
    }

    #[test]
    fn data_in_text_is_not_taken_for_an_instruction() {
        let elf = FlightElf {
            bytes: vec![],
            digest: String::new(),
            text: (0x100, vec![0xc0, 0x03, 0x5f, 0xd6, 0xf0, 0x00, 0x00, 0x00]),
            segments: vec![],
            other_exec: vec![],
            relocated: vec![],
            moved: None,
            symbols: BTreeMap::new(),
            named: vec![],
            rows: BTreeMap::new(),
            units: Units::default(),
            instances: vec![],
        };
        let head = "Disassembly of section .text:\n\n0000000000000100 <f>:\n     100: d65f03c0     \tret\n";
        assert_eq!(elf.functions(&format!("{head}     104: 000000f0     \tudf\t#0xf0\n")).unwrap()[0].insns.len(), 2);
        // The same word as a literal: listed byte by byte, first byte f0.
        let e = elf.functions(&format!("{head}     104: f0 00 00 00  \t.word\t0x000000f0\n")).unwrap_err();
        assert!(e.contains("data in .text"), "{e}");
    }

    #[test]
    fn dynamic_tables_distinguish_empty_missing_and_active_sizes() {
        use object::elf::*;
        for (addr, size) in [(DT_REL, DT_RELSZ), (DT_RELA, DT_RELASZ), (DT_JMPREL, DT_PLTRELSZ), (36, 35)] {
            let ptr = (u64::from(addr), 0x800);
            assert!(dynamic_relocation(&[(size.into(), 0), ptr]).is_none());
            assert!(dynamic_relocation(&[ptr]).is_some());
            assert!(dynamic_relocation(&[ptr, (size.into(), 24)]).is_some());
            assert!(dynamic_relocation(&[(size.into(), 24)]).is_some());
        }
        assert!(dynamic_relocation(&[(DT_STRTAB.into(), 0x800), (DT_STRSZ.into(), 10)]).is_none());
        assert!(dynamic_relocation(&[(DT_FLAGS.into(), DF_TEXTREL.into())]).is_some());
        assert!(dynamic_relocation(&[(0x7000_ffff, 1)]).is_some());
    }
}

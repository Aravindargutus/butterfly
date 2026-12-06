# Object-code MC/DC: requirements and design (draft F)

| Field | Value |
|---|---|
| Status | Draft F, the candidate requirements baseline, with the §11 prototype in `crates/omcdc`. External review of draft D (`object-mcdc-review-D.md`) added the acceptance cases H73–H88 and required six changes. Review of draft E (`object-mcdc-review-E.md`) approved the §11 prototype and required three corrections. All are applied here. |
| Branch | `feat/rust-object-mcdc` (local) |
| Feature | Source-level MC/DC for Rust (and C), measured on the flight object code by observing each condition's value in an emulator |
| Requirement IDs | `BF-OMCDC-…`, drafts here. Each moves to `docs/requirements/object-mcdc.toml` with its test, as the PR gate requires. |
| History | Draft A was reviewed in `object-mcdc-review-A.md` (findings X*, Y*). Draft B was reviewed in `object-mcdc-review-B.md` (findings cited as B-R1/B-R2 plus the item). Two independent reviewers each round: certification, and compiler/binary/QEMU. R2's claims were verified on rustc 1.97.1 and QEMU 11.0.3. Draft C was reviewed externally in `object-mcdc-review-C.md` (findings C1–C7 and CV). |
| Owner decisions | Flight identity first, with a "test image" fallback under a reviewed equivalence analysis. Observe condition values, not only branches. Boolean decisions in v1, pattern decisions in v2. |

## 1. Why

DO-178C Level A requires MC/DC (§6.4.4.2.b; Table A-7, objective 5). Rust has no
MC/DC tool today:

- rustc removed its partial MC/DC instrumentation in 2025 (rust-lang/rust#144999). A 2026 project goal aims to re-add it, unstable first.
- Stable rustc emits no branch regions.
- Butterfly reads LLVM MC/DC for C/C++ and lists `rust.mcdc` as not supported.

This feature works without instrumentation:

1. **Static:** map each source condition to the instructions where its truth
   value exists in processor state in the flight object code, and prove the mapping.
2. **Dynamic:** a QEMU plugin records that state, plus the values the
   conditions are computed from, as the requirements-based tests run.
3. **Reconstruction:** the ingest rebuilds each evaluation's vector under source
   short-circuit semantics and checks it five independent ways (§6.4) before giving credit.

It applies to C, and to other compilers with usable DWARF *column*
information. Column support is a prerequisite: without it every condition is
`dwarf-missing` (B-R1 minor).

**What it measures.** The result is *source-level MC/DC measured on flight object
code*, not object-code structural coverage. The applicant still performs the
source-to-object traceability analysis (§6.4.4.2.b, CAST-12/17). The tool feeds
that analysis: it lists speculative, implicit and untraceable object code (§4.2, §4.5).

## 2. Principles (non-negotiable)

**P1. The source defines the decisions.**
- A decision is every boolean expression with zero or more boolean operators, wherever it appears (CAST-10; DO-178C glossary).
- The object code is evidence, never the definition.
- A decision with no object code is reported, never omitted.

**P2. Proof, not inference.**
- Every condition-to-instruction mapping is fixed by rule (§5) and proven unique (BF-OMCDC-020), never searched for.
- Every observed evaluation passes the checks of §6.4.
- Anything else is refused with a reason code.

**P3. No silent credit.**
- Refused, not-analysed, absent, not-traced and not-flight-code conditions count as unproven in every summary and gate.
- Only a recorded, independently reviewed justification (§4.7) changes that.
- `Some(0)` and `None` stay distinct.
- The gate is reported both with and without justified conditions.

**P4. Values come from state and semantics.**
- A condition's value is computed from processor state before an instruction executes, and from that instruction's decoded semantics:
  - the condition codes, including FP unordered;
  - signedness;
  - shifted operands;
  - the conditional-compare `#nzcv` immediate.
- A branch's taken or fall-through direction is never used as a value.

**P5. The measured code is the flight code.** Credit goes only to code shown
identical to the configuration-managed flight image (§4.3).

**P6. Everything is bound by digest.**
- trace → loaded image;
- image → flight image;
- image → build configuration;
- image → source revision;
- evaluation → test;
- test → requirement;
- justification → decision.

**P7. Say which MC/DC.**
- Both forms are always computed and recorded: unique-cause with short-circuit don't-cares, and masking.
- The form used for credit comes from configuration-managed project config that cites the PSAC.
- The tool never switches the form on its own (B-R1-M3).

## 3. Scope

### 3.1 Version 1

- **Decisions:** Rust boolean decisions, meaning expressions over `&&`, `||` and `!`, with parentheses, of type `bool`.
  - In any expression context, single-condition decisions included.
  - Match guards as boolean expressions.
  - Closures.
- **C:** in v1, only as oracle and verification fixtures. Clang's LLVM MC/DC is the independent oracle. There is no C inventory producer in v1, so C projects get no credited inventory (C5).
- **Execution:** AArch64, ELF, bare metal, under a qualified QEMU configuration (§4.6), through Monarch's target runner.
- **Optimisation:** any level. Acceptance is per condition.
  - At O1 and above, much code uses conditional-compare chains, which are refused by default (§5.3.4).
  - In practice, v1 credit is concentrated in O0 builds and in branchy optimised code.

### 3.2 Inventoried in v1, reported `not-analysed`, counted unproven

- **Pattern decisions** (planned for v2): `match`, `if let`, `while let`, `let … else`, let chains, `matches!`, `?`. These are decisions per Zaeske et al. 2024. Their conditions are the directly refutable sub-patterns.
- **Decisions inside `macro_rules!` expansions.** Their DWARF points at the macro definition, and rustc's condition coverage has no regions for them.
- **Decisions in `async fn` bodies that span a suspension point.**
- **Eager `&` / `|` on `bool`, and conditional-compare chains:** these are not in this list.
  - Eager operators are analysed under the eager-evaluation rule (BF-OMCDC-058), when every operand has a proven point.
  - Conditional-compare chains follow BF-OMCDC-063.

Applicants should expect idiomatic, pattern-heavy Rust to be largely `not-analysed` in v1.

### 3.3 Out of scope for v1

- host execution and `qemu-user`;
- hardware trace;
- Arm32/Thumb, x86-64, RISC-V and PowerPC;
- Mach-O and PE/COFF;
- more than one vCPU (refused).

## 4. Requirements (draft)

"Refused" means one of:
- the ingest fails with a reason naming the input;
- where stated, the decision or condition gets that reason code and counts unproven.

### 4.1 Inventory

- **BF-OMCDC-001.** The inventory comes from typed compiler output: MIR/THIR spans from a companion build. For each decision it holds the decision, its conditions in source order with their full spans, and the canonical graph (§5.2). A syn/tree-sitter parse is a cross-check only.
- **BF-OMCDC-002.** The companion matches the flight build in target, `cfg` and feature set, and source digest. Otherwise the inventory is refused. A disagreement between the companion and the parse gives `inventory-disagreement`.
- **BF-OMCDC-003.** The inventory scope is an explicit, recorded list of crates and files. Monarch harness, target agent and test crates are excluded by rule and listed in provenance.
- **BF-OMCDC-004.** A nested decision is its own decision, and its result is one condition of the enclosing decision.
- **BF-OMCDC-005.** §3.2 items are `not-analysed`, with the reason.
- **BF-OMCDC-006.** Only the literals `true` and `false` are exempt as constant. Any other apparently constant condition needs a justification.
- **BF-OMCDC-007.** A decision with no code *in the flight ELF* gets `absent-in-object`, with a sub-reason:
  - `cfg-inactive`;
  - `compiled-out`;
  - `optimised-away`, which is listed as a §6.4.4.3 dead-code candidate.

  It is never decided on the test image (B-R1 minor 1).
- **BF-OMCDC-008 (reconciliation; C5).** The inventory is the union of three sources:
  - (a) typed decisions from the flight-configured companion build;
  - (b) a parse of every source file in the inventory scope, *including* items inactive under `#[cfg]`/`cfg_attr` and modules not compiled;
  - (c) macro expansions known to the compiler.

  Rules:
  - **`cfg-inactive` needs positive evidence.** A decision found only by (b) gets `absent-in-object(cfg-inactive)` only when (b) finds an *effective* `cfg` predicate that evaluates false under the recorded flight `cfg` set, on the item or on an enclosing item or module.
    - `cfg_attr` is expanded first: a false `cfg_attr` predicate removes only its attributes, never the item. For example `#[cfg_attr(feature = "trace", inline)]` leaves the function active when `trace` is off (checked with rustc 1.97.1).
    - Only a `cfg` predicate, written directly or produced by expanding `cfg_attr`, can make an item inactive.
    - An item whose effective predicate cannot be evaluated gives `denominator-unknown`. Such a decision counts in the denominator, and only a `deactivated` justification resolves it.
  - **A missing active decision is a disagreement.** A decision in an item that (b) shows to be active, but that (a) does not report, is `inventory-disagreement`. It fails the gate whatever the justifications for other items (H83).
  - Typing in (b) is not needed for `&&`/`||` expressions, or for comparisons: their operands' conditions are fixed by the syntax.
  - **Untyped operators.** An expression found only by (b) whose condition count depends on types it cannot resolve gives `denominator-unknown` (BF-OMCDC-009), not a guessed count (H88). Examples: `&`, `|`, `^` or `!` whose operands may be `bool` or integer.
  - A single-condition expression whose `bool` type is fixed by its context (an `if`/`while` condition, a match guard) is counted.
- **BF-OMCDC-009 (denominator; C5).** If any file or item in scope cannot be inventoried, the summary reports `denominator-unknown` with the item, and `--min-mcdc` fails whatever the percentage. Examples:
  - a parse failure;
  - a `macro_rules!` invocation inside inactive code, which cannot be expanded;
  - a module path that cannot be resolved.

  Adding a disabled module that contains decisions can never leave a 100% result unchanged: H69.

### 4.2 Static mapping and proof

- **BF-OMCDC-010.** DWARF line and column are read for every row and kept per instruction.
  - Columns are 1-based byte offsets; a tab counts as 1.
  - Line 0 or column 0 means "no column".
  - Rows with `is_stmt = false` are kept.
  - Line sequences outside the text segments are ignored.
- **BF-OMCDC-011.** Inline chains are read with `call_file`, `call_line` and `call_column`. An instance is identified by (containing symbol, inline chain).
- **BF-OMCDC-012.** Point kinds (§5.3): *flag consumer*, *register test*, *data operand*, *exit*, *operand-evaluated*, *builtin-compare result*. Every condition of an accepted instance has at least one point per path that evaluates it in the source.
- **BF-OMCDC-013.** A point's value function is derived from decoded instructions only, under the condition-code table and the canonicalisation table (§5.3). A relation that differs from the source's is accepted only through the canonicalisation table; anything else is `slice-unknown`.
  - Every accepted rewrite is **proven** for every operand value, never sampled (prototype review 2).
    - Compare-with-immediate (`cmp`, `cmn`, `subs`, `adds`), `cbz` and sign-bit tests are piecewise constant. Both predicates change only at computable breakpoints: 0, the maximum, k, the immediate, its negation, the sign boundary h, imm + h, and h - imm. Agreement at every breakpoint and its neighbours proves agreement everywhere.
    - Shapes without that structure are refused.
  - The decoded register width (`w`: 32, `x`: 64) must equal the operand type's width; a mismatch is refused.
  - The producer dominates its point (re-review P1-2). The consumer is no branch target. A `b.cc`'s producer immediately precedes it. For `cbz`/`tbz`, walking back through straight-line code (no branch, no branch target) reaches the instruction that writes the tested register, or the function entry for an argument register `x0`–`x7`.
- **BF-OMCDC-014 (column on the producer).** A point belongs to condition *i* only when the *producer* of the value it reads has a column in condition *i*'s span. For an inlined callee, the call-site column is used. The producer is the compare, conditional compare, or instruction that set the register.
  - A consumer's column is not used (B-R2-B3).
  - No column on the producer, with a slice that is not unique, gives `dwarf-missing`.
  - A column and slice that name different conditions give `dwarf-conflict`.
- **BF-OMCDC-015 (slice).** The slice from each producer ends in allowed leaves:
  - immediates;
  - entry parameters, by DWARF location;
  - frame slots resolved by `DW_AT_location` (prologue included);
  - loads whose address derives from leaves;
  - a call result, only when the condition's span is exactly that call;
  - a builtin-compare result (§5.3.3).

  A variable whose definition is the compare counts as that compare (O0 re-materialisation). Anything else gives `slice-unknown`.
- **BF-OMCDC-016 (roles).** One instruction may hold several roles: producer, point, outcome point. A point or producer that serves two decisions, or two conditions not related by nesting, gives `merged-condition` (B-R2-M2).
- **BF-OMCDC-017.** Each decision instance has an *outcome point*:
  - the then/else entry, for `if`/`while`/guards;
  - the register at the successor's pre-state after the materialising instruction, for value contexts;
  - the `ret` pre-state, for a returned `bool`.

  A decision without one gets `outcome-unobservable`. When the outcome point and a condition's point read the same definition, that condition is marked *outcome-shared* (B-R1-B1).
- **BF-OMCDC-018.** Every conditional consumer in an analysed function is classified as condition point, outcome point, implicit, library-inlined or untraceable.
  - *Implicit* applies only if it maps to no condition by column or call site.
  - Implicit and untraceable consumers are in the trace plan.
  - Their observed value sets ({T}, {F}, {T,F}) are reported for the §6.4.4.2.b analysis (B-R1-M6).
- **BF-OMCDC-019.** Code shared by several symbols or subprograms (ICF, MergeFunctions, linker `--icf`) gives `shared-code`, which is refused.
- **BF-OMCDC-020 (uniqueness proof).** For every condition point, the slice of its producer reaches leaves inside exactly one condition's span of that decision. When two conditions read the same leaf (for example `x`), each producer's compare operands and relation must match exactly one condition's source relation.
  - Failure gives `merged-condition`.
  - Credit is never given without this proof (B-R1-B1, B-R2-B1).
- **BF-OMCDC-021 (control dependence).** Each point is classified *control-dependent* if it is reachable only along the source-graph edge that evaluates its condition, and *speculative* otherwise.
- **BF-OMCDC-022 (speculation safety).** A speculative point's slice must contain:
  - no call except a builtin compare;
  - no store;
  - no volatile or device access;
  - no division;
  - no trap or panic edge;
  - no signalling FP compare (`fcmpe`).

  Otherwise the instance gets `unsafe-speculation`. Every speculative point is listed for the §6.4.4.2.b analysis as object code beyond source short-circuit semantics (B-R1-B2).
- **BF-OMCDC-023.** An unresolved indirect jump, or a suspension point, in a decision's range refuses the decision.
- **BF-OMCDC-025 (compiled copies; C4).** Each compiled copy of a decision has an identity within its image: (containing symbol, inline chain, the set of its point and producer instruction offsets from the symbol start, and its region's control-flow edges).
  - Copies of one decision inside one function and inline chain (for example H38's duplicated match guard) are distinct copies.
  - Credit moves from the test image to the flight image only through a one-to-one match of copies, by identical relative offsets and control-flow edges, and instruction words compared under BF-OMCDC-031's relocation-aware rule. A moved but identical callee preserves the match; a changed callee breaks it (H84).
  - Two or more candidate flight copies for one traced copy, with nothing to tell them apart, give `ambiguous-copy` and zero credit. A unique match keeps its evidence even when another copy of the same decision is unexecuted, and the unexecuted copy keeps the decision unproven (H85, H68).
  - An ambiguous or partial match gives `ambiguous-copy`, and no credit.
  - The mapper resolves each line row against the file table at that instruction of the DWARF line program. It uses the completed table for declaration file indices and compilation-unit membership. Source selection includes every file named in the completed tables of contributing units, even if it has only line-zero rows or only a declaration. A relative file without a known root can still be the requested file. If its path components permit that identity and attribution cannot be resolved, mapping gives `inventory-incomplete`. An unreadable reference cannot establish that a unit is foreign. [DWARF 4 §§6.2.4–6.2.5.3](https://dwarfstd.org/doc/DWARF4.pdf#page=136)
  - Every copy's execution is reported. BF-OMCDC-032's all-copies rule applies per copy.
- **BF-OMCDC-024.** A condition evaluated once outside the loop for many evaluations inside it (loop-invariant hoisting or unswitching) gives `hoisted-condition` (v1), which is refused (B-R2-M1).

### 4.3 Flight identity

- **BF-OMCDC-030 (preferred route).** The flight ELF runs unmodified, and the test harness is a separate image loaded at its own addresses. Identity is the SHA-256 of the flight ELF's PT_LOAD contents (`p_paddr`, `filesz`) read back from guest memory (§6.1), compared with the configuration-managed flight ELF. A segment's zero-filled tail (`memsz` beyond `filesz`, `.bss`) is loaded state as well: it is verified as a range of zeros, so a run that started with other bytes there did not start from the flight ELF. Memory outside every PT_LOAD range is not the ELF's and is not verified.
- **BF-OMCDC-031 (linked route).** When the harness is linked in, identity is decided per symbol. A symbol that fails gets `not-flight-code`. Both images are linked with `--emit-relocs`, or compared as objects.
  1. Equal size, and equal instruction words with relocation fields masked.
  2. For each relocation, the same type and addend, and an equivalent target: the same flight symbol, itself identical (recursively over the callee closure), or a data object with identical bytes (rodata, jump tables, literal pools).
  3. Veneers are transparent only to an equivalent target. Linker relaxation is disabled or recorded. Padding beyond `st_size` is excluded.
- **BF-OMCDC-032.** Instances are matched by compiled-copy identity (BF-OMCDC-025).
  - A flight instance with no test-image counterpart gets `not-traced`.
  - A source decision is proven only when every flight instance is proven, justified, or `const-at-site` with the condition fixed.
  - Test-image-only instances give no credit.
- **BF-OMCDC-035 (image binding; re-review P2-1).** The plan records the image region it was mapped from: its SHA-256, address and length. That record is part of the plan's semantic digest. The trace header records the region the plugin hashed and watched. Reconstruction refuses:
  - a different region;
  - a different digest;
  - a planned flight point outside the flight region, or a boundary outside both declared executable regions;
  - a region that is empty or overflows.

  Two trust boundaries remain in the prototype (focused re-review N5). They are stated, not yet verified:
  - The plugin hashes *physical* memory, while plan addresses are *virtual* PCs. The binding holds only under identity mapping, which v1's MMU-off configuration provides. A later version should assert VA = PA for every planned address.
  - The mapper trusts that the disassembly it was given comes from the hashed region. A later version should decode the planned instructions from the image bytes themselves.
- **BF-OMCDC-034 (runtime mapping; C6).** Flight credit is given only for points executed at addresses inside executable regions whose runtime mapping and bytes are verified for the measurement window.
  - The probe plan file carries the flight `.text` and the optional harness `.text` as explicit ranges. They contribute to the plan file digest. Capture requires the supplied `text` and `guard` arguments to agree exactly, then checks the whole instruction against those ranges. The trace header must record exactly one matching guard for a declared harness, and an explicit empty guard list for a flight-only plan. Omitting the field refuses the trace at ingest. A loadable data range grants no execute permission. Regenerate prototype plans and traces made before the explicit ranges were added.
  - The plugin hashes every executable region at its *execution* address at each test begin and at run end, and records the mapping.
  - The ingest requires each digest to equal the flight ELF's bytes for that region.
  - Execute-in-place regions (`p_vaddr = p_paddr`) are verified directly.
  - Code copied to RAM is verified at its destination. An executed destination that cannot be verified gives `mapping-unverified`, and no credit (H70).
  - **Continuity (D-P1).** Hashes at the window boundaries are necessary but not sufficient. Throughout each credited window, the plugin also records:
    - every guest store into an executable region, by a memory callback on store instructions whose target range is executable;
    - every change to the translation regime: writes to `TTBRn_ELx`, `TCR_ELx`, `SCTLR_ELx` and `MAIR_ELx`, and TLB invalidations, by instruction callbacks on `msr` to those registers and on `tlbi`.
  - Any such event in a window gives `mapping-unverified` for every point executed in that window after the event. So does a window in which this monitoring was not active. Matching boundary hashes never cure it (H80).
  - **Every writer (E-P1).** CPU store callbacks do not see device writes. A DMA-capable device can also write executable RAM. A credited configuration must establish, from the qualified-configuration list (BF-OMCDC-060), that every bus master able to write an executable region is either observed (its writes are recorded with the same effect as a CPU store) or excluded (not present in the machine, or unable to address that region). Otherwise every point in that region gives `mapping-unverified`, even with the MMU off and matching boundary hashes.
  - v1 credits only images with the MMU off, or with a mapping fixed before the first test begin and unchanged to run end, executing from memory that no unobserved writer can reach. The first prototype uses an MMU-off machine whose executable memory is read-only to every bus master.
- **BF-OMCDC-033.** `not-flight-code` can be credited only through a `test-image-equivalence` justification (§4.7). It needs an instruction-level difference listing mapped to the decisions it touches, and a per-decision argument that the flight instance's points, graph and outcome logic are equivalent (B-R1-M1).

### 4.4 Trace

- **BF-OMCDC-040.** The trace format is `butterfly-cond-trace/1` (§6.2): a JSON header, binary records, and a sealed end record (count plus SHA-256). Truncated, edited or appended traces are refused. The seal (and the manifest's) is unkeyed: it detects corruption and mix-ups, not forgery. Rewriting trace, results and manifest together passes it, so protection against forgery is configuration management's job (prototype review M5).
- **BF-OMCDC-041.** The header carries:
  - the loaded-image digests (BF-OMCDC-030);
  - the trace-plan digest;
  - the QEMU version, machine and CPU, and the plugin API version (≥ 6);
  - the plugin digest;
  - the vCPU count.

  The configuration is measured by the plugin inside the QEMU process, never taken from the caller: the SHA-256 of the code of the running QEMU (which stands for its version) and of the plugin itself, QEMU's plugin API version, and the machine and CPU model of QEMU's own command line. Each digest is taken from the image as it is loaded in memory (a Mach-O image's `__TEXT` segment; an ELF image's loadable segments that are not writable), so it is of the code that runs: a file replaced at the image's path after loading does not change it. The same digest can be computed from a file for the qualified list. The machine and the CPU model must each be given exactly once: QEMU merges the properties of repeated machine options and takes the last `-cpu`, so the settings in effect would not be the value recorded. Beyond those two, QEMU may be given only options on a fixed list, and any other option, and any argument that is not an option, refuses the launch: an option not on the list may change the machine in effect (`-usb` turns on the `virt` machine's `usb` property with `-M virt` unchanged). `-no-user-config` must be given, as QEMU otherwise also reads a default configuration file that can add devices and write guest memory whatever the command line says. Every listed option that can change what the guest sees, or give access to the running guest, is recorded with its value in the header's `options`, in command-line order with the places of `-M` and `-cpu` marked, and compared like the machine (QEMU applies its options in order, and a later one can override a property an earlier one set: `-M virt,graphics=on` then `-nographic` leaves the machine's graphics off, the other order on; ordered records tell the two apart): `-semihosting`, `-nodefaults`, `-no-reboot`, `-S`, `-nographic` (which puts a monitor on the standard streams), `-display`, `-monitor` (a monitor can change the guest mid-run), `-serial` (each one is a serial port, and an input to the guest), and `-device loader`, which may load only a whole 64-bit little-endian AArch64 ELF executable (its header, program headers, loadable segments, section headers and every section's own file bytes, other than a section that occupies none, all inside the file; no section headers at all, or an ordinary table of fewer than 0xff00 sections, not ELF's extended section numbering) and start a CPU at its entry, recorded with the file's digest and the CPU number (no address, raw blob, U-Boot image, Intel HEX or data). Each recorded option may be given at most once, its value may not contain `;`, and `-display` and `-nographic`, which both set the display with the later one winning, may not be given together. A recorded value must be UTF-8, and is written into the trace header with JSON escaping, so that it reads back exactly. Only QEMU's own log (`-d`, `-D`), `-kernel` (the flight image, verified by its segments) and `-plugin` (this plugin, given once, measured) are not recorded. So a qualified entry approves one exact launch: the tests' entry is `-no-user-config -nodefaults -display none -monitor none -serial none -semihosting`, which has no monitor and no network device. The prototype measures QEMU's main image only, not the libraries it loads, and keeps no protection against code injected into the QEMU process by the operating system's loader. A run in which any of these cannot be established does not start, and leaves no trace.

  The ingest refuses any of these: digest mismatches; a plan missing any point, producer, outcome, return, implicit or boundary address of an analysed instance; more than one vCPU; an unqualified configuration.
  For a whole-image mapping, the plan digest also covers all indirect call sites and the set of destinations the mapper followed. An executed indirect call without a verifiable destination in that set prevents reconstruction for the run (§5.5). The same holds for every return and indirect jump, each against its own set of destinations.
- **BF-OMCDC-042.** A record holds:
  - the address;
  - `cpsr` (NZCV, EL and SPSel);
  - the full values of the registers the plan names for that address (the tested register, data operands, the producer's leaf registers);
  - SP;
  - IRQ depth;
  - the vCPU.
- **BF-OMCDC-043.** Test delimitation comes from Monarch's boundary function (§4.8). A whole-image mapping resolves the one function symbol `monarch_test_boundary` in the image that holds the tests (the harness when one is declared, else the flight image) and binds its address into the plan digest. A trace whose boundary is any other address is refused, so no other function's calls can open or close a test window. With a harness declared it is the harness's function when it has one, else the flight image's. For the same reason the mapping is refused when any other symbol, of whatever type, has that address (an alias, or identical code folded by the linker). An image with no such function binds none, and no trace of it can be reconstructed.
  - The selected function must be defined in its owning ELF’s allocated, executable `.text` and start at a complete aligned instruction. An absolute symbol or a symbol in a different section cannot bind a boundary, even if its numeric address points into verified code. A malformed harness definition refuses mapping. The flight-boundary fallback applies when the harness has no definition.
  - The shared-address check retains ordinary and weak symbols with dollar-prefixed names. It omits section and file records and genuine AArch64 mapping symbols. These markers have local binding, type STT_NOTYPE, size zero, a defining section and a name of `$x` or `$d` optionally followed by a dot and suffix. [Arm ELF ABI §5.6.5](https://github.com/ARM-software/abi-aa/blob/main/aaelf64/aaelf64.rst#mapping-symbols)
  - The ingest refuses: missing, duplicated or out-of-order ordinals; a boundary address shared with another symbol; a boundary call count that differs from the plan.
  - Records between begin(k) and end(k) belong to test k. Setup or fixture code inside that window is credited to test k. This limitation is stated in the report (B-R1 minor 2).
  - **Boundaries close evaluations (D-P1).** At end(k), every evaluation still open from test k becomes incomplete. A record in test k+1 never extends or closes an evaluation opened in test k. An outcome record in a window with no matching evaluation opened in that window is an *orphan* and earns no credit (H73).
- **BF-OMCDC-045 (run binding; C3).** Each run has a unique run identifier, chosen by the runner and passed to both the plugin and Monarch.
  - The trace header and the Monarch results header carry it.
  - At the end of the run, the runner writes a sealed run manifest (TOR-MON-new-4) holding: the run identifier; the final trace digest; the final results digest; the ordinal-to-test-id map; and the plan digest.
  - The ingest refuses, before any pairing, when the manifest is missing, its seal or digests do not match, or the identifiers differ (H67).
  - The manifest's ordinal-to-test map must equal, entry by entry, the (ordinal, test id) pairs in the Monarch results records. A seal over transposed IDs is still `run-binding` (H82).
  - **One run decides.** In v1, the deciding evidence comes from one sealed run. Vectors from different runs are never paired. A retry is a separate run, and its verdicts never make another run's observations eligible (H74).
- **BF-OMCDC-044.** The plugin may run-length encode identical consecutive raw record subsequences between boundary records, and nothing more. Evaluations are formed only in the ingest. Volume beyond `BUTTERFLY_MAX_TRACE_MB` is refused, never sampled. The limit is in mebibytes and defaults to 256. It is enforced twice: the plugin stops recording and writes no trace once the next record would pass it (it also takes the limit as `max_mb=N`; the ceiling is the environment's limit or the default, and the argument can only lower it, so the plugin never allows what the ingest of the same environment refuses), and the ingest refuses a trace file larger than it before reading a record.

### 4.5 Evaluations and MC/DC

- **BF-OMCDC-050 (grouping).**
  - An evaluation of an instance opens at the first executed record inside the instance's object region, in object order, under a key (instance, SP, EL, SPSel, IRQ depth).
  - It closes at the outcome point.
  - The plan includes each analysed function's return points. A return, the end of the trace, a test boundary (BF-OMCDC-043), or a second region entry under the same key before the outcome leaves the evaluation *incomplete*.
  - **Evaluation identity (D-P1).** Every evaluation is identified by (run id, test ordinal, test id, compiled copy, the expanded trace record range from opening to outcome). Two evaluations of the same copy in the same test are distinct, and both may be pair halves (H79).
- **BF-OMCDC-051 (vector).** The vector is defined recursively over the decision tree (D-P1):
  - `Cond(i)` is evaluated: its value is observed.
  - `Not(e)` evaluates `e`.
  - `e1 && e2` evaluates `e1`. It evaluates `e2` only if `e1` is true; otherwise every condition in `e2` is not evaluated.
  - `e1 || e2` is the dual.
  - Eager `e1 & e2` and `e1 | e2` evaluate both `e1` and `e2`. Each is still evaluated by these rules, so lazy operators inside an eager operand still short-circuit. For example, in `(a && b) & c`, `c` is always evaluated and `b` is skipped when `a` is false (H81).

  Then, taking each evaluated condition's value from its point:
  - on-path conditions take their observed values;
  - off-path conditions are "not evaluated", per source semantics, provided the point was speculative and speculation-safe (BF-OMCDC-022);
  - an on-path condition with no observation *when the outcome point is reached* fails the path check (BF-OMCDC-052.3): the mapping is wrong, and the copy gives no credit. An evaluation that never reaches its outcome (test boundary, return, re-entry, end of trace) is *incomplete*: it is counted and gives nothing (prototype review D2).
- **BF-OMCDC-052 (five checks; any failure gives `trace-contradicts-mapping`, and the instance gives no credit):**
  1. **Outcome:** the graph's leaf for the observed values equals the observed outcome.
  2. **Operands:** where a producer's leaves are registers or immediates, the condition recomputed from the recorded leaf values equals the observed value.
  3. **Path:** no observation at a control-dependent off-path point, and an observation at every on-path point.
  4. **Template:** for conditional-compare chains (when enabled), each link's gating value agrees with the observed values of the conditions that gate it.
  5. **Entry:** a record at a condition point directly follows records at every address of the point's lead, in order and in the same exception context (EL, SPSel, IRQ depth). A point reached any other way (a computed branch past its compare) was not an evaluation of its condition. The prototype implements this check, and check 2 for immediate compares: the compare's record carries the compared register, and the flags at the branch must be the ones that compare gives for it. An interrupt between a lead and its point whose handler runs traced code fails the check; the copy then earns nothing in that run.
- **BF-OMCDC-053 (credit conditions).** A condition earns credit in an evaluation only if:
  - its point has the uniqueness proof (BF-OMCDC-020);
  - check 2 applies to it, unless it is outcome-shared, in which case check 2 *must* apply. An outcome-shared condition whose leaves are not registers gets `outcome-check-dependent` and no credit (B-R1-B1).
- **BF-OMCDC-054 (pairs).** Computed for both forms. The configured form gives credit.
  - **Unique-cause with short-circuit don't-cares:** two complete, credited evaluations with different outcomes and different values of condition i; every other condition is equal, or not evaluated in at least one of the two.
  - **Masking:** two complete, credited evaluations with different outcomes and different values of condition i that satisfy **both** formulations:
    - **Gate level:** every sibling subtree on i's path to the root passes i through in both halves. Under `&&`/`&` it is true; under `||`/`|` it is false; under `^` it has the same value in both halves (xor never masks); `!` passes through. A sibling one half short-circuited takes the other half's value; one neither evaluated refuses the pair.
    - **Per condition:** at each half, flipping i alone flips the outcome, and flipping any other condition that changed between the halves does not. Witness values as above; a condition neither evaluated takes every value.
    - The two formulations are not equivalent. In `a & (b | c)`, the evaluations (F,T,F) and (T,F,T) pass the gate level only. Requiring both can lose credit but never over-credits under either reading; the PSAC may later select one (P7).
    - Review history:
      - reachability of node i credited b in `a ^ (b & c)` from (F,F,F)/(T,T,F) (prototype review 2);
      - "i flips the outcome, earlier conditions free" credited c in `a ^ (b ^ c)` from (F,F,F)/(T,T,T), where b's change cancelled c's (re-review N1).
  - Verified against hand-worked tables for `(a||b)&&(c||d)` and `(a&&b)||(c&&d)`.
- **BF-OMCDC-058 (eager operators; C2).** In the canonical graph, an eager node (`&` or `|` on `bool`) evaluates both of its *operand expressions* whenever the node is reached. Each operand expression is evaluated recursively under BF-OMCDC-051, so a lazy operator inside an operand still short-circuits. In `(a && b) & c`, `(a && b)` and `c` are both evaluated, and `b` is skipped when `a` is false (H81, E-P2).
  - The short-circuit don't-care applies only to operands of `&&`/`||`.
  - For `a & b`, the evaluations (false,false)→F and (true,true)→T differ in both conditions, so they prove neither (H66).
- **BF-OMCDC-055.** A vector is credited only through tests that both passed and trace to at least one requirement. Other vectors are shown with the reason. The filter is applied before pairing.
- **BF-OMCDC-056.** Instances merge at source level only when they are accepted, flight code, of the same type arguments, and have identical canonical graphs. A `const-at-site` instance merges with the condition as fixed=v: it counts as evaluated with value v and can never be the condition a pair proves. Execution is reported per instance.
- **BF-OMCDC-057.** Every vector lists its tests. "Proven by" names each half's evaluation identity (BF-OMCDC-050): run, test ordinal and id, compiled copy, and record range.
  - A pair's two halves must be distinct evaluations from passing, requirement-traced test executions of the same run.
  - The two halves may come from one test (H79).
  - Fixed-value (`const-at-site`) provenance is kept through aggregation, so a fixed occurrence never witnesses a change in its condition (H75).

### 4.6 Environment

- **BF-OMCDC-060.** There is a qualified-configuration list: QEMU version, machine, CPU model, plugin API version (≥ 6) and plugin digest. A configuration outside the list is refused. Each entry names a QEMU version (a blank one makes the entry incomplete) and identifies that QEMU by the digest of its code. Reconstruction takes the list and refuses a run whose measured configuration (BF-OMCDC-041) equals no entry, or any list holding an entry that identifies nothing, before a record is read; an empty list qualifies no run. The flight verdict names the entry the run was made in. The machine is compared as the whole value of the one machine option, properties included, so an entry approves one spelling. The prototype does not hash the libraries QEMU loads, nor an image's writable data, and keeps no list of its own: the list is the applicant's.
- **BF-OMCDC-061.** The report states that the §6.4.1 emulator-representativeness justification is the applicant's. It accepts a sidecar reference to hardware results for the same flight digest, and shows the absence of one as a caveat.
- **BF-OMCDC-062.** Build identity is required, and refused when incomplete:
  - toolchain and rustc commit;
  - RUSTFLAGS and target features;
  - optimisation level, codegen-units, LTO, panic strategy;
  - overflow-checks and debug-assertions;
  - features and `cfg` set;
  - linker-script digest;
  - ICF, merge-functions and relaxation flags;
  - the soft-float or hard-float ABI.
- **BF-OMCDC-063.** Conditional-compare chains are refused (`merged-condition`) unless the project config sets `accept-ccmp-chains`. That option is qualified only after the C oracle corpus passes with zero divergence, and the result is recorded in the qualification data (B-R1 Q3).

### 4.7 Evidence, gate, review

- **BF-OMCDC-070.** The evidence schema becomes `butterfly-evidence/2`.
  - `Decision` gains `source` (Llvm or ObjectTrace), both form results, a verdict with reason, instances with their point maps and roles, incomplete counts, and per-instance execution.
  - LLVM and object-trace results are never merged. A disagreement between them gives an `mcdc-disagreement` caveat.
- **BF-OMCDC-071.** The summary reports, per form:
  - inventoried;
  - accepted;
  - refused, by reason;
  - not-analysed;
  - absent;
  - not-flight-code;
  - not-traced;
  - outcome-check-dependent;
  - conditions proven, justified and unproven.

  `--min-mcdc` counts every condition of every inventoried decision. It reports results with and without justifications, and with and without `test-image-equivalence`.
- **BF-OMCDC-076 (deciding fraction; C7).** The project config fixes four things:
  - the evidence source for the gate (`object-trace` or `llvm`, never both);
  - the MC/DC form;
  - the justification categories that may contribute;
  - whether `test-image-equivalence` may contribute.

  `--min-mcdc` decides on exactly one fraction (numerator and denominator) computed under that config. The CLI prints that fraction and the config that produced it, and the viewer shows the same fraction as the deciding one. The other figures of BF-OMCDC-071 are informational and never decide. Example (H71): a flight-object gate at 90%, with LLVM at 100% and object-trace at 50%, fails in both the CLI and the viewer.
- **BF-OMCDC-072.** A justification holds: category; text; evidence reference; author; reviewer (distinct from the author); date; the decision's source digest and per-function identity digest. For `test-image-equivalence`, it also holds the dependency closure the argument relies on: the identity digests of every callee and data object reached from the decision's points and producers, in both images. It goes stale when any of these digests changes, even if the caller's bytes and call targets are unchanged (H77). The categories are:
  - `coupled`: the conditions cannot vary independently. This allows masking credit for that decision only if the PSAC permits it, by a configuration-managed flag (B-R1 Q1).
  - `infeasible`: no input reaches a combination; a source or requirements argument.
  - `deactivated`: code not used in this configuration.
  - `const-at-site`: a condition constant at a call site, live elsewhere.
  - `test-image-equivalence`: BF-OMCDC-033.
  - `defensive`: code that cannot be reached by design. A §6.4.4.3 resolution.
- **BF-OMCDC-073.** In v1, coupling is only reviewer-declared, through an evidence-backed `coupled` justification. The tool never proposes or applies it.
  - An automatic proposal (a decision procedure over the slices' linear relations) is deferred to a later version.
  - That later version needs its own acceptance criteria for supported arithmetic and failure behaviour (B-R1-M3, B-R2-M4, review C).
- **BF-OMCDC-074.** The viewer shows, per decision:
  - the verdict;
  - point maps with roles and every copy;
  - the five checks (052);
  - the vectors with their tests;
  - both forms.

  It labels the result "source-level MC/DC measured on flight object code (emulator)" or "…on a test image".
- **BF-OMCDC-075.** Output is deterministic. Archived with digests:
  - the flight ELF and the test image;
  - the trace and the plan;
  - the companion export;
  - the Monarch results file and the sealed run manifest;
  - the requirement links;
  - the justifications and reviews;
  - the config.

  Replay from the archive alone reproduces the evidence bytes, the witness identities and the deciding fraction. A missing manifest gives `run-binding` before pairing (H86).

### 4.8 Monarch (companion TOR changes)

- **TOR-MON-new-1.** `monarch_test_boundary(kind, ordinal)` is called for begin, end and run_end.
  - Its body has an observable side effect (a volatile store of both arguments and a compiler fence).
  - It has a unique symbol.
- **TOR-MON-new-2.** The results file records each test's ordinal.
- **TOR-MON-new-3.** Monarch can run the tests as a separate image against an unmodified flight image (BF-OMCDC-030). Tests enter the flight image through its existing entry points.
  - The mapper is given the harness image with the flight image (`map_elf_with`). The harness holds no copy and needs no debug information, but its `.text` is in view: what an evaluation leaves is followed into it and back, its calls give the flight functions their return destinations, and the code pointers its data holds are callable addresses. The plan's digest covers its `.text` and every range it loads; reconstruction refuses a run that did not load exactly those ranges, and the flight verdict requires the loaded ranges to be the flight ELF's and the harness's and nothing else. The test boundary may lie in the harness. Only verified code may run: the plugin fails the run, and writes no trace, on the first instruction outside the flight image's `.text` and the harness's `.text` (a third image, code copied to a stack), and on any store into either, so the harness's code stays the code that was hashed. The trace header records that the run was confined and which code was guarded, and reconstruction refuses a trace without either. A harness whose ranges overlap the flight image, that is relocated when loaded, or any segment of which runs at another address than it is loaded at (the hashed ranges would not be the code that runs), or whose `.text` is not the file-backed bytes of one loadable range at the address it runs at, is refused. Without a declared harness, a return from flight code to an address outside the flight image refuses the run.
  - A call table is allowed only if the harness owns it.
  - It may hold only existing flight symbols, and must not change the flight image.
- **TOR-MON-new-4.** Under `--target-runner`, Monarch writes its run identifier into the results header. With the runner, it produces the sealed run manifest of BF-OMCDC-045.
  - As built: Monarch starts the target once for each test, and with `--evidence <DIR>` issues one identifier for the run, writes it into the results header, records each test's ordinal, tells the target that ordinal (the agent passes it to `monarch_test_boundary` before and after the test, and marks the end of the start), and gives the runner command `{evidence}`, `{invocation}` and `{ordinal}`, so the plugin's trace of each start is named and labelled `<invocation>-<ordinal>`. After the run Monarch writes `monarch-evidence.json` in the directory: the identifier, each ordinal's test, and the digest of the results file and of every file in the directory (the traces; the plan, put there before the run), sealed by the digest of its own contents.
  - Butterfly binds one start's trace through that manifest to the exact results file Monarch wrote (`monarch::bind_monarch`): the seal, the results digest and their header's identifier, the trace and plan digests, the trace's run label and plan, and the whole test map: the manifest's ordinals are 1 to n in order, once each, and the results' test records are the same tests at the same ordinals, in the same order. One entry wrong anywhere refuses every boot of the run.
  - An ordinal is 1 to 4294967295, in Monarch's target protocol and in the trace alike. A boundary record is decoded only as Monarch makes it: begin and end carry an ordinal in that range, the run's end carries 0, and both arguments must have been captured. Anything else (an ordinal of 0, one above the range, a nonzero run-end argument) is not a boundary, and refuses reconstruction. A trace or results of another run of Monarch, even of the same tests on the same image, is refused.
  - Evaluations of different starts are not pooled. One test can prove a decision by itself when it makes both evaluations of each pair (H79). Pooling the starts of one declared campaign is a separate decision (BF-OMCDC-045 / 057) and is not built.

## 5. Design: static side

### 5.1 Pipeline

```
companion build ─► MIR/THIR spans ─► typed decisions ─┐
source ─► parse ─► cross-check ───────────────────────┤► inventory + canonical graphs
flight ELF (+ test image) ─► CFG, DWARF line/col, inline chains (call_col),
   DW_AT_location, per-instruction producers/slices ─┘
inventory × object ─► points (§5.3) ─► uniqueness (020) ─► control dependence
   and speculation safety (021/022) ─► flight identity (§4.3) ─► verdicts
   ─► trace plan: points, producers' leaf registers, outcome, return, implicit,
      boundary addresses
```

### 5.2 Canonical graph

The reduced, ordered decision diagram in source order (as LLVM builds for clang MC/DC):
- `Not` swaps successors;
- `&&` sends the left node's false edge to outcome false;
- `||` is the dual;
- eager `&`/`|` nodes evaluate both operands whenever reached (BF-OMCDC-058).

The vector, path-check and pair rules use this graph.

### 5.3 Points (AArch64, v1)

**5.3.1 Kinds**

| Kind | Instruction | Value |
|---|---|---|
| flag consumer | `b.cc`, `cset(m)`, `csel`, `csinc`, `csinv`, `csneg`, `cinc`… | cc on pre-state NZCV |
| register test | `cbz`/`cbnz` (zero), `tbz`/`tbnz` (bit) | pre-state register |
| data operand | `csel`/`and`/`orr`/`eor` whose operand is a `bool` (including shifted-register operands) | the operand's bit, after the shift, at the pre-state; valid only where the selecting cc selects it |
| exit | `ret`, for a returned `bool` | w0 bit 0 at the pre-state |
| operand-evaluated | a producer whose compare is skipped at runtime (a short-circuited chain link) | the condition recomputed from leaf register values recorded at the chain head |
| builtin-compare result | `bl __ledf2`/`__gtdf2`/`__unorddf2`… then `cmp`/`csel` | the libgcc return-value contract decoded into the relation |

**5.3.2 Condition codes (all 14 from NZCV; an `fcmp` unordered result sets N=0, Z=0, C=1, V=1)**

| cc | true when | unordered (0,0,1,1) |
|---|---|---|
| eq / ne | Z / !Z | eq **false**, ne **true** |
| hs / lo | C / !C | hs **true**, lo **false** |
| mi / pl | N / !N | mi **false**, pl **true** |
| vs / vc | V / !V | vs **true**, vc **false** |
| hi / ls | C&!Z / !C\|Z | hi **true**, ls **false** |
| ge / lt | N=V / N≠V | ge **false**, lt **true** |
| gt / le | !Z&(N=V) / Z\|(N≠V) | gt **false**, le **true** |

True on unordered: `ne`, `hs`, `pl`, `vs`, `hi`, `lt`, `le`. False: `eq`, `lo`, `mi`, `vc`, `ls`, `ge`, `gt` (C1).

The value function's unit test checks all 14 codes against all four FP relations (less, equal, greater, unordered), and the integer codes against signed and unsigned operands (H30).

**Canonicalisation table.** Accepted rewrites, each checked on the slice:
- signed `x > 0` ≡ `cmp x,#1; ge`, or `cmp x,#0; gt`;
- unsigned `x > 0` ≡ `cmp x,#0; ne`, or `cmp x,#1; hs`. A signed code is never a value function for an unsigned condition: `0x80000001u32 > 0` is true, but `ge` after `cmp #1` is false (H87);
- division and remainder rewrites are not a general rule. Each one accepted (for example signed truncating `x / 2 == 0` ≡ `-1 <= x <= 1`; `x == 0` is *not* equivalent, H78) is a separate table entry. Each entry gives the type, signedness, rounding and the exact range, and is proven by exhaustive check for types of 16 bits or fewer, or by a stated algebraic argument with boundary fixtures otherwise;
- signed `x < 0` ≡ `tbnz x,#(width−1)`: bit 31 for `i32`, bit 63 for `i64`. Every rewrite is typed by operand width and signedness (C1). A `tbnz #31` on a 64-bit value is not a sign test: positive `i64` `0x80000000` has bit 31 set (H72);
- `x % 2 == 0` ≡ `tbz x,#0` (integers of any width and signedness);
- signed `<` ≡ unsigned `lo` only when the slice proves both operands non-negative; unsigned `<` is always `lo`;
- `<` ≡ `!=` in a rotated loop only when the slice proves equality of the ranges.

Anything not in the table gives `slice-unknown`.

**5.3.3 Builtin compares (soft-float).** These are leaves only for the builtins
listed, with the version recorded:
- `__eqdf2`, `__nedf2`, `__ltdf2`, `__ledf2`, `__gtdf2`, `__gedf2`, `__unorddf2`;
- the single-precision forms.

The return contract (sign of w0) gives the relation.

**5.3.4 Conditional-compare chains** (accepted only with `accept-ccmp-chains`; BF-OMCDC-063).
- **Shape:** a head `cmp|cmn|fcmp`, then N links of `ccmp|ccmn|fccmp`, then a consumer (`b.cc`, `cset`, `csel`, `csinc`, `csinv`, `csneg`), or two chains joined by `cset; cset; tst`.
- **Matching:** each link is matched to a condition by its slice, never by position. Object order may be the reverse of source order.
- **Link semantics:** if cc(pre) then compare, else NZCV = `#nzcv`. A link's gating polarity comes from its cc and `#nzcv`; for `||` chains the gate is the negated condition.
- **Missing values:** a condition whose compare is skipped at runtime gets an *operand-evaluated* value from the leaf registers recorded at the chain head. Speculation safety (BF-OMCDC-022) is required for that.
- **Check:** BF-OMCDC-052.4.

### 5.4 Acceptance of an instance

An instance is accepted when all of these hold:
- every condition has points per source path (BF-OMCDC-012);
- each point has a column and slice per BF-OMCDC-014/015;
- the uniqueness proof (020);
- control-dependence classification (021) and speculation safety (022);
- an outcome point (017);
- no `merged-condition`, `shared-code` or `hoisted-condition`;
- flight identity (§4.3).

The object evaluation order does not matter.

In the prototype's static walk, one evaluation of a copy ends where the source's evaluation ends: once every condition the source evaluates for an input has been visited, the block reached is the outcome block (BF-OMCDC-017). A point of condition 0 reached after that begins another evaluation: the same copy's in the next iteration of a loop, or the next copy's where the decision is inlined twice in a row. Each iteration and each copy is then reconstructed as its own evaluation. An outcome block that begins at a condition point is refused (`shape-differs`): one record would be both an outcome and a condition.

### 5.5 Reason codes

| Code | Meaning |
|---|---|
| `not-analysed` | a §3.2 construct |
| `absent-in-object` | `cfg-inactive`, `compiled-out` or `optimised-away` (in the flight ELF) |
| `inventory-disagreement` | the companion and the parse disagree |
| `merged-condition` | a point or producer serves two conditions or decisions; no uniqueness proof; a chain without `accept-ccmp-chains` |
| `not-branch-observable` | a condition has no point at all in the object code (its value is folded into a combined value before any consumer, e.g. eager `&`/`\|`/`^` at O0) (prototype, fuzz finding) |
| `shape-differs` | the static walk of §5.4 finds the object graph evaluating other conditions than the source on some input, or one outcome block reached for both outcomes (prototype, fuzz finding) |
| `dwarf-conflict` / `dwarf-missing` | on the producer |
| `slice-unknown` | the slice stops before allowed leaves; a relation not in the canonicalisation table |
| `outcome-unobservable` | no outcome point |
| `outcome-check-dependent` | an outcome-shared condition without operand recomputation (no credit) |
| `unsafe-speculation` | a speculative point with unsafe operations |
| `hoisted-condition` | a loop-invariant condition evaluated outside the loop |
| `shared-code` | ICF or MergeFunctions |
| `not-flight-code` / `not-traced` | §4.3 |
| `indirect-jump` / `suspension-point` | in the decision range |
| `trace-contradicts-mapping` | a §6.4 check failed |
| `ambiguous-copy` | no one-to-one copy match (BF-OMCDC-025) |
| `copy-unattributed` | a candidate copy whose ownership cannot be established (BF-OMCDC-012, 025, 032). Values and flags are followed on every path from where they are produced to every instruction that may read them, until they are replaced. The decision is refused when: a flag setter, flag reader (`b.cc`, `cset`/`csel` family) or register test in a condition's span is part of no mapped point, or carries no source column; flags that reach a reader outside the mapped points come from a setter in a condition's span; a mapped compare's flags reach any reader but its own branch (a later `cset`), or an instruction whose flag behaviour the decoder does not know; an instruction attributed to a condition writes a value that feeds no mapped point of that condition (`lsr w0, w0, #31` returning a sign bit), or that is used anywhere else: stored, copied out, read by another condition's point, passed to a call in x0–x8, returned in x0–x7, read in a callee, read in a caller after the function returns, or still held after a call (a callee may preserve any register) and then read. The following runs through the whole of `.text`, and a value still in place where it cannot be followed refuses the decision as well (see "What the copy inventory rests on"). A mapped compare that keeps its result (`subs w9, …`) has that register followed the same way. Last, the debug information lists every place the decision's source function was compiled into, as a function of its own or inlined: one that holds no mapped copy refuses the decision |
| `inventory-incomplete` | `.text` holds an instruction whose source the ELF's line table does not establish, and which does more than move data: it has no row (an object built without debug information, assembly), line 0, an unreadable file, two line sequences that place it differently (code folded by the linker), or no column on a line of the decision. It could belong to an unfound copy (BF-OMCDC-025, 032). Only a checked justification (below) lifts the refusal. Also: the debug information names no function for a mapped copy, or names code whose source function it does not state, so the places the decision's function was compiled into cannot be listed |
| `optimised-build` | the build record gives an optimisation level other than 0. The line table of an optimised build does not place every evaluation at its condition (rustc at opt-level 1 puts an inlined `x < 0`, lowered to `cmp; csel`, on the enclosing function's closing brace), so a copy inventory read from it cannot be shown complete. Optimised builds need the compiler-side inventory of BF-OMCDC-001 |
| `justification-invalid` | a justification of code of unknown source has a blank field (text, evidence, author, reviewer, date), has its author as reviewer, is not bound to the bytes it covers (range and SHA-256), or covers code whose source the line table does establish (BF-OMCDC-072) |
| `ambiguous-source` | the requested source path matches more than one source file of the line table. A file is identified by its path resolved against its compilation unit's directory, so two packages that each record `src/guard.rs` are two files; the candidates are listed |
| `mapping-unverified` | an executed region whose runtime bytes are not verified (BF-OMCDC-034) |
| `run-binding` (ingest refusal) | trace and results not from one sealed run (BF-OMCDC-045) |
| `denominator-unknown` (gate) | the inventory is incomplete (BF-OMCDC-009) |

**What the copy inventory rests on.** In this prototype the inventory of a decision's copies is read from the flight ELF alone, in two independent ways that must agree: by where the line table places code, and by the debug information's list of the places the decision's source function was compiled into. It is complete under these stated conditions. Each is a limit of the method, not something the mapper can check:

- **The build is unoptimised.** The build record (§4.6) must give optimisation level 0; anything else is `optimised-build`. The ELF does not carry its optimisation level, so the record is taken from configuration management and reported with every verdict. If the record is wrong, a copy placed on another line is still caught by the second inventory when the debug information keeps an inlined-function entry for it. It is not caught when the optimiser folds the evaluation into the caller and drops that entry (`a + (x < 0)` as `add w0, w1, w0, lsr #31`), or when it is one of several copies inside a single function.
- **The debug information is the compiler's.** It is bound to the ELF by the ELF's digest. Rows that are missing, line 0, unreadable, in conflict, or columnless on a line of the decision are treated as unknown. Debug information altered to say something plausible but false cannot be detected from the ELF.
- **A library's unit holds no code of the decision's file.** An instruction at line 0, or a function instance whose declaration cannot be read, is tolerated when every compilation unit whose line table covers it names no file that is the decision's source. Code compiled from a file is in a unit that names it (its own crate's, or one that instantiates or inlines it); a precompiled library such as `core` or `compiler_builtins` was built before the file existed. So `memcpy` and `core`'s formatting code need no justification. Line-0 code in a unit that does name the file (an array-fill loop in user code) is still unknown, as is code no unit covers.
- **Data moves need no source.** An instruction of unknown source is tolerated only when it produces nothing that depends on a computation over program data: `nop`, `udf` (zero padding), a direct `b`, `mov`/`movz`/`movn`/`movk` to a general register, a plain load or store through a base register and constant offset (never a register index), `adr`/`adrp`, and `add`/`sub` of a constant to `sp`. Compilers give these line 0 even unoptimised. The assumption is that evaluating a condition takes at least one instruction that computes on data, compares, selects or branches conditionally.
- **The decision is not in a macro body.** A `macro_rules!` expansion is placed at the macro's definition in its own crate and at the invocation in another crate, so a copy there carries no row of the decision. Such decisions are `not-analysed` by the inventory (§3.2); the mapper cannot tell and must not be given one.
- **A function is entered at its start.** The mapper shows, for each point, that the instruction producing what it tests is on every path of the function into it. A direct branch or call from elsewhere into the middle of a candidate function refuses it (`slice-unknown`); an instruction that only takes such an address as data does not. So does a call to a label of the function itself. A computed branch cannot be seen statically, so each point also has a *lead*: the straight-line instructions from that producer up to the point. They are traced, and reconstruction checks every record of the point (§6.4, the entry check).
- **Uses across the image.** The mapper follows a live register or NZCV through direct branches and calls. The value survives a direct call if the callee and its continuation can preserve it. This includes nested direct calls. Unresolved recursive paths conservatively retain the value. Returns also reach callers through tail branches and veneers. One instruction follows another only when it is at the next address, in whichever image that address lies: where two images, or two ranges of code, are apart, a call at the end of the first has no decoded continuation, and none is taken from the other. A call whose callee never comes to a return (an exit that loops) has no continuation, so a function that ends in one does not run on into the code after it. A second use, or a live value leaving the code the mapper can follow, refuses the decision.
- **Indirect calls.** The mapper considers every function start, the address an `adr` forms, the page an `adrp` forms when its register is then used as a value (called, copied, stored or passed, and not only offset or used as the base of a memory access), and constant offsets added to a surviving base along the function's direct branches. Loaded bytes at any alignment can hold an eight-byte code pointer, including a packed field spanning adjacent load ranges. Mapping refuses ELF load-time relocations and loader extensions whose effect on the input bytes is unknown. The trace plan binds both the target set and all indirect call sites in the mapped image. A plain `blr xN` records `xN` before the call. Reconstruction refuses the whole run if the target is missing or outside this set, including when a spill, reload or other calculation produced it. An executed authenticated indirect call also refuses the run because its raw register cannot establish its authenticated destination.
- **Return and exception assumptions.** The mapper assumes a return resumes a call's continuation and exceptions are transparent to interrupted code. A trap or exception return ends that path. A return and an indirect jump are also checked when they run: every `ret` and `br` of the mapped ELF is traced with its destination register, and reconstruction refuses a run in which a return went anywhere but an instruction its function may return to by the mapper's analysis, or an indirect jump anywhere but a callable address or the start of a block of its own function (its first instruction, a direct branch's target, or the instruction after one that does not simply run on). A jump table whose entries land elsewhere (C with case fall-through compiled by clang at `-O2` does this) is refused when such a jump runs: a refusal, never credit. The transfers of a declared harness are traced and checked the same way. With that check, a value live at an indirect jump is followed to exactly those destinations instead of refusing the decision. The plugin captures destination registers x0 through x30. Executing a transfer with an unsupported operand such as `ret xzr`, or an authenticated return or jump, refuses the run. Exception transparency is not checked. Registers x0–x8 may be supervisor-call arguments, x0–x7 may hold return values, and calls replace x30.
- **Return operands.** `ret` reads its explicit register or defaults to x30. Each authenticated return reads x30. `retaa` and `retab` can additionally read x16 when FEAT_PAuth_LR and PSTATE.PACM enable it. `retaasppcr` and `retabsppcr` read the modifier register they name. The PC-relative forms use their immediate modifier. An unknown return spelling refuses the mapping.
- **The decoder is a tool.** `.text` is decoded from the ELF's own bytes by `llvm-objdump`, whose name and version the mapping records. Data in `.text` (a literal pool) refuses the image: it is no instruction, and is not taken for one. A mnemonic the mapper does not know is treated as reading every general register and the flags, and as replacing neither.

**Justified code of unknown source.** Code the line table does not place (assembly start-up code, a library object without debug information) can be covered by a justification in the terms of BF-OMCDC-072: text, evidence, author, a distinct reviewer and date, bound to the address range and the SHA-256 of its bytes. The tool checks the binding and that the fields are present; it cannot check that the review happened. So a flight verdict whose inventory rests on any justification reports `proven` as false for every condition, and reports what would be proven if the justifications are accepted separately (`proven_if_accepted`), with the justifications themselves (P3: the gate is reported with and without justified conditions).

### 5.6 Model changes

- `Instr` gains `col`. `is_stmt` already exists.
- `InlineRec` gains `call_file` and `call_column`.
- `Condition` gains its span end, points and roles.
- `TestVector` gains its credit basis, and per-condition provenance (flag, register, data, operand-evaluated).
- `find_pair` runs on credited vectors, per form.
- Validation checks pair semantics under each form.
- Schema `/2`.

## 6. Design: dynamic side

### 6.1 Plugin `butterfly-cond-trace`

C source in the repo, built against a qualified QEMU, plugin API ≥ 6. Verified on
QEMU 11.0.3: API cur=6; `qemu_plugin_read_register`, `read_memory_vaddr`,
`read_memory_hwaddr` and `register_vcpu_discon_cb` are exported.

- **Inputs:** the plan.
- **Callbacks:** a per-instruction callback with `QEMU_PLUGIN_CB_R_REGS` at every plan address. Callbacks are attached per translation, so retranslation is harmless.
- **Flags and context:** read `cpsr`, which gives NZCV (bits 31:28), EL (bits 3:2) and SPSel (bit 0). There is no `nzcv` register name.
- **Registers:** read the plan's registers in full.
- **IRQ depth:** INTERRUPT and EXCEPTION discontinuities increment it. A callback on every translated `eret` decrements it, because the API reports no exception-return discontinuity.
- **Image digests:** hashed at the first executed instruction, from guest physical memory, using `p_paddr` and `filesz` for each PT_LOAD.
- **Volume:** RLE of identical consecutive raw subsequences only.
- **Cost:** measured on `examples/rust-qemu` before v1 is accepted.

### 6.2 Format `butterfly-cond-trace/1`

A JSON header; fixed-size binary records, with a register vector sized by the plan entry; a sealed end record.

### 6.3 Reconstruction

1. Group records by key and object region (BF-OMCDC-050).
2. Close each evaluation at its outcome point.
3. Build the vector (051).
4. Run the five checks (052).
5. Apply the credit conditions (053) and the test filter (055).
6. Compute pairs for both forms (054).

### 6.4 What the checks prove, and what they do not

- **Outcome check.** It shows only that f(observed) = outcome on the executed inputs. It cannot detect a permutation of conditions under which f is symmetric. *Verified:* `a && b` at O2 evaluates b first, and swapping the two passes the outcome check on every input while changing which condition is proven.
- **Uniqueness and operand checks.** The static uniqueness proof (020) and the runtime operand recomputation (052.2) are what bind a value to *its* condition.
- **Path check.** It catches polarity and control-dependence errors that the walk would otherwise hide (for example a flipped b in `(a&&b)||c`).
- **Outcome-shared conditions.** For these the outcome check adds nothing, so credit requires the operand check (053).
- **Oracles (§8).** They show correct behaviour on their corpora. They do not replace the per-project proofs above.

## 7. Hazard fixtures

Each fixture under `examples/object-mcdc/` asserts one exact verdict, under the
default configuration unless the row says otherwise.
- **Verified:** the object code was observed with rustc 1.97.1 (AArch64).
- **Hard-float / soft-float:** `aarch64-unknown-linux-gnu` / `aarch64-unknown-none-softfloat`.

The catalogue draws on *Engineering a Compiler* 2e (§7.4, §7.8, §8.4–8.7,
§9.2–9.5, §10.2–10.7, §12.4–12.5) and *Static Program Analysis* (ch. 5–8, 12).

| # | Fixture | Opt | Expected |
|---|---|---|---|
| H1/H52 | `if a>0 && b>0 {1} else {7}`; 3-condition `and3`; `or3` (reversed `ccmp`, *verified*) | O2 | `merged-condition` (chain); with `accept-ccmp-chains`: accepted, the skipped condition operand-evaluated |
| H2 | `x>3 && y<9` (chain); `x != 0 && 100/x > 1` (branch kept) | O2 | `merged-condition`; accepted |
| H3 | `if x<10 { if x<20 && x!=3 {..} }` | O2 | `absent-in-object(optimised-away)` for `x<20`, on the flight ELF |
| H4/H59 | `if flags&4 != 0 && n == 0` (`tbz`); value context (`and …, lsr #2`, *verified*); `x<0` → `tbz #31`; `y%2==0` → `tbnz #0` | O1, O2 | accepted (register test; shifted data operand; canonicalisation) |
| H5/H47 | duplicate `c==3` under `b<10`'s column; tail duplicate inheriting c1's column (*verified*) | O2 | `dwarf-conflict` |
| H6 | unrolled `for i in 0..4 { if v[i]>0 && v[i]<10 }` | O3 | per-copy instances, merged per 056 |
| H7 | `ok(1,y) \|\| ok(x,y)` on one line, `ok` inlined | O2 | instances told apart by `call_column`; first instance `const-at-site` (fixed C1) |
| H8/H43 | `while i<v.len() && v[i]!=0` (rotated, `<`→`!=`, *verified*) | O0; O2 | accepted; accepted only through the canonicalisation rule, else `slice-unknown` |
| H9 | `if a && b {p()} if a {q()}` (shared `tbz`, *verified*) | O2 | `merged-condition` |
| H10 | one compare feeding two decisions | O2 | `merged-condition` if a producer is shared |
| H11 | reordered side-effect-free conditions | O3 | accepted if branchy; chain rules otherwise |
| H12/H27 | range fusion, `(a\|b)==0`, char mask, `max`; vectorised `filter` (`cmhi`, *verified*) | O2 | `merged-condition` |
| H13 | `matches!(c,'a'\|'e') && n>0` | O2 | `not-analysed` (pattern); outer decision per 004 |
| H14 | `#[cold]` on one arm | O0, O2 | identical vectors to the plain build |
| H15 | `if a && (b\|\|c) {..} else if a && d`; `x = a && f(c && d)` | O0 | separate decisions; nested per 004 |
| H17 | C, GCC `-O2 -freorder-blocks-and-partition` | O2 | points followed across hot and cold symbols |
| H19 | producer with line 0 or col 0, slice not unique | O2 | `dwarf-missing` |
| H21/H49 | `assert!(a && b)`; `debug_assert!` with debug assertions off; `panic=abort` | O0, O2 | `assert!` accepted at its call site; `debug_assert!` `absent-in-object(compiled-out)` |
| H22 | multibyte UTF-8 before `&&` | O0 | byte columns (*verified*) |
| H23 | `if v[i]>0 && a+1>b` with overflow checks | O0 | bounds and overflow consumers implicit, value sets reported |
| H24 | `if may_panic(x) && g(y)`, unwind and abort | O0 | evaluation incomplete |
| H25 | recursion inside a condition | O0 | evaluations kept apart by key |
| H26/H46/H61 | IRQ calling `check()`; frameless stub; nested IRQ with `eret` | O0 | kept apart; IRQ depth correct |
| H28/H44 | closure decision; two `async` futures with `a && b.await` | O0 | accepted; `suspension-point` |
| H29 | `u128 > LIMIT && ok` (`ngcs`; `ok` a csel data operand, *verified*) | O0, O2 | accepted (data operand) |
| H30/H58 | f64 `x<=y && z`, hard-float (`fcmp`, `z` data operand) and soft-float (`bl __ledf2`). Each of the 14 condition codes against less, equal, greater and unordered | O0, O2 | accepted. The NaN vector is false for `x<=y`. Each code's unordered value matches §5.3.2 |
| H31 | build identity incomplete | — | refused (062) |
| H32–H34 | trace truncated, edited, appended; other image; test missing or duplicated | — | refused |
| H35 | empty boundary at O2 (removed or aliased, *verified*) | O2 | refused (043) |
| H36 | identical `a1`/`a2` (*verified*) | O2 | `shared-code` |
| H37 | `let x = a>0 && b<10;` (`cset`, *verified*) | O0 | accepted; b outcome-shared, credited through operand recomputation |
| H38 | `(1,_)\|(_,7) if c && d>3` (guard duplicated, *verified*) | O0 | two instances; guard evaluated per alternative |
| H39 | user macro `inr!(v) \|\| w==5` (DWARF at the definition, *verified*) | O0, O2 | `not-analysed` (macro) |
| H40 | `if p(a) && p(b)`, `p` not inlined | O0, O1 | accepted (call-result leaves) |
| H41 | `x.is_some() && y` inlined; `if` and value contexts (`csel`, *verified*) | O1 | accepted (call-site column; data operand) |
| H42 | `if bad { fault() }` with `fault() -> !` | O0 | condition point, not implicit |
| H45 | IRQ between a point and its successor | O0 | value correct (pre-state) |
| H48/H63 | IPSCCP-specialised function in the test image (*verified*); images differing only in callee addresses | O2 | `not-flight-code` with a listing; identical under 031 |
| H50 | generic `<T: PartialOrd>` for i32 and f64 | O0 | not merged |
| H51 | `x>5 && x>3`; `a && !a` | O0 | no automatic coupling or masking; unproven without a reviewer's `coupled` justification |
| H53 | symmetric swap of `a && b` (mutation) | O2 | outcome check passes; uniqueness or operand check refuses |
| H54 | `a>-5 && b==-1` (`cmn`/`ccmn`, *verified*) | O2 | `merged-condition` (default) |
| H55 | `mix2` (`cset; cset; tst; csinc`, *verified*) | O2 | `merged-condition` (default) |
| H56 | bool data operands: `opt`, `bools` (`orr; and`), `guard`, `calls` (*verified*) | O0, O2 | accepted where data-operand or exit points apply; `bools` at O2 accepted only if each `and`/`orr` operand is a proven point |
| H57 | `while i<lim && k>5` (`k>5` hoisted, *verified*) | O2 | `hoisted-condition` |
| H60 | `while i<len && v[i]!=0` | O0 | not coupled (shared leaf `i`) |
| H62 | PT_LOAD with VMA ≠ LMA | — | digest over `p_paddr` |
| H64 | speculative unsafe load: `i<len && buf[i]>0` with the load hoisted | O2 | `unsafe-speculation` |
| H65 | O0 re-materialisation: `let c = a>0; call(); if c && …` | O0 | accepted (the variable is defined by the compare) |
| H66 | `a & b` vs `a && b`, each with the runs (false,false) and (true,true) | O0 | eager: zero unique-cause credit. Short-circuit: (false,–)/(true,true) proves a |
| H67 | two otherwise identical runs (same image, plan and ordinals), one passing and one failing, with trace and results crossed | — | `run-binding` refusal before pairing |
| H68 | H38 with only one guard copy exercised | O0 | the other copy is visibly unexecuted; the decision is not proven |
| H69 | add a `#[cfg(feature = "off")]` module containing decisions to a 100% project | O0 | its decisions are `absent-in-object(cfg-inactive)` and unproven, so the result drops below 100% until a `deactivated` justification. An unexpandable macro there gives `denominator-unknown` |
| H70 | startup copies a function from flash to RAM and runs it there | O0 | credit only when the RAM destination's bytes are verified; otherwise `mapping-unverified` |
| H71 | `--min-mcdc 90` with source `object-trace`, LLVM 100%, object-trace 50% | — | fails; the CLI and the viewer show the same deciding fraction |
| H72 | `i64` `x < 0` with `x = 0x80000000` (positive, bit 31 set) | O0, O2 | a `tbnz #31` is not accepted as the sign test; only bit 63 is |

### 7.1 Evaluation ownership and condition values

These are planned acceptance cases. Use complete, correctly bound inputs and passing, requirements-linked test executions unless a case changes one of those facts. For every credited pair, check each half against the run ID, test ordinal and ID, compiled copy, and record range in the expanded trace. The range identifies the evaluation even when the same test and copy occur twice.

| Case | Setup | Expected evidence |
|---|---|---|
| H73 · BF-OMCDC-043, 050, 055 | A times out after the first condition. Its test window ends. In B's window, record an outcome at the same copy, SP, EL, SPSel and IRQ depth, followed by a fresh complete evaluation. | A's unfinished evaluation stays incomplete. B's orphan outcome earns no credit. Only B's fresh evaluation is complete, with both ends in B's window. Removing A's end boundary causes the boundary check to refuse the trace. |
| H74 · BF-OMCDC-045, 055, 057 | In run 1, test P observes false and passes. Q observes true and fails. In a separately sealed retry run, P and Q both pass and observe only false. Use the same image, test IDs and ordinals. | Neither run supplies a pair. Run 2's passing Q cannot make run 1's true observation eligible. Change Q in run 2 to observe true. That run now has one pair between P and Q, with both witnesses in run 2. |
| H75 · BF-OMCDC-025, 032, 056 | Use two identified flight copies of `flag && ready` with `flag` fixed false in one and true in the other. Run both with `ready=true`. Retain each copy's fixed-value provenance through aggregation. | Show the two outcomes and zero independence credit for `flag`. Neither fixed occurrence can witness a change in `flag`. |
| H76 · BF-OMCDC-015, 020, 051, 073 | Evaluate `flag.load(SeqCst) && !flag.load(SeqCst)`. Arrange a single-vCPU interrupt to clear the atomic flag between the two loads. Supply a point map that distinguishes the two load results, then repeat with ambiguous ownership. | For the distinct, proven points, both reads are evaluated. The first returns true, the second returns false, and negating the second makes the decision true. The ambiguous map earns no credit. The common address alone never establishes coupling. |
| H77 · BF-OMCDC-031, 033, 072 | Begin with a current test-image-equivalence review that depends on a callee. Keep the caller bytes, source and call target address fixed. Change the callee predicate in the test image only. | The previous review is stale for the affected decision and contributes zero equivalence credit. The original, unchanged image pair remains the positive control. |
| H78 · BF-OMCDC-013, 052 | Check the signed `i32` relation `x / 2 == 0` at −2, −1, 0, 1 and 2. Compare the source oracle with a proven range rewrite and with a candidate rewrite `x == 0`. | The five source values are F, T, T, T, F. The range −1 through 1 inclusive agrees. The candidate `x == 0` fails at −1 and 1 and cannot receive mapping credit. |
| H79 · BF-OMCDC-050, 054, 057 | One passing test calls the same copy of `a && b` twice, first with (false,true) and then (true,true). Repeat with two calls using only the first input. | In the first run, only `a` earns an independence pair. Both witnesses name the same test execution and distinct trace ranges. In the repeated-input run, zero pairs. |

### 7.2 Edge cases for draft D's revised rules

| Case | Setup | Expected evidence |
|---|---|---|
| H80 · BF-OMCDC-034, 041 | A test configuration runs a temporary code overlay at the traced address during a test, then restores the original mapping before the next digest. Compare with a run whose executable mapping is fixed throughout. | Matching boundary hashes alone give no flight credit for the overlay execution. Where continuous identity cannot be established, the decision receives `mapping-unverified`. The fixed, verified mapping remains eligible. |
| H81 · BF-OMCDC-051, 054, 058 | Evaluate `(a && b) & c` at (false,true,true), (true,true,true) and (true,true,false). | The vectors and outcomes are (F,–,T)→F, (T,T,T)→T and (T,T,F)→F. The first two prove `a`, the last two prove `c`, and none proves `b` under the unique-cause rule. |
| H82 · BF-OMCDC-043, 045, 055 | One valid run has two test ordinals with different verdicts. The runner produces an internally sealed manifest with the correct file digests, but transposes the two test IDs in its ordinal map compared with the results. | Ingest refuses with `run-binding` before assigning any verdict to a vector. The correctly mapped manifest over the same files passes the binding check. |
| H83 · BF-OMCDC-002, 008, 009 | Use one active and one demonstrably cfg-inactive source item, both containing `a && b`. Independently remove only the active decision from the companion export. | The inactive item is an unproven `cfg-inactive` obligation. The missing active item gives `inventory-disagreement` and prevents the gate from passing, even with a deactivation justification for the inactive item. |
| H84 · BF-OMCDC-025, 031, 032 | In the linked route use two otherwise identical images with one uniquely matched copy. Move its identical callee so that a call used as a producer has a different relocation displacement. Then change that callee's predicate. | The relocation-only difference preserves the match and flight identity under 031. The changed callee fails flight identity and gives no flight credit under the default policy. |
| H85 · BF-OMCDC-025, 032 | Supply a copy-matcher input that leaves two candidate flight copies for the same traced copy with no evidence to distinguish them. Repeat with a unique match to one of the two, leaving the other unexecuted as in H68. | The first case gives `ambiguous-copy` and transfers zero credit. In the second, the unique match can retain its evidence and the unexecuted copy keeps the decision unproven. |
| H86 · BF-OMCDC-045, 055, 072, 075 | Replay a run from its archive alone, with one credited pair and one counted justification. Include the results, sealed manifest, requirement links and review used for the original verdict. Then remove the run manifest. | The complete archive reproduces the evidence bytes, witness identities and deciding fraction. Missing the manifest gives `run-binding` before pairing. |
| H87 · BF-OMCDC-013, 052 | Check the candidate rewrite `cmp w0,#1; ge` for `x > 0` with `x = 0x80000001u32`. Compare with unsigned `hs` after the same compare. | Source and `hs` are true. Signed `ge` is false and cannot serve as this unsigned condition's value function. |
| H88 · BF-OMCDC-008, 009, 058, 071 | Start with nine proven conditions. In a cfg-inactive item add `(x & y) == z`, where the operand types are unresolved. If all three are Boolean, the inner eager decision has two conditions. If they are integers, the inner bitwise operation contributes none. | Until the missing type information establishes the number of obligations, report `denominator-unknown` and fail the gate. Counting one untyped comparison and passing a 90% floor at 9/10 is incorrect. |

## 8. Verification

1. **C oracle (differential), scoped (CV).**
   - Clang's MC/DC excludes single-condition decisions. The comparison therefore covers only short-circuit (`&&`/`||`) decisions with two or more conditions, from a corpus of the fixtures plus random expressions of 2–6 conditions, compiled with clang `-fcoverage-mcdc` and uninstrumented.
   - For every accepted decision, the executed vectors and the proven conditions are identical. Every refusal carries a reason code.
   - Zero divergence is required before `accept-ccmp-chains` is qualified.
1a. **Independently specified expectations.** Single-condition decisions, eager operators and the masking rules are checked against hand-specified expected vectors and pairs, not against clang.
1b. **Positive cases (CV).** Every enabled instruction shape (each point kind, each canonicalisation rule, and `ccmp` chains when enabled) has fixtures that must be *accepted* and credited. An implementation cannot meet the oracle criterion by refusing difficult inputs.
2. **Rust oracle.** Miri, or a source-instrumented companion, logging condition values per evaluation. It must agree with the vectors for every accepted decision.
3. **Hazard fixtures (§7).** Each asserts its exact verdict.
4. **Mutation.** Each of the following must give a refusal, `trace-contradicts-mapping`, or `outcome-check-dependent`, never a different credited result:
   - flip a polarity;
   - move a point;
   - swap two conditions of a symmetric decision;
   - drop, duplicate or reorder records;
   - swap or alias boundaries;
   - cross the trace and results of two runs;
   - make the correspondence of a traced copy ambiguous (H85).
5. **Cross-optimisation.** Accepted decisions agree across O0–O3 on the same tests.
6. **Determinism and limits.** The existing harnesses.

### 8.1 Acceptance cases for compiled copies, executable ranges and test boundaries

| Requirements | Fixture and required observations |
|---|---|
| BF-OMCDC-025, BF-OMCDC-032 | Link identical executable bytes twice, with the cold copy's file in the DWARF 4 header and then appended by the line program. In each campaign compare copy names, statuses and witness ordinals, tests and record intervals under unique-cause and masking. A hot-only run shows the cold copy as `NotExecuted` and remains unproven. Exercising both copies with independent witnesses proves both forms. A missing row file, missing declaration file, invalid directory or reference used before definition gives `inventory-incomplete`. A declaration can use a file defined after its last row. Line 0 in a known foreign library remains eligible for exclusion without a justification. |
| BF-OMCDC-030, BF-OMCDC-034, BF-OMCDC-035, BF-OMCDC-041 | Run the normal flight-only and separate-harness campaigns. Both retain their witnesses. Add a four-byte startup logger outside the verified images. Both an exact configuration that fetches the logger and an attempt to admit it through a disjoint or enlarged guard must leave a fresh trace path empty. Repeat with a duplicate guard and a guard on a flight-only plan. Independently seal traces with missing, extra, repeated, narrower and wider guard lists. Reconstruction must reject each mismatch even when the header records confinement and the harness segment digest is correct. The existing write-into-text, split-text and moved-harness controls remain refused. |
| BF-OMCDC-043, BF-OMCDC-041 | Run a campaign that calls only a progress function with folding disabled and enabled. A separate progress entry cannot delimit a completed run. Folding an ordinary or dollar-prefixed function onto the real entry refuses mapping. Check bare labels, global or weak mapping-like names, local functions with mapping-like names, duplicate definitions, and genuine local mapping markers. A trace naming a different entry is refused. A flight-owned boundary called from a declared harness without its own boundary and a harness-owned boundary both delimit valid witnesses. |

Additional regression criteria for these three rows follow.

* **BF-OMCDC-025 / 032.** Present two files named `signs.rs` to a short query. Refer to the cold file using positive rows, only line-zero rows, and only a declaration. Each short query gives `ambiguous-source`. An exact path for the distinct hot file retains its witnesses. For two copies of the same file, a known compilation directory retains the unexecuted cold copy under both forms. Removing the directory gives `inventory-incomplete` when the remaining relative path could name the requested source.
* **BF-OMCDC-043 / 041.** Run a progress-only harness against a flight image with a real, separate test boundary. The genuine fallback reports a missing run-end. Adding an absolute boundary function symbol at the flight progress callback refuses mapping. Check the same refusal for an absolute symbol numerically inside the harness, a one-past-end entry and an unaligned entry. Real harness-owned and flight-owned boundaries retain their witnesses.
* **BF-OMCDC-034 / 041.** Bind two flight-only traces with identical records and valid seals. The trace with `guarded: []` stays eligible. The trace omitting the field fails at ingest, before a verdict is produced.

## 9. Qualification

Zaeske et al. classify an MC/DC tool for Level A/B under Criteria 2 (TQL-4).
Others place coverage analysis under Criteria 3 (TQL-5). Draft C assumes TQL-4
rigour:
- every requirement is testable;
- QEMU and the plugin are part of the tool's environment;
- the conditional-compare option needs recorded oracle evidence.

The classification belongs to the applicant's PSAC.

## 10. Resolved questions (from draft C §10, per the external review)

1. **Monarch entry:** existing flight entry points. A call table is acceptable only if the harness owns it and it calls existing flight symbols without changing the flight image (TOR-MON-new-3).
2. **Coupling:** reviewer-declared and evidence-backed (`coupled` justification). The linear-relation solver of BF-OMCDC-073 is deferred until its supported arithmetic and failure behaviour have their own acceptance criteria. In v1 the tool proposes nothing automatically.
3. **Hoisting:** BF-OMCDC-024 stays a refusal. Revisit it when a real flight build shows its cost.

## 11. First milestone

One branchy Rust decision, end to end, on an unchanged, fixed-mapping AArch64 image under the qualified QEMU configuration. The milestone is met when Butterfly does all of the following:

1. It shows the same vectors as an independent source-level observation of the same tests (the Rust oracle, §8.2).
2. Each half of a credited pair identifies the run, test ordinal and ID, compiled copy, and expanded trace record range. H79 exercises two evaluations in one test.
3. It refuses a crossed run (H67) and an ambiguous copy (H85). A uniquely matched copy can retain its evidence when a second copy is unexecuted (H68).
4. It checks H73–H75 at the ingest boundary using prepared traces and copy maps. This exercises cross-test grouping, retry eligibility and fixed-value provenance before optimised builds enter the milestone.

Conditional-compare chains, optimised builds and qualification work wait until this milestone is met.

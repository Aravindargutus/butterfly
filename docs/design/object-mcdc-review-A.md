# Review of object-mcdc.md draft A

Two independent reviews, 2026-12-01. Neither reviewer was given the author's
conclusions.

- **R1: certification and MC/DC semantics.** The lens of an auditor of DO-178C Level A structural coverage tools.
- **R2: compilers, binaries and tracing.** Claims marked *verified* were checked by experiment with rustc 1.97.1:
  - targets: the host and `aarch64-unknown-none-softfloat`;
  - DWARF from `-g -C split-debuginfo=packed`;
  - nightly-2026-08-10 for `-Zcoverage-options=condition`.

Each finding has a proposed disposition:
- **accept:** draft B adopts it;
- **decide:** it needs the owner's call (see §5);
- **reject:** with a reason.

## 1. Blockers

| ID | Source | Finding | Disposition |
|---|---|---|---|
| X1 | R1-B2, R2-M1 (*verified*) | **The measured image is not the flight image.** Monarch's target runner links the tests into the image, so inlining, interprocedural constant propagation and dead-code removal differ from the flight link. *Verified:* at O2, `guard(o,b)` lost `b` and its Option check from its only call site, and `wh` lost an argument. | accept: BF-OMCDC-045/050 require per-function byte identity, relocations resolved, with a named, configuration-managed flight ELF. Otherwise the instance is refused as `not-flight-code`. How to test the flight image is a **decide** item (§5.1). |
| X2 | R2-B1 (*verified*) | **The Monarch boundary function vanishes at O2.** An empty `#[no_mangle] #[inline(never)] extern "C"` function has all its calls deleted (`memory(none)`). MergeFunctions also aliases it with another no-op, giving spurious boundaries and events credited to the wrong test. | accept: the boundary has an observable side effect (a volatile store plus a compiler fence, or an `asm!` barrier). Ingest refuses an aliased boundary address, a call count that differs from the plan, or ordinals that are not monotone. |
| X3 | R2-B5 (*verified*) | **Identical-code folding credits the wrong function.** Two identical functions became one body with two symbols, so tests of `a2` prove `a1`. | accept: new BF-OMCDC-019 refuses `folded` when symbols or subprograms share code. The linker `--icf` and merge-functions flags are recorded. |
| X4 | R2-B2 | **"PC and next PC" cannot be done.** A TCG callback runs before the instruction, and IRQs land at TB entry, right after a conditional branch. Treating "next ≠ target" as not-taken records an IRQ as a false condition. | accept: direction is true only when the successor is the target and false only when it is the fall-through. Anything else is a discontinuity (the plugin discontinuity callback) or a refusal. Branches whose two targets are equal are refused statically. A minimum QEMU plugin API is pinned. |
| X5 | R2-B3, R1-B1 (*verified*) | **The slicer cannot check "operands" and refuses common conditions.** There are no DWARF variable locations. O0 reloads come from prologue stores outside the region. Bool-returning calls end the slice (`bl p; cbz w0`). | accept: leaf kinds are defined (call result, frame slot via `DW_AT_location`, entry parameter, load addressed by an operand). The slicer follows `cset`, `csel` and `and #1`. A call or load is a leaf only when the condition's span is exactly that call or load. |
| X6 | R2-B4 | **Three holes in the acceptance rule.** The "…or to the two outcome blocks" clause lets a tail duplicate pass as another condition and fabricate vectors that complete a false pair. Outcome identification is circular. Root re-entry is unspecified. | accept: the "or" clause is removed. Outcomes are anchored independently (then/else spans; the stored constant for values). The map is fixed by column and slice, never searched for. Root re-entry closes the open evaluation as incomplete and raises `trace-contradicts-graph`. |
| X7 | R1-B3 | **QEMU is not the target.** DO-178C §6.4.1 needs a justification that an emulator is representative. QEMU and the plugin are part of the tool's operational environment. | accept: BF-OMCDC-051 (a qualified QEMU, machine and CPU list; plugin digest recorded) and BF-OMCDC-052 (the applicant's justification, with a sidecar for hardware results on the same image digest). |
| X8 | R1-B4 | **Credit only from requirements-based tests.** A passing test with no requirement trace gives no credit. `TestVector` mixes tests that passed and failed. | accept: BF-OMCDC-053. Vectors are filtered before `find_pair`, and the model gains the credit basis. |
| X9 | R1-B5 | **Coupled and infeasible conditions** (`x>5 && x>3`, `a && !a`). Unique-cause is impossible for them. H3 blamed the build for something infeasible in the source. | accept: `coupled-conditions` is detected (same operand leaves), masking is required for those decisions, and `constant-in-object` is split into "infeasible in source" and "folded by codegen". R2 notes the two cannot be told apart from object code alone, so a folded condition needs a reviewer to decide which. |

## 2. Major

| ID | Source | Finding | Disposition |
|---|---|---|---|
| Y1 | R2-M2 (*verified*) | **Value-context decisions are rarely branches.** At O0 the last condition of `let x = a>0 && b<10` is `cset`. At O1/O2, 8 of 10 sample functions were branch-free (`ccmp`/`csel`/`cinc`). | **decide** (§5.2): trace values, or scope to O0 `if`/`while`. |
| Y2 | R2-M3 (*verified*) | **Loops.** "Dominated by condition 1" pulls in the loop body, so every `while` is refused as irreducible. At O2, `while i < len && …` rotates, and `<` becomes `!=`. | accept: the region is defined on edges (single entry, single exit, back edges as outcomes). The H8 verdict is stated. |
| Y3 | R2-M4 (*verified*) | **Match guards** are duplicated at O0 for or-patterns and evaluated once per matching alternative. | accept: each copy is an instance with "guard false" as an outcome edge. Fixture H38. |
| Y4 | R2-M5 (*verified*) | **`macro_rules!` decisions.** DWARF points at the macro *definition*, rustc condition coverage has no branch region for them, and syn cannot see inside the call. | accept as a scope statement: user-macro decisions are `not-analysed` in v1 unless the expansion comes from `-Zunpretty=expanded` with span mapping (a later version). |
| Y5 | R2-M6, R1-M3 | **Implicit-branch rule misfires.** An inlined `x.is_some()` condition looks like library code. `if bad { fault() /* -> ! */ }` and `assert!` look like panic paths. Inlined `core` decisions and bounds checks drop out of coverage. | accept: a branch is implicit only if it maps to no condition through column or call site. BF-OMCDC-054: every conditional branch in the image gets exactly one class, and untraceable ones are listed for §6.4.4.2.b. `InlineRec` gains `call_file` and `call_column`. |
| Y6 | R2-M7 | **The (instance, SP) key fails for async futures** (interleaved polls at the same SP) **and frameless IRQ stubs.** | accept: the key adds EL, SPSel and IRQ depth. Open evaluations close on frame return. Regions with a suspension point are refused. |
| Y7 | R1-M2, R2 minor | **Inconsistent decision definition.** P1 says every boolean expression; BF-001 leaves out `let ok = x > 5;`. Types are needed to know what is boolean. | accept: the inventory comes from typed compiler output (MIR/THIR spans from the companion build), with syn only as a cross-check. Anything not covered is listed as such. |
| Y8 | R1-M4 | **`cfg`-inactive code, `debug_assert!` in release, optimiser-removed code** look like test gaps. | accept: BF-OMCDC-059 `absent-in-object` with sub-reasons. Optimiser removal becomes a dead-code finding. |
| Y9 | R1-M5 | **Per-instance versus source-level coverage is contradictory** (BF-033). | accept: source-level MC/DC is the objective, with instances as evidence. Identical accepted graphs are merged, with a per-instance execution report. Folded instances contribute through a partially evaluated graph. R2-H50 adds: a generic over `i32` and `f64` has the same graph but different semantics, so merge only instances of the same type arguments, or **decide**. |
| Y10 | R1-M6 | **Column-OR-slice contradiction** (BF-012 vs §5.3 vs H5). | accept: AND only. H5 expects `dwarf-conflict`. |
| Y11 | R1-M1 | **Masking form is not an algorithm.** | accept R1's text (both evaluations reach node *i*, take opposite edges and have different outcomes). Verify it on `(a\|\|b)&&(c\|\|d)`. Name the current form "unique-cause with short-circuit don't-cares". |
| Y12 | R1-M8 | **Build identity must refuse, not caveat.** Add the rustc commit, RUSTFLAGS, target features, overflow-checks, debug-assertions, features and cfg set, the linker-script digest, and the QEMU and plugin digests. | accept |
| Y13 | R1-M9 | **No independent oracle for Rust.** | accept: a Rust source-level oracle, either a Miri run logging condition values or a source-instrumented companion, compared per test and decision. |
| Y14 | R1-M10 | **Justifications.** They need a category, author, independent reviewer, date and digest, and go stale when the code changes. Report the gate both with and without justified conditions. | accept: BF-OMCDC-056 |
| Y15 | R1-M11 | **Harness, agent and fixture code** pollute the inventory. | accept: BF-OMCDC-057 sets an explicit inventory scope, and harness crates are excluded and listed. |
| Y16 | R2-M8 | **The companion build uses a different target and cfg** than the flight ELF. | accept: same target, same cfg, source digest. The companion is a check only. |
| Y17 | R2-M9 | **Model facts.** `Instr.is_stmt` already exists. `Condition` has no span end. `find_pair` pairs on `executed`. | accept: fix §5.6 |
| Y18 | R2-M10 | **The plugin cannot hash "the loaded ELF".** On this target, DWARF v4/v5 has no MD5. | accept: hash the PT_LOAD bytes read back from guest memory. Bind the image to the source through build-info. |
| Y19 | R2-M11 | **Volume.** About 4 GB per 1e8 events as text. "Never sample" rules out real suites. | accept: binary records, plus deduplication of distinct paths per (test, instance) in the plugin, which is lossless for MC/DC. Measure on rust-qemu. |

## 3. Minor (all accepted)

- **FP condition codes:** the truth table covers all four FP outcomes, including unordered; H30 asserts the NaN vector. *Correction:* AArch64 `x <= y` is one `b.ls`, with no ordered/unordered pair.
- **u128 on AArch64:** materialised through `cset`/`csel` (O0) and `ngcs` (O2). H29 is re-expected; decode `ngcs` and `sbcs`.
- **Signedness:** O2 may emit `<` as `b.lo` from range facts. The polarity table accepts it or refuses it.
- **DWARF columns:** rustc columns are 1-based **byte** offsets, and a tab counts 1 (*verified*). Line 0 can carry a non-zero column. rustc emits no discriminators; clang does.
- **Address 0:** tombstoned line sequences at address 0 are ignored outside text segments.
- **BF-031:** the primary result of a contradicting event is `trace-contradicts-graph`; "incomplete" is secondary.
- **§5.4:** distinguishable outcome blocks are not required (tail-merged arms); the outcome follows from the graph path.
- **§3.2:** add `while let`, let chains in `while`, and `if let … else if`. State that idiomatic Rust in v1 will be mostly not analysed.
- **Schema:** bump to `butterfly-evidence/2` (R1 answer to Q4). An old reader mislabelling ObjectTrace as LLVM breaks P3.
- **BF-OMCDC-061:** archive the image, trace, plan, companion and config with digests, so the evidence can be reproduced byte for byte.

## 4. Answers to the draft's open questions

| Q | Answer | Source |
|---|---|---|
| 1. Pass-only credit? | Yes, and the test must also trace to a requirement. | R1 |
| 2. Merge instances? | At source level, for identical accepted graphs with the same type arguments; report per instance. | R1, R2 |
| 3. Default form? | Compute and record both. The form used for credit comes from configuration-managed config citing the PSAC. Default to unique-cause with short-circuit don't-cares (parity with the LLVM oracle). Masking is mandatory for coupled conditions. | R1 |
| 4. Schema bump? | Yes, `/2`. | R1 |
| 5. `qemu-user` out of scope? | Yes. | R1 |

## 5. Decisions for the owner

1. **How do we measure the flight image (X1)?** The options:
   - (a) test the flight ELF itself, with the harness kept out of the flight code's optimisation (separate image, or no cross-crate inlining or LTO), checked by byte identity;
   - (b) accept a "test image" label and a §6.4.4.2.b-style analysis of the differences;
   - (c) both: (a) where possible and (b) otherwise.
2. **Branch-free code (Y1).** The options:
   - (a) v1 is effectively `opt-level=0` for `if`/`while` decisions, and everything else is refused;
   - (b) also trace condition *values* (the compare or `cset` result per condition), which observes branch-free code. This changes the trace from "branch events" to "condition events" and makes `ccmp` chains the only hard case.
3. **Scope of version 1.** With the findings above, v1 measures boolean `&&`/`||` decisions outside macros, in non-async code. Pattern decisions, user macros and value contexts (unless 2(b)) are reported as not analysed. Is that a release worth making, or should pattern decisions be in v1?

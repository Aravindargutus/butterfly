# Review of object-mcdc.md draft B (round 2)

Two independent reviews, 2026-12-01:
- **R1:** certification;
- **R2:** compiler, binary and QEMU.

R2 verified its claims with rustc 1.97.1 at O0, O1 and O2, and with a real plugin
on QEMU 11.0.3 (`-M virt`, cortex-a57). Its scratch work is in the session
scratchpad, `review-eng2/`.

Status: **applied in draft C** (2026-12-02).
- Every blocker, major and minor item has a requirement or fixture in `object-mcdc.md`.
- One choice is stricter than proposed: hoisted loop-invariant conditions are refused in v1 (BF-OMCDC-024), and the path-implied value rule is left as an open question.

## Blockers

1. **The outcome check cannot see symmetric swaps, and §6.4's residual-risk text is false** (R1-B1, R2-B1, *verified*).
   - In `a && b` at O2, LLVM compares b first (`cmp w1; ccmp w0,…,gt; csinc`). A swapped mapping passes the outcome check on every input, but proves a instead of b.
   - Flipped polarity can hide behind "off-path = not evaluated" (`(a&&b)||c`).
   - When the outcome point is the last condition's point (`cset`), the check is tautological.
   - Fix:
     - (a) static per-point uniqueness proof (each point's slice reaches leaves in exactly one condition's span) as a precondition for credit;
     - (b) operand recomputation: the plugin reads the compare's leaf registers, and the ingest recomputes the condition;
     - (c) a path-consistency check: an observation at a control-dependent off-path point, or a missing observation at an on-path one, gives `trace-contradicts-mapping`;
     - (d) mark decisions `outcome-check-dependent`;
     - (e) rewrite §6.4, and add the mutation "swap two conditions of a symmetric decision" to §8.4.
2. **Speculation guard** (R1-B2). "Off-path = not evaluated" holds only when the speculated computation has no call, store, volatile or device access, division, trap, or signalling FP compare. Otherwise the result is `unsafe-speculation`. Speculative points go into the §6.4.4.2.b object-to-source analysis. Relabel the result "source-level MC/DC measured on flight object code".
3. **The `ccmp` template does not match real code** (R2-B2, *verified*).
   - Real chains are reversed, have 3 links, use `ccmn`, and end in `cset`/`csel`/`csinc` consumers or `tst` joins.
   - For `||`, cc1 is negated.
   - When the object evaluates a source-later condition first and it short-circuits, the source-first condition is never compared, so b can never be proven.
   - Fix:
     - a general N-link `cmp|cmn|fcmp` + `ccmp|ccmn|fccmp` chain, matched by slice, with polarity from `#nzcv`;
     - *operand-evaluated points* (read the leaf registers, compute the skipped compare, record that provenance).
   - R1-Q3: refuse chains by default in v1, and enable them through qualified config only after the C oracle shows zero divergence.
4. **The column rule refuses the simplest decisions** (R2-B3, *verified*).
   - The consumer's column is wrong; the producer's is col 0 or the `if` column.
   - Fix: check the column on the *producer*, and treat col 0 as missing.
5. **`bool` data operands have no point** (R2-B4, *verified*). `csel` data operands, `and`/`orr` of bools, returned `bool`, and the O0 join.
   - Fix:
     - *data-operand* points (bit 0 of the selected register, valid under the selecting cc);
     - *exit* points (w0 at the `ret` pre-state);
     - the outcome taken at the successor's pre-state.
6. **Flight identity is undefined for linked ELFs** (R1-B3, R2-M6).
   - Fix, either of:
     - link with `--emit-relocs`; mask the relocation fields; require the same type and addend, and an equivalent target recursively over the callee and data closure (rodata, jump tables); treat veneers as transparent only to an equivalent target; disable or record relaxation;
     - **or** load the unmodified flight ELF with the harness as a separate image, so identity is the PT_LOAD digest (simpler, preferred).
   - Instances are matched by (symbol, inline chain). A flight instance missing from the test image is `not-traced`, and test-only instances give no credit.

## Major

- **Grouping (R1-M4, R2-M1, *verified* `whl`).** Open and close evaluations on the object-order region. Add return and epilogue points. Loop-invariant hoisting (`k>5` tested once before the loop) needs either a path-implied value rule (amending P4) or a `hoisted-condition` refusal.
- **Roles (R2-M2).** One instruction can be a condition point, a producer and the outcome, so allow role sets. Refuse only when a point serves two decisions. H9 is wrong: `tbz` is shared.
- **Coupling (R1-M3, R2-M4).** Shared leaves are not coupling (`while i<len && v[i]!=0`). Decide coupling with a solver or a reviewer. Masking for coupled decisions only if the PSAC allows it in advance, plus a reviewed `coupled` justification (R1-Q1).
- **Folded naming (R1-M2).** Rename the call-site case to `const-at-site`: fixed=v, never the proven condition. Define every justification category, including `test-image-equivalence` (R1-M1), with the required analysis content.
- **Plugin (R2-M5, *verified*).**
  - Plugin API ≥ 6 (QEMU 11.0.3 has cur=6).
  - NZCV, EL and SPSel come from `cpsr`.
  - There is no exception-return discontinuity, so instrument `eret` for IRQ depth.
  - Hash `p_paddr`/`filesz` at the first executed instruction.
  - Records hold full Xn values.
  - Deduplication of identical raw subsequences only; evaluations are formed in the ingest (R1-M5).
  - Measure the cost.
- **Semantics (R2-M7).** A full table of the 14 condition codes, including unordered. A soft-float compare is `bl __ledf2`, so add a compiler-builtin compare leaf. A canonicalisation equivalence table: `>0`→`<1`, sign or parity as `tbz` bit 31 or bit 0.
- **Implicit branches traced (R1-M6).** Implicit and untraceable consumers go in the plan, with their value sets reported.

## Minor

- `optimised-away` is decided on the flight ELF.
- Setup code inside a test window is a stated limitation.
- Justifications get a text and an evidence reference.
- DWARF columns are a stated prerequisite for other compilers.
- The masking table adds `(a&&b)||(c&&d)`.
- §7 expectations to correct: H1, H2 (no "or" verdicts), H4 (value context), H9, H27, H29, H30, H37, H41.
- O0 re-materialisation: the leaf is a variable whose definition is the compare.

## New fixtures

| # | Fixture |
|---|---|
| H52 | reversed `and2`/`and3` |
| H53 | symmetric swap |
| H54 | `ccmn` |
| H55 | `cset`+`tst` join |
| H56 | bool data operands at O0 and O2 |
| H57 | hoisted loop invariant |
| H58 | soft-float compare |
| H59 | `tbz` canonicalisation |
| H60 | `while i<len && v[i]!=0`, not coupled |
| H61 | `eret` nesting |
| H62 | VMA ≠ LMA |
| H63 | images differing only in callee addresses |

## Answers to draft B §10

1. **Masking for coupled conditions:** only with PSAC opt-in plus a reviewed justification.
2. **Folded instances:** the split is right. If every flight instance folds the condition, raise it as a §6.4.4.3 finding.
3. **`ccmp`:** refused by default in v1.
4. **Outcome check:** the residual risk is not acceptable. Require uniqueness, path consistency and operand recomputation.

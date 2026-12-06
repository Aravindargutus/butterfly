# Review of object-mcdc.md draft C (round 3, external)

**Reviewer:** an external design review of local commit `459000f`, 2026-12-02. It
covers draft C, both earlier review records, the archived disassembly, and
Butterfly's current pairing and gate code.

**Verdict:** approve a feasibility prototype. Request changes before adopting
draft C as the requirements baseline.

**Verified by the design author before applying:**
- Finding 1: the unordered NZCV values (0,0,1,1) give `ge` = false, `gt` = false, `lt` = true, `le` = true. Draft C's table was wrong for `ge` and `gt`.
- Finding 4: `evidence/round1-review-eng/g0.o.s` has both guard tests (`tbnz w8` at `0x38` and at `0x70`) in `g::g`, with the same inline chain.

**Status:** applied in draft D.

| # | Finding | Requirements | Disposition in draft D |
|---|---|---|---|
| 1 | The AArch64 truth table is wrong for NaN. The sign-test rewrite does not specify operand width. | 013, 052, §5.3.2 | Table corrected. All 14 codes are checked against less, equal, greater and unordered. Every rewrite is typed by operand width and signedness. H30 is extended; new H72 uses positive `i64` `0x80000000`. |
| 2 | Eager `&`/`\|` on `bool` can earn false independence credit under short-circuit reconstruction. | 051, 052, 054 | Eager nodes are added to the canonical graph: both operands are always evaluated (BF-OMCDC-058). Fixture H66 asserts zero unique-cause credit for `(false,false)` vs `(true,true)` on `a & b`, side by side with `a && b`. |
| 3 | A trace can be crossed with another run's Monarch results. | 040, 041, 043, 055, 075, TOR-MON-new-2 | A shared run identifier, and a runner-sealed manifest binding the trace digest, results digest and ordinal-to-test map (BF-OMCDC-045, TOR-MON-new-4). Fixture H67 crosses two otherwise identical runs, which must be refused before pairing. |
| 4 | The instance key collapses compiled copies (H38). | 011, 032, 050, 056 | A compiled-copy identity within the image, by verified instruction ranges and control-flow edges (BF-OMCDC-025). Credit transfers only on a one-to-one match. Fixture H68 exercises one H38 copy only. |
| 5 | The inventory cannot establish its denominator (cfg-inactive items). C has no inventory producer. | 001, 002, 005, 007, 071 | Reconciliation of active typed decisions, inactive source and expansions (BF-OMCDC-008). `denominator-unknown` fails the gate (BF-OMCDC-009). In v1, C is limited to oracle and verification fixtures. Fixture H69 adds a disabled module. |
| 6 | The flight digest establishes identity only at startup (code copied to RAM). | 030, 041, 074 | Flight credit only for points executing in regions whose runtime mapping and bytes are verified for the measurement window (BF-OMCDC-034). Fixture H70: code copied to RAM. |
| 7 | The gate has no specified deciding fraction. | 070, 071, 072 | Configured evidence source, form and creditable justification categories. One deciding fraction, printed, identical in the CLI and viewer (BF-OMCDC-076). Fixture H71. |
| V | Oracle scope. Clang excludes single-condition decisions, and refusing hard inputs could satisfy "zero divergence". | §8 | Clang comparison limited to short-circuit decisions with 2+ conditions. Independently specified expected vectors for single conditions, eager operators and masking. Positive cases required for every enabled instruction shape. |

**Reviewer's v1 decisions (adopted; they close draft C §10):**
- **Monarch entry:** existing flight entry points. A call table is acceptable only if the harness owns it and it calls existing flight symbols without changing the flight image.
- **Coupling:** reviewer-declared and evidence-backed. The solver is deferred until its supported arithmetic and failure behaviour have their own acceptance criteria.
- **Hoisting:** keep BF-OMCDC-024 as a refusal. Revisit it when a real flight build shows what it costs.

**First milestone (adopted, §11):** one branchy Rust decision, end to end, on an unchanged, fixed-mapping AArch64 image. Butterfly must:
- show the same vectors as an independent source observation;
- name the exact Monarch test and run for each half of a valid pair;
- refuse a crossed run and an ambiguous copy.

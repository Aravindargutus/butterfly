# Review of object-mcdc.md draft D (round 4, external)

**Reviewer:** external design review of local commit `8751316`, 2026-12-02.

**Verdict:** ready for the feasibility prototype. Approval of the requirements
baseline held until the items below are fixed.

**The reviewer's own edit:**
- 16 planned acceptance cases added directly to the design (§7.1 H73–H79, §7.2 H80–H88).
- §8 mutation item 4 replaced with H85.
- The milestone corrected: an unexecuted copy (H68) and an ambiguous copy (H85) need different verdicts.

The reviewer ran `git diff --check`, checked that the IDs are unique and that each requirement reference resolves, and independently calculated H78, H81 and H87.

**The design author checked the following before applying:**
- The reviewer's diff touches only §7, §8 item 4 and §11.
- **H78:** signed truncating `x/2 == 0` over −2…2 gives F,T,T,T,F. That equals the range −1…1 and differs from `x == 0` at ±1.
- **H87:** for `0x80000001u32`, `cmp #1` gives `hs` true and `ge` false, against the source value true. Draft D's canonicalisation entry `x > 0 ≡ cmp #1; ge` was wrong for unsigned types.
- **H81:** for `(a && b) & c`, unique-cause pairs exist for a and c, not b.

**Status:** applied in draft E.

| Priority | Requirements | Finding | Disposition in draft E |
|---|---|---|---|
| P1 | 034 | Hashes at test begin and run end can both match around a temporary overlay. | Continuity monitoring: stores into executable regions, and translation-regime changes (`msr` to TTBR/TCR/SCTLR/MAIR, `tlbi`). Any such event, or unmonitored time, gives `mapping-unverified`. v1 requires the MMU off or a fixed mapping (H80). |
| P1 | 043, 045, 050, 055, 057 | Evaluations crossing test boundaries; binding pair halves to executions; the sealed map against the results; retries. | Boundaries close evaluations, and orphan outcomes earn nothing (H73). Evaluation identity is (run, ordinal, test id, copy, record range) (H79). The manifest map must equal the results records (H82). One sealed run decides; retries never change eligibility (H74). Fixed-value provenance is kept (H75). |
| P1 | 002, 008, 009, 071 | `cfg-inactive` without evidence; a missing active decision; untyped operators changing the count. | `cfg-inactive` needs a false `cfg` predicate. A missing active decision is `inventory-disagreement`, which fails the gate (H83). Type-dependent condition counts give `denominator-unknown` (H88). |
| P1 | 013, 051, 054, 058 | Mixed lazy and eager evaluation; signedness in rewrites. | The vector is defined recursively over the tree (H81). The canonicalisation table is typed by signedness. Division and remainder rewrites are individual, proven entries (H78, H87). |
| P1 | 031, 033, 072 | An equivalence review is not bound to the callees and data it relies on. | The justification holds the dependency closure's identity digests and goes stale on any change (H77). |
| P2 | 025, 031, 032, 075 | Copy matching vs relocation-aware identity; archive contents. | Copy matching uses 031's relocation-aware rule (H84). Ambiguous copies get zero credit, unique ones keep theirs (H85). The archive adds the results, manifest, requirement links and reviews, and replay reproduces the witnesses and the deciding fraction (H86). |

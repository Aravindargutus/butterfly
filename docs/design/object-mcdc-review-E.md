# Review of object-mcdc.md draft E (round 5, external)

**Reviewer:** external review of local commit `b027951`, 2026-12-02.

**Verdict:** start the §11 feasibility prototype. For the first run, use an
MMU-off configuration with demonstrably read-only executable memory. The full
requirements baseline is held for three corrections.

The earlier findings below are closed at the design level:
- cross-test and retry attribution;
- stale equivalence reviews;
- relocation-aware copy matching;
- archive replay inputs;
- signed comparison rewrites.

The prototype tests whether the implementation meets those rules (H67, H68,
H73–H75, H79, H85).

**Status:** applied in draft F.

| Priority | Requirement | Finding | Disposition |
|---|---|---|---|
| P1 | 008 | A false `cfg_attr` predicate omits only the attribute, so the function stays active. *Verified by the design author:* with `#[cfg_attr(feature="trace", inline)]` and `trace` off, rustc 1.97.1 still emits the function. | `cfg_attr` is expanded first. Only an effective `cfg` predicate makes an item inactive, and one that cannot be evaluated gives `denominator-unknown`. A missing active function remains `inventory-disagreement` (H83). |
| P1 | 034 | CPU store callbacks miss DMA and other device writes to executable RAM. | Every bus master able to write an executable region must be observed or excluded, as established by the qualified configuration. Otherwise `mapping-unverified`. The first prototype uses MMU-off read-only executable memory. |
| P2 | 051, 058 | 058 said every condition in an eager operand is evaluated. | 058 now evaluates the *operand expressions* recursively under 051 (H81). |

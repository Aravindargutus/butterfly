# Monarch trace credit verification, revision 4.1.1

This supplement covers the reviews of a269631 and ce5e687. Use the two passing sensor tests and a matching build. R is the fault case, N is the nominal case and P is their procedure. Read the obligations in R, N, P order. S means satisfied, D means declared, G means gap and U means not checked. Exit codes are development / release. E uses a YAML procedure, I an implicit script and L a linked implicit script. A passing test alone never establishes trace credit.

## Revision 4.1.1 against b7dc2c4

Use both profiles. Check the individual case and procedure obligations, execution,
findings, exit status and applied IDs. A failing gate alone cannot prove that a
duplicate or unrelated waiver had no effect.

| Cases | Change one input at a time | Expected result |
|---|---|---|
| Y01–42, K00–31 | Collect a nested null expectation. Change it to `!!str null`, then to the quoted text. | Old null run GSG 3/3, TR-C-02. Fresh string run SSS 0/0 under both string spellings. Reject unsupported tags. |
| W01–18 | Put null before, after or between valid members. Repeat an approval ID within and across files, varying order and malformed fields. | Invalid or duplicate records grant nothing. Preserve an independent valid approval. Require TR-I-03, TR-I-01 or TR-L-08 as applicable. |
| W19–50 | Combine overlapping and separate scopes, inactive siblings, partial coverage and quoted IDs. Reverse file, approval and entry order. | A failure remains visible. A valid approval of R alone in the single-procedure fixture gives DSD 0/0. An out-of-scope member invalidates the entire approval. Check each sibling independently. |
| J01–13 | Vary padding, missing versions, same-name tests in another adapter and decoded link members. | Match exact decoded IDs only. No borrowed versions or normalized links. |
| D01–30 | Compare direct and leading-dot scripts, then repeat with incompatible observations, aliases and unreadable scripts. | Both direct controls SSS 0/0. Exact contradictions GGG 3/3. Unresolved identity UUU 0/3. |
| Z01–23 | Recheck old and new sidecars, then compare CLI, exports, viewer and copied chain. | Changed YAML bytes, effective configuration or decisions invalidate the old report. A stale report supplies no display, copy or export. Equivalent TOML escapes retain currency. |
| M and H | Cross versions, retries, outcomes and script conflicts. Add stale observations in both orders. | Apply G before U before D before S. Check each contributing reason and compare both profiles. |

An old digest alone cannot establish which spelling a previous reader saw.
Recollect ambiguous historical results. Native filesystem checks require the
actual host and filesystem. Record unavailable lanes separately.

## Revision 2 against a269631

Revision 2 retains the nine original witnesses and the pinned Monarch producer. It adds eleven groups for the independent review of a269631. The previous baseline remains available unchanged. V19 now reads SUU in line with its original assertion. C10 includes both tagged requirements so that a missing declaration cannot mask the test correction.

| ID | Fixture and method | Stimulus | Expected | Exits | Required checks |
|---|---|---|---|---|---|
| I22 | E · CLI | Supply a positional array with null or string schema and valid maps, or an additional object key. Repeat in the raw header and saved traceVersions. | **REFUSE** | 1/1 | Reject before credit in ingest, trace, report and check. Omitted, null and string schema in valid objects still load. |
| V22 | E+I · REAL | Collect expected stdout SAFE in a nested map. Change the quoted payload only, adding a leading space, final space, tab, LF, CRLF or nonbreaking space. | **GSG** | 3/3 | Only the R digest changes. Show TR-C-02, both digest prefixes and an unaffected nominal execution. |
| V23 | E+I · REAL | Collect a nested expectation ending in LF. Remove the LF without collecting again. | **GSG** | 3/3 | A trimmed expectation cannot inherit the original credit. Repeat with a changed nested list entry. |
| V24 | E+I · REAL | Keep the LF. Change only YAML escape spelling or use an equivalent literal block. Reorder mapping keys. | **SSS** | 0/0 | Compare decoded payloads and digests. Preserve the exact two passes. |
| P25 | I · CLI | On a recorded Windows host add a conflicting drive, verbatim, UNC or relative path ending in tools/verify.sh::$DATA. Include a named stream. | **UUU** | 0/3 | Exercise raw ingest, both checks, gate and export. A stream spelling is insufficient for positive proof. |
| P26 | I · CLI | Repeat Windows stream cases with a missing or unfamiliar host. | **UUU** | 0/3 | Any plausible Windows reading prevents credit. Give the conflicting input in the reason. |
| P27 | I · CLI | Give the same literal stream paths on Linux, macOS and iOS. Also use other/verify.sh::$DATA on Windows and an unknown host. | **SSS** | 0/0 | Preserve literal colons on POSIX and conclusively distinct directories. |
| L16 | L · REAL | Collect both the linked script and a differently named equal copy, in both orders. Retarget to the copy without collecting again. | **UUU** | 0/3 | Withhold before and after. Require an explanation that the script must be the sole artifact. |
| L17 | L · REAL | Repeat L16 with a changed first target during collection. Restore its original bytes before evaluation. | **UUU** | 0/3 | Before retargeting, GGG and 3/3 with TR-C-02. After retargeting the same run, UUU and 0/3. Test both orders. |
| L18 | L · REAL | Collect solely through the linked script, then repeat after retargeting and regenerating the run. | **SSS** | 0/0 | The earlier single observation gives UUU and 0/3 after retargeting. A non-artifact role alone gives UUU. An ordinary direct script still supports multiple artifacts. |
| C16 | L · UI | Use the positive a269631 sidecar from the L16 run. Recheck after retargeting under the revised reader. | **STALE** | 3/3 | Both profiles reject old gate and all three exports without output. The viewer offers no prior credit or copy. Fresh UUU exports remain available. |
| V19 | E+I · CLI | Remove only N from recorded case versions. | **SUU** | 0/3 | R stays satisfied. Missing N leaves P unchecked. |
| C10 | I · REAL | For claims, keep both tagged requirements in scope. Claim process_reading for both. Keep LLR-SENSOR-02 with the nominal test. For LLR-SENSOR-01 change only the claimed test from nominal to fault. | **SSS** | 0/0 | Trace still assesses declared execution. Independently assert claims 3 before correction and 0 after, measured fault reach 0/1 and 1/1. |

The primary controls are a direct script without an artifact, a linked script with a single exact artifact, and an explicit procedure. All three give SSS and 0/0. An exact changed script gives GGG and 3/3. A moved linked tree or a conflicting Unicode alias gives UUU and 0/3. Keep positive and stale sidecars separate. Check native Linux ext4 and macOS APFS separately. A synthetic Windows path exercises the recorded spelling only.

## Revision 3 against ce5e687

The 187 groups are retained. T06, T20 and X03 now cover the review of ce5e687. Compare the exact decoded value of every identity, including quoted whitespace. Blank identifiers remain invalid. Display-only shortening takes place after comparison. Keep the v2 Linux requirements and all existing controls.

- **T06** Use the two passing Monarch tests in both the YAML procedure and implicit TOML fixture. Cross each of space, tab, LF and NBSP with leading and trailing position. Only change the quoted fault test ID. The procedure digest must change. The old run gives GGG with TR-C-02. After regenerating versions, the unpadded actual test stays undeclared and its declared counterpart did not run. Require GSG, TR-R-06 and TR-U-04. Both checks exit 3 in each profile. Include a fresh real LF run and check gate and export. Pad an adapter separately and require TR-I-13, no matching execution and exit 3. Pad a case link and require a changed digest and no substitution. A matching unpadded declaration or equivalent escape keeps SSS 0/0. A matched ID with internal whitespace stays exact.
- **T20** Use the bound failed R and passed N fixture, with waiver acceptance on in both profiles. Independently change the run, adapter, test or listed case by the same eight whitespace variants. All give GSG 3/3, and the export retains the failure as a gap. Test case references in both list and scalar form. An unrelated run gives TR-R-07. An undeclared test or adapter gives TR-L-08 and TR-R-07. A wrong case gives TR-L-08. A valid waiver gives DSD 0/0 and still reports the failure. Neither a malformed waiver nor a prior positive sidecar may discharge it.
- **X03** List two different files ending in tools/verify.sh with identical stale bytes. Try ordinary paths, an identical prefix over 200 characters, and the same long prefix and suffix with a difference in the middle. Supply them in both orders with and without a duplicate. Compare the complete explanations on each obligation for a fixed run. Keep both names or distinguishable labels once each, including in an export. Preserve the 0/3 exit pair and UUU. Only the exact stale script changes that to GGG 3/3.

## Z03 · Script digest labels (BF-TRACE-027)

Give one path two different stale SHA-256 values with the same first 12 digits. Repeat one observation, reverse their order and include a pair that differs only at digit 64. Test a possible suffix match (UUU, exits 0/3) and an exact match (GGG, exits 3/3). Include a collision with the current digest and a control with distinct prefixes.

Check the actual labels in the CLI, exported reports, viewer and copied chain. For each execution require one comparison per distinct path and digest in stable order. Each label must identify exactly one digest among the conflicting values and the current value. Keep 12 digits when sufficient. Repeated wording alone does not establish distinct identities.

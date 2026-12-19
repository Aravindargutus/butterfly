# Source identity acceptance checks for BF-REVISION-001

These checks extend the frozen source revision register for `15e8556` (original ZIP SHA-256 `38c387ea470dee4f9e7192722a631fe2a29fe75fb14ce459cde7cc6bb3c343c6`). Keep R01–R08 and F01–F05 and the full original catalogue. Run the five new families before handoff. No previous result transfers to a changed candidate.

Use C, C++ with C linkage and Rust with C linkage on native macOS and Linux. F08 uses Clang C and C++ only. Run F06–F08 in Git and SVN, F09–F10 in SVN. For each language, compile the original and alternate separately and confirm `is_fault(-1), is_fault(42)` returns (1, 0) and (0, 1) respectively. Use the real two-test Monarch campaign for the Git binding checks. Keep the image, companion debug file, export, results and map fixed while changing one filesystem fact. Restore it and repeat with fresh destinations. Independently compare the recorded source digest and covered text with the compiler input.

C means clean, M modified, U unknown and X rejected input. For Git use `check --require-test-results` with a clean matched run. Require exit 0 for C only with a matching controlled build record. Missing proof, U or M gives exit 3. Every positive test-credit control below requires this record. For X require refusal before a fresh evidence file is published. Check SVN source state directly because a Git binding cannot prove SVN identity. Record the compiler, hashes, raw status, evidence and cause for each variant. A different failure is inconclusive.

| ID | Setup | Required result | Control |
|---|---|---|---|
| F06 | Select a/fault then b/fault through a loose directory link. Both a/controller.c and b/controller.c lead to the same tracked file. Only the latter has a DWARF mapping. Keep the two leaf implementations tracked, with opposite predicates. Repeat with a byte-identical twin, duplicate source spellings and with the two inputs reversed. | U for the uncovered selector on each reading. A valid mapping for a sibling cannot grant credit. Git gate 3. | Map each selected input independently to its original spelling, physical path and SHA-256. Before switching C, after switching X, restored C. A tracked unchanged link stays C. An unversioned selector alone never proves the choice. |
| F07 | Build old/fault with n < 0, remap it onto tracked new/fault with n > 0 using -ffile-prefix-map or --remap-path-prefix. Declare the exact invocation. Bind the remapped DWARF name to the genuine old file. Use real coverage at the new name. Repeat with equal bytes at distinct paths. | X conflicting coverage origin. No evidence associating the old hits with the new source. With or without a map X for declared coverage-changing flags. | Debug-only remap with coverage still at the original and the correct manifest C. Repeat with an unambiguous exact mapping. Check embedded source path, SHA-256, text and line hits. A canonical or spelling collision cannot confer agreement. |
| F08 | Use Clang -fcoverage-prefix-map=old=new and record that flag. DWARF remains old. Coverage names the other tracked implementation. Repeat with coverage compilation directory overrides and with an identical alternate. | X with or without a manifest. A debug-only entry is insufficient. | Remove the flag and rebuild with the unchanged true source. Require C, correct embedded digest and Git gate 0. A representable coverage mapping must check the exact bytes and physical destination. |
| F09 | Replace a tracked file by copying its opposite implementation in SVN, then put the replaced file into a changelist. Check the raw XML, original contents and copy schedule. Repeat with this source unlisted and with a versioned link. | M for a named replacement even in a changelist. U for an unlisted replacement. Never verify the copy against itself. | Before the change C. Changelist membership by itself stays C. Replacing without a changelist gives M. Removing the changelist must not conceal the change. Revert to C. |
| F10 | Replace a versioned directory via SVN delete and copy. The child has a fresh copy checksum and no individual replaced status. Repeat two levels deep, on a path traversed through a selector, and with an unlisted source. | M for the replaced ancestor of a used source. U when only an unlisted subtree changed. Count the changed path once. | Clean and reverted C. A normal parent and a similarly prefixed sibling remain distinct. Repeat with an added directory and with the used child reached through a symlink. Do not count a verified child as proof of its parent. |

## V1 scope decision and closure checks

The README eligibility table defines the support boundary for BF-REVISION-001.
The original F07/F08 no-map controls required U. V1 deliberately tightens
that outcome to X for declared coverage-changing flags. U alone still
publishes line counts against a potentially wrong implementation. Keep the
original observations separate. No change to the other families is implied.

| Case | Required experiment | Acceptance |
|---|---|---|
| F11, F07/F08 | Link an instrumented negative predicate and a different uninstrumented positive predicate. Remap the first onto the second's real debug name. Use a valid DWARF map. Repeat with the first unit lacking debug data in C, C++ and Rust. In Clang repeat with both debug units present and a separate debug prefix for the first. Reverse the order of the declared flags. | X before publication for every declared coverage-changing configuration, with and without the map. Both Monarch tests pass independently. An existing output must remain unchanged. The literal control must show the correct text and two hits, C and gate 0. A debug-only remap with verified originals and literal coverage remains eligible. |
| F12, G11/F02 | Compile through generated/../controller.c with a second linked unit lacking debug data. Restore the changed loose source under generated after a clean run. Turn generated into an untracked nested Git repository. Remove only its repository metadata, then remove the changed source. Repeat with a literal caller path, with and without a map, in all three languages. | C, U, U, U, C and gate 0, 3, 3, 3, 0. Verify that Git actually reports generated/ and that the directory is in the debug path. A recorded clean submodule remains eligible. |
| F13, B03/S11/F09 | Replace a versioned file by a copy in an SVN changelist. Interpose a status helper returning success with a warning and partial data, a missing target, an unknown item, malformed XML or a plausible empty target omitting the scheduled copy. | Each incomplete response prevents clean credit. With normal SVN expect M for the named replacement and C after revert. A valid empty target on an unchanged checkout is C. A separately proven modification still wins. |
| F14 | Repeat F11 with the Rust option name in single quotes followed by a separate value, and the quoted C and C++ option names followed by an unquoted equals sign. | X with and without the map, including adjacent quoted parts. |
| F15 | Forward a coverage prefix map using Clang's joined and separate -Xclang forms in C and C++. Repeat with just the forwarded debug option. | Coverage gives X with and without the map. Debug-only gives U without the map. |
| F16 | Supply an include path containing spaces around a remap flag name. Check external records and the build command. Break the closing quote or leave a dangling escape. | The complete literal path gives C with the right source and two hits, gate 0. Malformed lists give X. |
| F17 | As a non-root user in Git and SVN, remove read access to an unchanged tracked README, restore access, then edit it. | U with the filename and read advice, C after restore, U with commit or restore advice for the edit. In Git make a second, later file unreadable. Preserve the first edit diagnostic and report the count as unavailable. |
| F18 | In SVN edit A_README and add two untracked directories z_out1 and z_out2. Revert only the edit. | U naming A_README with three outside entries, then U naming z_out1 with two. |

A supported case with incorrect results, an unsupported case earning
credit or a silent loss of an eligible control blocks sign-off. Record
out-of-scope requests that already withhold credit as follow-ups. Require
native host evidence separately before claiming platform qualification.

## F19–F21 · Twenty additional false-clean cases

Use the F11 Monarch harness on a clean checkout. Track both `a/fault.EXT`
and `b/fault.EXT` with opposite predicates. The instrumented input is A
(`n < 0`), and B contains `n > 0`. For the two-unit cases link B as a
second, uninstrumented function with its own symbol and debug information.
Keep the controller's debug rows. A has no debug rows in those cases.
In the map column, “yes” means a complete artifact-bound manifest for
the visible DWARF rows, including the real B row. Use exactly the same
executable, dSYM or matching debug file, results and coverage export in
each no-map and map pair. On macOS use Clang in both its standard and
CL driver modes targeting the same native architecture.

* **F19** uses the F11 prefix map from A's directory to B's. Record the
  actual flag as the first argument of the first `flags_instr=` line and
  prepend exactly `EF BB BF`. Use `-ffile-prefix-map=A=B` for C and C++
  and `--remap-path-prefix=A=B` for Rust. Repeat without the three bytes.
* **F20** passes `-Wp,-fcoverage-prefix-map=A=B` or, in CL mode,
  `/clang:-fcoverage-prefix-map=A=B` to the actual compiler. Record the
  exact arguments. Check the export really names B.
* **F21** uses no remap option. Track `a/sub/keep` and the directory
  symlink `b/link -> ../a/sub`. Compile `b/link/../fault.EXT`. Check
  that the filesystem selects A and the export names B. For the last
  two cases give both sources the same symbol, link only A with DWARF 4,
  verify the debug spelling retains `b/link/..`, and omit the map.

| ID | Language | Input | Map | Expected |
|---|---|---|---|---|
| F19-01 | C | UTF-8 signature | no | X |
| F19-02 | C | UTF-8 signature | yes | X |
| F19-03 | C++ | UTF-8 signature | no | X |
| F19-04 | C++ | UTF-8 signature | yes | X |
| F19-05 | Rust | UTF-8 signature | no | X |
| F19-06 | Rust | UTF-8 signature | yes | X |
| F20-07 | C | `-Wp,` | no | X |
| F20-08 | C | `-Wp,` | yes | X |
| F20-09 | C | `/clang:` | no | X |
| F20-10 | C | `/clang:` | yes | X |
| F21-11 | C | Two units | no | X |
| F21-12 | C | Two units | yes | X |
| F20-13 | C++ | `-Wp,` | no | X |
| F20-14 | C++ | `-Wp,` | yes | X |
| F20-15 | C++ | `/clang:` | no | X |
| F20-16 | C++ | `/clang:` | yes | X |
| F21-17 | C++ | Two units | no | X |
| F21-18 | C++ | Two units | yes | X |
| F21-19 | C | Single linked definition | no | X |
| F21-20 | C++ | Single linked definition | no | X |

**Oracle.** First reproduce on the prior patch. Both tests must pass,
both bindings must match, the revision must be clean and the gate must
exit 0 while the embedded SHA-256 and text are B's and its hit count is
two. On the candidate require X specifically for a declared coverage
remap (F19/F20) or a conflicting or ambiguous physical source (F21).
A different error is inconclusive. No fresh evidence may appear. A
pre-existing output must retain its exact bytes. The gate cannot be run
against stale output as evidence of this campaign.

**Controls.** Require C, A's exact path, digest and text, two hits and
gate 0 on direct builds of A in C, C++ and Rust. Repeat the direct path
in the single-definition C and C++ fixtures. A Rust export retaining
the link traversal must resolve to A. Repeat the single-definition
conflict with a map identifying A and require X. Check the signature
on a benign record preserves the original input digest and decoded
first key. Reject duplicate signatures. Test a later forwarded argument
in a comma list and preserve flag-like text inside paths and definitions.
Check identical twins, two successive link cancellations, an inward
link, an unambiguous sibling and SVN's versioned directory link.

## F22–F24 · Further false-clean cases on the v2 patch for 3849986

Keep F01–F21 unchanged. Use the F19 Monarch campaign, with both predicates
and all links and overlay descriptions tracked. Use a clean revision.
The actual condition in A is `n < 0`. B contains `n > 0`. Keep the executable,
results, debug companion and export identical across each bare and mapped
pair. The map names only the true origins of the visible debug rows.
The controller always has a debug row. A lacks one except in the rows
marked DWARF 4. Two-unit cases include a non-instrumented B with its own
symbol and genuine debug row. Single-unit cases use the same symbol in
the two source files and link just the implementation read from A.

* **F22** uses two units, no prefix map, and the F21 link traversal.
  For the first layout use `b -> long`, `long/link -> ../a/sub` and
  `long/fault.EXT -> ../c/fault.EXT`. Compile `b/link/../fault.EXT`.
  For the second use `long/src -> ../c`, put A under `a/src` and compile
  `b/link/../src/fault.EXT`. For the third make `b` a real directory
  with the link and file alias from the first layout. Spell it `B` in
  the compiler invocation on a case-insensitive volume. Verify that
  removing the traversal from each spelling selects the opposite source.
  On a case-sensitive volume require a real equivalent alias or record
  the case variant separately as unavailable.
* **F23** uses Clang. Compile B with the declared option that reads A.
  File overlays use `-ivfsoverlay inputs.yaml`, a file entry from B to
  A and `use-external-names: false`. For the directory case redirect the
  containing directory with `directory-remap`. The driver overlay uses
  `-vfsoverlay inputs.yaml`. Frontend substitution uses
  `-Xclang -remap-file -Xclang 'B;A'` with absolute filenames.
  Unless marked two units, link a single instrumented definition.
  Verify that the real coverage export names B.
* **F24** uses the two-unit Rust build with nightly-2026-08-10. Compile
  A from its own directory. Use `-Zremap-cwd-prefix=B_DIR`,
  `-Z remap-cwd-prefix=B_DIR`, or the joined form followed by
  `--remap-path-scope=coverage`. Record every option and verify that
  the export names B. Use the matching nightly tools and runtime.

| ID | Language | Layout or arguments | Map | Expected |
|---|---|---|---|---|
| F22-01 | C | Directory alias then file alias | no | X |
| F22-02 | C | Directory alias then file alias | yes | X |
| F22-03 | C++ | Directory alias then file alias | no | X |
| F22-04 | C++ | Directory alias then file alias | yes | X |
| F22-05 | C | Directory alias then directory alias | no | X |
| F22-06 | C | Directory alias then directory alias | yes | X |
| F22-07 | C++ | Directory alias then directory alias | no | X |
| F22-08 | C++ | Directory alias then directory alias | yes | X |
| F22-09 | C | Case variant then file alias | no | X |
| F22-10 | C | Case variant then file alias | yes | X |
| F22-11 | C++ | Case variant then file alias | no | X |
| F22-12 | C++ | Case variant then file alias | yes | X |
| F23-13 | C | File overlay, two units | no | X |
| F23-14 | C | File overlay, two units | yes | X |
| F23-15 | C++ | File overlay, two units | no | X |
| F23-16 | C++ | File overlay, two units | yes | X |
| F23-17 | C | File overlay, single unit | no | X |
| F23-18 | C | File overlay, single unit | yes | X |
| F23-19 | C++ | File overlay, single unit | no | X |
| F23-20 | C++ | File overlay, single unit | yes | X |
| F23-21 | C | Frontend substitution, no debug row | no | X |
| F23-22 | C | Frontend substitution, no debug row | yes | X |
| F23-23 | C++ | Frontend substitution, no debug row | no | X |
| F23-24 | C++ | Frontend substitution, no debug row | yes | X |
| F23-25 | C | Frontend substitution, DWARF 4 | no | X |
| F23-26 | C++ | Frontend substitution, DWARF 4 | no | X |
| F23-27 | C | Driver overlay, DWARF 4 | no | X |
| F23-28 | C++ | Driver overlay, DWARF 4 | no | X |
| F23-29 | C | File overlay, DWARF 4 | no | X |
| F23-30 | C++ | File overlay, DWARF 4 | no | X |
| F23-31 | C | Directory overlay, two units | no | X |
| F23-32 | C | Directory overlay, two units | yes | X |
| F24-33 | Rust | Joined | no | X |
| F24-34 | Rust | Joined | yes | X |
| F24-35 | Rust | Separate | no | X |
| F24-36 | Rust | Separate | yes | X |
| F24-37 | Rust | Coverage scope | no | X |
| F24-38 | Rust | Coverage scope | yes | X |

**Verification.** On v2 require both tests to pass, matching executable
and revision bindings, a clean state and exit 0 from
`check --require-test-results`. Verify that the embedded text and SHA-256
belong to B while the two hits came from A. On the candidate require a
nonzero ingest exit for ambiguous coverage (F22) or unsupported source
selection (F23/F24). Check fresh and pre-existing output paths separately.
Require no new evidence and no change to previous bytes. An unrelated
error is inconclusive. Check Git and SVN directory aliases, joined and
forwarded options, a later debug flag, malformed lists, a grouped Rust
switch, unexpanded option files and flag-like text in a path or definition.

**F25 · Retained Rust traversal.** Repeat F21 and all three F22 layouts
with stable Rust. Verify the export retains `link/..`, the path actually
opens A and a distinct B supplies its own DWARF row. On v2 the lower-case
traversal can fail with a map. Require C with and without the map, A's
path, bytes and SHA-256, two hits, both bindings matching and gate 0.
Repeat with identical bytes, an exact recorded traversal that points to
the wrong physical source (X), and a shortened export contradicting the
mapped traversal (X). A manifest can never override a conflicting exact
name. Supply both the retained and the shortened DWARF names in one
map. The retained export must select the exact entry. A shortened export
that could denote either entry must be refused. Use a direct build of A
as a positive control in every language.
Repeat Rust without unstable options and with the supported condition
coverage option. Keep the ordinary prefix-map refusal on stable and nightly.

## F26–F28 · Coverage ownership across path boundaries

Use tracked files in a clean checkout. Confirm the compiler input opens
A and the shortened spelling opens B. Compile the two opposite predicates
and check their behaviour independently. Record the unmodified export
and identify the function body by its file index. Repeat each case without
and with a matching origin map where the format permits it. On X require
the identity diagnostic, no new evidence and unchanged prior evidence.
A missing input, unrelated error or failing test does not establish X.

| ID | Setup | Required result |
|---|---|---|
| F26 | With `b/up -> ..` and `pick -> a/sub/deep`, compile `b/up/pick/../../fault.c`. With `b/pick -> ../a/sub/deep/more`, compile `b/pick/../../../NAME/b/fault.c` where NAME is the checkout directory name. | First A is `a/fault.c`, second A is `a/NAME/b/fault.c`. B is `b/fault.c` for both. If the export gives B, require X. |
| F27 | With `pick -> b/n/sub`, compile `pick/../b/fault.c`. Both `b/n/b/fault.c` and `b/fault.c` are inside `b`. Select the checkout and then just `b` as source root. | A collapsed export of B gives X for both roots. A direct, unambiguous source remains C. Narrowing the root must never turn X into C. |
| F28 | With `b/first -> ../a/sub` and `b/second -> ../c/sub`, compile Rust bodies at `b/first/../fault.rs` and `b/second/../fault.rs`. Run only the first. Exchange the two physical targets and independently reverse export order. | When both names survive, require C. The two-hit function owns A and the unexecuted function owns the other file. Verify each path, SHA-256, text, function ID, reverse membership, counts and covered lines (1 and 0) against the actual export. A shared short name cannot decide ownership. |

For F26 and F27 use Clang C and C++ under Git and SVN. Repeat with
a mixed-debug build, a fully debugged build and a direct control.
Include GCC with gcov and DWARF 4 and 5 for the nested alias and direct
control. Use the matching extension for each language. Check retained Rust
paths separately against their actual targets. For a bound Git run, check
both passing Monarch results, both bindings and gate 0 on the positive
controls. Check SVN identity directly.

For F28 also test an exact literal file alongside both traversals, a
non-exact ambiguous abbreviation, an unknown traversal with an identical
short name, a duplicate file record, a function from an excluded
directory and a unique ordinary spelling differing only by `./`. Exact
owners win. Ambiguity and duplicate records give X. Excluded functions
remain unassigned. An ambiguous debug row cannot supply a file ID.

## F29–F30 · Lost selectors and inlined code

Freeze both cases with inputs 42 and -1. Check the two independent
Monarch passes, the executable digest, revision binding and the actual
export. Check SVN revision state directly. Record the compiler options,
raw source paths and hashes, debug paths, line counts, selected file IDs
and the gate exit. A green gate alone is insufficient.

### F29 · An ignored link disappears from the export

1. Track A at `a/fault.c` with `is_fault(n) = n < 0`, B at `b/fault.c`
   with `is_other(n) = n > 0`, and a file in `a/sub`. Ignore `b/pick`
   in Git or with `svn:ignore`. Create `b/pick -> ../a/sub`. Check the
   clean inventory and confirm that opening `b/pick/../fault.c` reads A.
2. Compile the selector spelling with Clang coverage and DWARF 4. Use
   `-fdebug-prefix-map=ROOT=/build/original` only on this unit. Link B
   without instrumentation under its literal debug name. Keep both
   functions in the image. Verify that the export says B, two hits.
   Repeat in C++ with C linkage and the corresponding extension.
3. Supply the actual map, including the remapped debug name, the original
   traversal, A's physical name and digest, the independent B record
   and the other required records. Check both map orders. **Require X**
   with and without the map. Repeat without debug rows for A, with a
   tracked selector, with identical bytes and with the selector in an
   ignored subdirectory. Use the checkout and a narrower source root
   where both candidates are inside it. Refusal must name the ambiguity
   and preserve existing evidence. No fresh evidence may be published.
4. Compile A directly with a valid map and require C, correct bytes and
   two hits. A unique unrelated sibling stays C. Repeat with stable Rust
   retaining the traversal. Without proof of the loose link require U
   and gate 3. An independently bound unambiguous traversal gives C,
   the actual A bytes, two hits and gate 0. Check a cycle in an ignored
   directory without recursing through it. At the exact inventory budget
   require completion, one entry over it require X.

### F30 · A same-named file owns no counters for an inline body

1. In C and C++ compile `a/common.h` with an always-inline,
   non-instrumented helper using a volatile local. In stable Rust use
   `a/common.rs` in an uninstrumented rlib with an always-inline helper.
   Call it only at input zero. Use an instrumented, non-inlined helper
   in `b/common.h` or `b/common.rs` on the ordinary path. Align the
   executable lines. Keep debug information in both units.
2. Establish that the helper call has zero hits and B has two. Use
   disassembly with line numbers to identify A's instructions in the
   caller. Require at least one such row. For every one require no file
   ID and unknown projected status. The original arm64 fixtures have
   four such instructions each. Compare by address and debug location,
   never a fixed address or an architecture-independent count.
3. With and without a valid map, require C and gate 0 for the bound
   run. Verify B keeps its own counts and projection. Rename only B to
   `other.h` or `other.rs` and repeat. Reverse the covered and unexecuted
   paths so that B has zero hits. A must not inherit 'uncovered' either.
   Check unique full-path matches, equivalent `./` spellings and same
   basenames in different directories in both file orders. Re-run F28.

## F31–F33 · Frozen V1 boundary for BF-REVISION-001

Use the README V1 eligibility table for C, C++ and Rust. Keep F01–F30
and the original catalogue. Use immutable inputs during each ingest.
For Git check the real Monarch executable digest, commit and both passes
at 42 and -1. Check the revision in SVN separately. Save the exact
flags, export, source digests, file IDs, counts and binding results.
A refusal must name the ownership problem, create no evidence at a
fresh destination and leave an existing destination byte-for-byte intact.
An unrelated error fails the check.

| Input | Frozen decision |
|---|---|
| Literal in-tree files, internal aliases and approved toolchain inputs | Keep the prior controls, including distinct retained Rust paths |
| Outbound directory link, even in an ignored folder | X for release. For inspection, reject external selectors even with a map. Retain the per-file crossing and origin checks |
| External link selecting a project input in debug data alone | U if unproved, M if a change is independently established |
| Direct external SDK file | Keep the explicit external-source policy |
| Confirmed root administration | Exclude only that VCS's own administrative directory |
| Other directories, including names resembling administration | Inspect within the budget or X |

### F31 · A cancelled traversal returns through an external directory

Track A at `a/fault.c` with a negative predicate and B at `b/fault.c`
with a positive one under another symbol. Track `b/via` pointing to a
sibling directory outside the checkout. Put a link `pick` there to
`a/d/sub` inside the checkout. Confirm `b/via/pick/../../fault.c` opens
A. Instrument that spelling without debug rows and link B uninstrumented
with DWARF 4. Confirm Clang reports two hits at B. Repeat in C++.

Require X with no map and with a complete debug map for B and the other
debug inputs, in either order. Repeat under a narrower source root.
The raw Rust spelling may retain the links. With no proof of the coverage
input, require X even if the map proves B. Check a direct build in a
checkout free of outbound directory links for C, the right text, two hits
and Git gate 0. Preserve the internal-link controls from F26–F29.

### F32 · A retained path switches between two tracked implementations

In Git and SVN track `via` to an external directory and put `pick` there
pointing to in-tree A. Compile `via/pick/fault` with debug rows and
coverage. Use the language's extension and repeat in all three languages.
Keep the executable, export, debug data and results fixed. Between ingests
change only `pick` from A to tracked B and back to A. Confirm the working
copy remains clean. Repeat with byte-identical copies at distinct paths.

- No origin proof gives X in all three states for source coverage.
- Even an exact map for A gives X on all three visits through the
  external selector. B must fail the physical-path check. Use a direct
  build of A for the two-hit positive control.
- Add an exported sibling using the same link without its own record.
  Require X in both file orders. A's proof cannot cover the sibling.
- Repeat with the selector wholly in the checkout and ignored. Preserve
  U and Git gate 3 without proof, and C, X, C with the map. A map
  alone still gives gate 3 on both clean visits.
- With a literal caller's coverage and only debug rows for an unproved
  external selector back into the project, require U even for equal bytes.

### F33 · An ordinary directory has a version-control name

In Git ignore `b/.svn` and in SVN ignore `b/.git`. Put `pick` there
pointing to `../../a/d/sub`. Check that the VCS reports no changes.
Compile through `b/DIR/pick/../../fault` as in F31. For shortened C
and C++ exports require X with and without a map. Repeat with `cache`
and with an ordinary nested `.git` in Git. A unique unaffected sibling
stays C. A Rust export retaining an unverified in-tree selector stays U.
Check active root metadata is skipped, and retain the exact budget and
one-past-budget checks. Do not scan outward through a link.

## V1 release checks for BF-REVISION-001 and BF-MONARCH-002

Apply these release rules to the whole checklist, including historical
fixtures that predate controlled build records. C, U and M
describe the checkout only. Every unbound run must fail
`check --require-test-results` with exit 3, even on C. Every hard refusal
must preserve an existing evidence file and create no new one. Check the
actual reason. Missing tools and skipped fixtures are inconclusive.

The reference run uses macOS 27.2.1 on Apple silicon, Homebrew Clang
23.1.7 targeting arm64-apple-darwin27.2.0 and stable rustc 1.97.1
targeting aarch64-apple-darwin. Pin the worker and toolchain for each
independent replay. These engineering controls do not qualify other hosts.

Use a clean, isolated Git snapshot. Record the commit, host, compiler,
target, build recipe, all effective flags, relevant SDK and builder image
identity, source paths and hashes, artifact hashes and raw test results.
Recheck after save and load. Withhold retest, claim and trace credit for
an unbound run. Exercise both the report and the viewer. Never display a
guessed overlay. Repeat F34 and F35 for SVN inspection without Git credit.

| ID | Fixture and mutation | Required observation |
|---|---|---|
| F34 | Same symbol in a/fault and b/fault with opposite predicates. Set b/up to the checkout root and a sibling include link to a/sub. Compile b/up/../include/../fault. Use both narrow and full roots. | Refuse a collapsed B with and without an origins map. A retained spelling cannot credit B. A direct A gives two hits. A unique name under the same escaping prefix is insufficient. |
| F35 | Track via through an external selector. Move its destination from A to the parent of the checkout and back. Repeat with equal file contents. | No borrowed authority from the ancestor. Refuse a coverage selector on all three visits. Reject changed exact destinations. A debug-only unproved selector gives U. Check a genuine system prefix and a project alias separately. |
| F36 | Restore the original executable at a new commit after changing the predicate. Compare the old run and a fresh run of that same executable, with and without predicate debug data. Test both aggregate and per-test coverage. | No credit for either run even with a debug map. A stale build record is refused. Without a record the results remain unbound and profiles are refused. A fresh matching build and record give both passes and gate 0. |
| F37 | Change only LIMIT in a header or Rust module from 0 to -20. Keep tests for 42 and -1 and the same function body. | A cached pass gives no credit. Rebuild B. The nominal test passes and the negative test fails. With B's matching record, require binding gate 0 and failed-requirement gate 3 at threshold 0 without dispositions. |
| F38 | Build C through Make and CMake, C++ through CMake and stable Rust through Cargo. Use spaces, direct external products and ordinary ignored output directories. Change and restore a tracked README. | Check source hashes and hit counts. The C examples give 8 files, 18 functions, 87/112 lines and 25/40 branches. The two other predicates execute twice. The unrelated edit blocks clean and restoration recovers it. Missing SDK sources withhold credit. |
| F39 | Add ignored Bazel output links beside the otherwise unchanged C builds. | Explain the external link, preserve prior output, then recover F38 after removing the links. This is a rejection test. Bazel release support requires its own positive demonstration. |

Check a mismatched object, compiler, build-info file, dSYM, origin map,
aggregate export, profile binary, unsupported route, incomplete record,
removed receipt and edited saved binding. Never allow a failing result
to become a passing one. For development evidence preserve usable counts
when the only missing fact is build identity. A historical saved positive
binding without a record must be regenerated.

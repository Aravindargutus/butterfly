# Object-code MC/DC: command line, evidence, gate and viewer (plan, revision 2)

Status: plan, revised 2026-12-03 after the design review of `71a6b26`.

It implements, for what `crates/omcdc` does today, the parts of
[object-mcdc.md](object-mcdc.md) §4.7 listed in §10:

- milestone 1: one Monarch test per QEMU start;
- a declared, not reconciled, decision inventory;
- no justifications.

The prerequisites are §0. What a passing gate attests is §5. Every review
finding maps to a section in §11.

## 0. Prerequisites and base

- PR A is based on Butterfly `main` (Aravindargutus/butterfly) after
  Butterfly #25 (`crates/omcdc`) and Monarch #4 (`--evidence`) have both
  merged. Neither is on any `main` yet.
- PR B is based on `main` after PR A has merged. It is never based on A's
  branch.
- Both are built and reviewed locally. Nothing is pushed until the reviewer
  approves.

## 1. Words used here

| Term | Meaning |
|---|---|
| **Declared set** | The decisions listed in the project's decision file (§3.2). It is what this milestone measures. It is **not** shown to be every decision in the build: BF-OMCDC-008's reconciliation does not exist yet. |
| **Decision id** | The descriptor's `id`. It is unique within the file and stable across runs, and every record of the decision carries it. |
| **Campaign** | One `monarch --evidence` invocation: a listing start (ordinal 0) and one start per test (ordinals 1..N). |
| **Boot** | One QEMU start, identified by `<invocation>-<ordinal>`. It is the "run" of BF-OMCDC-050/057. |
| **Eligible evaluation** | Complete, with its copy not contradicted in that boot, from a test that passed and traces to a requirement (BF-OMCDC-050, 052, 055), and not from ordinal 0. |

## 2. The user's flow (literal; paths may contain spaces)

```sh
# 0. Build the flight image through butterfly-rustc-record (Cargo's
#    RUSTC_WRAPPER), from a clean target folder: it records each rustc
#    invocation's exact arguments and outputs (BF-OMCDC-083).
RUSTC_WRAPPER="$(command -v butterfly-rustc-record)" BUTTERFLY_RUSTC_RECORD="build dir/rustc-args" \
    cargo build --target aarch64-unknown-none-softfloat --target-dir "build dir/target"

# Once: build the trace plugin to a fixed path and keep that file.
butterfly omcdc plugin --out "$HOME/.butterfly/plugins/bct-1"   # prints the file it wrote

# 1. Map the declared decisions and prepare the campaign folder.
butterfly omcdc plan --image "build dir/app.elf" --config butterfly.toml \
    --plugin "$HOME/.butterfly/plugins/bct-1" --out "run 1" --runner-file "run 1.runner"
#    writes, flat in "run 1/" (Monarch's manifest refuses subfolders, TOR-MON-307):
#      bct            a byte copy of the plugin
#      plan.txt       the merged plan
#      campaign.json  the pinned inputs and mapping outcome (§4.1)
#    and writes "run 1.runner": the complete --target-runner value, with this
#    image's real boundary, text and segment values; it also prints it.

# 2. Run the tests. The runner value is used exactly as plan wrote it.
monarch --target-image "build dir/app.elf" \
    --target-runner "$(cat "run 1.runner")" \
    --environment qemu-virt-cortex-a57 \
    --evidence "run 1" --results "run 1 results.jsonl"
#    "run 1.runner" holds, for example (values from the image, not typed):
#    qemu-system-aarch64 -M virt -cpu cortex-a57 -no-user-config -nodefaults -display none
#    -monitor none -serial stdio -no-reboot -kernel {image} -plugin {evidence}/bct,
#    plan={evidence}/plan.txt,boundary=40081ab0,text=40080000:40396,
#    out={evidence}/{invocation}-{ordinal}.trace,run={invocation}-{ordinal},
#    seg=40080000:40396,seg=40089dd0:22748,seg=4008f6b0:288,seg=4008f7d0:48
#    (one line in the file; wrapped here)

# 3. Review the configuration the run recorded, and approve it by hand in the
#    approvals file (§3.1). It is read at ingest, so no new run is needed.
butterfly omcdc configuration "run 1" --qemu "$(command -v qemu-system-aarch64)" --name qemu-11.0.3-virt-a57

# 4. Ingest. --object is the same image; the archive is written beside evidence.json.
butterfly ingest "build dir" --object "build dir/app.elf" --source-root . --config butterfly.toml \
    --monarch-results "run 1 results.jsonl" --object-mcdc "run 1" --rustc-args "build dir/rustc-args" -o evidence.json

# 5. Use it.
butterfly check evidence.json --min-mcdc 90
butterfly report evidence.json -o report.html
butterfly serve evidence.json
```

Rules this depends on:

- **One flat folder.** Monarch seals every regular file in the evidence
  folder into its manifest, and refuses a subfolder. So `bct`, `plan.txt` and
  `campaign.json` are sealed with the traces (§4.4 relies on this). The
  results file sits outside the folder.
- **Placeholders carry the paths.** Monarch splits `--target-runner` on
  single spaces, then fills in `{image}`, `{evidence}`, `{invocation}` and
  `{ordinal}` (TOR-MON-271, 305). The runner value `plan` writes contains no
  literal path, so a space in any path is never split.
- **`--environment` is required** with `--target-runner` (TOR-MON-286).
- **Commas:** QEMU splits `-plugin` arguments at commas. `plan` refuses an
  output folder or image path containing a comma, with a named diagnostic.
- **The plugin is pinned.** Its bytes are copied to `run 1/bct`. A copy keeps
  its loaded-code digest; a rebuild does not (on macOS the digest covers the
  install name and build ID). So an approval holds for the same plugin file
  across runs, and a rebuilt plugin needs a new approval.

## 3. Project files

### 3.1 `butterfly.toml`

This is configuration-managed. In this milestone some values are fixed, and
any other value is refused.

```toml
[object_mcdc]
decisions = "omcdc-decisions.toml"   # the declared set (§3.2)
opt_level = "0"                      # a build assertion, checked against the recorded build (§4.4)
approvals = "omcdc-approved.toml"    # the approved QEMU configurations, read at ingest
exclusions = "omcdc-exclusions.toml" # optional: reviewed justifications for code of unknown source (§4.5)

[mcdc]                               # the deciding policy of BF-OMCDC-076
source = "object-trace"              # "llvm" | "object-trace"
form = "masking"                     # "masking" | "unique-cause"
scope = "declared"                   # only "declared" in this milestone; "build" is refused (§5)
justifications = []                  # only [] in this milestone
test_image_equivalence = false       # only false in this milestone
threshold = 90                       # optional; the percentage the report and viewer judge against (§5)

# Approvals: a separate, configuration-managed file, read at ingest time.
# It is not pinned by plan (§4.1), so approving after a run needs no new run.
# File: omcdc-approved.toml, named by [object_mcdc] approvals = "…".
[[qualified]]                        # BF-OMCDC-041/060; added by a reviewer, never by a tool
name = "qemu-11.0.3-virt-a57"
qemu_version = "11.0.3"
qemu_sha256 = "…"
machine = "virt"
cpu = "cortex-a57"
options = "M;cpu;nodefaults;display:none;monitor:none;serial:stdio;no-reboot"
plugin_api = 6
plugin_sha256 = "…"
```

- **No `[mcdc]` section:** the policy is `llvm`, as today. Existing projects
  keep their results (§8).
- **`source = "object-trace"` with no object evidence:** the gate fails. It
  never falls back to LLVM.
- **Validation:** every source and form combination is checked. Unknown
  keys and values are refused by name.

### 3.2 The decision file

```toml
[[decision]]
id = "in_range#if"                 # unique; the stable identity
file = "src/main.rs"               # relative to --source-root
text = "a && b"                    # the tree; leaves are named a, b, c… in source order
[[decision.condition]]             # one per leaf, in source order
line = 28
cols = [8, 12]                     # 1-based, inclusive, in bytes of the line's UTF-8
type = "i32"                       # i8 i16 i32 i64 u8 u16 u32 u64 bool
rel = ">"                          # < <= > >= == !=
k = 0                              # a TOML integer; a u64 above i64::MAX as a decimal string, e.g. "18446744073709551615"
[[decision.condition]]
line = 28
cols = [17, 22]
type = "i32"
rel = "<"
k = 10
```

Refused with a named diagnostic, before mapping:

- a duplicate `id`;
- a leaf count different from the condition count;
- overlapping condition spans;
- a constant out of range for its type;
- a `type` or `rel` not in the lists above.

A decision that is well formed but doesn't map stays in the declared set,
with its reason code (§4.3).

## 4. Binding: one campaign, several decisions

### 4.1 What `plan` writes

`plan` writes three files, flat in the evidence folder, so that Monarch's
manifest seals all three with the traces:

- **`plan.txt`**: the merged plan, which the plugin reads. Its digest is
  sealed into every trace header.
- **`campaign.json`**: the pinned inputs and the outcome of mapping:
  - the flight ELF's SHA-256;
  - the decision file's SHA-256;
  - the exclusions file's SHA-256 and each exclusion's identity (§4.5), or
    "none";
  - the `[object_mcdc]` settings except `approvals` (approvals are read at
    ingest, §3.1);
  - the build assertion;
  - `llvm-objdump`'s path, version and SHA-256;
  - the declared inventory: every decision id with its condition count, and
    for each either its own plan digest and the exclusions it relied on
    (§4.5), or its refusal reason;
  - the declared-set digest (over that inventory);
  - the merged plan's digest.
- **`bct`**: the plugin's bytes.

`plan` also writes the runner file: the complete `--target-runner` value for
this image (§2). It sits outside the evidence folder.

### 4.2 Deterministic mapping

- Decisions are mapped in `id` order, whatever their order in the file, so
  reordering the file changes nothing.
- Each mapped decision's plan is merged into the campaign plan
  (`Plan::merge`).
- **Capture conflict:** a decision whose plan conflicts with what is already
  merged (two registers captured at one address) is refused with
  `capture-conflict`. It stays in the declared set; the rest proceed.

### 4.3 Library change (`crates/omcdc`)

The change is a `CampaignMapping`:

- **What it holds:** every decision's `ElfMapping`, the refusals, and the
  merged plan.
- **`CampaignMapping::verdict(rec, flight, decision_id, form)`:**
  - checks that the reconstruction is bound to the merged plan;
  - checks that each decision's own plan is contained, unchanged, in the
    merged plan;
  - computes that decision's copies and pairs exactly as `flight_verdict`
    does.
- The flight-identity, image and loaded-segment checks are kept unchanged.

The existing one-decision `flight_verdict` stays, for compatibility.

Two more library changes, for §6:

- **`bind_listing`:** binds the listing start (ordinal 0). It checks the
  manifest's seal, the trace's invocation, its plan digest and its
  configuration. It needs no test record, which `bind_monarch` requires and
  ordinal 0 has none of.
- **Boots of failed tests:** a boot whose test did not pass is bound (seal,
  invocation, plan, configuration), but not reconstructed. A panic can leave
  its test window open, and reconstruction refuses an open window (§6.3).

### 4.4 What ingest checks before any credit

First, `campaign.json` and `plan.txt` must be files the Monarch manifest
lists, with the digests it seals. A campaign record that is missing, unsealed
or edited refuses the input.

Ingest then does not trust `plan.txt` to describe the mappings. It maps again:

- from the archived ELF and the archived decision file;
- with the same `llvm-objdump` identity, refusing if it differs;
- under the same settings.

It then requires each of these to agree; any disagreement refuses the whole
`--object-mcdc` input:

- **Decision file:** the supplied decision file's digest equals the one
  `campaign.json` records.
- **Inventory:** the re-mapped inventory equals `campaign.json`'s: the same
  decision ids, the same condition counts, the same refusals with the same
  reasons, the same declared-set digest. A refused decision contributes
  nothing to `plan.txt`, so this check, not the plan digest, is what keeps
  it in the denominator.
- **Plan digests:** the result's merged-plan digest equals `campaign.json`'s,
  `plan.txt`'s and every trace header's.
- **ELF:** the flight ELF's digest equals the image ingest analyses (`--object`).

So a different ELF with the same symbol names, a changed decision file or a
plan from a previous campaign is refused, not attached.

Acceptance: collect a campaign that gives 2/4 (one decision refused). Remove
only the refused decision from the decision file, then ingest the old
campaign: **refused** (decision-file digest and inventory differ). Plan and
collect a new campaign with the shorter file: it may give 2/2, under its own
declared-set digest.
- **Build assertion:** `opt_level` matches the optimisation level ingest
  records for the build, with its provenance. An unknown level is refused.
  As implemented (reviews of 73e328e, be7eb22 and 795bdd6): `build-info.txt`
  cannot record rustc's arguments without loss, so its flags never
  establish the level. The level comes from `butterfly-rustc-record`,
  Cargo's `RUSTC_WRAPPER`, which lets every build run and records what can
  be established. It accepts only the toolchain's own rustc (directly or by
  a rustup proxy) as the compiler. It runs rustc on a private snapshot of
  its expanded response files. It keeps the artifacts rustc itself reports
  writing (`--json=artifacts`). For the qualified AArch64 GNU LLD link, the recorder forwards actual
  linker arguments and passes private copies of the measured Rust archives.
  LLD's dependency file must account for those copies, and its output must
  match the rustc artifact. Replay checks the stored argument vector against
  the library list and output path. The effective compiler argv includes the
  recorder's linker override. The record names the resolved downstream linker.
  As with rustc, this assumes a trusted build toolchain and a linker that
  reports its dependencies faithfully. Private files share an owner-only
  temporary directory, removed after compilation. Schema 4 requires a fresh
  recording of builds previously recorded under schema 3. Ingest (`--rustc-args`) takes the invocation that wrote the flight
  ELF as a link artifact. It binds every Rust library that linker command
  read, except the target's precompiled core, alloc and compiler_builtins, to the invocation that wrote it, by
  digest wherever the file was. Each must be a complete record of a
  compilation able to write its artifact, use the image's compiler (rustc
  1.97, the release the reader was established on) and give one level.
  Anything the reader cannot interpret exactly is refused, as is any refused
  record (BF-OMCDC-083). Objects passed to the linker directly (`-C
  link-arg`), native libraries and the toolchain's precompiled sysroot crates
  are not covered.
- **No source coverage needed.** With `--object-mcdc`, ingest runs without a
  coverage export: an empty one stands in, and a provenance caveat says the
  evidence holds object-code MC/DC only.

### 4.5 Exclusions: conditional, never counted

An exclusion (`map::Exclusion`) is a reviewed justification for a range of
`.text` whose source the line table can't establish:

- It is bound to the range's bytes, and must name a distinct author and
  reviewer.
- It lets the mapper accept a copy inventory that would otherwise be refused
  as `inventory-incomplete`.
- The tool can check its form but not its truth: in image G, the
  justification for `guarded_cold` is false, and the tool can't know that.
  So credit that rests on one is never unconditional.

**Input.** The exclusions file holds `[[exclusion]]` entries with the fields
of `map::Exclusion`. Each exclusion's identity is the SHA-256 of its
canonical form. `plan` pins the file's digest and every identity in
`campaign.json`, which Monarch's manifest seals, so the exclusions are sealed
with the campaign through that record. An exclusions file changed
after collection is refused at ingest, like a changed decision file (§4.4).

**What a decision relied on (library change).** `ElfMapping` today keeps
every exclusion it was given. PR A changes it to also record the exclusions
the mapping **relied on**: those covering at least one instruction that the
inventory check would otherwise have refused (unresolved source, not inert).
Every decision's inventory check examines the whole image: a copy of the
decision could be anywhere. So an exclusion over code of unknown source is
relied on by **every** decision of the image, which is right: it asserts that
code holds no decision. Only an exclusion that covers nothing the check
examines (inert code such as padding) is not relied on. (Corrected during
implementation: revision 4 said an exclusion would not make "an unrelated
decision" conditional, which the whole-image check makes untrue.)

**Credit rule**, the same in ingest, load, replay and the deciding fraction.
Per decision, form and condition:

| Copy inventory | Every copy has a valid pair | Result |
|---|---|---|
| Refused, empty or unknown | (n/a) | **0**, unproven; counted in the denominator |
| Relied on no exclusion | yes | **proven**, counted in the numerator |
| Relied on no exclusion | no | unproven |
| Relied on one or more exclusions | yes | **conditionally witnessed**: shown with the exclusions it rests on, never counted |
| Relied on one or more exclusions | no | unproven |

The deciding fraction counts only "proven". Conditionally witnessed
conditions are reported beside it, for example: "0/2 (2 more conditionally
witnessed, resting on 1 exclusion)".

**Saved.**

- `evidence.objectMcdc.exclusions` lists each exclusion record with its
  identity.
- Each object-trace decision lists the identities it relied on.
- Every copy's witnesses are kept whether or not the result is conditional.
- The derived per-condition result is proven, conditional or unproven.

**Checked on load:**

- Every relied-on identity must resolve to a saved exclusion record.
- The result is derived again from the copy witnesses and the relied-on
  list. A saved "proven" for a decision with any relied-on exclusion is
  refused.

**Checked at replay:**

- The exclusions file is archived (§7.2).
- Replay maps again from the archived ELF, decision file and exclusions
  file, and requires the same relied-on identities for every decision.
- A saved list that disagrees with the archived mapping is refused.

**Regression (PR A).** `object_mcdc_guarded_cold_exclusion_stays_conditional`
uses image G and its `guarded_cold` exclusion. The core fixture already gives
`proven_if_accepted = [true, true]` and `proven = [false, false]`.

1. Ingest the result, save it, reload it, and replay it from the archive.
   Each time, these must hold:
   - both copies' witnesses for both conditions, in both forms;
   - the relied-on exclusion identity;
   - conditionally witnessed 2, proven 0;
   - the gate at **0/2**.
2. These must be refused:
   - the saved evidence edited to an unconditional **2/2** (proven, with the
     dependency kept), on load;
   - the same evidence edited so a relied-on identity names no saved
     exclusion, on load;
   - the saved relied-on list edited to differ from the archived mapping
     (an identity removed or added), at replay.

Control: `object_mcdc_exclusion_free_copies_earn_full_credit`. The same
decision, fully witnessed on every copy with no exclusion relied on, earns
**2/2** through ingest, reload and replay.

## 5. The gate and what it attests (BF-OMCDC-009, 071, 076)

- **One calculation.** The deciding fraction is computed once, at ingest,
  and stored in the evidence with its policy. `check`, `summary`, the report
  and every viewer display read that stored value:
  - `{source, form, scope, justifications, testImageEquivalence, threshold}`;
  - the numerator and denominator;
  - the declared-set digest.

  The viewer recomputes it and shows a mismatch as an error, never as a
  number.
- **The threshold.** A pass or fail is shown only next to the threshold it
  was judged against:
  - `check --min-mcdc N` judges against N and prints N.
  - The report and the viewer judge against the policy's saved `threshold`,
    and name it: "1/2 (50%), failed against 90% (butterfly.toml)". With no
    saved threshold they show "1/2 (50%)" and no verdict.
  - `report --min-mcdc N` and `serve --min-mcdc N` judge against N instead,
    and say so.

  Acceptance: the same 1/2 evidence passes at 50% and fails at 90%, and
  every surface that shows a verdict names the threshold it used.
- **Denominator (scope `declared`).** The denominator is every condition of
  every declared decision. That includes:
  - decisions refused at mapping, binding or reconstruction, counted by
    their descriptor's condition count;
  - decisions mapped but never traced.

  Only conditions proven under the policy count in the numerator.

  Acceptance:
  - one proven two-condition decision and one refused two-condition decision
    give **2/4**, displayed as "2/4 conditions of 2 declared decisions (not
    reconciled against the build)";
  - deleting the refused entry gives 2/2 *of a different declared set*:
    - the declared-set digest changes;
    - `check` against a baseline names the removed decision;
    - nothing anywhere calls it a whole-build result.
- **Whole-build scope.** `scope = "build"` is refused in this milestone. It
  needs BF-OMCDC-008's reconciliation, so an inventory claim is never made.
- **Unknown or empty.** A declared decision whose condition count is unknown
  gives `denominator-unknown`, and the gate fails at any threshold. So does
  a policy with `source = "object-trace"` and no declared decisions.
- **Conditional credit.** Credit that rests on an exclusion is shown as
  "conditionally witnessed" and never counted (§4.5).
- **The policy is saved.** The policy is part of the evidence. If
  `butterfly.toml`'s `[mcdc]` differs from the saved one at `check` time,
  `check` fails and names the difference. A local change cannot silently
  change what was attested.
- **Two sources.** LLVM at 100%, object trace at 50%, policy object-trace at
  90% (saved threshold): CLI, report, overview tile, chip and badge all show
  **1/2, failed against 90%**.

## 6. Campaign aggregation (single boot; BF-OMCDC-045, 050, 055, 057)

### 6.1 What refuses the whole object-trace input

The whole input is refused with its reason, and no object-trace credit is
given, when:

- the manifest's seal or digests fail;
- the results file is not the one the manifest seals;
- a trace's invocation differs from the manifest's (a crossed invocation);
- the manifest's ordinal map differs from the results' map;
- an expected test ordinal (1..N) has no trace file;
- a boot whose test **passed** fails reconstruction (an open window, no
  run-end): a passing test must leave a complete trace;
- a trace or plan digest differs from §4.4.

Files the manifest doesn't list are ignored and reported by name. They are
never read as traces.

### 6.2 Ordinal 0 (the listing start)

It is bound with `bind_listing` (§4.3): manifest seal, invocation, plan digest
and configuration. It has no test record and is never reconstructed, so it
never contributes evaluations. A listing trace that fails these checks
refuses the input like any other trace (§6.1).

### 6.3 Per boot

- **A test that did not pass** (failed, panicked, timed out, crashed): the
  boot is bound but not reconstructed (§4.3). It contributes no evaluations,
  and the decision view lists the boot with "test <id> <status>: not
  reconstructed, no credit". A panic's open window therefore never reaches
  the reconstructor.

A passing boot is reconstructed on its own. Within it, credit is withheld
locally, and the withheld evaluations are kept with their reasons, for:

- a requirement-unlinked test (BF-OMCDC-055);
- incomplete evaluations;
- a copy contradicted in that boot (BF-OMCDC-052); that copy earns nothing
  in that boot.

### 6.4 Pairs

Both halves of a pair come from **one boot**: distinct eligible evaluations
of the **same compiled copy**. Pairs are never assembled from two boots.

- **A condition of a copy** is proven if at least one boot holds a pair for
  it. Different conditions may be proven in different boots, each by a pair
  from a single boot. A boot that never touches the decision changes
  nothing.
- **A decision** is proven for a condition only when every compiled copy
  has it (BF-OMCDC-032). The witnesses are each half's (boot, ordinal,
  test, copy, record range) (BF-OMCDC-057).

### 6.5 Acceptance

- Two passing boots each holding one half of a would-be pair: **no pair**.
- One passing, requirement-linked boot with both halves: **a pair**. A
  second, untouched boot doesn't remove it.
- Listing, failed and unlinked tests: **no credit**.
- A crossed invocation, a missing expected boot, a mismatched ordinal map:
  **the whole input is refused**, each with its own message.
- An unrelated file in the folder: **reported and ignored**.
- Two conditions proven in different boots: **both proven**, each with its
  own boot as witness.
- One listing, one passing test and one panicked test in one campaign: the
  listing and the panicked boot give **no credit** and no error; the passing
  boot keeps its own witnesses. The same campaign with a trace from another
  invocation in place of one of them is **refused**.

## 7. Evidence, archive and replay (BF-OMCDC-070, 075)

### 7.1 Model

The evidence schema becomes `butterfly-evidence/2`.

**As implemented (PR A):** object-trace decisions are not added to the
functions' `decisions`. They are kept in `evidence.objectMcdc.decisions`,
each anchored to the one function that holds all its copies (or listed with
why it is not anchored). The summary's decision counts, the `mcdcCovered`
derivation and the LLVM gate all count the functions' `decisions`; putting
object-trace records there would count the two sources together, which §8
forbids. The content below is the same; only its place differs. The design
originally read: `Decision` gains `source`:

- `llvm`: as today.
- `objectTrace`: carries
  - the decision id;
  - the policy-form verdict and both forms' results;
  - per copy:
    - its points (address, role, condition);
    - whether it was executed, per boot;
    - its complete and incomplete evaluation counts;
    - contradiction reasons;
    - the per-check results of §9.2;
  - the evaluations (§6) with their eligibility and reasons;
  - **witnesses per copy:** for each compiled copy, each condition and each
    form, that copy's pair as two evaluation references, or none;
  - the identities of the exclusions its inventory relied on (§4.5).

  The decision's verdict per condition and form is not a stored fact. It is
  derived on load from the complete copy inventory and the relied-on
  exclusions (§4.5): proven only if every copy has a valid pair
  (BF-OMCDC-032) and no exclusion was relied on; conditionally witnessed if
  every copy has a pair and one was. A saved verdict that disagrees with the
  derivation refuses the evidence.

  An evaluation reference is `(boot, copy, record range)`, never an array
  index, so the order of evaluations doesn't matter.

`evidence.objectMcdc` holds the campaign:

- configuration and approval;
- the exclusion records (§4.5);
- invocation;
- the digests of §7.2;
- refusals (including decisions with no function anchor);
- the deciding fraction (§5).

Every list is sorted by a stated key. The section contains no absolute paths
and no timestamps.

### 7.2 The archive

Ingest writes `evidence.archive/` beside `evidence.json`. Each file is named
by its SHA-256. The index, which maps each role to its digests, is itself a
member; the evidence records its digest (`campaign.archiveIndexSha256`), and
replay reads that index. It holds:

- the flight ELF;
- the decision file;
- the exclusions file, if any;
- `campaign.json` and `plan.txt`;
- the trace of the listing and of each test the manifest names;
- `monarch-evidence.json`;
- the Monarch results file;
- the `[object_mcdc]` and `[mcdc]` sections of `butterfly.toml`, and the
  approvals file, as ingested.

What is not archived, and why:

- QEMU and the plugin. Replay doesn't run them. Their measured digests and
  the approved entry are in the evidence.
- Any other file the manifest seals (a note put in the folder before the
  run): it has no replay role. A file the manifest does not list is reported
  by name and never read.

As implemented (review of 8c0fbef): the archive folder is held by one
descriptor and only added to. A repeat ingest at the same output checks each
member already present against its name, publishes each new file by an
atomic rename (the index last) and removes nothing, so an earlier evidence
file still replays and an interrupted write leaves no index naming a missing
member.
- `llvm-objdump`. Its identity is recorded, and replay requires the same
  identity.
- The test image. That route is not supported (§10).

### 7.3 Two kinds of validation

- **On load (self-consistency), in every command.** For each pair, both
  halves must:
  - exist as distinct evaluations of the same boot and the same copy of the
    same decision;
  - both be eligible;
  - have different outcomes;
  - satisfy the stated form's rule, recomputed from the stored tree and
    values with the `omcdc` pair functions.

  Counts and verdicts are derived again (§7.1). Refused on load:
  - a cross-copy pair;
  - one evaluation used as both halves;
  - a changed form;
  - a pair that fails the rule;
  - a decision saved as proven where any copy's pair is missing.

  Acceptance: two copies prove one condition with different pairs; both
  pairs survive save, load and replay. Deleting either pair while keeping
  the saved `proven` fails validation.
- **`butterfly omcdc replay <evidence.json>`.** This re-derives the whole
  object-trace part from `evidence.archive/` alone, with the original build
  and config unavailable, in any directory.
  - It must reproduce the same bytes of that part, the same witness
    identities and the same deciding fraction.
  - It catches what the JSON alone cannot: a failed test relabelled as
    eligible (against the archived results), a stale plan, or a missing
    manifest (binding fails).
  - Extraction path and file enumeration order don't change the result.
  - **It replays the object-trace part only.** The LLVM coverage export and
    review resolutions are not archived in this milestone, so BF-OMCDC-075 is
    delivered for object-trace results only. Replay says which result it
    verified: with `source = "object-trace"`, "object-trace part and deciding
    fraction reproduced"; with `source = "llvm"`, "object-trace part
    reproduced; the deciding (LLVM) fraction was not replayed: its inputs are
    not archived".

## 8. Compatibility and the two sources

- **Reading and writing.** `/1` evidence is read as before: every decision
  is `llvm`, and its gate, summary, serve and report results are unchanged.
  `/2` is written.
- **Resolution keys.** Today's key, `cond:<fn>:<site>:<index>`, stays
  LLVM-only. Object-trace conditions use `ocond:<decision id>:<index>`. So an
  LLVM resolution can never resolve an object-trace condition at the same
  place.
- **Same condition, both sources.** Both records are kept. Only the policy's
  source counts. An `mcdc-disagreement` caveat is raised only when the two
  name the same file, line and condition spans and differ in which
  conditions are proven.
- **Baselines.** A baseline with a different schema, policy or declared set
  is compared with that difference named first. It never counts as an
  unchanged result.
- **Mixed C, C++ and Rust projects.** Under `source = "object-trace"`, the
  fraction covers the declared object-trace decisions only. LLVM decisions
  are listed as informational.
- **Ambiguous anchors.** An object-trace decision whose copy can't be tied
  to one function (no symbol, or duplicate symbols) is shown in the campaign
  list as unanchored, with its reason. It is never attached to a guess.

## 9. Viewer and report (BF-OMCDC-074, 071)

### 9.1 MC/DC tab, "Object code, measured" section

For a Rust function, this section is the tab. It shows:

- **The label:** "source-level MC/DC measured on flight object code
  (emulator)", shown only when flight identity was verified. Otherwise the
  decision is refused and labelled as such; a test image never gets the
  flight label.
- **The verdict** per form, with the policy form marked as deciding.
- **Every copy** with its points, its execution per boot, its complete and
  incomplete counts, and its check results.
- **The evaluations table:** values, outcome, test, ordinal, boot,
  eligibility and reason.
- **Each condition's pair** per form, with both witnesses, or why it has
  none. A conditionally witnessed condition shows its witnesses and the
  exclusions it rests on (range, reason, author, reviewer). It is marked as
  not counted, and never shown in the colour of a proven condition.
- **Four distinct states:** a mapping refusal, a copy never executed, a copy
  contradicted, and an evaluation that is incomplete.

### 9.2 The checks

BF-OMCDC-052 defines **five** checks; 074's "four" is corrected to five in
PR A. Per copy and boot, the viewer shows each as passed, failed,
inapplicable or unavailable, with its reason:

| Check | What the viewer can show in this milestone |
|---|---|
| 1 Outcome | passed or failed |
| 2 Operands | passed or failed for immediate compares; unavailable where the operand isn't a register or immediate |
| 3 Path | passed or failed |
| 4 Template | inapplicable: conditional-compare chains are refused |
| 5 Entry | passed or failed |

This needs `omcdc` to report which checks ran per copy and boot, which is a
library change in PR A.

### 9.3 Other surfaces

- The Object tab marks condition and outcome points. Each mark opens the
  matching decision and copy in the MC/DC tab, for the same ELF.
- The overview tile, top-bar chip and sidebar badge show the stored
  deciding fraction (§5). Where conditions are conditionally witnessed, they
  show that count beside the fraction, never inside it. Image G shows
  **0/2**, plus "2 conditionally witnessed".
- The caveat bar says the trace is from QEMU, not the target.
- The report has an object-code MC/DC section with the same content and the
  same fraction.

**As implemented (PR B):**

- The words of every deciding display come from one place,
  `butterfly_ingest::gate::DecidingView`, which the viewer mirrors. The
  viewer's tests compare its words and categories with what the report gives
  for the same evidence (`crates/view/tests/fixtures/object-mcdc-*.json`).
- The overview tile and top-bar chip show the campaign's stored fraction,
  and only they carry a verdict. The sidebar badge is per function, so it
  shows that function's share (`obj share 1/2`): its anchored decisions'
  conditions proven under the policy form, with the conditionally witnessed
  count beside it. It is a contribution, drawn neutral, never pass or fail;
  this replaces §5's mention of the badge among the surfaces that show the
  verdict (review of d437262). The report's function table has the same
  share in its own column.
- The Gates panel judges MC/DC against the floor `check` would use: one
  entered in the panel, else `serve --min-mcdc`, else the saved threshold.
  It says which, and its command carries `--min-mcdc` unless the floor is
  the saved one.
- Object-tab marks are bound to the flight ELF: each object body records the
  digest of the object it was read from (`objectSha256`), and only a body
  whose digest is the campaign's `elfSha256` is marked.
- Copies are named by their identity (`guard#if@guard@0x10`), never by symbol
  alone.
- One percentage rule everywhere: tenths, half rounded up, computed in
  integers. Verdicts judge the exact ratio.
- A decision anchored to no function (image G's copies are in two) is
  listed in a campaign panel on the overview and shown there in full. An
  Object-tab mark of such a decision opens it there.
- Under an object-trace policy, LLVM's MC/DC tile, chip and badge stay and
  are labelled informational.
- Evidence with no saved `[mcdc]` policy and no threshold given shows no
  deciding display, and its report is unchanged.

### 9.4 Summary categories (BF-OMCDC-071)

Each category is delivered or marked "not available in this milestone".
None is shown as 0.

| Category | In this milestone |
|---|---|
| Inventoried | "declared", with count |
| Accepted | yes |
| Refused, by reason | yes |
| Absent | not available (mapping refuses code missing from the flight ELF as `not-branch-observable`, with code it cannot observe) |
| Not traced | yes |
| Outcome-check-dependent | not available (an unmodelled compare is refused as `slice-unknown` or `copy-unattributed`) |
| Conditions proven / unproven | yes |
| Not analysed | not available (no compiler-side inventory) |
| Not flight code | not available |
| Justified | 0 by policy (`justifications = []`), and labelled so |

## 10. Requirements and scope

- **Delivered:**
  - BF-OMCDC-070 and 076, for the declared scope;
  - BF-OMCDC-075, for object-trace results only (§7.3);
  - BF-OMCDC-071, partially, as in §9.4;
  - BF-OMCDC-074, with "four" corrected to "five".
- **New requirements in PR A:**
  - the plugin, plan, configuration and replay commands;
  - the two file formats;
  - the campaign binding (§4);
  - exclusions and the credit rule (§4.5);
  - aggregation (§6);
  - the saved policy (§5);
  - the archive (§7.2).
- **New requirements in PR B:** the report section.
- Each requirement carries named tests in `docs/requirements/object-mcdc.toml`.
- **Not in scope:**
  - justifications (BF-OMCDC-072/073) and `test-image-equivalence`;
  - whole-build scope (BF-OMCDC-008/009 reconciliation);
  - pooling across boots;
  - optimised builds;
  - hardware.
- **Support matrix:** when PR B merges, `rust.object-mcdc` drops "no
  butterfly command, report section or viewer tab" and adds "declared
  decisions only".

### 10.1 Verification

Both PRs are exercised through the installed `butterfly` binary from their
intended base. The end-to-end example (`examples/object-mcdc`) runs §2 as
written, from a clean export whose path contains a space:

- **The runner file:** `plan` writes the runner file; Monarch runs with it
  and writes a sealed manifest listing `bct`, `plan.txt`, `campaign.json`
  and every trace; ingest succeeds.
- **Approval:**
  - ingesting the campaign with an empty approvals file gives no credit, and
    names the recorded configuration;
  - after a reviewed, digest-matched entry is added, ingesting the **same**
    campaign again earns credit, with no new run;
  - a rebuilt plugin's campaign needs a new entry.
- **Two decisions** in one ELF, mapped by `plan` and judged by `ingest` in
  separate processes, both get their correct verdicts from one campaign.
- **Exclusions:** the image G regression and its exclusion-free control
  (§4.5).
- **The cases of §4.4, §5, §6.5 and §7.3**, each as a named test.

## 11. Review of 71a6b26: where each finding is answered

| Finding | Section |
|---|---|
| P1 Denominator of a manual inventory | §1, §5, §9.4 |
| P1 Binding several decisions to one merged plan | §4 |
| P1 Campaign aggregation without pooling | §1, §6 |
| P1 Archive, replay and witness validation | §7 |
| P2 `/1` compatibility, source ownership, resolutions, baselines | §3.1, §8 |
| P2 Runnable example, configuration approval, descriptor rules | §2, §3 |
| P2 Summary categories, five checks, one fraction, prerequisites, requirements | §0, §5, §9, §10 |

## 12. Review of 6d8b08f: where each finding is answered

| Finding | Section |
|---|---|
| P1 The quickstart's `plugin/` subfolder can't be sealed | §2 (flat folder, runner file written by `plan`), §4.1, §10.1 |
| P1 The merged-plan digest doesn't bind the denominator | §4.1 (inventory and declared-set digest in `campaign.json`), §4.4 (sealed by the manifest; decision file and inventory compared; the 2/4 acceptance case) |
| P1 One pair per condition can't witness an all-copy verdict | §7.1 (witnesses per copy, condition and form; verdict derived on load), §7.3 (acceptance case) |
| P2 Replay can't reproduce an LLVM-decided fraction | §7.3 (replay limited to object-trace, says what it verified), §10 (BF-OMCDC-075 partial) |
| P2 Listing and panicked boots | §4.3 (`bind_listing`; failed-test boots bound, not reconstructed), §6.1-§6.3, §6.5 (acceptance case) |
| P2 No threshold for the report and viewer | §3.1 (`threshold` in `[mcdc]`), §5 (every verdict names its threshold) |
| Approval after collection | §3.1 (separate approvals file, read at ingest, not pinned), §4.1, §10.1 (same campaign re-ingested) |

## 13. Review of 36681b6: where the finding is answered

| Finding | Section |
|---|---|
| P1 Exclusion-dependent credit after saving evidence | §4.5 (input, relied-on exclusions, credit rule, what is saved and checked on load and at replay, image G regression and control); §3.1, §4.1, §5, §7.1-§7.2, §9.1, §9.3, §10, §10.1 carry it through |

Delivery base and requirements (the checklist's §1, third item): §0 and §10
are unchanged. PR A's requirements file records the five checks
(BF-OMCDC-052/074) and the partial delivery of BF-OMCDC-071 and 075 by name.

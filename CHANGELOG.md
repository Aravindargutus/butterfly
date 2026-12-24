<!--
SPDX-License-Identifier: MIT OR Apache-2.0
Copyright (c) 2026 Dhakshnamoorthy Durgaraj
-->

# Changelog

All notable changes to butterfly are recorded here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Version numbers follow the rules in
[`docs/qualification/versioning.md`](docs/qualification/versioning.md), which
is this project's reading of [Semantic Versioning](https://semver.org/).

**About this first entry.** `0.1.0` was never released. It was the version in
`Cargo.toml` from the first commit (2026-08-28) and it never moved, so every
evidence file butterfly has ever written says `0.1.0` regardless of which
build produced it — the DO-330 assessment records that as a gap
(`docs/qualification/DO-330-assessment.md`, T-8 objective 2). There is no
`0.1.0` tag and no `0.1.0` release to diff against. `0.2.0` is therefore the
first release, and its entry describes everything in the tree rather than a
delta: the initial direct commits (`162c544`..`14814ef`, 2026-08-28 to
2026-08-30) and the 78 pull requests merged since (#16 to #228).

Entries are grouped by area, not by pull request. Where a line names a pull
request, that is where to read the reasoning. A plain number is a pull
request of the project's earlier repository; a linked number is an issue in
this one.

## [Unreleased]

### Added

- **`butterfly collect` binds which test each execution is, and what it came
  to** (Module 04; BF-SETUP-011, -027, -031, -034, -047). Before anything
  runs it refuses two tests registered under one name and any selection
  CTest says selects more or less than that one test. Each execution records
  its exact CTest arguments and exit status, and the record an inventory of
  the tests with their commands and folders; `ingest --run` checks them. An
  outcome needs the JUnit report and CTest's exit to agree, else it is
  `error`; a skip keeps its reason in the results (`message`). **Fixed:** an
  empty `.profraw`, which LLVM's runtime creates when a process starts and
  never fills when it ends by `exec` or a signal, was merged as a profile, so
  a test that measured nothing read as reaching nothing; it is now recorded
  as `empty_profiles` and the test's reach is not measured. Evidence names
  such executions in `provenance.unmeasuredExecutions`, and `claims` reports
  `test-reach-not-measured` instead of "no test of that name was run". An
  execution leaving an empty profile beside written ones is recorded as
  `incomplete`: its written counters count toward the run's coverage, and no
  reach of its own is taken from it (decision D4). The evidence then carries
  an `INCOMPLETE COVERAGE` caveat, shown as serious by the report and the
  viewer: a zero count is not proof of non-execution. A collection from
  before this version is refused by ingest with "collect again".
  **Minor**: new record and evidence fields; a run record written before this
  version is refused by `ingest --run` and is collected again.
- **`butterfly prepare`: Butterfly's own reference and coverage builds,
  and ingest's build-equivalence check** (Module 03; BF-SETUP-010, -023,
  -028, -033, -047). `prepare --analysis-build B` seeds two builds from B's
  cache (INTERNAL and STATIC entries left out, types and exact values kept
  with FORCE, CMake's quoting of a trailing space undone): a reference build
  `ref-<12 hex>` with B's settings, and a coverage build `cov-<12 hex>` with
  only the coverage options added, in `<checkout>-builds` (`--builds` to
  choose: never inside the checkout or B, never through `..`). Both are
  configured with a hidden launcher, `butterfly record-step`, as the C and
  C++ compiler and linker launcher; checked through CMake's File API to
  write every target's outputs and generated sources inside their own
  folder before anything is built; and built in full (`--clean-first`), the
  launcher recording each compile and link as it ran (`butterfly-steps.json`:
  arguments, every input with its SHA-256 then, the output's SHA-256,
  archive members, the files the linker reports it loaded (`-dependency_info`
  on macOS, `--dependency-file` on Linux: libraries an object or a driver
  `--config` file asks for included), what could not be resolved (a linker
  script, specs, response files, another linker, a precompiled header); the
  reference build's object code digest and the profile-runtime symbols its
  objects refer to; for each coverage compile, the digest of the object code
  it makes when run again without the coverage options and whether that
  object has code at all, whether its preprocessed text is the same with and
  without them, tokens at the same lines of the same files (Clang defines
  `__LLVM_INSTR_PROFILE_GENERATE` under them; only the markers of the
  compiler's own `<built-in>` text are left out; a project's `-P` is left
  out of this run, response files read in full, and text with no markers
  at all makes the proof unavailable), whether its object carries
  coverage records, and the functions it defines with no profile counter,
  read from the same compile with the profile names uncompressed. Functions
  are told by symbol type: ELF `STT_FUNC` whatever the name, Mach-O code
  symbols with the C prefix. A C++ constructor or destructor entry point
  (C1, C3, D1, D0) that forwards to a base variant with a counter is
  measured through it; other C++ entry points with no counter (thunks,
  constructors of templates) are not supported in this version and make the
  proof unavailable, the coverage staying on the coverage build). Cache entries naming a folder in B (an output directory,
  FetchContent's base directory) name the same folder in each of
  Butterfly's builds. Configure and build run where they cannot write into
  the checkout, B or a folder a link in the checkout leads to
  (`sandbox-exec` on macOS, bubblewrap on Linux; without one, prepare
  refuses); B and the whole checkout, ignored files included, are also
  compared before and after, and a change there is named as made by another
  program. A coverage unit or link without the coverage options in effect
  (a later `-fno-` form, a source's own COMPILE_OPTIONS), a unit with code
  and no coverage records, or a function left out of measurement
  (`no_profile_instrument_function`, `-fprofile-list`: exclusions are not
  supported in this version) is refused (exit 2), and ingest withholds the
  transfer for such a record on its own; only a unit shown to have no code,
  compiled without the coverage options, needs no record. A precompiled
  header is prepared and makes the proof unavailable, with its reason. An earlier marker is removed first, so a refusal never
  leaves the builds marked prepared. A build that sets a compiler or linker
  launcher in its cache is refused before anything is configured. `init` on a build whose tested
  executable carries no coverage instrumentation plans this step, bound to
  its seed (`--seed sha256:...`, refused once B's settings change); a build
  it cannot prepare is a refusal. `collect` there copies both records and
  the reference executable into the run. `ingest --run` transfers the
  coverage to B's object code only when (1) B's executable is the
  reference executable as the loader reads it (every load command but the
  UUID and code signature, every section outside debug information, the
  fixup, bind and export tables, the imported, exported and indirect symbols
  by name; on ELF the program headers and allocated sections), and (2) the
  reference and coverage records show the same compiles with equal
  arguments (the instrumentation removed, each build's folder relocated in
  path arguments only; a `-D` compared as written), reading equal inputs and
  making the same object code once the instrumentation is removed, and the
  same links of the same objects, archive members and other files by their
  bytes, the coverage executable being the record's own link; and (3) B's
  line table describes the sources the run measured (DWARF 5 checksums):
  otherwise its instructions would be put on the wrong lines, and the object
  code shown stays the coverage build's; ingest prints the outcome and the
  object code it read once, after that check. A source whose preprocessed
  text or the lines of its tokens change under the coverage options, or an
  object referring to the profile runtime, is a mismatch. A link input
  made inside the build by a step not recorded (a copy, a project's own
  launcher), or a program holding its build folder's path, is proof
  unavailable. A difference is a mismatch; what the records cannot
  show (an unresolved input, a project shared library, another generator)
  is proof unavailable; either withholds the transfer, named in the new
  `provenance.buildEquivalence` and a caveat. Nothing read after the run
  changes the result. **Minor**: new commands, run-record and evidence
  fields (docs/qualification/versioning.md). Unix Makefiles with CMake 3.21
  or later only. Init's source binding refuses an empty dependency file or a
  compiled target's missing `DependInfo.cmake`, the sole target's included
  (reviews of 702eb5e and dca5b00, P2). A collected run's evidence no longer
  says its object code is a non-instrumented build when it is the
  instrumented executable.
- **Prepared coverage: the V1 support boundary** (Module 03 matrix r3,
  frozen). The step records are `butterfly-build-steps/2` with a proof
  revision (1); a record of another schema or revision, on either side, is
  the one finding of the proof ("prepare both builds again"), and nothing
  else is derived from it; `init` on a coverage build prepared by an
  earlier check plans `prepare` again. A function owns a profile counter by
  its own name only (Mach-O: the symbol, and the symbol without its `_`):
  one left out of measurement is refused whatever it is called (an explicit
  assembler name included); a symbol in code not known to be a function, a
  C++ entry point with no counter of its own (a thunk, a template's
  constructor variant), a constructor or destructor with no counter (one
  the compiler defines implicitly), a compiler helper (`__cxx_global_var_init`), or a
  counter two symbols could own make the proof unavailable, each named; the
  assembler's own labels and the profile runtime's hook are nothing; a
  function of a system header, which Clang gives no counter (it gains one
  under `-mllvm -system-headers-coverage`, compiled once more to tell), is
  the system's and no exclusion. Two
  linked functions of one profile name (static functions in two sources of
  one base name) are measured as neither: their lines carry no count, no
  test reaches them, the transfer is unavailable and the run diagnostic.
  Collect reads which functions own the counters from the raw profiles
  (a name llvm-profdata lists twice) and seals it in the run, so this holds
  with the reference build gone or records of an earlier proof format. A
  run that does not say is read at ingest from its own raw profiles with
  the llvm-profdata it names; if they cannot be read, no function's counts
  are shown as measured and the run is diagnostic. `claims` reports such a function's
  claim, by its full or short name on any source of its base name, as
  `measurement-ambiguous`, not `code-not-found`, and a diagnostic
  run's test claims as `run-diagnostic`, with its reason.
  A claim's path is resolved as `trace` resolves it: the exact path from
  the source root first, then the longer paths that end with it, in that
  direction only. A claim is not checked whenever a function left out of
  the measurement may be the one it names in that tier and scope, and it
  then credits no measured function beside it and infers no omission from
  it. A claim that matches more than one measured function is a new
  disagreement kind, `code-ambiguous` (exit 3), listing every match in
  `candidates`. An `implemented` requirement tagged only in left-out code is
  `measurement-ambiguous`, not `implemented-no-code`. Tags of a same-named
  source are never taken for a left-out function when that source defines
  the measured function of its name. The viewer's requirement panel says
  "not measured" and "part not measured" as the report does.
  Response files are read in full, nested ones relative to the step's
  folder as Clang reads them, eight deep (deeper is unavailable), so a `-P`
  anywhere is left out of the location check. Each step records its
  compiler or linker by resolved path and SHA-256: another program is a
  mismatch, the same one through a link is equal. Prepare refuses
  cross-compiling builds (a toolchain file naming another system), a
  compiler that is a script or a compiler cache, and a folder of the
  build's name that is not the seed's (no cache, another source or
  generator, a seeded entry changed or missing, another seed of the same
  short name), each before anything is written. An analysis executable with
  no line table (plain `Release`) is unavailable, with advice;
  `RelWithDebInfo` is proven. Documented limits: C++ on macOS is
  unavailable ("not proven in this version"), and a DWARF 5 line table the
  reader cannot read stops ingest with exit 2 and advice, writing nothing;
  Ninja is prepared and unavailable; multi-configuration generators are
  refused.
- **Setup approval binds what the plan relies on, and collect checks the
  collection it approved** (Module 02). `butterfly init`'s plan digest now
  binds the project's commit and every path `git status` lists with its
  digest; the compiled sources and the project headers they include, by
  their bytes, whether Git tracks, ignores or has never seen them, for
  every target CMake's Makefile generators list, nested ones included (a
  built object whose dependency file is missing refuses the plan by name);
  the
  executable the tests run, by its bytes; the tools collect will run (the
  compiler, ctest, llvm-profdata, llvm-cov and, on macOS, llvm-dwarfdump and
  dsymutil, including which one a fallback would choose), by their files'
  digests; and the collect command with its folder and `LLVM_BIN`. A change
  at the prompt names each changed input and applies nothing. The printed
  collect command carries `--operation sha256:...`, the digest of the
  collection as planned (the tests registered, each with the arguments and
  working directory CTest runs it with, the executable, the tools, the run
  folder and the settings it will leave), which a new `butterfly collect
  --operation` checks against the build and CTest's own test list before
  anything runs: a test registered, an argument or folder changed or an
  executable rebuilt after approval runs nothing. A build whose CTest files
  hold what init does not read without running CTest (an `include`, as
  TEST_INCLUDE_FILES writes, a condition or a variable) gets no checked
  operation: the plan names why and offers a manual collect command, whose
  run records no setup operation or plan. Once a plan is applied, the command also carries `--plan
  sha256:...`, a reference to that plan which collect records but cannot
  check, and which it accepts only beside `--operation`. Both are in the run
  record, and `ingest --run` writes them to the evidence as
  `provenance.setupOperation` and `provenance.setupPlan`. **Minor**: new
  flags and new evidence fields (docs/qualification/versioning.md). A run
  folder Git would see is refused with an eligible one offered; an existing
  empty folder gets a new `run-1` inside it; repeating the same setup, a
  template still as init wrote it included, is a no-op rather than a
  refusal, and a no-op or a preview names no plan.
- **`butterfly init DIR --starter c|c++`: a new C or C++ project** (Module
  01B). In a new or empty folder only, it creates a CMake project with CTest
  (`CMakeLists.txt`, `include/`, `src/`, `tests/`) and a `butterfly.toml`
  with no `[trace]` section, through the same plan, digests and approval as
  `init`. Sample code, sample tests, an illustrative tag, a new `.gitignore`
  and record templates are each chosen on their own, and every sample is
  labelled SAMPLE. A non-empty folder is refused, as is a file appearing in
  it during creation; init never configures, builds, runs or commits, and
  refuses another generator or runner rather than switching to it.
- **`butterfly init`: Butterfly set up on a project as it is laid out**
  (Module 01A, BF-SETUP-080 to -082). It reads the project without running
  any project build or test (Git is only asked, read-only, about ignore
  rules and what is committed): the CMake builds configured for this source root, the tests
  each registers (from `CTestTestfile.cmake`), the executable they run, the
  YAML files holding trace records, and any `[trace]` section. Two builds,
  two executables, records in more than one folder, or no trace mode is a
  choice it names, never a guess (exit 2, nothing written). `--trace use`
  appends a `[trace]` section naming the project's own record files, once
  the record reader accepts them; `--trace templates` creates commented,
  inactive `.yaml.in` templates for the record families that are missing,
  where the engineer says, and never where a `[trace.files]` glob would
  read one; `--trace skip` leaves trace alone. An existing `[trace]` section
  is never changed. The plan lists every folder and file with its bytes and
  SHA-256 and the `butterfly.toml` diff, with a configuration digest (the
  choices) and a plan digest (with everything observed); it is applied only
  when approved in the terminal or with `--approve-config`, and only after
  the project is read again and found unchanged. Files are created
  exclusively, through folders that refuse a symlink; a path that leaves
  the project or differs only in case is refused before any write; and
  `butterfly.toml` is written last, only if it is still the bytes the plan
  read. A failure part-way lists what was and was not done and removes
  nothing; running `init` again offers only what is missing.
- **`butterfly collect`: each test measured on its own, and the run closed.**
  For a CMake build tested with CTest (3.21 or later), built by Clang with
  coverage: each test runs alone (`-R ^name$`) in a fresh folder with its
  own `LLVM_PROFILE_FILE` and JUnit report, and is closed before the next
  runs: its profiles merged and exported, every file hashed. The run is
  written as `butterfly-results/1` (the trace's case and procedure versions
  in its header, with `--config`) and a `butterfly-collection/1` run record
  listing every file by SHA-256, its own digest computed last, and is
  published in one rename that never replaces anything: `--out` must name a
  new folder, and a run that fails leaves nothing. On macOS the run keeps
  the executable's debug information in `symbols/`, copied from a `.dSYM`
  beside it that is this build's or written by `dsymutil` into the run,
  checked against the executable's UUID and architecture and for a line
  table; nothing is written in the build folder. One executable per run.
- **`butterfly ingest --run DIR`** verifies a collected run before anything
  of it is used: the record's digest, every file's, that each test's outcome
  is the same in its JUnit report, the results and the record, that the
  executable is still the one the tests ran, and that the folder holds no
  file the record does not list. What is analysed is the run's executable,
  by its digest, with the run's debug information: another object given
  with `--object`, or an export found in a directory given beside it, is
  refused. Each test's export is then linked to its execution
  (`TestRun.execution`), and the bytes ingest read are checked against the
  verified ones. A broken link refuses the whole run with exit 3, names it,
  and writes nothing (BF-SETUP-069). A verified run is credited only when it
  measured the code analysed now: its recorded commit is the sources'
  commit, it was collected from a clean checkout, the files the build used
  are unchanged, it was built by a compiler positively identified as an
  LLVM clang other than Apple's (one that cannot be run or does not say it
  is a clang earns nothing until it is identified), and on macOS it holds the
  executable's debug information. Every source it measured must also be
  proven the one the executable was compiled from, by the MD5 the build
  recorded in its DWARF 5 line tables: a unit missing from the debug
  information, DWARF 4 (no checksums) or a different checksum proves
  nothing, since a clean checkout does not say the executable was built
  from it. `collect` decides this when the run closes and records why in
  `credit.withheld`; such a run's results carry no source revision, so the
  trace binds none of them either, however they are read. Otherwise its
  tests stay unlinked, its coverage is shown as diagnostic with the reason
  on every page, and no requirement, claim, MC/DC witness or trace run
  obligation is credited from it.
- **`examples/sensor`**: the two-test CMake project the slice is
  demonstrated on, with its trace records and a wrong and a corrected
  claims document. A claim's path is read from the source root the analysis read
(`provenance.sourceRoot`, new, recorded resolved by every ingest), never
from the working copy's top directory or a file's whole path. A path that
is absolute or climbs above the root names no file.
- `ingest --run` refuses a `--source-root` other than the run's root, and
  any `--source-root` that is not a folder, with exit 2, before writing.
  `trace` refuses, with exit 2, a `source_root` that is empty, absolute,
  missing, or not the evidence's recorded root. Evidence without a recorded
  root whose labels fit several roots reports a claim that names different
  code under them as `root-unavailable`, not a miss.
- Every ingest is a snapshot of the project. `claims` and `trace` refuse
  stale evidence (a recorded source edited, moved, deleted or relinked, or
  the project folder moved) with exit 3, and credit nothing from it.
  Claims and trace read every file's place from the saved evidence alone,
  never from links on disk.
- The same snapshot decision covers `check --trace` and `butterfly serve`
  (trace page and claims: "Project changes detected", previous results
  only as historical), and relative source paths. Every changed file says
  how it changed.

- **Object-code MC/DC on the command line and in the evidence.**
  `butterfly omcdc plugin` builds the QEMU trace plugin; `butterfly omcdc
  plan` maps a project's declared decisions in a flight ELF and prepares a
  campaign folder and the `--target-runner` value for `monarch --evidence`;
  `butterfly omcdc configuration` prints the configuration a run recorded as
  an approval entry; `butterfly ingest --object-mcdc` records the campaign's
  object-code MC/DC, with an archive, and `butterfly omcdc replay`
  re-derives it from that archive. The deciding policy is the project's
  `[mcdc]` section (BF-OMCDC-070 to 085). The build's optimisation level
  comes from `butterfly-rustc-record`, a Cargo `RUSTC_WRAPPER` that records
  each rustc invocation without loss (`ingest --rustc-args`).
- **Object-code MC/DC in the report and the viewer.** The report has an
  object-code MC/DC section: the policy and campaign, the summary
  categories per form, and every declared decision with its copies, the
  five checks per start, the evaluations and each condition's witnesses.
  The viewer shows the same in the MC/DC tab, marks each condition and
  outcome point in the Object tab, and lists every declared decision in a
  campaign panel on the overview. The report's tile and the viewer's tile,
  chip and badge show the stored deciding fraction beside the threshold it
  was judged against, and say where that threshold came from;
  `report --min-mcdc` and `serve --min-mcdc` replace the saved one
  (BF-OMCDC-071, 074, 086). Evidence with no saved `[mcdc]` policy is shown
  as before. Each object body records the digest of the object it was read
  from (`objectSha256`), so the Object tab marks only the flight ELF's code,
  and the Gates panel applies the saved or `serve --min-mcdc` floor as
  `check` does.

### Changed

- **A per-test coverage export that only carries a test's name gives no
  per-test reach.** Nothing tied such an export (`ingest --tests`) to the
  execution it came from, so two exchanged exports gave each test the
  other's reach: a wrong claim agreed and the trace page drew the exchanged
  lines. Claims, the requirements matrix, the report and the trace page now
  use only test runs linked to their execution, from `ingest --run` or a
  Monarch run's own profiles; the others are listed as not linked, and the
  claims they would have answered are reported as not checked, never as
  agreement (BF-SETUP-070, BF-TRACE-032 amended). Nor does such an export
  name the tests that produced an MC/DC vector: the vectors are shown by
  number, and the viewer drops names saved by older evidence too. `--tests`
  still records each export's attribution.
- The evidence schema is `butterfly-evidence/2`; `/1` files are still read.
- serde_json is 1.0.157: `cargo audit` fails on 1.0.151 since
  RUSTSEC-2026-0649 and RUSTSEC-2026-0650 were published (2026-12-06).

### Fixed

- **A C or C++ file with a lone carriage return is numbered as its compiler
  numbers it.** clang and GCC end a line at a `\r` not followed by `\n`, as
  at `\n` and `\r\n`, and number the coverage export and the line table that
  way; ingest split the source at `\n` alone. So in such a file every count
  after the first lone `\r` sat on the wrong line in the evidence, the viewer
  and the trace, and a function past the file's `\n` count stopped the
  ingest. The source is now split where the compiler ends a line (rustc ends
  one at `\n` alone, so a Rust file is split as before). Such a file is named
  in a caveat, and records where each `\n` line starts (`newlineLines`), so
  the definition index moves ctags' lines onto the evidence's. A baseline
  taken before reads the functions of such a file as changed, and a
  source-to-object review recorded before is filed under the function's old
  text and no longer matches it; reviews of a line keep their keys. Where a
  file's only lone `\r` ends its last line, git counts the same lines, and
  nothing is recorded or said.
- **The image's code without source-coverage evidence is counted once per
  address.** An address with several names, such as an ELF C1 that is its
  C2, or functions the compiler or the linker folded into one body (an
  optimizing rustc merges identical functions, and the std it links ships
  optimized), was counted once per name. So the report and the
  viewer could say more of the image was uncovered than the image holds:
  "39992 of 39528 bytes, 101.2%", and `examples/rust` read 100.3%. The
  finding now counts each address once, as `textBytes` always did, says how
  many addresses the names are at, and lists an address's names together.
  `textSymbolsUncovered` no longer lists an alias of code a coverage record
  stands behind.
- **A relative line-table name is placed by its MD5, not by where it
  lands.** A name the DWARF gives relative to a directory it does not record
  (no absolute `DW_AT_comp_dir`: a hand-written assembly unit, or
  `-fdebug-prefix-map=<dir>=.`) was taken against the source root and judged
  there. Where another file of that name sat, a build that compiled a
  modified file read `clean`; where nothing did, a clean checkout read
  `modified`, with the name as `notInRevision`. It is now placed only where a
  file has the MD5 the line tables record for it (DWARF 5, as clang writes
  it): at that path from the source root, or a file ingest read whose path
  ends with it. Without one, or where no file has it, the source revision is
  `unknown` with the reason, for git and SVN alike, one doubt per reason
  however many names share it. An MD5 identifies content, not a path: where
  another file of the working copy that ends with the name has the same MD5,
  and one of the two is as the revision holds it and the other is not (an
  untracked or changed copy of a tracked file), the name is not placed
  either, and the doubt names both. Each is judged as the build would have
  read it by that name, with the file a link leads to and every link on the
  way, and a file added to git's index and not committed is among them, as
  is the file itself where a link on the way placed the name at it, and a
  link that cannot be followed for want of permission (judged not read).
  Where both differ from the revision,
  the record is `modified` whichever the build read: both are judged, and a
  note names them. A name is matched without regard to case where the file
  system finds one in any case. In an SVN working copy an unversioned link to
  a file is among the files looked at, and a versioned file is as the
  revision holds it only when its bytes also have its base checksum, where
  its properties allow the comparison: `svn status` alone missed an edit that
  kept the file's size and time. Past 100,000 untracked or unversioned
  entries, or with an unversioned directory that cannot be read, no name an
  MD5 placed is judged.
- **The file an absolute line-table name gives is judged by what the build
  read.** Where the line tables record an MD5 for it (DWARF 5), a file whose
  bytes do not have it is not the one the build read: a header edited for the
  build and put back before ingest read `clean`, and one edited after the
  build read `modified` by an edit the build never read. It is now a doubt,
  and so is a name the units record different MD5s for; the source revision
  is `unknown` unless a file is modified. The files that could not be read
  are one doubt however many, naming the first five with why: forty headers
  made forty doubts.
- **The DWARF of an unlinked x86_64 or AArch64 ELF object is read with its
  relocations applied.** In such an object (`.o`) every string offset in the
  debug sections is a RELA relocation the file holds as zero, so the line
  tables named the wrong files -- the compilation directory, or the
  producer's -- and the source revision read `modified` or `unknown`, while
  no instruction took its coverage from a source line. The relocations are
  now applied as a linker applies them. ARM (REL) and Mach-O objects were
  read correctly, and still are. A line-table name that is a directory is a
  doubt, not a file the revision lacks.
- **An unlinked ELF object the analyses would read wrong is refused.** Until
  an object is linked each of its sections starts at address 0, so with its
  code in more than one section (`-ffunction-sections`, or a C++ inline
  function or template emitted out of line, which takes a section of its
  own) the functions shared addresses, and an
  instruction never run took a covered line of another function. A 64-bit
  PowerPC ELFv1 function symbol names a descriptor in `.opd`, whose address
  was read as code. A line-table relocation that is not applied moved every
  later row onto other instructions (RISC-V and LoongArch linker
  relaxation), or, for a target whose relocations are not known here (Lanai,
  VE), left the line tables naming the compiler or the build directory for a
  file. Such an object is now not analysed: ingest names it and says
  why, and where there is a way around it, says that too: link the object
  and pass that binary, or compile it with its code in one section, or with
  `-mno-relax`.
- **A `..` after a symlink, and a tracked symlink, are judged as the build met
  them.** The source revision folded the `..` of an absolute line-table name
  by its text: with `link -> a/b`, `<repo>/link/../util.c`, which the compiler
  opened as `a/util.c`, was judged as the top-level `util.c`, and an edit to
  `a/util.c` read `clean` where the tables record no MD5 (DWARF 4). It is now
  resolved as the kernel resolves it. A tracked symlink on the path the build
  named a file by was not judged at all: retargeted since the commit, it led
  the build to another file, and the record read `clean`. It is now judged
  against the revision, for git and SVN: retargeted, or standing where the
  revision holds a file, a directory or a submodule, it is `modified`; a link
  the revision does not hold is followed. With only the link removed since the
  build, the same name was still taken by its text to the top-level `util.c`
  and read `clean`. A `..` after a name that no directory is at now is no
  longer resolved: where the revision holds a link or a file at that name, the
  record is `modified` (`missing`, or `content` for a file put in the link's
  place), and otherwise `unknown`, naming the line-table name: a build
  directory removed since the build, in `<repo>/build/../src/a.c`, makes the
  record `unknown` too. A directory a `..` leaves where the revision holds a
  link or a file, such as a directory put in the link's place, is `modified`.
  This holds where the name is outside the working copy as well: with
  `/work/alias -> <repo>/a/b` removed, `/work/alias/../util.c` was listed as
  outside it by its text, and the record read `clean` over the edited
  `<repo>/a/util.c` the build read.
- **An image whose line tables were not read leaves the source revision
  `unknown`.** An image with compressed debug sections (`-gz`), or with no
  line tables (no `-g`, or a linked Mach-O image without its dSYM), names
  none of the files its code was compiled from, so a modified header only
  those tables name read `clean`. `ingest` now says why in a caveat -- for
  compressed sections, that they are compressed and how to undo that, where
  it said "build with -g" -- and the record is `unknown`, naming the images,
  unless a file is modified. A declared debug build whose tables are
  compressed is refused with that reason.
- **An object discovery leaves out is named in the evidence.** An object in
  the build directory past the object limit was passed over without a word,
  so the evidence had none of its code and did not say so. The limit stays;
  `ingest` names the object and why in a caveat.
- **`doctor` checks the route the coverage takes.** It takes `ingest`'s
  `--coverage`, `--monarch-results` with `--monarch-profiles`, and
  `--object-mcdc`. With a Monarch run's profiles the build directory holds no
  export by design: `doctor` reported "WRONG no coverage export", and making
  one makes `ingest` refuse the run. It now reports an export there as the
  fault, and a run `ingest` would refuse (of another binary, without
  profiles, with a profiles directory it does not open, or with none of the
  run's profiles usable there) with the reason `ingest` gives and the fix for
  that reason: where no profile is usable, the tests by reason, five of each
  and the rest counted, and a fix for each reason; a results file past the
  size limit, the limit. It decides the profiles with `ingest`'s own code,
  reading each and checking it against the size and digest the run recorded. Told nothing
  of the route, its missing-export finding names these options among the
  fixes; `butterfly run`, which takes none of them, does not. Its fixes fit
  what is wrong, not only the reason's name: a limit is raised whichever it
  is, the total budget as much as the results file's own cap; a run whose
  binary is not in the directory is told of the object limit, past which
  discovery leaves one out; the run's own coverage directory, as its results
  name it, is not to be given again, but restored; a profile, a test's
  directory or the coverage directory that cannot be read is said so, with
  why, where it was counted as changed or misplaced; a profile the results
  record outside its test's directory makes the results file the fault, not
  the directory; and with `--coverage` naming another export than the
  directory's, both are named, as `ingest` now names both when it refuses
  them.
  `ingest <dir> --coverage <export>` and `ingest <dir> --object-mcdc
  <campaign>` no longer fail when the directory holds no export of its own.
- **A directory butterfly writes is not reached through a symlink.**
  Butterfly holds some directories open as its own and refuses a link there:
  the coverage directory of a Monarch run, the build directory `run` clears
  and writes, and the directory `build` keeps its outputs in. Named `link/`
  or `link/.`, the kernel resolved the link before `O_NOFOLLOW` applied, so
  `run --out-dir build/` removed the evidence and report from where a linked
  `build` pointed, and wrote them there when the build script made the link.
  Such a path is now taken as its components spell it, and refused as a
  symlink; `run` checks again after the build, and writes its outputs
  through the directory it checked. `butterfly build` followed a link at
  `out_dir`, removing an earlier run's outputs from its target and writing
  its own there; it now refuses one before anything runs. `..` after a
  symlink in such a path names the parent of where the link points, and is
  refused too. A link above the directory is followed when it was there
  before the build, and refused when the build put it there. `butterfly
  build` checked its directories only before its commands ran: a command
  that swapped the output directory, or a variant's, for a link sent the
  next command's outputs, and butterfly's own writes, into the link's
  target. It now runs a `clang`, `gcc` or `rustc` variant's compiler and
  linker, `dsymutil` and `llvm-profdata` in the directory it opened, with
  their outputs named relative to it, and checks its directories after every
  command: a command that leaves one replaced stops the build when it
  returns, before its next command. The coverage build's output, the
  coverage run's profile (`LLVM_PROFILE_FILE`) and a custom variant's
  `{out}` are absolute paths, so that command's own output still goes
  through the link: this is detected, not prevented. An `out_dir` that names
  a file is refused, naming it.
  `butterfly run` read the build directory by name after its check, so a
  directory swapped while `ingest` read it went into the evidence; it now
  checks again before it writes the evidence or the report, and before it
  serves them.

## [0.2.0] — unreleased

The date is filled in when `v0.2.0` is tagged. Everything below is on `main`;
nothing below is waiting on the tag.

### Ingest and the evidence database

- `butterfly ingest` reads an llvm-cov export, the linked binary, its DWARF
  and `llvm-objdump` output, and writes one self-describing `evidence.json`
  (`butterfly-evidence/1`). Every number the viewer shows is derived from that
  file, and every value is traceable to an input listed in
  `provenance.inputs` by SHA-256.
- Every evidence file names the build of butterfly that wrote it, not only
  the version: `provenance.toolCommit` is the commit the tool was built from
  and `provenance.toolDirty` whether its work tree was modified at the time,
  captured when the `ingest` crate is compiled (#117). A build that is not
  from a checkout records `unknown`, or the id given in
  `BUTTERFLY_BUILD_COMMIT`; it never guesses. The report, the viewer's
  Provenance panel and `butterfly --version` show the same words, and the
  release workflow refuses a binary whose answer is not the tagged commit on
  a clean tree. Evidence written before the field existed still loads and
  reads `commit not recorded`. An additive field: the schema string stays
  `butterfly-evidence/1`, and by `docs/qualification/versioning.md` the
  change is a minor bump, which `0.2.0` already is.
- GCC coverage via `gcov`, without inventing the fields GCC does not record
  (#70, issue #45).
- Requirement text read into a sidecar from YAML (#58), and from CSV and
  Markdown, chosen by the file's extension (#110).
- `.su` stack-usage files from `-fstack-usage` (#20).
- Per-test coverage: one export per test, so evidence can say which test
  exercised what, with attribution rules that refuse to guess (#47, issue
  #41).
- Execution traces (QEMU `-d in_asm,exec,nochain`, execlog CSV, or one
  address per line) for measured — not projected — object coverage.
- Resource limits on untrusted artifacts and on evidence loading (#31, issue
  #5). Five file reads outside `ingest` that skipped them — the evidence
  `tags` and `claims` read, the `claims` requirements sidecar, the `build`
  config, the requirement documents `serve` re-hashes, and the sources
  `/api/freshness` re-hashes — now go through the same bounded readers
  (#240, issue #231). Helper programs (`git`, `llvm-objdump`, `llvm-cov`,
  `ctags`, `rustc`) now run under one policy: resolved absolute path, a
  cleared environment, a deadline, per-stream output ceilings, a process-wide
  concurrency bound, and no silent fallback from a configured tool to another
  copy (issue #246).
- Evidence is now a function of its inputs alone. Iteration order that
  depended on the process's `HashMap` seed leaked into the output, so two
  ingests of the same build could differ; that is fixed and tested (#222,
  issue #215).

### Object code, DWARF and disassembly

- ELF and Mach-O. Mach-O `LC_MAIN` `entryoff` is normalised to a virtual
  address (#29, issue #8); chained fixups and `__DATA_CONST` are decoded;
  stub call targets are named by a two-pass `objdump`.
- Same-named local symbols in different compilation units are told apart by
  their DWARF compilation unit (#37, issue #36).
- Instruction origins — prologue, epilogue, stack protector, runtime check,
  line 0, no line, padding, inlined — with per-function and overall
  compiler-generated counts.
- Inlined subroutines from DWARF, including folded ones; folded-call detection
  for project functions and for library builtins.
- Line attribution fixed where a DWARF sequence terminator shared an address
  with a real row and hid it.
- Variable access read from DWARF and the disassembly, never from the source
  text (#80, issue #52), extended to a variable's declaration and every line
  the object code touches it on, in static instruction order (#109, issue
  #53). x86-64 global reads and writes are tracked through a materialised
  address (#16).
- Indirect call sites with static candidates (address-taken functions and
  tables that are read) and trace-resolved targets.
- Object-level dead-code candidates from address-taken analysis, the call
  graph and unreachable blocks.
- A block ending in a call to a function that does not return is no longer
  given a fall-through edge. The rule is the callee's own `DW_AT_noreturn` —
  C/C++ `_Noreturn` and `[[noreturn]]`, and any Rust `fn` returning an
  uninhabited type — read at the callee's `DW_AT_low_pc`; no symbol name is
  read as a statement about behaviour. The block records the rule, the callee
  and the call site, and the viewer shows it as *does not return*. In
  `examples/rust-qemu` this removes three edges — the fall-throughs out of
  `rustc`'s bounds-check and overflow panics — and no summary figure moves
  with them: an object branch outcome was only ever counted out of a
  two-successor block, so 27 of 42 is unchanged (issue #210).

### Coverage analysis

- MC/DC from clang's `-fcoverage-mcdc`, with the independence pairs stated in
  words — what MC/DC proved and what it did not (#40). Each pair is named by
  the tests that produced it (#84, issue #48).
- Branch-outcome coverage measured from trace transitions, and
  branch-outcome inference for blocks reachable only through a never-taken
  outcome.
- A line is drawn as partly covered when a statement on it never ran (#76,
  issue #74).
- CAST-12 sample-adequacy view; source-construct inventory and a
  source-to-object review record.
- Coverage records of the same source function are merged, and a function with
  no object code says why.

### Requirements and traceability

- Requirement tags per instruction, per line and per function, with the tag
  patterns configurable per project (`butterfly.toml`).
- A requirements universe (`ingest --requirements`) so that a requirement no
  code is tagged with is *knowable* rather than merely absent (issue #42).
- Requirements × tests matrix for DO-178C A-7 objectives 3 and 4 (#51).
- `butterfly claims`: the requirements document's claims checked against the
  measurement (#59, issue #57).
- Requirement statements in the source pane (#60), in the report (#62), and a
  requirements viewer (#68).
- Requirements-based test verdicts from Monarch, a separately qualified
  DO-178C test harness for Rust ([#16](https://github.com/Aravindargutus/butterfly/issues/16)). `butterfly ingest --monarch-results`
  reads its results file (`monarch-result/1`) whole or refuses it: an unknown
  schema, a record out of place, an unknown status, a run without its
  summary, counts that disagree, or a cited identifier missing from the
  listing its declared requirements, test-case or couplings file promises are
  errors naming the file and line. The
  verdicts are kept in a new optional `testResults` section, checked on every
  load, and the file is recorded in `provenance.inputs` (role
  `monarch-results`). The requirements matrix gains per-requirement verdicts
  and three lists (no passing test, a failing test, tested but tagged nowhere);
  the report gains a "Requirements-based test results (Monarch)" section,
  present only when the evidence carries results; the viewer's requirement
  panel shows the tests citing a requirement and their statuses. Butterfly
  shares no code with Monarch and does not judge tests: every verdict is
  attributed to the Monarch run by the results file's digest. An additive
  field; evidence without it loads as before.
- Monarch results are bound to the analysed build ([#17](https://github.com/Aravindargutus/butterfly/issues/17)): ingest records
  whether Monarch's executable or target image is an object Butterfly
  analysed (by SHA-256) and whether Monarch's commit is Butterfly's source
  revision, each `matches`, `differs` or `unknown` with the reason, and
  results not bound to the build are a provenance caveat; every load
  checks the stored binding against the evidence. The report and the viewer
  say plainly when results are not shown to belong to the build. `check`
  gains `--require-test-results`, `--max-requirements-without-passing-test`
  and `--max-failed-requirements`; without Monarch results each is a breach.
- Monarch phase 3 ([#18](https://github.com/Aravindargutus/butterfly/issues/18)), from results bound to the build only: `impact`
  discharges a `retest-requirement` obligation when the run executed every
  registered test and every Monarch test citing the requirement passed, and
  lists it under `discharged` with the tests and the run's digest, out of the
  open counts (a filtered run discharges nothing: a test it skipped may also
  verify the requirement); `claims` checks the document's test claims against
  Monarch's verdicts (`test-not-in-run`, `test-does-not-cite`,
  `test-did-not-pass`, `cited-not-claimed`), and reports claims on an unbound
  run, and `file::id` claims whose file is not the one Monarch recorded, as
  not checked.
- Trace data, T1: `butterfly trace check` reads a project's own YAML
  records -- system, high-level and low-level requirements, test cases and
  test procedures -- checks every record and link, and gives each DO-178C
  trace obligation exactly one outcome (satisfied, declared, gap, not
  checked, not applicable) under the `development` or `release` profile
  and the software level the project states. Exit 3 for CI, `--json` for
  machines. An add-on in its own crate (`crates/trace`): active only with
  a `[trace]` section in `butterfly.toml`, it writes nothing, and no other
  command reads anything it produces. Obligations that need evidence or
  test results are reported as not checked until T2 binds them.
- Trace data, T2: the obligations that need evidence and test results are
  decided.
  - **Code.** `trace check --evidence` resolves each record's
    `path::symbol` claims exactly against the evidence's functions, reads
    role-labelled tags (`@satisfies`, `@verifies`) from the comments of the
    source the evidence embeds, and decides `O-LLR-CODE` and `O-CODE-REQ`
    under `code_link = either | both`. A tag counts only where every way
    the file may have been compiled (C, C++ and Rust, in each dialect the
    text can tell apart) reads it as a comment; one only some readings find
    is reported (`TR-K-08`) and credits nothing.
  - **Results.** `O-TC-RUN` and `O-TP-RUN` are decided from runs bound to
    the analysed build by executable digest and Git commit: Monarch results
    in the evidence, JUnit XML with a run manifest (`butterfly-run/1`), and
    `butterfly-results/1` JSON Lines. Every attempt is read under
    `retries = all | last`: under `all` a pass counts only where every
    attempt passed and every attempt is reported. A JUnit report whose
    suite says more of its tests failed or were skipped than its test
    cases show gives no pass to a test case that states nothing of its
    outcome. A result for another version of its case or
    procedure is stale (`TR-C-02`); a failure stays failed whatever
    explains it, and a waiver declares it only under a profile that sets
    `accept_waivers`. A test that ran and no procedure names is `TR-U-04`.
    A result input that is not there yet is evidence not yet supplied: a
    warning under `development`, an error under `release`.
    `butterfly trace digests` prints the versions a run records. JUnit XML
    is read with `roxmltree`, the one dependency this adds, after a check
    that refuses the shapes that reader is slow on.
  - **The sidecar.** `trace build` records the check in `trace.json`
    (`butterfly-trace/1`), bound by digest to the evidence, the effective
    configuration, every record file, the waiver register, every result
    input and run manifest, and an implicit procedure's script. Every use
    re-checks all of them and runs the check again, so a stale or
    hand-edited sidecar is refused. `trace export` writes the trace data
    of a current sidecar as CSV, JSON or HTML, and `check --trace` gates
    on one.
- Trace data, T3: the trace in the viewer. `serve --trace trace.json`
  (with `--trace-config`, `--trace-profile` and, for several evidence
  files, `--trace-variant`) adds a Trace button and a read-only page at
  `#/trace`, from a sidecar checked current at most every few seconds; a
  stale one shows only its reasons. *From the requirements* is a matrix,
  one row per requirement under its parent: what it traces up to and is
  developed into, its cases, procedures, results and outcome, and the
  functions that implement no requirement (`TR-U-03`). *From the code*
  lists the functions by file with their requirements, and for one shows
  its source, its chain to the system level, each case, procedure,
  execution and result, and per requirement how many of the lines the
  trace links it to each test's own coverage reached, only where that
  coverage is the execution's (a Monarch run's own profiles, or an export
  under a test name one adapter alone runs). The page decides nothing: every
  number and outcome is the check's, joined by `butterfly_trace::view`.
- Monarch phase 4 (#20): `ingest --monarch-profiles DIR` turns a Monarch
  run's per-test profiles (`--coverage-profiles`, Monarch TOR §28) into the
  coverage. Butterfly merges every collected, exited profile into the
  aggregate and exports each eligible (also fork-free) test's profile on its
  own as a test run named by the Monarch identity, with the
  operator-chosen `llvm-profdata` and `llvm-cov` recorded in provenance with
  their SHA-256 (`ExternalTool.sha256`). A profile is used
  only as its own test's file, read once and checked against its digest;
  one not used keeps its reason. A coverage run binds to the coverage
  binary. The report gains where the coverage came from and the profiles not
  attributed; the matrix and the viewer show each Monarch test's verdict and
  reach.
  `claims` lists a claimed Monarch test with no attributed coverage as
  not checked for reach (`test-reach-not-checked`) when other tests have
  per-test coverage, and the aggregate merge reads its profiles from a list
  file, so a large run is not bounded by the argument limit (review of
  7515f80).

- A requirement tag above a C function whose opening brace is on a line of
  its own (Allman style) is found. The header scan started at the brace,
  where the coverage region starts, and stopped at the signature, so the
  requirement read as NO CODE with nothing said; it now skips back over the
  declaration first (#12).

- Two placements of a requirement tag in a C function are read as written
  (#13). A tag at the end of the signature line (`int f(...) {   /* @satisfies
  X */`) was read by neither the header scan nor the line-level one, and the
  requirement read as NO CODE; it is now the function's, as is a tag on an
  Allman declaration or between the signature and its brace. A tag on a
  comment line of its own inside the body claimed that line, 0 of 0 lines,
  which no test could verify; it is now the next source line's, when that
  line holds instrumented code and is not a preprocessor line or a closing
  brace. Lines are judged with their comments taken out, so a trailing
  comment no longer hides the `;` or `}` that ends the line above an Allman
  declaration.

### Baselines and change impact

- `butterfly baseline` freezes an analysis baseline (DO-178C 4.4.2.c). An
  ingest given `--baseline <file>` compares against it and marks the affected
  reviews stale. A `butterfly-baseline.json` placed in the build directory is
  discovered and compared the same way (#238, fixed by #241); an ingest with
  neither emits `baseline: null`. The baseline
  fingerprints the actual object code (#18) — which is why
  `butterfly-baseline` is at schema `/2` and a `/1` baseline is rejected with
  an instruction rather than silently compared.
- `butterfly changes` attributes function changes by git ancestry, not author
  timestamps (#17).
- `butterfly impact`: what to test next, ranked by what one test would close
  (#50, issue #44).

### Gates, reports and the CLI

- `butterfly check`: fails a build on a coverage breach or a regression
  against a baseline (#49, issue #43). A passing run now says what it
  checked, and `--no-resolutions` means what it says (#228, issue #213).
- `butterfly run`: run the project's build script, check it with `doctor`,
  ingest, report and serve — one command, saying what it did at each step
  (#79).
- `butterfly doctor`: check a build directory before trusting it, for clang
  and for GCC (#71).
- `butterfly build`: exploratory multi-variant builds (clang/gcc/rustc/custom)
  with a Compare page, stamped "exploratory" — not certification evidence.
- `butterfly summary`, `butterfly tags`, `butterfly requirements`,
  `butterfly serve`.
- A self-contained HTML report (`butterfly report`, `/api/report`, and a
  button in the viewer). Its sections are numbered by position, so a missing
  one is visible (#202, issue #156).
- `llvm-profdata` and `llvm-cov` are paired with the clang that wrote the
  profile, rather than whatever is first on `PATH` (#54).

### Viewer

- Ten per-function tabs — Flow, Calls, Object, Gaps, MC/DC, Stack, Data,
  Variables, Changes, Requirements (`ui/app.js:852`) — beside an overview
  dashboard, a file view and a variant Compare page.
- Control-flow graph with a Sugiyama-style layout, orthogonal routed edges,
  machine-condition edge labels and a coverage overlay (none / projected /
  measured). The footer now names the overlay that is on instead of saying
  "Projected" in every mode (#211, issue #209).
- Call graph that grows outward on demand instead of one hop at a time (#101,
  issue #100).
- File view: sticky function headers, a minimap heat strip, an
  instruction-density gutter, a fold mode, a requirement lens and a file
  dashboard (risk table, coupling, dead code, baseline marks).
- Source ↔ graph highlighting is bidirectional (#39); the numbers navigate and
  explain themselves (#35).
- Gap resolutions: recorded in a sidecar, validated against the evidence they
  claim to resolve (#83, issue #66).
- Gates answered in the viewer — "does this pass?" (#77, issue #75).
- Optional "go to definition" index from Universal Ctags.
- The Stack tab's standing note no longer claims interrupt frames are
  accounted for — nothing in the stack model detects one — and now names
  dynamic frames (`alloca` / VLA), which it does detect. Interrupts and
  alternate stacks are stated to be outside the figure. The categories the
  note names are checked against the reasons `crates/ingest/src/stack.rs` can
  actually report (issue #234).
- Fixes: a leaked window-listener pair on every graph redraw (#85, issue #72);
  five review defects BF-QA-01..05 (#68); a `glob()` shadowing that blanked
  files carrying global data references; a panic in the config header
  lookback (#87, issue #86); the tab segment in the URL is validated.

### Security and robustness

Most of this landed as a hardening pass against issues #1–#11 and a later one
against #65/#67.

- Source reads are bounded to `--source-root`, with
  `--allow-external-source` as the explicit opt-out (#21, issue #1).
- The resolutions sidecar is replaced atomically and never through a symlink
  (#22, issue #2); updates are serialised with their write (#23, issue #4); a
  sidecar that cannot be read fails closed rather than being treated as empty
  (#19); multi-variant resolution filenames can no longer collide (#27, issue
  #6).
- `butterfly serve` is read-only by default off loopback and requires a bearer
  token otherwise (#24, issue #3). The token is kept out of URLs, out of
  `argv` and off plain-HTTP listeners unless the operator says otherwise
  (#106, issue #65). The expensive routes are bounded by a semaphore and
  timeouts (#107, issue #67).
- `SourceFile.functionIds` and the positional ID invariants are validated on
  load (#26, issue #11).
- Freshness is marked stale when analysed sources are missing or unreadable
  (#30, issue #10).
- Build adapters are held to what they declare (issue #245): `ingest`
  refuses a build whose `build-info.txt` declares `-g` with no line table in
  the image, has no effective `-g`, or declares `-fstack-usage` with an
  analysed function left without a `.su` record. The shell examples share
  `examples/adapter.sh` (per-unit compiles, collision-checked `.su`
  collection, mandatory `dsymutil`, compiler path and target recorded);
  CMake and Make stop on a missing or colliding `.su`; the Bazel rule
  enforces `-c dbg`, `--define llvm_bin`, `--spawn_strategy=local` and
  `--strip=never` and reads its compiler and flags from the C++ toolchain.
  This fixed `c-per-test`, `c-header-inline` and `c-unprofiled-static`,
  whose single-command builds had let one `.su` overwrite the others.
- Filesystem authority (issue #248): a hard-linked source is refused by
  `ingest` like one outside `--source-root`; the viewer's freshness check
  reads sources only under its own `--source-root` and runs `git` only in
  `--repo`, never where the evidence points; and every output (evidence,
  change cache, report, baseline) is replaced atomically through one
  directory descriptor, never written through a symlink.

### Performance

- Evidence is served from one shared buffer instead of a copy per request
  (#104, issue #73).
- `validate`'s error messages are built only when validation fails (#97).
- A benchmark harness, so scaling is measured rather than guessed (#96).

### Examples and build-system integration

- Worked examples in C, C++ and Rust, including multi-file libraries,
  header-inline duplicates in C and C++, a per-test example, and a call-graph
  example with depth, recursion, mutual recursion and indirect and external
  calls.
- A GCC example driving the `gcov` path.
- `examples/rust-qemu`: a bare-metal AArch64 image run under QEMU with its
  trace ingested — the only example in the tree that exercises `ingest
  --trace` on a real trace (#208, issue #164). It is declared local-only:
  hosted CI does not build it, and `scripts/ci-local.sh` reports a named skip
  where the host cannot.
- CMake, make and Bazel integration shown end to end (#33, issue #32).
- A build template the project owns, and the reason butterfly will not run it
  for you (#78).
- `run-all.sh`: every example built, ingested, reported and served at once
  (#81).
- Every example README now carries a `butterfly:numbers` block — functions,
  source files, lines, branch outcomes — and
  `crates/ingest/tests/example_numbers.rs` ingests each example and compares
  the block with the evidence, so a figure cannot drift in the prose, in the
  test or in the tool without a failure that names which moved. Gap totals
  are pinned in one table in that file rather than in eleven READMEs, since
  they move whenever gap classification improves. Instruction counts are not
  asserted at all: they are the host toolchain's figure, and a README that
  prints one has to say so. `examples/cpp-lib` said 479 instructions at
  `-O0` where the build produces 554, and its gap total had drifted too
  (issue #158).

### Project infrastructure

- `scripts/ci-local.sh`: every job in `ci.yml`, step for step, on one host
  (#28). It keeps the log of anything that failed and summarises why a test
  failed (#102, issue #98). It reports skips by name rather than passing
  silently.
- `support/matrix.toml`: one checked file stating what butterfly supports,
  one row per construct, toolchain and architecture. A claim with no example,
  or whose evidence has moved, fails the build (#207, issue #151). At this
  release it carries 90 rows: 21 `supported`, 41 `caveats`, 28
  `not-supported`.
- `docs/showcase/`: a generated page built from a captured run rather than
  written by hand, with the generator and the capture both in the tree, and a
  workflow that rebuilds the page from the committed capture and requires it
  to be byte-identical (#212, issue #154).
- Real-browser regression checks under Playwright, run from the repository
  instead of one laptop (#95, issue #69), sweeping every tab including
  Variables against real evidence (#205).
- rustfmt and Clippy enforced across the workspace with `-D warnings` (#25,
  issue #15).
- Every GitHub Action pinned to a reviewed commit SHA (#82, issue #64);
  `actions/checkout` and `actions/upload-artifact` bumped to 7.0.1 (#90,
  #149).
- CI Actions consumption cut by about 90% per pull request (#63), then again:
  the macOS leg dropped, prose-only changes skipped, superseded runs cancelled
  (#147). `cargo audit` moved to its own workflow so it is never cancelled.
- Test isolation fixes: HTTP test servers choose their own port and say why a
  request failed (#94, #105, issues #91 and #99); the GCC fixture is built
  only where something reads it (#103, issue #92); preflight gets a directory
  per caller rather than per process (#226, issue #148).

### Documentation and qualification

- A DO-330 assessment: where butterfly stands, which TQL applies, and what
  qualification would take (#111). It is what asked for this release's work.
- Version rules written down — this release (#120, step 1):
  `docs/qualification/versioning.md`.
- Keyboard shortcuts documented in all three places `viewerKeydown` is
  described (#203, issue #157); `examples/cpp-header-inline` explained with
  the numbers it produces (#204, issue #159).
- Corrections. Three false statements on the showcase page and a rendering
  leak (#220, issue #219), three more confirmed false statements and their
  copies elsewhere (#225, issue #221), and a plain statement that C++ and Rust
  are not checked by CI (#223). These were documentation claiming more than
  the code does; they are listed because the pattern matters more than any one
  of them.

### Known limits at this release

Stated so the entry above is not read as more than it is. The full list, with
its evidence, is `support/matrix.toml`.

- Of 90 surveyed capabilities, 21 are `supported` (worked example plus a test
  that reads it), 41 carry written caveats, and 28 are `not-supported`.
- MC/DC is supported for C. For C++ it carries caveats; **for Rust it is
  `not-supported`** (`rust.mcdc`). Rust generics, `dyn` dispatch and
  `macro_rules!` are `not-supported` too.
- Hosted CI runs Linux only. C++ and Rust are not checked by CI (#223), and
  neither is the QEMU measured-coverage example — both are verified by
  `scripts/ci-local.sh` on a developer host.
- Object coverage is *projected* from source coverage unless `ingest --trace`
  is given a real trace. Where it is projected the evidence carries no
  `measured` block, and the viewer's coverage overlay names which of the two
  it is showing (#211).
- `provenance.toolDirty` is decided when cargo runs the `ingest` build
  script, which it does on a commit, checkout, add or `git status` and on any
  change under `crates/`, `ui/`, `Cargo.toml` or `Cargo.lock`. A change
  outside those paths does not go into the binary and is not watched, so a
  developer's own build can say `clean tree` while, say, a script differs. A
  release is built from a fresh checkout and checked, so a released binary's
  answer is exact.
- butterfly is **not qualified** under DO-330 and this release does not change
  that. See `docs/qualification/DO-330-assessment.md`.

### Changed in this release

- Workspace version `0.1.0` → `0.2.0`. `butterfly --version` and
  `provenance.toolVersion` in newly written evidence change with it, and
  `--version` now adds the commit and tree state after the version (#117).
Two committed artifacts were generated by the old binary and said
`butterfly 0.1.0`. One has since been recaptured; the other is left alone
deliberately, and is named rather than left to be found:

- `docs/showcase/capture.json`, and `docs/showcase/index.html` built from it,
  **now say `0.2.0`** — the recapture #234 needed for `v07-stack.jpg` was the
  next capture this entry was waiting for. Three provenance-bearing
  screenshots moved with the version, and the page's commit line now names a
  clean tree rather than one with an uncommitted change in it.
- `examples/build-systems/bazel/report.html`, a sample report committed for
  the Bazel integration example (against `.gitignore:27`, which ignores
  `report.html`). Its provenance line and footer say "Generated by butterfly
  0.1.0". Nothing reads, tests or regenerates it — no test, no workflow, not
  even the example's own README — so nothing breaks; it is simply stale, and
  will be until someone re-runs the Bazel example. An artifact that no longer
  matches the tool that claims to have written it is the exact failure the
  DO-330 assessment describes, on a smaller scale.

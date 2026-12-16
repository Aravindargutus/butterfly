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

- **Ingest reads requirement tags as trace does.** One reader and one
  placement rule, in `butterfly_model::comments` and `::placement`, serve
  both. A tag is read from comments only, every way the file may have been
  compiled; it is placed among all of a file's functions at once, so a tag
  in one function's body is never its neighbour's; and a tag that counts
  for none (in compiled-out code, in an arm of a conditional group above a
  function outside that arm, on either of two functions, in a comment
  only some readings find, matched as an implements and a verifies tag at
  once) is kept in the evidence as `tagNotes`, with why, and listed by
  `ingest`. A `;` ends a declaration wherever on a line it stands, so a tag
  in a prototype written beside a definition is the prototype's, and one
  after the `;` is the definition's though its name is on the next line;
  a parenthesised group after a name that closes before the function's own
  parameter list ends a declaration as well, since a macro there
  (`END_DECL`, `DECLARE(g)`) may expand to one, and so does a macro after
  a variable or after a prototype's attribute, seen by the second type or
  parameter list that follows it; an object-like macro the file defines is
  read as what it stands for, through every arm of the conditional groups
  around its definitions and not past an `#include` or a `pop_macro` that
  may change it, a literal in it being no token (`annotate("a;b")` ends
  nothing), and before it is read as a keyword or a calling convention
  (`#define inline unrelated; int`), a `##` in it joining the words on
  its sides into one (`in ## t` is `int`); a function-like macro the file
  defines one way is read through its invocation, at its `)`, so a tag
  after `HELPERS()` defining a whole function is the next function's and a
  tag in its arguments is no function's, and one taking `...`, naming a
  parameter twice or holding `#` or `##` is read as an end; a use past
  256 macros deep, 4096
  uses or 65536 tokens within it is read as an end, never as a name; and
  any other name
  before the function's own,
  besides its type where no keyword names one, is read as a macro that may
  end another declaration and hold its name (`int /* tag */ DECLS f`,
  `DECLS` being `x; int`), so a tag above `int WINAPI f`, `LIB_API int f`
  or `__STATIC_INLINE uint32_t f` now counts for none where the file does
  not define the macro; after an `#include`, even the apparent
  function name, a qualifier or a type keyword may hide another declaration.
  Put whole-function tags after the signature (`int f(void) /* tag */ {`).
  Both tag roles exclude arguments of known or possible macros, including
  long and chained calls and calls in a function body. A declaration tag
  cannot cross an include. Split names, numeric universal character names
  and trigraph pastes are read in dialects that support them. Explicit and deduced C++ specializations
  follow the same rule. A tag in a body whose brace a macro makes
  (`int f(int x) OPEN`) claims its line, not the whole function; a tag in a
  block that closes before a function on its line (an unused `static
  inline` function, a namespace, an `extern "C"` block) is not that
  function's; a macro whose replacement leaves a `(` open (`#define START
  DROP(`) opens a possible argument list where it is used; and where a
  word an include may define, or a `{` in a possible macro call's
  arguments, leaves it unknown whether a tag is in the body, it counts for
  none. A tag withheld so, or on no function at all, is kept in `tagNotes`
  with why, reported by trace (`TR-K-11`), and its ID still checked:
  `TR-K-05`, `TR-K-04` or `TR-L-02` in the trace, `tag-not-in-document`
  in `claims`. A tag in an arm of a
  conditional group inside a function's body is the function's only where
  its own coverage records show it compiled with the arm -- under gcov, the
  lines its unit states for it, not the extent gcov gives the function,
  and none of a line two of one unit's functions hold, neither written
  inside the other as a lambda is in its function, which gcov names for
  one by position alone -- so one text two units compile with opposite
  `#if`s credits only the copy that holds the tag, the copies of a
  header's `static` being one declaration in the trace (a Rust generic's
  instances, a `':'` in their names, staying apart), and evidence keeps
  each function's arms (`compiledArms`) and loads again where llvm-cov's
  file view shows no code on a line one copy compiled with its arm, or on
  any line of the directive opening or closing it, and the other compiled
  without it, and only there; a directive whose name runs on over a line
  splice (`#el\` `se`) is the directive it spells; and a
  comment is white space inside a directive, so `# /* c */ if 0` opens a
  group as `#if 0` does. Two placements change: a tag after the opening
  brace, on the signature line too, claims that line, not the whole
  function; and a tag after `--` is no longer read, since no language
  butterfly reads opens a comment with it (BF-TAGS-001, 002).
- **Reader 13 keeps requirement tags with their source.** Conditional arms
  and alternative brace tokens preserve line scope. A tag in a discarded
  argument or a previous definition cannot claim the following function.
  Trace checks IDs even in excluded code and headers with no function,
  keeps unplaced citations visible and distinguishes comments on the same
  line by byte column. Re-ingest older evidence and rebuild its trace.
- **`@verifies` is a verifies tag in the evidence too.** It moves from
  `[requirements] patterns` to its own `[requirements] verifies` list, is
  recorded as `verifies` / `lineVerifies`, and is never counted as code
  implementing a requirement; an implements pattern that matches
  `@verifies X-1` is refused, and a tag an implements pattern and a
  verifies pattern both match counts as a verifies tag only, noted with
  both patterns (`TR-K-10` in the trace). Update a `butterfly.toml` that
  lists it under `patterns`. Evidence now names the reader that read its
  tags (`tagReader`, 13); for evidence that names none, or an earlier
  reader, the viewer, the report and the summary say its tags may be
  misplaced or their roles not kept, even when the file contains only
  verification citations. `claims` reports what rests on
  them as not checked, `tags-from-older-ingest`, until it is ingested
  again; for a reader newer than the butterfly reading it,
  `tags-from-newer-ingest` (BF-TAGS-003).
- **`butterfly claims` resolves a path to one file.** An absolute path
  names only the file recorded at exactly that path, and a shorter path
  that ends two files' paths is `code-ambiguous`, naming both; a relative
  path longer than the one the coverage recorded names another file under
  the source root, and is `code-not-found`; two recorded paths that start
  apart (`/w/a.c`, `w/a.c`) are two files. A `\` separates directories
  only where the host that ran ingest reads a path so, which the evidence
  now records (`pathSyntax`): ingest opened every analysed file there.
  Elsewhere than Windows it is part of a file's name, and a leading `C:` a
  directory's; no recorded path decides it. In evidence that does not
  record it, a claim whose two readings name different code is
  `code-path-unclear`, not checked. A space at either end of a file's
  name, beside the `::` too, is part of it, in `claims` and the trace
  alike, and a CSV `code` cell keeps it inside quotes; white space a cell
  does not settle (beside the list separator, or at the edge of a cell
  without quotes) is refused when the document is read. A test
  reaches a requirement only through the claiming function's own code: a
  line it shares with a function the test entered instead is no reach, and
  one both ran on is `test-reach-unclear`, not checked (BF-TAGS-004).
- The evidence schema is `butterfly-evidence/2`; `/1` files are still read.
- serde_json is 1.0.157: `cargo audit` fails on 1.0.151 since
  RUSTSEC-2026-0649 and RUSTSEC-2026-0650 were published (2026-12-06).

### Fixed

- **A requirement tag credits only the code it was written for** (the tag
  audit of `fa161ed`). Ingest took tags from strings, raw strings and a
  macro's string, and a prefix from an ID cut by a line splice; tagged both
  functions on one line, or both overloads; promoted a tag after a
  statement on the opening line to the whole function, and attached one
  after a closing brace to the function before it; carried a tag in `#if 0`
  or a dead `#else` arm to the live function below; and read `@verifies` as
  an implementation. Trace, and ingest, lost the header of an Allman or a
  multi-line definition depending on where the compiler starts it, and a
  first-line header behind a UTF-8 byte-order mark. A tag in an arm of a
  conditional group that shows no compiled code is now `TR-K-09` in the
  trace, a note in the evidence, and credits nothing. A misspelt
  `[requirements] scope` is refused; `body` and `both` are said in a caveat
  and in `claims`. `butterfly claims` agreed with an absolute path naming
  another file, with a short path matching two, and with a test whose only
  hit was a neighbour's on a shared line. The re-review of `2a0027f` found
  four more: a tag in a prototype written beside a definition credited the
  definition; a comment inside a directive (`# /* c */ if 0`) hid its
  group; an implements pattern that took the ID of `@verifies LLR-1`
  credited it as an implementation; and `src\sensor.c`, a file of its own
  outside Windows, matched `src/sensor.c`. `examples/c-tags` is each case,
  compiled, and `crates/cli/tests/tag_audit.rs` holds ingest and `claims`
  to it.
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

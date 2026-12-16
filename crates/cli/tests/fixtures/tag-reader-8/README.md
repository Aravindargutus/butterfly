# Saved reader-8 evidence

Each directory holds what `butterfly ingest` wrote at b2f48a8 (tag reader 8)
for its `src/sensor.c`, compiled by Homebrew clang 23.1.7 with coverage and run
once: `coverage.json` is that run's `llvm-cov export`. Both are the tag review
of b2f48a8's P1 cases, and in both reader 8 credited the tag to `innocent`,
which the preprocessor gives to the declaration `unrelated` before it:

- `include/`: the file defines the keyword `inline` as nothing, then includes
  `decl_attr.h`, which redefines it as `unrelated; int`; reader 8 kept the
  file's definition, and read `inline` as the keyword after the include;
- `paste/`: `SPEC` is `unsigned ## long`, which the compiler pastes into
  `unsignedlong`, defined as `int unrelated; int`; reader 8 read the two
  words apart, as type keywords.

`@ROOT@` stands for the directory the files were in, and `fixture` for the host;
the test puts its own directory in place of `@ROOT@`. Only `src/sensor.c` is in
the evidence: `include/src/decl_attr.h` is the header it was compiled with.
`crates/cli/tests/tag_audit.rs` checks that each saved false credit agrees with
nothing in claims and is flagged in the report, that trace reading the same
evidence credits no function, and that ingest run again gives the tag to none.

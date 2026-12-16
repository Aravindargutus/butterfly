# Saved reader-7 evidence

Each directory holds what `butterfly ingest` wrote at f297895 (tag reader 7)
for its `src/sensor.c`, compiled by Homebrew clang 23.1.7 with coverage and run
once: `coverage.json` is that run's `llvm-cov export`. Both are the tag review
of f297895's P1 cases, and in both reader 7 credited the tag to `innocent`,
which the preprocessor gives to the declaration `unrelated` before it:

- `inline/`: the file defines the keyword `inline` as `unrelated; int`, and
  reader 7 read it as the keyword;
- `depth/`: the tag stands before `TYPE0`, the first of 18 macros each the next,
  the last `int unrelated; int`, and reader 7 read the use past 16 macros deep
  as a name, which passed for the function's type.

`@ROOT@` stands for the directory the files were in, and `fixture` for the host;
the test puts its own directory in place of `@ROOT@`.
`crates/cli/tests/tag_audit.rs` checks that each saved false credit agrees with
nothing in claims and is flagged in the report, that trace reading the same
evidence credits no function, and that ingest run again gives the tag to none.

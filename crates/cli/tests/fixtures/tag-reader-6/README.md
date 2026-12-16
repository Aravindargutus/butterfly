# Saved reader-6 evidence

`reader-6-evidence.json` is what `butterfly ingest` wrote at 5c91c6e (tag reader 6) for
`src/sensor.c`, compiled by Homebrew clang 23.1.7 with coverage and run once:
`coverage.json` is that run's `llvm-cov export`. Reader 6 kept the file's own
empty `#define API` across the `#include` that redefines it, and credited the
tag before `API` to `innocent`, which the preprocessor gives to `unrelated`.

`@ROOT@` stands for the directory the files were in; the test puts its own in
its place. `crates/cli/tests/tag_audit.rs` checks that this saved false credit
agrees with nothing, and that ingest run again gives the tag to no function.

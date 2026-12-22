<!--
SPDX-License-Identifier: MIT OR Apache-2.0
Copyright (c) 2026 Dhakshnamoorthy Durgaraj
-->

# sensor: each test's reach, bound to its own execution

Two CTest tests of one executable, each reaching a different tagged line of
`process_reading`:

| Test | Argument | LLR-SENSOR-01 (line 11, safe state) | LLR-SENSOR-02 (line 13, active) |
|---|---|---|---|
| accepts_valid_reading | nominal | not reached | reached |
| rejects_invalid_reading | fault | reached | not reached |

`requirements.yaml`, `cases.yaml` and `procedures.yaml` are the trace
records; `butterfly.toml` reads the results `butterfly collect` writes to
`out/`. `claims/before.yaml` says accepts_valid_reading verifies both
requirements, which is wrong; `claims/after.yaml` corrects it.

Commit the project first: the results record the source revision, and the
trace binds them only to evidence of the same, unmodified commit.

```sh
cmake -S . -B build -DCMAKE_C_COMPILER=clang \
      -DCMAKE_C_FLAGS="-fprofile-instr-generate -fcoverage-mapping -O0 -g"
cmake --build build
butterfly collect --build build --out out --config butterfly.toml
butterfly ingest --run out --config butterfly.toml -o evidence.json
butterfly trace check --evidence evidence.json      # 18 satisfied, 4 gaps: exit 3
butterfly requirements claims/before.yaml -o before.json
butterfly claims evidence.json --requirements before.json   # exit 3
butterfly requirements claims/after.yaml -o after.json
butterfly claims evidence.json --requirements after.json    # exit 0
butterfly serve evidence.json
```

On macOS add `-DCMAKE_OSX_SYSROOT=$(xcrun --show-sdk-path)`, and use an LLVM
clang (Homebrew's `llvm`), passing its `bin` folder as `--llvm-bin`; a run
built by Apple clang, or by a compiler `collect` cannot run to identify
(the one `CMAKE_C_COMPILER` names), is diagnostic and credits nothing. The run keeps the
executable's debug information in `out/symbols/`: the `.dSYM` beside the
executable when it is this build's, otherwise one `dsymutil` writes into the
run; nothing is written in the build folder. To collect again, give a new
`--out`, or move `out` away yourself: `collect` never replaces a folder.

Change `src/controller.c` after collecting, or commit a change, and the run
is diagnostic: `ingest --run` shows its coverage, says why, and credits no
test, so neither claims document agrees or disagrees. So is a run of an
executable built before such a change and not rebuilt, even collected from
the new commit: the MD5 of each source that its debug information records
is not the new file's. A unit the debug information leaves out, or DWARF 4,
which records no checksum, proves nothing either. Rebuild and collect
again, and the claims follow the new lines.

The four gaps are the fixture's on purpose: LLR-SENSOR-01 has no normal-range
case, LLR-SENSOR-02 no robustness case, and `main` and `enter_safe_state`
implement no requirement.

Exchange `out/executions/e1/coverage.json` and `e2/coverage.json`, or the
two profiles, and `ingest --run` exits 3 naming the broken link, and writes
nothing; so does `--object` naming another build's executable. Give the same exports with `--tests` and no test is credited with
any reach. `crates/cli/tests/collect_sensor.rs` runs all of this.

## Licence

Like the rest of the repository, these files are licensed under MIT OR
Apache-2.0, Copyright (c) 2026 Dhakshnamoorthy Durgaraj. `CMakeLists.txt`,
`driver.c`, `src/controller.c` and the three record files carry no SPDX
header on purpose: they keep the bytes of the fixture the setup plan's
verification was written against, so the lines it cites (11 and 13) and the
records' digests stay the same.

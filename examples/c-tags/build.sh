#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (c) 2026 Dhakshnamoorthy Durgaraj
#
# The tag audit's cases, compiled: one instrumented binary run once per test
# (as examples/c-per-test), its per-test exports and their aggregate; and the
# same source built again with LIMIT defined, so one #ifdef is seen both
# compiled out and compiled in. crates/cli/tests/tag_audit.rs reads these.
set -eu
cd "$(dirname "$0")"
CC="${CC:-clang}"
LLVM_FROM="$CC"
. ../adapter.sh
. ../llvm-env.sh
begin_output build build/prof build/tests build/gen build/limit-on
COMMON="-std=c11 -Wall -Wextra -g -Iinc"
TESTS="t_called t_decoy t_sensor_normal t_all"

# 9: a byte-order mark, CRLF line ends and no final newline -- written here,
# where no checkout or editor can normalise them away. The tag is on the
# 30th line above the function, the last the header search reads; far.c's
# is on the 31st, one past it.
{
  printf '\357\273\277/* @satisfies LLR-BOM */\r\n'
  i=2; while [ "$i" -le 30 ]; do printf '/* %d */\r\n' "$i"; i=$((i + 1)); done
  printf 'int bom_fn(void) { return 9; }'
} > build/gen/bom.c
{
  printf '/* @satisfies LLR-FAR */\n'
  i=2; while [ "$i" -le 31 ]; do printf '/* %d */\n' "$i"; i=$((i + 1)); done
  printf 'int far_fn(void) { return 10; }\n'
} > build/gen/far.c

# the re-review of 9ebce70: inc/arms.h compiled by two units, one with its
# arms in (on.c) and one without (off.c)
SRC="src/tags.c src/left/guard.c src/right/guard.c build/gen/bom.c build/gen/far.c src/arms/on.c src/arms/off.c src/tests.c"
INSTR="-O0 -fprofile-instr-generate -fcoverage-mapping"

# shellcheck disable=SC2086
"$CC" $COMMON $INSTR $SRC -o build/tests-instr
for t in $TESTS; do
  LLVM_PROFILE_FILE="build/prof/$t.profraw" ./build/tests-instr "$t" || {
    echo "test $t failed" >&2; exit 1; }
  "$LLVM_PROFDATA" merge -sparse "build/prof/$t.profraw" -o "build/prof/$t.profdata"
  "$LLVM_COV" export -format=text -instr-profile="build/prof/$t.profdata" \
      build/tests-instr > "build/tests/$t.json"
done
"$LLVM_PROFDATA" merge -sparse build/prof/*.profraw -o build/all.profdata
"$LLVM_COV" export -format=text -instr-profile=build/all.profdata build/tests-instr > build/coverage.json

# 6: the same source with LIMIT defined
# shellcheck disable=SC2086
"$CC" $COMMON $INSTR -DLIMIT $SRC -o build/limit-on/tests-instr
LLVM_PROFILE_FILE="build/limit-on/all.profraw" ./build/limit-on/tests-instr t_all
"$LLVM_PROFDATA" merge -sparse build/limit-on/all.profraw -o build/limit-on/all.profdata
"$LLVM_COV" export -format=text -instr-profile=build/limit-on/all.profdata \
    build/limit-on/tests-instr > build/limit-on/coverage.json

# shellcheck disable=SC2086
compile_each build/obj "$CC" "$COMMON -O0 -fstack-usage" $SRC
# shellcheck disable=SC2086
"$CC" $COMMON -O0 $OBJECTS -o build/app
link_debug "$CC" build/app
collect_su build/obj build

write_build_info build/build-info.txt "$CC" \
  "$COMMON $INSTR" \
  "$COMMON -O0 -fstack-usage" \
  "tests=$(echo $TESTS | tr ' ' ',')"
end_output
echo "ok: $(ls build) | tests: $(ls build/tests)"

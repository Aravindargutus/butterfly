#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Builds the object-code MC/DC milestone sample (docs/design/object-mcdc.md §11)
# and records the fixtures the omcdc tests read:
#   expected/decide.objdump   llvm-objdump of `decide`
#   expected/decide.lines     "addr line col" for each of its instructions (DWARF)
# Needs: the pinned toolchain with the aarch64-unknown-none-softfloat target,
# llvm-tools, and llvm-dwarfdump (xcrun on macOS, or on PATH).
set -eu
cd "$(dirname "$0")"
TARGET=aarch64-unknown-none-softfloat
BIN="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's/^host: //p')/bin"
DWARFDUMP="${DWARFDUMP:-$(command -v llvm-dwarfdump || echo 'xcrun llvm-dwarfdump')}"
mkdir -p build expected
rustc --edition 2021 --crate-name milestone --target "$TARGET" -g -Copt-level=0 \
      -Cpanic=abort -Clink-arg=-Tlink.ld src/main.rs -o build/milestone.elf
"$BIN/llvm-objdump" -d --no-show-raw-insn --disassemble-symbols=decide build/milestone.elf \
  | sed 's/^build\/milestone.elf/milestone.elf/' > expected/decide.objdump
: > expected/decide.lines
for a in $(awk -F: '/^ *[0-9a-f]+:/ {gsub(/ /, "", $1); print $1}' expected/decide.objdump); do
  lc=$($DWARFDUMP --lookup=0x$a build/milestone.elf | sed -n 's/.*Line info:.* line \([0-9]*\), column \([0-9]*\).*/\1 \2/p' | head -1)
  echo "$a ${lc:-0 0}" >> expected/decide.lines
done
echo "built build/milestone.elf; fixtures in expected/"

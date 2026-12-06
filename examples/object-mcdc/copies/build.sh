#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Builds the two-copy sample twice (image A: one copy exercised; image B: both)
# and the four-copy sample (images C to G, src/cold.rs), and records,
# for images A and B, the fixtures the omcdc tests read:
#   expected/<img>.objdump   llvm-objdump of `guarded`
#   expected/<img>.lines     "addr line col" for each of its instructions (DWARF)
set -eu
cd "$(dirname "$0")"
TARGET=aarch64-unknown-none-softfloat
BIN="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's/^host: //p')/bin"
DWARFDUMP="${DWARFDUMP:-$(command -v llvm-dwarfdump || echo 'xcrun llvm-dwarfdump')}"
mkdir -p build expected
# An object with no compiler debug information: rustc <name> <source> [cfg…]
obj() {
  name=$1; src=$2; shift 2
  rustc --edition 2021 --crate-name "$(basename "$src" .rs)" --crate-type lib --emit obj \
        -Ccodegen-units=1 --target "$TARGET" -Copt-level=0 -Cpanic=abort "$@" \
        "$src" -o "build/$name.o"
}
# An image: image <label> <crate> <source> [rustc arguments…]; every image
# links the entry stub.
image() {
  label=$1; crate=$2; src=$3; shift 3
  rustc --edition 2021 --crate-name "$crate" --target "$TARGET" -g -Copt-level="${OPT:-0}" \
        -Cpanic=abort -Clink-arg=-Tlink.ld -Clink-arg=build/start.o "$@" \
        "$src" -o "build/copies-$label.elf"
}
obj start src/start.rs
for img in A B; do
  cfg=""
  [ "$img" = B ] && cfg="--cfg both"
  # shellcheck disable=SC2086
  image "$img" copies src/main.rs $cfg
  # Each fixture is written to a private file and moved into place, so two
  # builds at once never interleave one, and a test reading a fixture while
  # a build runs reads a whole one, old or new (review of cb634ae).
  dump="expected/.$img.objdump.$$"
  "$BIN/llvm-objdump" -d --no-show-raw-insn --disassemble-symbols=guarded "build/copies-$img.elf" \
    | sed "s#^build/copies-$img.elf#copies-$img.elf#" > "$dump"
  tmp="expected/.$img.lines.$$"
  : > "$tmp"
  for a in $(awk -F: '/^ *[0-9a-f]+:/ {gsub(/ /, "", $1); print $1}' "$dump"); do
    lc=$($DWARFDUMP --lookup=0x$a "build/copies-$img.elf" | sed -n 's/.*Line info:.* line \([0-9]*\), column \([0-9]*\).*/\1 \2/p' | head -1)
    echo "$a ${lc:-0 0}" >> "$tmp"
  done
  mv "$dump" "expected/$img.objdump"
  mv "$tmp" "expected/$img.lines"
done
# Images C to G: the guard inlined into two functions (src/cold.rs; see its
# header for each image). The tests read the ELFs from build/.
obj cold_nodebug src/cold_nodebug.rs
image C cold src/cold.rs --cfg hot
image D cold src/cold.rs --cfg hot --cfg cold
image E cold src/cold.rs --cfg hot --cfg ramfunc
image F cold src/cold.rs --cfg hot --cfg twin
image G cold src/cold.rs --cfg hot --cfg nodebug -Clink-arg=build/cold_nodebug.o
# Images S-* and T: image C plus the assembly lowerings of src/signs.rs.
keep="-Clink-arg=--undefined=sign_hot"
obj signs src/signs.rs
image S cold src/cold.rs --cfg hot -Clink-arg=build/signs.o $keep
for v in pair call flags; do
  obj "signs-$v" src/signs.rs --cfg "$v"
  image "S-$v" cold src/cold.rs --cfg hot "-Clink-arg=build/signs-$v.o" $keep -Clink-arg=--undefined=shared_sign
done
for v in line0 col0 moved; do
  obj "signs-$v" src/signs.rs --cfg "$v"
  image "S-$v" cold src/cold.rs --cfg hot "-Clink-arg=build/signs-$v.o" $keep -Clink-arg=--undefined=sign_cold
done
obj signs-split src/signs.rs --cfg split
image S-split cold src/cold.rs --cfg hot -Clink-arg=build/signs-split.o $keep -Clink-arg=--undefined=sign_mid
# Uses of an evaluation reached by a call or a return, returns that read
# x30, and entries past a compare (review of 1d9a091).
for v in kills keeps nested_kill nested_keep; do
  obj "signs-$v" src/signs.rs --cfg "$v"
  image "S-$v" cold src/cold.rs --cfg hot "-Clink-arg=build/signs-$v.o" $keep -Clink-arg=--undefined=sign_kept
done
for v in local inside diamond table packed callee; do
  obj "signs-$v" src/signs.rs --cfg "$v"
  image "S-$v" cold src/cold.rs --cfg hot "-Clink-arg=build/signs-$v.o" $keep -Clink-arg=--no-relax -Clink-arg=--undefined=sign_reuse
done
# An absolute code pointer in the packed object also produces a real dynamic RELA in a PIE.
image S-relocated cold src/cold.rs --cfg hot -Crelocation-model=pic -Clink-arg=-pie -Clink-arg=-Bsymbolic \
    -Clink-arg=build/signs-packed.o $keep -Clink-arg=--undefined=sign_reuse
"$BIN/llvm-objcopy" --rename-section .rela.dyn=.audit_relocations build/copies-S-relocated.elf build/copies-S-renamed.elf
for v in auth authb; do
  obj "signs-$v" src/signs.rs --cfg "$v"
  image "S-$v" cold src/cold.rs --cfg hot "-Clink-arg=build/signs-$v.o" $keep -Clink-arg=--undefined=sign_auth
done
for v in caller veneer; do
  obj "signs-$v" src/signs.rs --cfg "$v"
  image "S-$v" cold src/cold.rs --cfg hot "-Clink-arg=build/signs-$v.o" $keep -Clink-arg=--undefined=sign_user
done
obj signs-skip src/signs.rs --cfg skip
image S-skip cold src/cold.rs --cfg hot -Clink-arg=build/signs-skip.o $keep -Clink-arg=--undefined=skip_in
obj signs-peek src/signs.rs --cfg peek
image S-peek cold src/cold.rs --cfg hot -Clink-arg=build/signs-peek.o $keep -Clink-arg=--undefined=peek
# Image P: compiled decisions followed by a call, and in a recursive
# function (src/plain.rs).
image P plain src/plain.rs
# Image L: decisions in loops and inlined twice in a row (src/loops.rs).
image L loops src/loops.rs
# Image M: a decision beside precompiled library code (src/libs.rs).
image M libs src/libs.rs
# Images J-*: src/entry.rs runs sign_hot through `dispatch`.
for v in front data computed known_blr runtime_blr forged_ret runtime_br volume; do
  obj "signs-$v" src/signs.rs --cfg "$v"
  cfg=""
  [ "$v" = computed ] && cfg="--cfg computed"
  # shellcheck disable=SC2086
  image "J-$v" entry src/entry.rs "-Clink-arg=build/signs-$v.o" $cfg
done
# Image H: a test harness of its own (src/harness.rs), linked at another
# address against the address of image S's sign_hot. It is loaded beside
# the unmodified image S.
sign_hot=$("$BIN/llvm-objdump" -t build/copies-S.elf | awk '$NF == "sign_hot" { print $1 }')
rustc --edition 2021 --crate-name harness --target "$TARGET" -g -Copt-level=0 -Cpanic=abort \
      -Clink-arg=-Tharness.ld -Clink-arg=build/start.o "-Clink-arg=--defsym=sign_hot=0x$sign_hot" \
      src/harness.rs -o build/copies-H.elf
# The same harness linked to run where image H does but load elsewhere.
sed 's/\.text   :/.text   : AT(0x40300000)/' harness.ld > build/harness-away.ld
rustc --edition 2021 --crate-name harness --target "$TARGET" -g -Copt-level=0 -Cpanic=abort \
      -Clink-arg=-Tbuild/harness-away.ld -Clink-arg=build/start.o "-Clink-arg=--defsym=sign_hot=0x$sign_hot" \
      src/harness.rs -o build/copies-H-away.elf
# With a second function symbol at the boundary's address; and with its
# code in no loadable range (the first range starts after .text).
harness() {
  label=$1; script=$2; shift 2
  rustc --edition 2021 --crate-name harness --target "$TARGET" -g -Copt-level=0 -Cpanic=abort \
        "-Clink-arg=-T$script" -Clink-arg=build/start.o "-Clink-arg=--defsym=sign_hot=0x$sign_hot" "$@" \
        src/harness.rs -o "build/copies-$label.elf"
}
harness H-alias harness.ld --cfg alias
harness H-label harness.ld --cfg label
harness H-selfmod harness.ld --cfg selfmod
harness H-board harness.ld --cfg board_logger -Clink-arg=--defsym=board_log_ready=0x40200000
for fold in none all; do
  harness "H-fold-$fold" harness.ld --cfg fold_progress "-Clink-arg=--icf=$fold" -Clink-arg=--undefined=monarch_test_boundary '-Clink-arg=--undefined=$monitor'
done
boundary=$("$BIN/llvm-objdump" -t build/copies-S.elf | awk '$NF == "monarch_test_boundary" { print $1 }')
harness H-fallback harness.ld --cfg flight_boundary "-Clink-arg=--defsym=flight_boundary_entry=0x$boundary"
# This campaign only reports progress in the flight image. Its real boundary
# stays linked but never runs.
image S-progress cold src/cold.rs --cfg hot --cfg progress -Clink-arg=build/signs.o $keep -Clink-arg=--undefined=report_progress
(
  sign_hot=$("$BIN/llvm-objdump" -t build/copies-S-progress.elf | awk '$NF == "sign_hot" { print $1 }')
  progress=$("$BIN/llvm-objdump" -t build/copies-S-progress.elf | awk '$NF == "report_progress" { print $1 }')
  harness H-progress harness.ld --cfg flight_boundary "-Clink-arg=--defsym=flight_boundary_entry=0x$progress"
)
sed -e 's/^SECTIONS/PHDRS { code PT_NULL; data PT_LOAD; }\nSECTIONS/' -e 's/KEEP(\*(\.text\._start)) \*(\.text \.text\.\*) }/& :code/' \
    -e 's/\*(\.rodata \.rodata\.\*) }/& :data/' harness.ld > build/harness-split.ld
harness H-split build/harness-split.ld
# Two decisions needing different captures at one address (review of 8c0fbef).
obj conflict src/conflict.rs
image K cold src/cold.rs --cfg hot -Clink-arg=build/conflict.o -Clink-arg=--undefined=conflict
# Identical .text within each campaign. Only the cold CU's file table changes.
obj file-hot src/line_files.rs --cfg hot --cfg header
for table in header dynamic late bad_row bad_decl bad_dir bad_form decl_only vendor vendor_zero vendor_decl relative rooted decl_relied decl_inert; do
  obj file-cold src/line_files.rs --cfg "$table"
  image "files-$table" harness src/harness.rs -Clink-arg=build/file-hot.o -Clink-arg=build/file-cold.o -Clink-arg=--undefined=sign_cold
  case "$table" in header|dynamic)
    image "files-$table-both" harness src/harness.rs --cfg exercise_cold -Clink-arg=build/file-hot.o -Clink-arg=build/file-cold.o ;;
  esac
done
obj signs-left src/signs.rs --cfg pkg_left
obj signs-right src/signs.rs --cfg pkg_right
image T cold src/cold.rs --cfg hot -Clink-arg=build/signs-left.o -Clink-arg=build/signs-right.o \
      -Clink-arg=--undefined=sign_left -Clink-arg=--undefined=sign_right
# The same two objects with identical code folded by the linker.
image T-icf cold src/cold.rs --cfg hot -Clink-arg=build/signs-left.o -Clink-arg=build/signs-right.o \
      -Clink-arg=--undefined=sign_left -Clink-arg=--undefined=sign_right -Clink-arg=--icf=all
# Image Z: an optimised build (src/hide.rs).
OPT=1 image Z hide src/hide.rs
echo "built build/copies-{A..H,J*,L,M,P,S*,T*,Z}.elf; fixtures in expected/"

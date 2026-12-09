#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Copyright (c) 2026 Dhakshnamoorthy Durgaraj
# Regenerates the unlinked ELF objects unlinked_elf_refused.rs reads, from the
# sources here. Needs a clang with the RISC-V, LoongArch, PowerPC and Lanai targets
# (Apple's has none of them; Homebrew's llvm or a distribution's clang has).
# The objects are committed so the suite runs on any host, with no cross
# compiler. -fdebug-compilation-dir=. keeps the build's directory out of them.
set -eu
cd "$(dirname "$0")"
CLANG=${CLANG:-clang}
cc() { out=$1; target=$2; src=$3; shift 3
  "$CLANG" --target="$target" -c -O0 -gdwarf-5 -fdebug-compilation-dir=. "$@" "$src" -o "$out"
}
cc x86_64.o x86_64-linux-gnu a.c
cc x86_64-sections.o x86_64-linux-gnu a.c -ffunction-sections
cc aarch64-inline.o aarch64-linux-gnu h.cc
cc riscv64-relax.o riscv64-linux-gnu call.c
cc riscv64-norelax.o riscv64-linux-gnu call.c -mno-relax
cc loongarch64-relax.o loongarch64-linux-gnu call.c
cc ppc64-elfv1.o powerpc64-linux-gnu a.c
cc ppc64le.o powerpc64le-linux-gnu a.c
cc lanai.o lanai-unknown-unknown a.c

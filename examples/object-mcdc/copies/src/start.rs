// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The samples' entry stub, built on its own (no compiler debug
//! information) and linked into every image.
//!
//! Assembly gets no line rows from the compiler, and code without rows
//! refuses a decision's copy inventory. So the stub declares its own, as an
//! assembler's `-g` would: one `.loc` naming the `global_asm!` line below,
//! and the minimal compilation unit that points at the line table.
#![no_std]

core::arch::global_asm!(
    ".section .text._start,\"ax\"",
    ".file 1 \"start.rs\"",
    ".global _start",
    ".type _start,%function",
    "_start:",
    ".loc 1 13 1",
    "  adrp x0, __stack_top",
    "  add  x0, x0, :lo12:__stack_top",
    "  mov  sp, x0",
    "  bl   kmain",
    "0: wfe",
    "  b    0b",
    ".size _start,.-_start",
    // DW_TAG_compile_unit with DW_AT_stmt_list only (DWARF 4).
    ".section .debug_abbrev,\"\",@progbits",
    "9: .byte 1,0x11,0,0x10,0x17,0,0,0",
    ".section .debug_info,\"\",@progbits",
    ".long 8f-7f",
    "7: .short 4",
    ".long 9b",
    ".byte 8,1",
    ".long .debug_line",
    "8:",
);

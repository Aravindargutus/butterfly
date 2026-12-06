// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Two declared decisions whose plans need different captures at one
//! address (review of 8c0fbef, A3.4). In `conflict` (declared at line 9 of
//! `conflict.rs`), `x < 0` at 10:4-8 is `cmp w0; b.lt`; its false edge falls
//! through to `y < 0` at 11:4-8, a `cmp w1; b.lt`. That `cmp` is the first
//! decision's false outcome block, traced with no register, and the lead of
//! the second decision's condition point, which captures x1 there for its
//! operand check: one merged plan
//! cannot give both, so the decision merged second is refused as
//! `capture-conflict`, and the first keeps its own captures.
#![no_std]

core::arch::global_asm!(
    ".file 1 \"conflict.rs\"",
    ".text",
    ".global conflict",
    ".type conflict,%function",
    "conflict:",
    ".loc 1 10 4",
    "  cmp w0, #0",
    "  b.lt 2f",
    ".loc 1 11 4",
    "  cmp w1, #0",
    "  b.lt 3f",
    ".loc 1 12 1",
    "  mov w0, #0",
    "  ret",
    "2: mov w0, #1",
    "  ret",
    "3: mov w0, #2",
    "  ret",
    ".Lconflict_end:",
    ".size conflict,.-conflict",
    ".section .debug_abbrev,\"\",@progbits",
    ".Lc_abbrev: .byte 1,0x11,1,0x10,0x17,0,0, 2,0x2e,0,0x03,0x08,0x3a,0x0b,0x3b,0x0b,0x11,0x01,0x12,0x06,0,0, 0",
    ".section .debug_info,\"\",@progbits",
    ".long .Lc_end-.Lc_start",
    ".Lc_start: .short 4",
    ".long .Lc_abbrev",
    ".byte 8,1",
    ".long .debug_line",
    ".byte 2",
    ".asciz \"conflict\"",
    ".byte 1,9",
    ".quad conflict",
    ".long .Lconflict_end-conflict",
    ".byte 0",
    ".Lc_end:",
);

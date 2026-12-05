// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! One of two same-named sources (src/left/guard.rs, src/right/guard.rs)
//! whose guards sit at identical coordinates (image F, review of 51360f8):
//! asking for `guard.rs` must name one file, never merge both.

#[inline(never)]
#[no_mangle]
pub fn twin_right(x: i32, y: i32, c: bool, d: i32) -> u32 {
    match (x, y) {
        (1, _) | (_, 7) if c && d > 3 => 1,
        _ => 7,
    }
}

#[used]
static KEEP: fn(i32, i32, bool, i32) -> u32 = twin_right;

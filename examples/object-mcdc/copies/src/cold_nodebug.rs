// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Image G (review of 51360f8): `guarded_cold`, with the same guard,
//! compiled into an object with no debug information and linked into
//! cold.rs. The line table says nothing about it, so whether it holds a
//! copy cannot be read from the ELF: mapping must refuse, not skip it.
#![no_std]

#[inline(always)]
fn guard(x: i32, y: i32, c: bool, d: i32) -> u32 {
    match (x, y) {
        (1, _) | (_, 7) if c && d > 3 => 1,
        _ => 7,
    }
}

#[inline(never)]
#[no_mangle]
pub fn guarded_cold(x: i32, y: i32, c: bool, d: i32) -> u32 {
    guard(x, y, c, d)
}

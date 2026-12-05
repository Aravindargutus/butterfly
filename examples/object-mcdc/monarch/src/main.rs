// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! A real Monarch campaign for object-code MC/DC: one decision,
//! `a > 0 && b < 10`, one Monarch test that evaluates it three times, and a
//! second test that does not reach it.
//!
//! Monarch starts the target once for each test, so evidence from different
//! tests is never pooled. One test can still prove both conditions: the
//! three calls give (true, true), (true, false) and (false, not evaluated),
//! and each condition has a pair among them (design H79).
//!
//! The feature `drop_tf` leaves out the (true, false) call: `b < 10` then has no
//! pair and stays unproven.
//!
//! The image is the Monarch target agent, this file and the board support
//! in board.rs, started by ../copies/src/start.rs.
#![no_std]
#![no_main]

mod board;

use monarch_test::prelude::*;

#[inline(never)]
#[unsafe(no_mangle)]
pub fn in_range(a: i32, b: i32) -> u32 {
    if a > 0 && b < 10 {
        1
    } else {
        0
    }
}

#[monarch_test(req = ["LLR-RANGE-1"], test_type = Normal, method = LowLevel, test_cases = ["TC-RANGE-1"])]
fn in_range_decides() {
    check!(in_range(5, 3) == 1);
    #[cfg(not(feature = "drop_tf"))]
    check!(in_range(5, 20) == 0);
    check!(in_range(-1, 3) == 0);
}

/// A second test, which does not reach the decision: the run then has two
/// boots, and its test map two entries.
#[monarch_test(req = ["LLR-RANGE-2"], test_type = Normal, method = LowLevel, test_cases = ["TC-RANGE-2"])]
fn then_nothing() {
    check!(1 + 1 == 2);
}

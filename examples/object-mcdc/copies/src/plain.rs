// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Image P: two ordinary decisions the mapper must not refuse (re-check of
//! the 1d9a091 fixes). Unoptimised, each compare keeps its result in w8
//! (`subs w8, w0, #5`), a register that is dead but still in place:
//! - `then_calls`: at the call its outcome block makes;
//! - `recurses`: at a call to the function itself.
//!
//! The image is mapped, not run.
#![no_std]
#![no_main]

#[inline(never)]
#[no_mangle]
pub fn helper() {}

#[inline(never)]
#[no_mangle]
pub fn then_calls(x: i32) -> u32 {
    if x < 5 {
        helper();
    }
    7
}

#[inline(never)]
#[no_mangle]
pub fn recurses(x: i32) -> u32 {
    if x < 5 {
        1
    } else {
        recurses(x - 10)
    }
}

#[no_mangle]
pub extern "C" fn kmain() -> ! {
    let _ = then_calls(1) + recurses(20);
    loop {}
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

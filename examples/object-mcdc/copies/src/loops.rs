// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Image L: decisions that are evaluated again right after an evaluation
//! ends.
//! - `spin`: one copy in a loop. Each iteration is one evaluation.
//! - `spin2`: a two-condition decision in a loop.
//! - `twice`: `clampz` inlined twice in a row: two copies, one after the
//!   other.
//!
//! The tests record, for each call, every evaluation it makes.
#![no_std]
#![no_main]

#[inline(never)]
#[no_mangle]
pub fn spin(mut x: i32) -> i32 {
    loop {
        if x < 5 {
            return x;
        }
        x = x.wrapping_sub(3);
    }
}

#[inline(never)]
#[no_mangle]
pub fn spin2(mut x: i32, mut y: i32) -> i32 {
    loop {
        if x < 5 && y < 7 {
            return x;
        }
        x = x.wrapping_sub(3);
        y = y.wrapping_sub(1);
    }
}

#[inline(always)]
fn clampz(x: i32) -> i32 {
    if x < 5 { 0 } else { x }
}

#[inline(never)]
#[no_mangle]
pub fn twice(a: i32, b: i32) -> i32 {
    clampz(a) ^ clampz(b)
}

static mut BOUNDARY_LOG: [u64; 2] = [0; 2];

#[inline(never)]
#[no_mangle]
pub extern "C" fn monarch_test_boundary(kind: u64, ordinal: u64) {
    unsafe {
        let p = core::ptr::addr_of_mut!(BOUNDARY_LOG) as *mut u64;
        core::ptr::write_volatile(p, kind);
        core::ptr::write_volatile(p.add(1), ordinal);
    }
    core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::SeqCst);
}

#[inline(never)]
fn run_test(ordinal: u64, which: u32, a: i32, b: i32, expect: i32) -> bool {
    monarch_test_boundary(0, ordinal);
    let got = match which {
        0 => spin(a),
        1 => spin2(a, b),
        _ => twice(a, b),
    };
    monarch_test_boundary(1, ordinal);
    got == expect
}

fn campaign() -> i32 {
    let mut failed = 0;
    // spin(11): 11, 8, 5 are not below 5; 2 is.
    if !run_test(1, 0, 11, 0, 2) { failed = 1; }
    // spin(3): true at once.
    if !run_test(2, 0, 3, 0, 3) { failed = 2; }
    // spin2(8, 9): (8,9) x false; (5,8) x false; (2,7) x true, y false;
    // (-1,6) both true.
    if !run_test(3, 1, 8, 9, -1) { failed = 3; }
    // twice(1, 9): the first copy true, the second false.
    if !run_test(4, 2, 1, 9, 9) { failed = 4; }
    // twice(9, 1): the first copy false, the second true.
    if !run_test(5, 2, 9, 1, 9) { failed = 5; }
    monarch_test_boundary(2, 0);
    failed
}

fn semihost_exit(status: i32) -> ! {
    let block: [u64; 2] = [0x20026, status as u64];
    unsafe {
        core::arch::asm!("hlt #0xf000", in("x0") 0x18u64, in("x1") block.as_ptr());
    }
    loop {}
}

#[no_mangle]
pub extern "C" fn kmain() -> ! {
    semihost_exit(campaign())
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    semihost_exit(101)
}

// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Two tests of the decision of src/signs.rs, `x < 0`, reached through
//! `dispatch(x, selector)`, which that file writes in assembly (review of
//! 1d9a091).
//! - images J-front and J-data: `dispatch` enters `sign_hot` at its start.
//!   The tests pass x = -3 and x = 4, and prove the decision.
//! - image J-computed (`--cfg computed`): `dispatch` enters at `sign_hot`'s
//!   conditional branch, past its compare, with the flags of a compare of
//!   the selector. Both tests pass x = 5; the branch follows the selector.
//!   The decision was evaluated for neither test, and must earn nothing.
#![no_std]
#![no_main]

extern "C" {
    fn dispatch(x: i32, selector: i32) -> u32;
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
fn run_test(ordinal: u64, selector: i32, expect: u32) -> bool {
    monarch_test_boundary(0, ordinal);
    let x = if cfg!(computed) { 5 } else { selector };
    let ok = unsafe { dispatch(x, selector) } == expect;
    monarch_test_boundary(1, ordinal);
    ok
}

fn campaign() -> i32 {
    let mut failed = 0;
    if !run_test(1, -3, 1) { failed = 1; }
    if !run_test(2, 4, 0) { failed = 2; }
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

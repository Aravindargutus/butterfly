// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Object-code MC/DC milestone sample (docs/design/object-mcdc.md §11).
//!
//! One branchy decision, `a > 0 && b < 10`, run by three "tests" separated by
//! the Monarch boundary function of TOR-MON-new-1. The image runs unchanged
//! under QEMU `virt` (MMU off), and the observation plugin records the
//! decision's points and the boundaries.
//!
//! Tests and their inputs:
//!   1: (a, b) = (-1, 5)  -> a false, b not evaluated, outcome false
//!   2: (a, b) = ( 3, 5)  -> a true,  b true,          outcome true
//!   3: (a, b) = ( 3, 20) -> a true,  b false,         outcome false
//! Tests 1 and 2 prove `a`; tests 2 and 3 prove `b` (unique-cause).
#![no_std]
#![no_main]

/// The decision under measurement. `#[inline(never)]` keeps one compiled
/// copy, so the milestone measures exactly one.
#[inline(never)]
#[no_mangle]
pub fn decide(a: i32, b: i32) -> u32 {
    if a > 0 && b < 10 {
        1
    } else {
        7
    }
}

static mut BOUNDARY_LOG: [u64; 2] = [0; 2];

/// TOR-MON-new-1: begin (0), end (1) and run end (2), with the test ordinal.
/// The volatile stores are an observable side effect, so the calls are
/// neither removed nor merged with another function.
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
fn run_test(ordinal: u64, a: i32, b: i32, expect: u32) -> bool {
    monarch_test_boundary(0, ordinal);
    let ok = decide(a, b) == expect;
    monarch_test_boundary(1, ordinal);
    ok
}

fn campaign() -> i32 {
    let mut failed = 0;
    if !run_test(1, -1, 5, 7) { failed = 1; }
    if !run_test(2, 3, 5, 1) { failed = 2; }
    if !run_test(3, 3, 20, 7) { failed = 3; }
    monarch_test_boundary(2, 0);
    failed
}

core::arch::global_asm!(
    ".section .text._start,\"ax\"",
    ".global _start",
    "_start:",
    "  adrp x0, __stack_top",
    "  add  x0, x0, :lo12:__stack_top",
    "  mov  sp, x0",
    "  bl   kmain",
    "0: wfe",
    "  b    0b",
);

fn semihost_exit(status: i32) -> ! {
    const SYS_EXIT: u64 = 0x18;
    const ADP_STOPPED_APPLICATION_EXIT: u64 = 0x20026;
    let block: [u64; 2] = [ADP_STOPPED_APPLICATION_EXIT, status as u64];
    unsafe {
        core::arch::asm!("hlt #0xf000", in("x0") SYS_EXIT, in("x1") block.as_ptr());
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

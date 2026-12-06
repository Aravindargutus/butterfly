// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Object-code MC/DC: one decision, two compiled copies (H38/H68).
//!
//! The guard `c && d > 3` on an or-pattern is compiled once per
//! alternative, so the source decision has two copies in `guarded`. Built
//! twice:
//! - image A (default): tests exercise only the `(1, _)` alternative's copy.
//!   The other copy is never run, so the decision must stay unproven (H68).
//! - image B (`--cfg both`): tests also exercise the `(_, 7)` copy, and the
//!   decision is proven.
#![no_std]
#![no_main]

#[inline(never)]
#[no_mangle]
pub fn guarded(x: i32, y: i32, c: bool, d: i32) -> u32 {
    match (x, y) {
        (1, _) | (_, 7) if c && d > 3 => 1,
        _ => 7,
    }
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
fn run_test(ordinal: u64, x: i32, y: i32, c: bool, d: i32, expect: u32) -> bool {
    monarch_test_boundary(0, ordinal);
    let ok = guarded(x, y, c, d) == expect;
    monarch_test_boundary(1, ordinal);
    ok
}

fn campaign() -> i32 {
    let mut failed = 0;
    // The (1, _) alternative's copy: (c, d>3) = (T,T), (T,F), (F,-).
    if !run_test(1, 1, 0, true, 5, 1) { failed = 1; }
    if !run_test(2, 1, 0, true, 2, 7) { failed = 2; }
    if !run_test(3, 1, 0, false, 5, 7) { failed = 3; }
    // The (_, 7) alternative's copy, image B only.
    #[cfg(both)]
    {
        if !run_test(4, 0, 7, true, 5, 1) { failed = 4; }
        if !run_test(5, 0, 7, true, 2, 7) { failed = 5; }
        if !run_test(6, 0, 7, false, 5, 7) { failed = 6; }
    }
    monarch_test_boundary(2, 0);
    failed
}

// The entry stub `_start` is src/start.rs, linked into every image.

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

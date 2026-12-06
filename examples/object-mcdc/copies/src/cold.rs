// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! One source decision, four compiled copies in two functions (review of
//! 1c56452): the guard is inlined into `guarded` and `guarded_cold`, and
//! each inlined body compiles the guard once per or-pattern alternative.
//! - image C (`--cfg hot`): tests exercise `guarded` only. Its two copies
//!   prove both conditions; `guarded_cold`'s two never run, so the decision
//!   stays unproven.
//! - image D (`--cfg hot --cfg cold`): tests exercise all four copies.
//! - image E (`--cfg hot --cfg ramfunc`): as C, with `guarded_cold` in an
//!   executable `.ramfunc` section outside `.text`; mapping it must refuse.
//! - image F (`--cfg hot --cfg twin`): as C, plus src/left/guard.rs and
//!   src/right/guard.rs, two sources with the same name and coordinates.
//! - image G (`--cfg hot --cfg nodebug`): as C, with `guarded_cold` linked
//!   from src/cold_nodebug.rs, an object with no debug information.
//! - images S-* and T: as C, with the assembly lowerings of src/signs.rs
//!   linked in (see there).
//!
//! `ENABLE` is one `.rodata` byte the tests read: changing it from 1 to 0
//! makes `c` false everywhere and fails the tests, with `.text` unchanged.
#![no_std]
#![no_main]

#[inline(always)]
fn guard(x: i32, y: i32, c: bool, d: i32) -> u32 {
    match (x, y) {
        (1, _) | (_, 7) if c && d > 3 => 1,
        _ => 7,
    }
}

#[inline(never)]
#[no_mangle]
pub fn guarded(x: i32, y: i32, c: bool, d: i32) -> u32 {
    guard(x, y, c, d)
}

#[cfg(not(nodebug))]
#[inline(never)]
#[no_mangle]
#[cfg_attr(ramfunc, link_section = ".ramfunc")]
pub fn guarded_cold(x: i32, y: i32, c: bool, d: i32) -> u32 {
    guard(x, y, c, d)
}

/// Keeps `guarded_cold` in every image, called or not: flight code that
/// the tests never run.
#[cfg(not(nodebug))]
#[used]
static KEEP_COLD: fn(i32, i32, bool, i32) -> u32 = guarded_cold;

#[cfg(nodebug)]
extern "Rust" {
    fn guarded_cold(x: i32, y: i32, c: bool, d: i32) -> u32;
}

#[cfg(nodebug)]
#[used]
static KEEP_COLD: unsafe fn(i32, i32, bool, i32) -> u32 = guarded_cold;

#[cfg(twin)]
#[path = "left/guard.rs"]
mod left;
#[cfg(twin)]
#[path = "right/guard.rs"]
mod right;

#[no_mangle]
static ENABLE: [u8; 1] = [1];

fn enabled(c: bool) -> bool {
    c && unsafe { core::ptr::read_volatile(core::ptr::addr_of!(ENABLE) as *const u8) } != 0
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
fn run_test(ordinal: u64, f: fn(i32, i32, bool, i32) -> u32, x: i32, y: i32, c: bool, d: i32, expect: u32) -> bool {
    monarch_test_boundary(0, ordinal);
    let ok = f(x, y, enabled(c), d) == expect;
    monarch_test_boundary(1, ordinal);
    ok
}

#[allow(unused_mut)]
fn campaign() -> i32 {
    let mut failed = 0;
    // `guarded`: both alternatives' copies, each (c, d>3) = (T,T), (T,F), (F,-).
    if !run_test(1, guarded, 1, 0, true, 5, 1) { failed = 1; }
    if !run_test(2, guarded, 1, 0, true, 2, 7) { failed = 2; }
    if !run_test(3, guarded, 1, 0, false, 5, 7) { failed = 3; }
    if !run_test(4, guarded, 0, 7, true, 5, 1) { failed = 4; }
    if !run_test(5, guarded, 0, 7, true, 2, 7) { failed = 5; }
    if !run_test(6, guarded, 0, 7, false, 5, 7) { failed = 6; }
    #[cfg(cold)]
    {
        if !run_test(7, guarded_cold, 1, 0, true, 5, 1) { failed = 7; }
        if !run_test(8, guarded_cold, 1, 0, true, 2, 7) { failed = 8; }
        if !run_test(9, guarded_cold, 1, 0, false, 5, 7) { failed = 9; }
        if !run_test(10, guarded_cold, 0, 7, true, 5, 1) { failed = 10; }
        if !run_test(11, guarded_cold, 0, 7, true, 2, 7) { failed = 11; }
        if !run_test(12, guarded_cold, 0, 7, false, 5, 7) { failed = 12; }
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


// S-progress exposes a status API whose counter is independent of test windows.
#[cfg(progress)]
#[no_mangle]
#[inline(never)]
pub extern "C" fn progress_tick(kind: u64, ordinal: u64) {
    static mut PROGRESS: [u64; 2] = [0; 2];
    let p = core::ptr::addr_of_mut!(PROGRESS) as *mut u64;
    unsafe {
        core::ptr::write_volatile(p, kind);
        core::ptr::write_volatile(p.add(1), ordinal);
    }
}

#[cfg(progress)]
#[no_mangle]
#[inline(never)]
pub extern "C" fn report_progress(kind: u64, ordinal: u64) {
    progress_tick(kind, ordinal);
}

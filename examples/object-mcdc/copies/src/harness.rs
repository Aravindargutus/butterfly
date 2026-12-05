// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Image H: the tests as an image of their own (TOR-MON-new-3; review of
//! 52918a7). It is linked at another address (harness.ld) and calls
//! `sign_hot`, the decision `x < 0` of src/signs.rs, at its address in the
//! unmodified flight image S, which is loaded beside it. The test boundary
//! and the campaign are here; nothing of the flight image is changed, and
//! none of its own start-up code runs.
#![no_std]
#![no_main]

extern "C" {
    fn sign_hot(x: i32) -> u32;
}

// Image H-alias (`--cfg alias`): a second function symbol at the boundary
// function's address, as an alias or a linker folding identical code would
// leave. Calls of it would be calls of the boundary.
#[cfg(alias)]
core::arch::global_asm!(".global progress_event", ".type progress_event,%function", ".set progress_event, monarch_test_boundary");

#[cfg(flight_boundary)]
extern "C" { #[link_name = "flight_boundary_entry"] fn flight_boundary(kind: u64, ordinal: u64); }

#[cfg(flight_boundary)]
#[inline(always)]
fn monarch_test_boundary(kind: u64, ordinal: u64) {
    unsafe { flight_boundary(kind, ordinal); }
}

#[cfg(not(flight_boundary))]
static mut BOUNDARY_LOG: [u64; 2] = [0; 2];

#[cfg(not(flight_boundary))]
#[inline(never)]
#[no_mangle]
pub extern "C" fn monarch_test_boundary(kind: u64, ordinal: u64) {
    record_boundary(kind, ordinal);
}

// For the ICF fixtures these two entry points have identical instructions.
#[cfg(fold_progress)]
#[inline(never)]
#[export_name="$monitor"]
pub extern "C" fn progress_marker(kind: u64, ordinal: u64) {
    record_boundary(kind, ordinal);
}

#[cfg(not(flight_boundary))]
#[inline(always)]
fn record_boundary(kind: u64, ordinal: u64) {
    unsafe {
        let p = core::ptr::addr_of_mut!(BOUNDARY_LOG) as *mut u64;
        core::ptr::write_volatile(p, kind);
        core::ptr::write_volatile(p.add(1), ordinal);
    }
    core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::SeqCst);
}

// Image H-label (`--cfg label`): one more name for the same address.
#[cfg(label)]
core::arch::global_asm!(".global progress_label", ".set progress_label, monarch_test_boundary", ".type progress_label,%notype");

#[inline(never)]
fn run_test(ordinal: u64, x: i32, expect: u32) -> bool {
    #[cfg(fold_progress)]
    use crate::progress_marker as monarch_test_boundary;
    monarch_test_boundary(0, ordinal);
    let ok = unsafe { sign_hot(x) } == expect;
    #[cfg(exercise_cold)]
    let ok = {
        extern "C" { fn sign_cold(x: i32) -> u32; }
        let cold = unsafe { sign_cold(x) };
        ok && cold == expect
    };
    monarch_test_boundary(1, ordinal);
    ok
}

fn campaign() -> i32 {
    #[cfg(fold_progress)]
    use crate::progress_marker as monarch_test_boundary;
    let mut failed = 0;
    // Image H-selfmod (`--cfg selfmod`): the harness stores into its own
    // code, here the same instruction back in place.
    #[cfg(selfmod)]
    unsafe {
        let at = run_test as *const () as *mut u32;
        core::ptr::write_volatile(at, core::ptr::read_volatile(at));
    }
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
    #[cfg(board_logger)]
    unsafe {
        extern "C" { fn board_log_ready(); }
        board_log_ready();
    }
    semihost_exit(campaign())
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    semihost_exit(101)
}

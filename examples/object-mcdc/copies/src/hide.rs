// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Image Z, built with `-Copt-level=1`: why the copy inventory is limited
//! to unoptimised builds (re-check of the d5cef97 fixes).
//!
//! `pick` is inlined into `branchy` and `flat`. In `branchy` its `x < 0` is
//! a `tbnz` the line table places at the condition. In `flat` it becomes
//! `cmp; csel`, which rustc places on `pick`'s closing brace: by its rows,
//! code of another line. The tests run `branchy` only.
#![no_std]
#![no_main]

static mut LOG: [i32; 2] = [0; 2];

#[inline(never)]
#[no_mangle]
pub fn side1(x: i32) -> i32 {
    unsafe { core::ptr::write_volatile(core::ptr::addr_of_mut!(LOG) as *mut i32, x) };
    1
}

#[inline(never)]
#[no_mangle]
pub fn side2(x: i32) -> i32 {
    unsafe { core::ptr::write_volatile((core::ptr::addr_of_mut!(LOG) as *mut i32).add(1), x) };
    2
}

#[inline(always)]
fn pick<F: FnOnce() -> i32, G: FnOnce() -> i32>(x: i32, f: F, g: G) -> i32 {
    if x < 0 { f() } else { g() }
}

#[inline(never)]
#[no_mangle]
pub fn branchy(x: i32) -> i32 {
    pick(x, || side1(x), || side2(x))
}

#[inline(never)]
#[no_mangle]
pub fn flat(x: i32, a: i32, b: i32) -> i32 {
    pick(x, || a, || b)
}

/// Keeps `flat` in the image: flight code no test runs.
#[used]
static KEEP: fn(i32, i32, i32) -> i32 = flat;

#[no_mangle]
pub extern "C" fn kmain() -> ! {
    let ok = branchy(-5) == 1 && branchy(5) == 2;
    let block: [u64; 2] = [0x20026, u64::from(!ok)];
    unsafe {
        core::arch::asm!("hlt #0xf000", in("x0") 0x18u64, in("x1") block.as_ptr());
    }
    loop {}
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

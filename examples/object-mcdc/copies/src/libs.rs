// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Image M: one decision in an image that links precompiled library code
//! whose line table has line-0 instructions: `memcpy` (a struct copy) and
//! `core`'s panic formatting (a bounds check). That code is in the
//! libraries' own compilation units, which were built before this file
//! existed and cannot hold code compiled from it. The image is mapped, not
//! run.
#![no_std]
#![no_main]

#[derive(Clone, Copy)]
pub struct Block {
    pub words: [u64; 64],
}

#[inline(never)]
#[no_mangle]
pub fn pick(table: &[Block; 2], out: &mut Block, i: usize, x: i32) -> u64 {
    // A copy large enough to be a call to memcpy.
    *out = table[0];
    let chosen = if x < 5 { 1 } else { 2 };
    // A bounds check: its failure path formats a panic message.
    out.words[i] + chosen
}

static TABLE: [Block; 2] = [Block { words: [0; 64] }; 2];
static mut OUT: Block = Block { words: [0; 64] };

#[no_mangle]
pub extern "C" fn kmain() -> ! {
    let _ = pick(&TABLE, unsafe { &mut *core::ptr::addr_of_mut!(OUT) }, 3, 1);
    loop {}
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    // Formatting the message keeps `core::fmt` in the image.
    let _ = core::fmt::write(&mut Sink, format_args!("{info}"));
    loop {}
}

struct Sink;
impl core::fmt::Write for Sink {
    fn write_str(&mut self, _: &str) -> core::fmt::Result {
        Ok(())
    }
}

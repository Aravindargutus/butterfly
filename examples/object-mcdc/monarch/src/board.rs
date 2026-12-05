// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Board support for QEMU's `virt` machine: the PL011 UART as Monarch's
//! channel, and PSCI power-off to end a start of the target. The entry stub
//! is ../../copies/src/start.rs, which calls `kmain`.

const UART: usize = 0x0900_0000;
const DR: usize = 0x00;
const FR: usize = 0x18;
const CR: usize = 0x30;
const FR_RXFE: u32 = 1 << 4;
const FR_TXFF: u32 = 1 << 5;

fn reg(offset: usize) -> *mut u32 {
    (UART + offset) as *mut u32
}

struct Pl011;

impl monarch_test::target::Transport for Pl011 {
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            // SAFETY: the PL011 flag and data registers of `virt`.
            unsafe {
                while reg(FR).read_volatile() & FR_TXFF != 0 {}
                reg(DR).write_volatile(u32::from(byte));
            }
        }
    }

    fn read_byte(&mut self) -> u8 {
        // SAFETY: the PL011 flag and data registers of `virt`.
        unsafe {
            while reg(FR).read_volatile() & FR_RXFE != 0 {}
            reg(DR).read_volatile() as u8
        }
    }

    fn end(&mut self) -> ! {
        // SAFETY: PSCI SYSTEM_OFF through the conduit `virt` provides.
        unsafe { core::arch::asm!("hvc #0", in("x0") 0x8400_0008u64, options(noreturn)) }
    }
}

static mut CHANNEL: Pl011 = Pl011;

#[unsafe(no_mangle)]
extern "C" fn kmain() -> ! {
    // SAFETY: the PL011 control register; the only reference to CHANNEL.
    unsafe {
        reg(CR).write_volatile(0x301);
        monarch_test::target::run(&mut *core::ptr::addr_of_mut!(CHANNEL))
    }
}

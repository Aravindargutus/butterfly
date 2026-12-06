#![no_std]
#![no_main]
use core::arch::global_asm;
global_asm!(r#"
.section .text.start
.global _start
_start:
  ldr x0, =__stack_top
  mov sp, x0
  bl main
  mov x1, #0x26
  movk x1, #2, lsl #16
  str x1, [sp, #-16]!
  str xzr, [sp, #8]
  mov x1, sp
  mov w0, #0x18
  hlt #0xf000
1: b 1b
"#);
#[no_mangle] #[inline(never)] pub fn and2(a: i32, b: i32) -> i32 { if a > 0 && b > 0 {1} else {7} }
#[no_mangle] #[inline(never)] pub fn valor(a: i32, b: i32) -> bool { a > 0 || b < 10 }
static mut SINK: i32 = 0;
#[no_mangle] pub extern "C" fn main() {
  let v: [(i32,i32);4] = [(1,1),(1,0),(0,1),(0,0)];
  for &(a,b) in core::hint::black_box(&v).iter() { unsafe { SINK += and2(a,b) + valor(a,b) as i32; } }
}
#[panic_handler] fn ph(_: &core::panic::PanicInfo) -> ! { loop {} }

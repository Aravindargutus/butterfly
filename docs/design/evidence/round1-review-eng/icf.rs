#![no_std]
#[inline(never)] pub fn a1(x: i32, y: i32, p: &mut i32) { if x > 0 && y < 10 { *p += 1 } else { *p -= 7 } }
#[inline(never)] pub fn a2(x: i32, y: i32, p: &mut i32) { if x > 0 && y < 10 { *p += 1 } else { *p -= 7 } }

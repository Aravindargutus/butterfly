#![no_std]
#[inline(never)] pub fn g(o: (u8, i32), c: bool, d: i32) -> i32 { match o { (1, _) | (_, 7) if c && d > 3 => 10, _ => 20 } }

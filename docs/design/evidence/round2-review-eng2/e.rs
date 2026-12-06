#![no_std]
#![crate_type="lib"]
extern "C" { fn q(); fn r(x: i32); }
#[no_mangle] #[inline(never)] pub fn unsw(v: &[i32], flag: bool) -> usize { let mut n=0; for &x in v { if flag && x > 0 { unsafe{q()} n+=1 } } n }
#[no_mangle] #[inline(never)] pub fn unsw2(v: &[i32], k: i32) { for &x in v { if k > 3 && x > 0 { unsafe{r(x)} } } }
#[no_mangle] #[inline(never)] pub fn sign(x: i32, y: i32) { if x < 0 && y % 2 == 0 { unsafe{q()} } }
#[no_mangle] #[inline(never)] pub fn div(x: i32) { if x != 0 && 100 / x > 1 { unsafe{q()} } }
#[no_mangle] #[inline(never)] pub fn cse(a: i32, b: i32) { if a > 0 && b > 0 { unsafe{q()} } if a > 0 || b == 2 { unsafe{r(1)} } }
#[no_mangle] #[inline(never)] pub fn isso(x: Option<u32>, n: u32) { if x.is_some() && n > 3 { unsafe{q()} } }
#[no_mangle] #[inline(never)] pub fn and4(a: i32, b: i32, c: i32, d: i32) { if a > 0 && b < 10 && c != 3 && d == 7 { unsafe{q()} } }
#[no_mangle] #[inline(never)] pub fn mixo(a: i32, b: i32, c: i32) { if a > 0 && (b < 10 || c != 3) { unsafe{q()} } }
#[no_mangle] #[inline(never)] pub fn whl(mut i: u32, lim: u32, k: i32) -> u32 { while i < lim && k > 5 { i += 1; unsafe{q()} } i }
#[no_mangle] #[inline(never)] pub fn fl(x: f32, y: f32) { if x > y || x.is_nan() { unsafe{q()} } }
#[no_mangle] #[inline(never)] pub fn nb(x: f64, y: f64) { if !(x < y) && y > 1.0 { unsafe{q()} } }
#[no_mangle] #[inline(never)] pub fn two_cond(a: u8, b: u8) -> u32 { if a == 1 && b == 1 { 3 } else { 5 } }

#![no_std]
#![crate_type="lib"]
#[no_mangle] #[inline(never)] pub fn and2(a: i32, b: i32) -> i32 { if a > 0 && b > 0 {1} else {7} }
#[no_mangle] #[inline(never)] pub fn or2(a: i32, b: i32) -> i32 { if a > 0 || b > 0 {1} else {7} }
#[no_mangle] #[inline(never)] pub fn and3(a: i32, b: i32, c: i32) -> i32 { if a > 0 && b < 10 && c != 3 {1} else {7} }
#[no_mangle] #[inline(never)] pub fn or3(a: i32, b: i32, c: i32) -> i32 { if a > 0 || b < 10 || c != 3 {1} else {7} }
#[no_mangle] #[inline(never)] pub fn mix(a: i32, b: i32, c: i32) -> i32 { if (a > 0 && b < 10) || c == 3 {1} else {7} }
#[no_mangle] #[inline(never)] pub fn mix2(a: i32, b: i32, c: i32, d: i32) -> i32 { if (a > 0 || b < 10) && (c == 3 || d > 5) {1} else {7} }
#[no_mangle] #[inline(never)] pub fn neg(a: i32, b: i32) -> bool { !(a > 0) && !(b == 4) }
#[no_mangle] #[inline(never)] pub fn val(a: i32, b: i32) -> bool { a > 0 && b < 10 }
#[no_mangle] #[inline(never)] pub fn valor(a: i32, b: i32) -> bool { a > 0 || b < 10 }
#[no_mangle] #[inline(never)] pub fn bools(a: bool, b: bool, c: bool) -> bool { a && (b || c) }
#[no_mangle] #[inline(never)] pub fn boolsx(a: bool, b: bool) -> bool { a && !b }
#[no_mangle] #[inline(never)] pub fn f64c(x: f64, y: f64, z: bool) -> bool { x <= y && z }
#[no_mangle] #[inline(never)] pub fn f64c2(x: f64, y: f64, w: f64) -> bool { x < y && y < w }
#[no_mangle] #[inline(never)] pub fn f64or(x: f64, y: f64) -> bool { x < y || x == 0.0 }
#[no_mangle] #[inline(never)] pub fn u128c(x: u128, ok: bool) -> bool { x > 1000 && ok }
#[no_mangle] #[inline(never)] pub fn opt(x: Option<u32>, y: bool) -> bool { x.is_some() && y }
#[no_mangle] #[inline(never)] pub fn opt2(x: Option<u32>, n: u32) -> bool { x.is_some() && n > 3 }
#[no_mangle] #[inline(never)] pub fn ld(p: &[i32; 4], i: usize) -> bool { p[0] > 0 && p[3] < 9 }
#[no_mangle] #[inline(never)] pub fn eqs(a: u32, b: u32) -> bool { a == 0 && b == 0 }
#[no_mangle] #[inline(never)] pub fn ranges(a: u32) -> bool { a >= 10 && a <= 20 }
#[no_mangle] #[inline(never)] pub fn eqor(a: u32, b: u32) -> bool { a == 3 || b == 3 }
#[no_mangle] #[inline(never)] pub fn bitt(f: u32, n: u32) -> bool { f & 4 != 0 && n == 0 }
#[no_mangle] #[inline(never)] pub fn cmpeq(a: i64, b: i64, c: i64) -> bool { a == b && b == c }
#[no_mangle] #[inline(never)] pub fn sel(a: i32, b: i32, x: i32, y: i32) -> i32 { let c = a > 0 && b > 0; if c { x } else { y } }
#[no_mangle] #[inline(never)] pub fn wh(v: &[u8]) -> usize { let mut i = 0; while i < v.len() && v[i] != 0 { i += 1 } i }
#[no_mangle] #[inline(never)] pub fn wh2(v: &[i32], lim: i32) -> i32 { let mut s=0; let mut i=0; while i < v.len() && s < lim { s += v[i]; i+=1 } s }
#[no_mangle] #[inline(never)] pub fn cnt(v: &[i32]) -> usize { let mut n=0; for &x in v { if x > 0 && x < 10 { n+=1 } } n }
#[no_mangle] #[inline(never)] pub fn guard(o: Option<i32>, c: bool) -> i32 { match o { Some(x) if c && x > 3 => 1, _ => 0 } }
extern "C" { fn p(x: i32) -> bool; fn q(); }
#[no_mangle] #[inline(never)] pub fn calls(a: i32, b: i32) -> i32 { if unsafe{p(a)} && unsafe{p(b)} {1} else {0} }
#[no_mangle] #[inline(never)] pub fn two(a: bool, b: bool) { if a && b { unsafe{q()} } if a { unsafe{q()} } }
#[no_mangle] #[inline(never)] pub fn spill(a: i32, b: i32) -> i32 { let c = a > 0; unsafe{q()}; if c && b > 0 {1} else {7} }
#[no_mangle] #[inline(never)] pub fn mn(a: i32, b: i32) -> bool { a > -5 && b == -1 }
#[no_mangle] #[inline(never)] pub fn xorish(a: bool, b: bool, c: i32) -> i32 { if (a || b) && c > 0 { 5 } else { 9 } }

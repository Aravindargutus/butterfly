macro_rules! inr { ($x:expr) => { $x > 0 && $x < 10 } }
#[inline(never)] pub fn u(é: i32, b: i32) -> i32 { let s = "ééé"; if s.len() > é as usize && b > 0 { 1 } else { 2 } }
#[inline(never)] pub fn v(a: i32, b: i32) -> bool { let x = a > 0 && b < 10; x }
#[inline(never)] pub fn m(v: i32, w: i32) -> i32 { if inr!(v) || w == 5 { 3 } else { 4 } }
fn main(){ let k = std::hint::black_box(1); println!("{} {} {}", u(k,2), v(k,k), m(k,k)); }

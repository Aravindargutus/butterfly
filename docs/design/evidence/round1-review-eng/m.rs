use std::hint::black_box as bb;
#[inline(never)] pub fn alpha(a: &[i32], i: usize) -> i32 { if a[i] > 0 && a[i+1] < 10 { 1 } else { 7 } }
#[inline(never)] pub fn beta(a: &[i32], j: usize) -> i32 { if a[j] > 0 && a[j+1] < 10 { 1 } else { 7 } }
macro_rules! inr { ($x:expr) => { $x > 0 && $x < 10 } }
#[inline(never)] pub fn mac2(v: i32, w: i32) -> i32 { if inr!(v) || w == 5 { 3 } else { 4 } }
#[inline(never)] pub fn wh(v: &[i32]) -> usize { let mut i = 0; while i < v.len() && v[i] != 0 { i += 1; } i }
#[inline(never)] pub fn fl(x: f64, y: f64, z: bool) -> i32 { if x <= y && z { 1 } else { 0 } }
#[inline(never)] pub fn big(x: u128, ok: bool) -> i32 { if x > 1000 && ok { 1 } else { 0 } }
#[inline(never)] pub fn ovf(a: i32, b: i32) -> i32 { if a + 1 > b && b > 0 { 1 } else { 0 } }
fn main() {
  let v: Vec<i32> = bb(vec![1,2,0,4]);
  println!("{} {} {} {} {} {} {}", beta(&v, bb(1)), mac2(bb(3), bb(5)), wh(&v), fl(bb(1.0), bb(2.0), bb(true)), big(bb(5), bb(true)), ovf(bb(1),bb(2)), if bb(false) { alpha(&v, 0) } else { 0 });
}

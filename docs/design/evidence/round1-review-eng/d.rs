#[inline(never)] pub fn val(a: i32, b: i32) -> bool { let x = a > 0 && b < 10; x }
#[inline(never)] pub fn ret_or(a: i32, b: i32) -> bool { a == 3 || b == 7 }
#[inline(never)] pub fn same(a: i32) -> i32 { if a > 0 && a > 0 { 1 } else { 2 } }
#[inline(never)] pub fn calls(a: i32, b: i32) -> i32 { if p(a) && p(b) { 11 } else { 22 } }
#[inline(never)] fn p(x: i32) -> bool { std::hint::black_box(x) > 5 }
#[inline(never)] pub fn guard(o: Option<i32>, b: bool) -> i32 { match o { Some(v) if v > 2 && b => 1, _ => 0 } }
#[inline(never)] pub fn wh(v: &[i32]) -> usize { let mut i = 0; while i < v.len() && v[i] != 0 { i += 1; } i }
#[inline(never)] pub fn fl(x: f64, y: f64, z: bool) -> i32 { if x <= y && z { 1 } else { 0 } }
#[inline(never)] pub fn big(x: u128, ok: bool) -> i32 { if x > 1000 && ok { 1 } else { 0 } }
#[inline(never)] pub fn ovf(a: i32, b: i32) -> i32 { if a + 1 > b && b > 0 { 1 } else { 0 } }
macro_rules! both { ($a:expr, $b:expr) => { $a && $b } }
#[inline(never)] pub fn mac(a: i32, b: i32) -> i32 { if both!(a > 0, b > 0) { 1 } else { 0 } }
fn main() {
  let a = std::hint::black_box(3);
  println!("{} {} {} {} {} {} {} {} {} {}", val(a,a), ret_or(a,a), same(a), calls(a,a), guard(Some(a), true), wh(&[a,0]), fl(1.0,2.0,true), big(a as u128, true), ovf(a,a), mac(a,a));
}

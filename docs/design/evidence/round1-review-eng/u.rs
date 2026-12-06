#[inline(never)] pub fn u(é: i32, b: i32) -> i32 { let s = "ééé"; if s.len() > é as usize && b > 0 { 1 } else { 2 } }
fn main(){ println!("{}", u(std::hint::black_box(1),2)); }

#[no_mangle]
#[inline(never)]
pub fn decide(a: i32, b: i32, c: i32) -> bool {
    if (a > 0 && b < 10) || c == 3 {
        return true;
    }
    false
}
fn main() { let v: Vec<i32> = std::env::args().skip(1).map(|s| s.parse().unwrap()).collect(); println!("{}", decide(v[0], v[1], v[2])); }

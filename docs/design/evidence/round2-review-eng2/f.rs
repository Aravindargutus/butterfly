#![no_std]
#![crate_type="lib"]
extern "C" { fn q(); }
#[no_mangle] #[inline(never)] pub fn f64c(x: f64, y: f64, z: bool) -> bool { x <= y && z }
#[no_mangle] #[inline(never)] pub fn bitif(f: u32, n: u32) { if f & 4 != 0 && n == 0 { unsafe{q()} } }
#[no_mangle] #[inline(never)] pub fn optif(x: Option<u32>, y: bool) { if x.is_some() && y { unsafe{q()} } }

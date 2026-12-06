#![no_std]
#[no_mangle] #[inline(never)] pub extern "C" fn monarch_test_boundary(_kind: u32, _ord: u32) {}
#[no_mangle] #[inline(never)] pub extern "C" fn other_noop(_a: u32, _b: u32) {}
#[no_mangle] pub fn run(t: &[fn() -> bool], out: &mut [bool]) { for (i, f) in t.iter().enumerate() { monarch_test_boundary(0, i as u32); out[i] = f(); monarch_test_boundary(1, i as u32); } other_noop(2,2); }

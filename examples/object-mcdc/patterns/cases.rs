// SPDX-License-Identifier: MIT OR Apache-2.0
//! The eight Rust pattern cases of the MC/DC validation checklist (DLR paper
//! §4 rules), compiled for aarch64-unknown-none-softfloat by
//! crates/omcdc/tests/mcdc_patterns.rs to check what the object code shows.
#![no_std]
#![allow(dead_code)]

#[derive(Copy, Clone, PartialEq)]
pub enum LinkState { Down, Init, Active, Fault }

pub struct FrameHeader {
    pub version: u8,
    pub msg_type: u8,
    pub payload_len: u16,
}

// Case 1: short-circuit boolean + range: 3 conditions, A && (B || C).
#[no_mangle]
pub fn case1_bool(armed: bool, alt: u32, override_ok: bool) -> bool {
    armed && ((100..=5000).contains(&alt) || override_ok)
}

// Case 2: tuple + enum discriminant + guard: 3 conditions.
#[no_mangle]
pub fn case2_tuple_guard(state: LinkState, alt: u32, sensor_ok: bool) -> bool {
    match (state, alt) {
        (LinkState::Active, 100..=5000) if sensor_ok => true,
        _ => false,
    }
}

// Case 3: struct destructuring with @ binding: 2 conditions.
#[no_mangle]
pub fn case3_struct_at(hdr: &FrameHeader) -> u16 {
    match hdr {
        FrameHeader { version: 2, payload_len: len @ 1..=1024, .. } => *len,
        _ => 0,
    }
}

// Case 4: dynamic slice with rest: 3 conditions (len >= 3, [0]==0x7F, last==0xFF).
#[no_mangle]
pub fn case4_slice_rest(buf: &[u8]) -> bool {
    match buf {
        [0x7F, _mid, .., 0xFF] => true,
        _ => false,
    }
}

// Case 5: fixed-size array: 1 condition only, no runtime length check.
#[no_mangle]
pub fn case5_fixed_array(buf: &[u8; 2]) -> bool {
    match buf {
        [0xAA, _crc] => true,
        _ => false,
    }
}

// Case 6: the DLR paper's nested Option slice: 5 conditions (len == 3,
// [0] is Some, [1] is None, [2] is Some, [2]'s value >= 1).
#[no_mangle]
pub fn case6_dlr_nested(items: &[Option<u8>]) -> u8 {
    if let [Some(first), None, Some(1..)] = items {
        *first
    } else {
        0
    }
}

// Case 7: or-pattern: 2 conditions (Down || Fault).
#[no_mangle]
pub fn case7_or_pattern(state: LinkState) -> bool {
    matches!(state, LinkState::Down | LinkState::Fault)
}

// Case 8: `?` and let-else: two separate 1-condition decisions.
#[no_mangle]
pub fn case8_try_and_let_else(a: Option<u8>, b: Option<u8>) -> Option<u8> {
    let x = a?;
    let Some(y) = b else { return None; };
    Some(x.wrapping_add(y))
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

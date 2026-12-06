// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! A decision's own plan inside a campaign's merged plan
//! (object-mcdc-cli-and-viewer.md §4.3).

use butterfly_omcdc::campaign::contained;
use butterfly_omcdc::reconstruct::{Lead, Plan};

#[test]
fn a_lead_another_decision_overwrote_is_not_contained() {
    let mut own = Plan::default();
    own.leads.insert(0x10, Lead { addrs: vec![0x8], compare: None });
    let mut merged = own.clone();
    assert!(contained(&own, &merged).is_ok());
    merged.leads.insert(0x10, Lead { addrs: vec![0xc], compare: None });
    assert!(contained(&own, &merged).unwrap_err().contains("lead of 0x10"));
    // The campaign may add what other decisions need, never change this one's.
    let mut merged = own.clone();
    merged.capture.insert(0x20, 3);
    assert!(contained(&own, &merged).is_ok());
    let mut own_cap = own.clone();
    own_cap.capture.insert(0x20, 1);
    assert!(contained(&own_cap, &merged).unwrap_err().contains("capture at 0x20"));
    let mut merged = own.clone();
    merged.boundary = Some(0x40);
    assert!(contained(&own, &merged).unwrap_err().contains("boundary"));
}

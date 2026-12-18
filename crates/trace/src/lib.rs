// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Butterfly Trace: DO-178C trace data as an add-on.
//!
//! From the YAML records a project already keeps -- system, high-level and
//! low-level requirements, test cases and test procedures -- this crate
//! builds the trace data DO-178C §11.21 describes, checks each record and
//! link, and gives every obligation an explicit outcome under a profile and
//! the project's software level.
//!
//! It is an add-on in the strict sense:
//! - it is active only when `butterfly.toml` has a `[trace]` section, and
//!   nothing is discovered;
//! - it never writes to the evidence or to `requirements.json`;
//! - no existing command reads anything it produces.
//!
//! Butterfly does not decide compliance. Each rule cites the DO-178C section
//! it is meant to support, and the project checks that mapping against its
//! controlled copy.
//!
//! What decides an obligation, and from what:
//! - records, links and profiles: the YAML alone ([`records`],
//!   [`obligations`]);
//! - `O-LLR-CODE` and `O-CODE-REQ`: the evidence's functions and the source
//!   it embeds ([`code`]);
//! - `O-TC-RUN` and `O-TP-RUN`: test results bound to the analysed build
//!   ([`results`]).
//!
//! An obligation whose input was not given is *not checked*, with the
//! reason, and never shown as a pass.

pub mod check;
pub mod code;
mod comments;
pub mod config;
pub mod export;
pub mod finding;
pub mod glob;
mod junit;
pub mod model;
pub mod obligations;
pub mod records;
pub mod results;
mod script;
pub mod sidecar;
pub mod view;
pub mod yaml;

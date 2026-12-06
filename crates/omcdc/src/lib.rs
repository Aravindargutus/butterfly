//! Object-code MC/DC (design: `docs/design/object-mcdc.md`, draft F).
//!
//! The feasibility prototype of §11, built module by module:
//!
//! - [`decision`]: source decisions as expression trees, and the recursive
//!   evaluation rule that fixes which conditions an evaluation evaluates
//!   (BF-OMCDC-051, 058).
//! - [`pairs`]: independence pairs under both MC/DC forms, with the credit
//!   filter and the witness of each pair half (BF-OMCDC-054, 055, 057).
//! - [`cc`]: AArch64 condition-code values from NZCV, and typed compare
//!   rewrites (BF-OMCDC-013, §5.3.2).
//! - [`trace`]: the sealed `butterfly-cond-trace/1` format and the sealed run
//!   manifest that binds a trace to its Monarch results (BF-OMCDC-040, 045).
//! - [`map`]: maps a branchy decision's conditions onto its observation
//!   points in disassembled object code, and checks the object graph against
//!   the source decision for every input (BF-OMCDC-012..017, §5.4).
//! - [`patterns`]: pattern decisions' refutability and condition counts (DLR
//!   paper §4; v2 groundwork, inventoried as not analysed in v1).
//! - [`reconstruct`]: test windows, evaluation identity and the checks that
//!   turn trace records into evaluations (BF-OMCDC-043, 050, 052).
//! - [`verdict`]: decision-level verdicts over compiled copies: proven only
//!   when every copy proves it (BF-OMCDC-025, 032; H68).

pub mod campaign;
pub mod cc;
pub mod decision;
pub mod elf;
pub mod map;
pub mod monarch;
pub mod pairs;
pub mod patterns;
pub mod project;
pub mod reconstruct;
pub mod tools;
pub mod trace;
pub mod verdict;

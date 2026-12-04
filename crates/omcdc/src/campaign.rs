// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Several decisions of one flight ELF, traced in one campaign
//! (docs/design/object-mcdc-cli-and-viewer.md §4).
//!
//! The trace plugin reads one plan, so a campaign's decisions are mapped one
//! by one and their plans merged. Every decision keeps its own
//! [`ElfMapping`]: its copies, identities and the exclusions it relied on.
//! A verdict is computed from a reconstruction bound to the *merged* plan,
//! with that decision's mapping, so no decision's verdict can come from
//! another plan.
//!
//! - Decisions are mapped in id order, whatever order they are given in, so
//!   the merged plan does not depend on the order of a decision file.
//! - A decision that does not map, or whose plan conflicts with what is
//!   already merged, is refused with its reason and kept in the inventory:
//!   it counts in a denominator, it is never dropped.

use crate::elf::FlightElf;
use crate::map::{map_elf, BuildRecord, DecisionSpec, ElfMapping, Exclusion, Refused};
use crate::pairs::Form;
use crate::reconstruct::{Plan, Reconstruction};
use crate::verdict::{flight_verdict_under, FlightVerdict};
use std::collections::BTreeMap;
use std::path::Path;

/// One declared decision: its source file (as `map_elf` takes it) and its
/// description. Its id is `spec.copy`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declared {
    pub file: String,
    pub spec: DecisionSpec,
}

/// What became of one declared decision.
#[derive(Clone, Debug)]
pub enum Outcome {
    Mapped(Box<ElfMapping>),
    Refused(Refused),
}

/// A campaign's decisions over one flight ELF, and the merged plan the trace
/// plugin reads.
#[derive(Clone, Debug)]
pub struct CampaignMapping {
    elf: String,
    decisions: BTreeMap<String, (usize, Outcome)>,
    plan: Plan,
}

impl CampaignMapping {
    /// Map every declared decision of `elf`. Only a declared set that cannot
    /// be mapped at all is an error: two decisions with one id, or one with
    /// no condition.
    pub fn map(elf: &FlightElf, objdump: &Path, build: &BuildRecord, declared: &[Declared], excluded: &[Exclusion]) -> Result<CampaignMapping, Refused> {
        let mut by_id: BTreeMap<&str, &Declared> = BTreeMap::new();
        for d in declared {
            if d.spec.conds.is_empty() {
                return Err(Refused { code: "decision-invalid", detail: format!("decision {} has no condition", d.spec.copy) });
            }
            if by_id.insert(d.spec.copy.as_str(), d).is_some() {
                return Err(Refused { code: "decision-duplicate", detail: format!("decision {} is declared twice", d.spec.copy) });
            }
        }
        let mut plan = Plan::default();
        let mut decisions = BTreeMap::new();
        for (id, d) in by_id {
            let conditions = d.spec.conds.len();
            let outcome = match map_elf(elf, objdump, build, &d.file, &d.spec, excluded) {
                Err(r) => Outcome::Refused(r),
                Ok(m) => {
                    // A refused merge leaves `plan` as it was.
                    let mut merged = plan.clone();
                    match merged.merge(m.plan().clone()) {
                        Ok(()) => {
                            plan = merged;
                            Outcome::Mapped(Box::new(m))
                        }
                        Err(r) => {
                            let code = if r.0.contains(" captures x") { "capture-conflict" } else { "plan-conflict" };
                            Outcome::Refused(Refused { code, detail: format!("decision {id} cannot be traced with the decisions before it: {}", r.0) })
                        }
                    }
                }
            };
            decisions.insert(id.to_string(), (conditions, outcome));
        }
        Ok(CampaignMapping { elf: elf.digest().to_string(), decisions, plan })
    }

    /// The merged plan, which the plugin reads and every trace is sealed to.
    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    /// The flight ELF's digest.
    pub fn elf_digest(&self) -> &str {
        &self.elf
    }

    /// Every declared decision in id order, with its declared condition count.
    pub fn decisions(&self) -> impl Iterator<Item = (&str, usize, &Outcome)> {
        self.decisions.iter().map(|(id, (n, o))| (id.as_str(), *n, o))
    }

    /// One decision's mapping, when it mapped and merged.
    pub fn mapping(&self, id: &str) -> Option<&ElfMapping> {
        match self.decisions.get(id) {
            Some((_, Outcome::Mapped(m))) => Some(m),
            _ => None,
        }
    }

    /// Decision `id`'s verdict from a reconstruction bound to the merged plan:
    /// the run, image and flight-identity checks of [`crate::verdict::flight_verdict`],
    /// against this campaign's plan.
    pub fn verdict(&self, rec: &Reconstruction, flight: &FlightElf, id: &str, form: Form) -> Result<FlightVerdict, String> {
        if flight.digest() != self.elf {
            return Err("the campaign was not mapped from this flight ELF".into());
        }
        let m = match self.decisions.get(id) {
            None => return Err(format!("decision {id} is not in the campaign")),
            Some((_, Outcome::Refused(r))) => return Err(format!("decision {id} was refused ({}): {}", r.code, r.detail)),
            Some((_, Outcome::Mapped(m))) => m,
        };
        contained(m.plan(), &self.plan).map_err(|e| format!("decision {id}: {e}"))?;
        flight_verdict_under(rec, m, &self.plan, flight, form)
    }
}

/// `own` is inside `merged` unchanged: its trees, every role at each of its
/// addresses, its captures, its leads, and the image, boundary, harness and
/// indirect-call sets. A merge that dropped or replaced any of them (a lead
/// overwritten by another decision's at the same address) would let the
/// trace be read with another decision's points, so it is refused here.
pub fn contained(own: &Plan, merged: &Plan) -> Result<(), String> {
    for (copy, d) in &own.decisions {
        if merged.decisions.get(copy) != Some(d) {
            return Err(format!("copy {copy} differs in the campaign plan"));
        }
    }
    for (addr, roles) in &own.roles {
        let there = merged.roles.get(addr).map_or(&[][..], |r| r.as_slice());
        if let Some(r) = roles.iter().find(|r| !there.contains(r)) {
            return Err(format!("the role {r:?} at {addr:#x} is not in the campaign plan"));
        }
    }
    for (addr, reg) in &own.capture {
        if merged.capture.get(addr) != Some(reg) {
            return Err(format!("the capture at {addr:#x} differs in the campaign plan"));
        }
    }
    for (addr, lead) in &own.leads {
        if merged.leads.get(addr) != Some(lead) {
            return Err(format!("the lead of {addr:#x} differs in the campaign plan"));
        }
    }
    if own.image != merged.image || own.boundary != merged.boundary || own.harness != merged.harness || own.indirect_calls != merged.indirect_calls {
        return Err("the image, boundary, harness or indirect calls differ in the campaign plan".into());
    }
    Ok(())
}

// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The trace view (T3): a fresh check's report, joined so that it can be
//! read from either end.
//! - **From the requirements:** one row per requirement, in the order of the
//!   hierarchy, with what it traces up to, what it is developed into (lower
//!   requirements and code), the test cases that verify it, the procedures
//!   that implement those cases, their executions, and the obligations that
//!   bear on it.
//! - **From the code:** one entry per analysed function, with the links that
//!   land on it, the requirements it is credited with implementing, and the
//!   obligations that bear on it.
//!
//! Nothing here decides an outcome. Every outcome is an obligation row of
//! the report, named by its index; every record, link and execution is the
//! report's, named the same way. What this adds is which of them belong
//! together, and how they are counted:
//! - a requirement's row holds its own obligations, those of each test case
//!   that verifies it, those of each procedure that implements one of those
//!   cases, and the `O-CODE-REQ` of each function credited with implementing
//!   it;
//! - a function holds its own `O-CODE-REQ` and the row of every requirement
//!   it is credited with implementing;
//! - each obligation is counted once in a row or a function, though a case,
//!   a procedure or a function shared by two rows is in both. The report's
//!   own counts, each obligation once, are the totals.
//!
//! Who links to whom is read through the same reverse links the obligations
//! were decided from, so a case listed beside a requirement is a case its
//! `O-REQ-NORMAL` or `O-REQ-ROB` counted.
//!
//! A link credits a function only where `O-CODE-REQ` would take it as
//! implementation: an `implements` link resolved to that function, with
//! nothing withholding credit (`no_credit`), to an active low-level
//! requirement. A link to any other requirement (high-level, system, or a
//! planned, draft or retired one) is among the function's `edges` and the
//! requirement's `code`, and credits nothing. An ambiguous link is listed
//! beside each function it could mean, and credits none of them.

use crate::check::{Counts, Report};
use crate::code::{CodeScope, Edge, Resolution, Role, Source};
use crate::model::{Class, Kind, Obligation};
use crate::obligations::reverse_of;
use butterfly_model::comments::{self, Read};
use butterfly_model::placement::tag_line;
use butterfly_model::reqmatrix::{scoped_lines, Scope};
use butterfly_model::Evidence;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

pub const VIEW_SCHEMA: &str = "butterfly-trace-view/1";

/// Where a requirement's row sits in the requirements view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Group {
    /// Under a system requirement, through the parents the records give.
    Hierarchy,
    /// A derived requirement that traces to no requirement above it, and
    /// what is developed from it.
    Derived,
    /// A requirement that is not derived and traces to no requirement the
    /// records hold one level up, and what is developed from it.
    Unparented,
}

/// One parent a requirement names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Up {
    pub id: String,
    /// The record, when one that is not retired has the ID and is of the
    /// kind one level up (a system requirement for a high-level one, a
    /// high-level requirement for a low-level one): a parent the obligations
    /// and the hierarchy take as one. `None` otherwise.
    pub record: Option<usize>,
}

/// One requirement, as the requirements view lists it. Every number in it is
/// an index into the report: `record`, `down`, `cases` and `procedures` into
/// `records`, `code` into `edges`, `executions` into `executions`,
/// `obligations` into `obligations`; `functions` is an index into this
/// view's `functions`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReqRow {
    pub id: String,
    pub record: usize,
    pub group: Group,
    /// 0 for a row with no parent shown above it, one more per level below.
    pub depth: usize,
    pub up: Vec<Up>,
    /// The requirements one level down whose `parents` name it.
    pub down: Vec<usize>,
    /// Every `implements` link naming it: claims and tags, however they
    /// resolved.
    pub code: Vec<usize>,
    /// The functions credited with implementing it.
    pub functions: Vec<usize>,
    /// The test cases whose `verifies` names it.
    pub cases: Vec<usize>,
    /// The procedures that implement one of those cases.
    pub procedures: Vec<usize>,
    /// The executions of those procedures that list one of those cases.
    pub executions: Vec<usize>,
    pub obligations: Vec<usize>,
    pub counts: Counts,
}

/// One analysed function, as the code view lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FnTrace {
    /// Its `O-CODE-REQ` item.
    pub item: String,
    /// The evidence's ids for it and its file.
    pub function_id: usize,
    pub file_id: usize,
    /// Relative to the source root; absent outside it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub scope: CodeScope,
    pub lines: (u32, u32),
    /// Its `O-CODE-REQ` row.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub obligation: Option<usize>,
    /// Every link resolved to it or to lines inside it, of either role.
    pub edges: Vec<usize>,
    /// Every link that could mean it and is ambiguous: it credits nothing.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ambiguous: Vec<usize>,
    /// The requirements it is credited with implementing, in link order: the
    /// active low-level requirements its `O-CODE-REQ` counts.
    pub requirements: Vec<String>,
    /// For each of them, the lines of it that requirement claims: filled
    /// where the view is built with its evidence (`build_with`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub claims: BTreeMap<String, Claim>,
    pub obligations: Vec<usize>,
    pub counts: Counts,
}

/// The lines of a function a requirement credited to it claims, and what
/// placed them: what a test must reach for that requirement (T3 reach).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Claim {
    /// Instrumented lines only, as the requirements panel counts them
    /// (`reqmatrix::scoped_lines`): a line with no code is no line to reach.
    pub lines: Vec<u32>,
    pub how: How,
}

/// What placed a requirement's lines in a function: only the links that
/// credit it there, never what the ingest happened to read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum How {
    /// A tag on the function: all of it.
    Function,
    /// Tags in its body, each about the line `tag_line` gives it.
    Tags { tags: Vec<TagAt> },
    /// A record names the function, and no tag places it: all of it.
    Record,
}

/// A tag in a function's body: its line, and the line it is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct TagAt {
    pub line: u32,
    pub at: u32,
}

/// The trace view of one report.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub schema: &'static str,
    /// In the order the requirements view lists them: the hierarchy from
    /// each system requirement down, then the derived, then the unparented.
    pub rows: Vec<ReqRow>,
    /// In the order the check decided `O-CODE-REQ` for them.
    pub functions: Vec<FnTrace>,
}

/// The function an edge credits, when it credits one, by `O-CODE-REQ`'s rule
/// (`code::code_req`): an `implements` link, resolved, with nothing
/// withholding credit, to an active low-level requirement.
fn credits(r: &Report, index: &BTreeMap<&str, usize>, e: &Edge) -> Option<usize> {
    let req = &r.records[*index.get(e.requirement.as_str())?];
    if req.kind != Some(Kind::LowLevel) || req.class != Class::Active {
        return None;
    }
    match (&e.role, &e.resolution, &e.no_credit) {
        (Role::Implements, Resolution::Resolved { place }, None) => Some(place.function_id),
        _ => None,
    }
}

/// What each requirement credited to function `fid` claims of it: placed by
/// the links that credit it there (as `credits` decides), each tag in the
/// body about the line the ingest's rule gives it (`tag_line`), and counted
/// over the lines the requirements panel counts (`scoped_lines`). A tag on
/// the function, or a record with no tag to place it, claims all of it.
fn claims_of(
    r: &Report,
    index: &BTreeMap<&str, usize>,
    ev: &Evidence,
    fid: usize,
    edges: &[usize],
    requirements: &[String],
    sources: &mut BTreeMap<usize, Read>,
) -> BTreeMap<String, Claim> {
    let mut out = BTreeMap::new();
    let Some(func) = ev.functions.get(fid).filter(|f| f.id == fid) else { return out };
    let Some(file) = ev.files.get(func.file_id) else { return out };
    let code = sources.entry(func.file_id).or_insert_with(|| comments::read(&file.text, &[]));
    let end = func.line_end.min(u32::try_from(file.text.len()).unwrap_or(u32::MAX));
    let has_code = |l: u32| l > 0 && file.lines.get((l - 1) as usize).is_some_and(|c| c.count.is_some());
    for req in requirements {
        let (mut on_function, mut tags) = (false, BTreeSet::new());
        for &i in edges {
            let e = &r.edges[i];
            if e.requirement != *req || credits(r, index, e) != Some(fid) {
                continue;
            }
            let Resolution::Resolved { place } = &e.resolution else { continue };
            match (&e.source, place.whole) {
                (Source::Tag { .. }, true) => on_function = true,
                (Source::Tag { .. }, false) => {
                    tags.insert(TagAt { line: place.lines.0, at: tag_line(code, place.lines.0, end, has_code) });
                }
                // a record's claim names the function, and places no line
                (Source::Yaml { .. }, _) => {}
            }
        }
        let (scope, how) = if on_function {
            (Scope::Whole, How::Function)
        } else if !tags.is_empty() {
            (Scope::Lines(tags.iter().map(|t| t.at).collect()), How::Tags { tags: tags.into_iter().collect() })
        } else {
            (Scope::Whole, How::Record)
        };
        out.insert(req.clone(), Claim { lines: scoped_lines(ev, fid, &scope), how });
    }
    out
}

/// The kind of a requirement's parents: one level up.
fn parent_kind(k: Option<Kind>) -> Option<Kind> {
    match k {
        Some(Kind::HighLevel) => Some(Kind::System),
        Some(Kind::LowLevel) => Some(Kind::HighLevel),
        _ => None,
    }
}

fn counts(r: &Report, rows: &BTreeSet<usize>) -> Counts {
    Counts::of(rows.iter().map(|&i| &r.obligations[i]))
}

/// The trace view of `r`. Build it only from a report the caller has shown
/// to be current (`sidecar::currency`): the view adds no check of its own.
pub fn build(r: &Report) -> View {
    build_with(r, None)
}

/// The view, with each function's `claims` where `ev` is the evidence the
/// report was checked against.
pub fn build_with(r: &Report, ev: Option<&Evidence>) -> View {
    let rev = reverse_of(&r.records);
    let index: BTreeMap<&str, usize> = r.records.iter().enumerate().map(|(i, x)| (x.id.as_str(), i)).collect();
    let live = |id: &str| index.get(id).copied().filter(|&i| r.records[i].class != Class::Retired);
    let is_req = |i: usize| r.records[i].class != Class::Retired && r.records[i].kind.is_some_and(Kind::is_requirement);

    // Each list is read once, into an index, so that the view of a large
    // record set is built in one pass over each rather than one per row.
    let mut by_item: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (k, o) in r.obligations.iter().enumerate() {
        by_item.entry(o.item.as_str()).or_default().push(k);
    }
    let mut on_function: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut maybe_function: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut implementing: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (k, e) in r.edges.iter().enumerate() {
        match &e.resolution {
            Resolution::Resolved { place } => on_function.entry(place.function_id).or_default().push(k),
            Resolution::Ambiguous { candidates } => {
                let mut ids: Vec<usize> = candidates.iter().map(|p| p.function_id).collect();
                ids.dedup();
                for id in ids {
                    maybe_function.entry(id).or_default().push(k);
                }
            }
            _ => {}
        }
        if e.role == Role::Implements {
            implementing.entry(e.requirement.as_str()).or_default().push(k);
        }
    }
    let mut of_procedure: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (k, x) in r.executions.iter().enumerate() {
        of_procedure.entry(x.procedure.as_str()).or_default().push(k);
    }

    // ---- the functions ----
    // each file's code, comments taken out, read once for the tags in it
    let mut sources: BTreeMap<usize, Read> = BTreeMap::new();
    let mut functions: Vec<FnTrace> = r
        .functions
        .iter()
        .map(|f| {
            let edges = on_function.get(&f.function_id).cloned().unwrap_or_default();
            let mut ambiguous = maybe_function.get(&f.function_id).cloned().unwrap_or_default();
            ambiguous.dedup();
            let mut requirements: Vec<String> = Vec::new();
            for &i in &edges {
                let e = &r.edges[i];
                if credits(r, &index, e) == Some(f.function_id) && !requirements.contains(&e.requirement) {
                    requirements.push(e.requirement.clone());
                }
            }
            let claims = ev.map(|ev| claims_of(r, &index, ev, f.function_id, &edges, &requirements, &mut sources)).unwrap_or_default();
            let obligation = by_item.get(f.item.as_str()).and_then(|rows| rows.iter().copied().find(|&o| r.obligations[o].obligation == Obligation::CodeReq));
            FnTrace {
                item: f.item.clone(),
                function_id: f.function_id,
                file_id: f.file_id,
                file: f.file.clone(),
                scope: f.scope,
                lines: f.lines,
                obligation,
                edges,
                ambiguous,
                requirements,
                claims,
                obligations: Vec::new(),
                counts: Counts::default(),
            }
        })
        .collect();

    // ---- the rows, in the order of the hierarchy ----
    let mut order: Vec<(usize, Group, usize)> = Vec::new();
    let mut placed = vec![false; r.records.len()];
    // `root` and what is developed from it, depth first, each requirement
    // once: under the first parent that reaches it
    let mut place = |root: usize, group: Group| {
        let mut stack = vec![(root, 0usize)];
        while let Some((i, depth)) = stack.pop() {
            if std::mem::replace(&mut placed[i], true) {
                continue;
            }
            order.push((i, group, depth));
            let children = rev.children.get(r.records[i].id.as_str()).map(Vec::as_slice).unwrap_or_default();
            stack.extend(children.iter().rev().filter_map(|c| index.get(c.id.as_str())).map(|&c| (c, depth + 1)));
        }
    };
    // a requirement placed under a requirement the records hold, one level
    // up and not retired; under a retired one it has no parent to be shown
    // beneath
    let has_parent: BTreeSet<&str> = rev.children.iter().filter(|(p, _)| live(p).is_some()).flat_map(|(_, c)| c.iter().map(|c| c.id.as_str())).collect();
    let reqs: Vec<usize> = (0..r.records.len()).filter(|&i| is_req(i)).collect();
    for &i in reqs.iter().filter(|&&i| r.records[i].kind == Some(Kind::System)) {
        place(i, Group::Hierarchy);
    }
    for &i in reqs.iter().filter(|&&i| r.records[i].derived && !has_parent.contains(r.records[i].id.as_str())) {
        place(i, Group::Derived);
    }
    for &i in reqs.iter().filter(|&&i| !has_parent.contains(r.records[i].id.as_str())) {
        place(i, Group::Unparented);
    }
    // Every requirement is placed by now: one with a live parent is placed
    // under it, the levels running one way from a system requirement, which
    // has none. This keeps that true, so a row is never dropped.
    for &i in &reqs {
        place(i, Group::Unparented);
    }

    let mut credited: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (k, f) in functions.iter().enumerate() {
        for q in &f.requirements {
            credited.entry(q.as_str()).or_default().push(k);
        }
    }

    let mut rows: Vec<ReqRow> = Vec::new();
    for (i, group, depth) in order {
        let rec = &r.records[i];
        let id = rec.id.as_str();
        let want = parent_kind(rec.kind);
        let mut up: Vec<Up> = Vec::new();
        for p in &rec.parents {
            if !up.iter().any(|u| u.id == p.id) {
                up.push(Up { id: p.id.clone(), record: live(&p.id).filter(|&j| want.is_some() && r.records[j].kind == want) });
            }
        }
        // each once, though a record may name the same parent or the same
        // requirement twice
        let mut down: Vec<usize> = Vec::new();
        for c in rev.children.get(id).map(Vec::as_slice).unwrap_or_default().iter().filter_map(|c| index.get(c.id.as_str()).copied()) {
            if !down.contains(&c) {
                down.push(c);
            }
        }
        let code = implementing.get(id).cloned().unwrap_or_default();
        let fns = credited.get(id).cloned().unwrap_or_default();
        let mut cases: Vec<usize> = Vec::new();
        for c in rev.verifiers.get(id).map(Vec::as_slice).unwrap_or_default().iter().filter_map(|c| index.get(c.id.as_str()).copied()) {
            if !cases.contains(&c) {
                cases.push(c);
            }
        }
        let mut procedures: Vec<usize> = Vec::new();
        for &c in &cases {
            for p in rev.implementers.get(r.records[c].id.as_str()).map(Vec::as_slice).unwrap_or_default() {
                if let Some(&p) = index.get(p.id.as_str()) {
                    if !procedures.contains(&p) {
                        procedures.push(p);
                    }
                }
            }
        }
        procedures.sort_unstable();
        let case_ids: BTreeSet<&str> = cases.iter().map(|&c| r.records[c].id.as_str()).collect();
        let proc_ids: BTreeSet<&str> = procedures.iter().map(|&p| r.records[p].id.as_str()).collect();
        let mut executions: Vec<usize> = proc_ids
            .iter()
            .flat_map(|p| of_procedure.get(p).map(Vec::as_slice).unwrap_or_default())
            .copied()
            // an execution of a case its procedure implements: one of a case
            // it does not is TR-L-07, and runs nothing for that case
            .filter(|&k| {
                let x = &r.executions[k];
                x.cases.iter().any(|c| case_ids.contains(c.as_str()) && rev.implementers.get(c.as_str()).is_some_and(|ps| ps.iter().any(|p| p.id == x.procedure)))
            })
            .collect();
        executions.sort_unstable();
        let mut obligations: BTreeSet<usize> = BTreeSet::new();
        // A record's own rows; an O-CODE-REQ item is a function's name, never
        // a record's ID, but is kept out by kind all the same.
        for it in std::iter::once(id).chain(case_ids.iter().copied()).chain(proc_ids.iter().copied()) {
            obligations.extend(by_item.get(it).map(Vec::as_slice).unwrap_or_default().iter().copied().filter(|&o| r.obligations[o].obligation != Obligation::CodeReq));
        }
        for &f in &fns {
            obligations.extend(functions[f].obligation);
        }
        let counted = counts(r, &obligations);
        rows.push(ReqRow {
            id: id.to_string(),
            record: i,
            group,
            depth,
            up,
            down,
            code,
            functions: fns,
            cases,
            procedures,
            executions,
            obligations: obligations.into_iter().collect(),
            counts: counted,
        });
    }

    // ---- what bears on each function ----
    let row_of: BTreeMap<&str, usize> = rows.iter().enumerate().map(|(k, w)| (w.id.as_str(), k)).collect();
    let mut bearing: Vec<BTreeSet<usize>> = Vec::with_capacity(functions.len());
    for f in &functions {
        let mut obligations: BTreeSet<usize> = f.obligation.into_iter().collect();
        for q in &f.requirements {
            if let Some(&k) = row_of.get(q.as_str()) {
                obligations.extend(rows[k].obligations.iter().copied());
            }
        }
        bearing.push(obligations);
    }
    for (f, obligations) in functions.iter_mut().zip(bearing) {
        f.counts = counts(r, &obligations);
        f.obligations = obligations.into_iter().collect();
    }

    View { schema: VIEW_SCHEMA, rows, functions }
}

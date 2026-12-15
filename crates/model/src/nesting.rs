// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Whose code a line is, where more than one function holds it.
//!
//! Coverage counts lines of a file; it does not say which function's code
//! on a line ran. Two functions written on one line share it, as a closure
//! shares lines with the function it is in. A hit on such a line is a
//! function's own only where the evidence shows the other's code to be its
//! own source text: the same function compiled again, a copy written at the
//! same place (a template's instances), or code that lies within it (a
//! closure). The trace's tag placement, the requirements matrix and the
//! viewer ask this one question, and answer it here (the viewer's copy is
//! `fnPartOf` in ui/app.js).

use crate::{Evidence, Function};

/// Two functions written at the same place to the column: one source text,
/// as a template's instances have, or the functions one macro call writes.
/// A tag in that text is in each of them. Without columns, the same lines
/// may hold different code, so this needs them.
pub fn colocated(a: &Function, b: &Function) -> bool {
    a.file_id == b.file_id
        && (a.line_start, a.line_end) == (b.line_start, b.line_end)
        && a.col_start.is_some()
        && a.col_end.is_some()
        && (a.col_start, a.col_end) == (b.col_start, b.col_end)
}

/// Does the evidence show `inner`'s code to lie within `outer`'s, as a
/// closure lies in its function? Lines in common are not enough: two
/// functions written on one line share it, and neither holds the other. It
/// takes one of these:
/// - their columns put one inside the other;
/// - `inner`'s lines lie strictly inside `outer`'s;
/// - `inner`'s name continues `outer`'s path (`outer::{closure#0}`), and
///   its lines lie within `outer`'s.
pub fn within(inner: &Function, outer: &Function) -> bool {
    let at = |f: &Function| (f.file_id, f.line_start, f.line_end, f.col_start, f.col_end);
    if inner.file_id != outer.file_id || at(inner) == at(outer) {
        return false;
    }
    if !(outer.line_start <= inner.line_start && inner.line_end <= outer.line_end) {
        return false;
    }
    let strictly = outer.line_start < inner.line_start && inner.line_end < outer.line_end;
    let columns = match (outer.col_start, outer.col_end, inner.col_start, inner.col_end) {
        (Some(os), Some(oe), Some(is), Some(ie)) => (outer.line_start, os) <= (inner.line_start, is) && (inner.line_end, ie) <= (outer.line_end, oe),
        _ => false,
    };
    let named = inner.name.strip_prefix(outer.name.as_str()).is_some_and(|rest| rest.len() > 2 && rest.starts_with("::"));
    strictly || columns || named
}

/// One function compiled more than once: the same file, lines, columns and
/// name (#22).
pub fn same_declaration(a: &Function, b: &Function) -> bool {
    (a.file_id, a.line_start, a.line_end, a.col_start, a.col_end) == (b.file_id, b.line_start, b.line_end, b.col_start, b.col_end) && a.name == b.name
}

/// Is code of `other` on a line `f` holds `f`'s own source text?
pub fn part_of(other: &Function, f: &Function) -> bool {
    same_declaration(other, f) || colocated(other, f) || within(other, f)
}

/// What a hit on a line of a function tells of that function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Owner {
    /// The function ran, and no other code that ran holds the line.
    Its,
    /// The function did not run: the hit is another's.
    NotRun,
    /// It ran, and so did these other functions holding the line, whose
    /// code is not its own: line coverage cannot tell whose the hit is.
    Unclear(Vec<usize>),
}

/// Whose is a hit on line `ln` of function `f`, given the functions that
/// ran (`ran`: a test's entered functions, or those whose count is above
/// zero)? Only `f`'s where `f` ran and every other function that ran and
/// holds `ln` is part of `f`'s own text.
pub fn owner(ev: &Evidence, ran: &[usize], f: usize, ln: u32) -> Owner {
    let Some(func) = ev.functions.get(f) else { return Owner::NotRun };
    if !ran.contains(&f) {
        return Owner::NotRun;
    }
    let others: Vec<usize> = ran
        .iter()
        .copied()
        .filter(|&g| g != f)
        .filter(|&g| ev.functions.get(g).is_some_and(|o| o.file_id == func.file_id && o.line_start <= ln && ln <= o.line_end && !part_of(o, func)))
        .collect();
    if others.is_empty() {
        Owner::Its
    } else {
        Owner::Unclear(others)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn func(name: &str, lines: (u32, u32), cols: Option<(u32, u32)>) -> Function {
        Function { name: name.into(), line_start: lines.0, line_end: lines.1, col_start: cols.map(|c| c.0), col_end: cols.map(|c| c.1), ..Default::default() }
    }

    #[test]
    fn functions_written_at_one_place_to_the_column_share_their_text() {
        let c = Some((27, 38));
        assert!(colocated(&func("int f<1>()", (2, 2), c), &func("int f<2>()", (2, 2), c)));
        assert!(!colocated(&func("f", (1, 1), None), &func("g", (1, 1), None)), "without columns the same lines may hold different code");
        assert!(!colocated(&func("f", (1, 1), Some((1, 20))), &func("g", (1, 1), Some((22, 40)))));
    }

    #[test]
    fn nesting_takes_evidence_beyond_lines_in_common() {
        let outer = func("outer", (1, 6), None);
        assert!(within(&func("outer::{closure#0}", (3, 5), None), &outer), "strictly inside");
        assert!(within(&func("outer::{closure#0}", (3, 6), None), &outer), "named, and ending on its last line");
        assert!(!within(&func("other", (3, 6), None), &outer), "unnamed, sharing its last line");
        // two functions on one line: neither holds the other
        assert!(!within(&func("g", (1, 1), None), &func("f", (1, 1), None)));
        assert!(!within(&func("f", (1, 1), None), &func("g", (1, 1), None)));
        // columns decide
        assert!(within(&func("g", (1, 1), Some((20, 30))), &func("f", (1, 1), Some((10, 40)))));
        assert!(!within(&func("g", (1, 1), Some((20, 30))), &func("f", (1, 1), Some((1, 15)))));
    }

    /// Evidence holding these functions, all in file 0, ids in order.
    fn ev(fns: Vec<Function>) -> Evidence {
        Evidence { functions: fns.into_iter().enumerate().map(|(id, f)| Function { id, ..f }).collect(), ..Default::default() }
    }

    #[test]
    fn a_hit_is_a_functions_own_only_where_no_other_code_that_ran_holds_the_line() {
        // two functions on one line, without columns
        let e = ev(vec![func("f", (1, 1), None), func("g", (1, 1), None)]);
        assert_eq!(owner(&e, &[1], 0, 1), Owner::NotRun, "only g ran: the hit is g's");
        assert_eq!(owner(&e, &[0, 1], 0, 1), Owner::Unclear(vec![1]), "both ran: not told apart");
        assert_eq!(owner(&e, &[0], 0, 1), Owner::Its);
        // the same, told apart by their columns only where one holds the other
        let e = ev(vec![func("f", (1, 1), Some((1, 20))), func("g", (1, 1), Some((22, 40)))]);
        assert_eq!(owner(&e, &[0, 1], 0, 1), Owner::Unclear(vec![1]));
        // a closure in f is f's own text; f in a closure's line is not the closure's
        let e = ev(vec![func("outer", (1, 6), None), func("outer::{closure#0}", (3, 3), None)]);
        assert_eq!(owner(&e, &[0, 1], 0, 3), Owner::Its, "the closure is outer's own code");
        assert_eq!(owner(&e, &[0, 1], 1, 3), Owner::Unclear(vec![0]), "outer's own code shares the closure's line");
        // a template's instances, written at one place, are one text
        let c = Some((27, 38));
        let e = ev(vec![func("int f<1>()", (2, 2), c), func("int f<2>()", (2, 2), c)]);
        assert_eq!(owner(&e, &[0, 1], 0, 2), Owner::Its);
        // one function compiled twice
        let e = ev(vec![func("id", (1, 3), None), func("id", (1, 3), None)]);
        assert_eq!(owner(&e, &[0, 1], 0, 2), Owner::Its);
        // another function that ran elsewhere in the file is no matter
        let e = ev(vec![func("f", (1, 3), None), func("g", (5, 9), None)]);
        assert_eq!(owner(&e, &[0, 1], 0, 2), Owner::Its);
    }
}

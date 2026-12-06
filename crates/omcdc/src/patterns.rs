//! Pattern decisions: refutability and condition counts (design §3.2, v2
//! groundwork). The rules are those of Zaeske, Albini, Gilcher and Durak,
//! *Towards Modified Condition/Decision Coverage of Rust* (2024), §4.2–4.4:
//!
//! - A refutable pattern is a decision; an irrefutable one is not.
//! - The conditions of a pattern decision are its *directly refutable*
//!   sub-patterns: those that can fail on their own value. An indirectly
//!   refutable wrapper (a tuple, a single-variant struct, a reference, a
//!   binding `x @ p`) adds no condition; its children do.
//!
//! v1 *inventories* pattern decisions and reports them "not analysed"
//! (BF-OMCDC-005); it does not measure them. This module fixes the counts
//! the v2 measurement must reach, so they can be tested now.
//!
//! Deciding the kind of a pattern needs type information: whether an
//! identifier is a binding or a path, a range's coverage of its type, an
//! enum's variant count, and whether a slice is an array. The caller supplies
//! these facts in the [`Pat`] tree; in the tool they come from the compiler
//! (BF-OMCDC-001).

/// A pattern, with the type facts its refutability depends on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pat {
    /// `0x7F`, `'A'`, `true`, `b"ELF"`: directly refutable.
    Literal,
    /// `x`, `mut y`, `ref z`: binds, irrefutable.
    Ident,
    /// `_`: irrefutable.
    Wildcard,
    /// `..` inside a tuple, struct or slice: irrefutable by itself.
    Rest,
    /// `100..=5000`, `..10`, `'a'..='z'`. Irrefutable only when the range
    /// covers every value of the matched type (`0..=255` on `u8`).
    Range { covers_type: bool },
    /// A path: a `const` (directly refutable: `x == MAX` is a runtime
    /// comparison of a non-constant operand), a unit struct (irrefutable),
    /// or an enum variant (refutable iff the enum has more than one variant).
    Path(PathKind),
    /// A tuple, tuple struct or enum payload (`(a, b)`, `Some(x)`,
    /// `Packet(h, c)`), or a struct pattern (`Header { version: 2, .. }`):
    /// one discriminant condition when the type is an enum with more than one
    /// variant, plus the children's conditions.
    Composite { variants: usize, fields: Vec<Pat> },
    /// `&p`, `&mut p`: delegates to `p`.
    Ref(Box<Pat>),
    /// `[a, b, .., z]` on a fixed array `[T; N]` (`fixed: true`: no length
    /// condition) or a slice `&[T]` (`fixed: false`: one length condition,
    /// `len == k` without `..` and `len >= k` with it, none for `[..]`).
    Slice { fixed: bool, elems: Vec<Pat> },
    /// `p1 | p2 | …`: each alternative's conditions. An or-pattern whose
    /// alternatives together cover the type (`A | B` on a two-variant enum)
    /// is irrefutable (`exhaustive: true`).
    Or { alts: Vec<Pat>, exhaustive: bool },
    /// `x @ p`: delegates to `p`.
    Bind(Box<Pat>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathKind {
    Const,
    UnitStruct,
    EnumVariant { variants: usize },
}

impl Pat {
    /// The number of conditions this pattern contributes to its decision.
    pub fn conditions(&self) -> usize {
        match self {
            Pat::Literal => 1,
            Pat::Ident | Pat::Wildcard | Pat::Rest => 0,
            Pat::Range { covers_type } => usize::from(!covers_type),
            Pat::Path(PathKind::Const) => 1,
            Pat::Path(PathKind::UnitStruct) => 0,
            Pat::Path(PathKind::EnumVariant { variants }) => usize::from(*variants > 1),
            Pat::Composite { variants, fields } => usize::from(*variants > 1) + fields.iter().map(Pat::conditions).sum::<usize>(),
            Pat::Ref(p) | Pat::Bind(p) => p.conditions(),
            Pat::Slice { fixed, elems } => {
                // A rest may be bound (`tail @ ..`): still a rest, so
                // `let [tail @ ..] = slice` has no length condition
                // (prototype review 2).
                let is_rest = |e: &Pat| matches!(e, Pat::Rest) || matches!(e, Pat::Bind(inner) if **inner == Pat::Rest);
                let non_rest = elems.iter().filter(|e| !is_rest(e)).count();
                let has_rest = elems.iter().any(is_rest);
                let length = !fixed && !(has_rest && non_rest == 0);
                usize::from(length) + elems.iter().map(Pat::conditions).sum::<usize>()
            }
            Pat::Or { alts, exhaustive } => {
                if *exhaustive {
                    0
                } else {
                    alts.iter().map(Pat::conditions).sum()
                }
            }
        }
    }

    /// Refutable patterns are decisions (§4.4).
    pub fn refutable(&self) -> bool {
        self.conditions() > 0
    }
}

/// A `match` arm or `if let`: the pattern's conditions and the guard's
/// conditions together form one decision, as
/// `pattern && guard` (C_pat && C_guard…).
pub fn arm_conditions(pat: &Pat, guard: Option<&crate::decision::Decision>) -> usize {
    pat.conditions() + guard.map(|g| g.conditions).unwrap_or(0)
}

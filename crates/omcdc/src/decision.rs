//! Source decisions and the evaluation rule (BF-OMCDC-051, 058).
//!
//! A decision is a tree over its conditions. The tree, not the object code,
//! fixes which conditions one evaluation evaluates:
//!
//! - `Cond(i)` is evaluated, and its value observed.
//! - `Not(e)` evaluates `e`.
//! - `e1 && e2` evaluates `e1`, and `e2` only when `e1` is true.
//! - `e1 || e2` evaluates `e1`, and `e2` only when `e1` is false.
//! - eager `e1 & e2`, `e1 | e2` and `e1 ^ e2` evaluate both operand *expressions*, each
//!   under these same rules, so a lazy operator inside an operand still
//!   short-circuits: in `(a && b) & c`, `c` is always evaluated and `b` is
//!   skipped when `a` is false (H81).
//!
//! Conditions are numbered from 0 in source order (left to right).

use std::fmt;

/// A decision's expression tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr {
    /// Condition `i`, numbered in source order from 0.
    Cond(usize),
    Not(Box<Expr>),
    /// `&&`
    And(Box<Expr>, Box<Expr>),
    /// `||`
    Or(Box<Expr>, Box<Expr>),
    /// `&` on `bool`
    EagerAnd(Box<Expr>, Box<Expr>),
    /// `|` on `bool`
    EagerOr(Box<Expr>, Box<Expr>),
    /// `^` on `bool`: both operands are always evaluated.
    EagerXor(Box<Expr>, Box<Expr>),
}

/// One condition's state in one evaluation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Val {
    /// Not evaluated, under source semantics: off the path the walk took.
    NotEvaluated,
    /// Evaluated, with the value observed in the trace.
    Observed(bool),
    /// Evaluated, but constant at this compiled copy's call site
    /// (`const-at-site`, BF-OMCDC-056). A fixed value can complete a pair for
    /// another condition, but never proves its own condition (H75).
    Fixed(bool),
}

impl Val {
    /// The value, when the condition was evaluated.
    pub fn value(self) -> Option<bool> {
        match self {
            Val::NotEvaluated => None,
            Val::Observed(v) | Val::Fixed(v) => Some(v),
        }
    }
}

/// Why a walk could not produce a vector.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WalkError {
    /// The walk needed condition `i`, and nothing gave its value: the
    /// evaluation is incomplete (BF-OMCDC-051).
    Missing(usize),
    /// Condition `i` is outside the decision's numbering.
    OutOfRange(usize),
}

impl fmt::Display for WalkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WalkError::Missing(i) => write!(f, "condition {i} is on the evaluated path but has no value"),
            WalkError::OutOfRange(i) => write!(f, "condition {i} is not a condition of this decision"),
        }
    }
}

/// A decision: its tree and its number of conditions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub expr: Expr,
    pub conditions: usize,
}

/// The result of walking a decision: which conditions were evaluated, with
/// their values, and the outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Walk {
    pub values: Vec<Val>,
    pub outcome: bool,
}

impl Decision {
    /// A decision over `expr`, numbering its conditions. Refuses a tree whose
    /// conditions are not exactly `0..n`, each once, in source order.
    pub fn new(expr: Expr) -> Result<Decision, String> {
        let mut seen = Vec::new();
        collect(&expr, &mut seen);
        for (pos, &i) in seen.iter().enumerate() {
            if i != pos {
                return Err(format!("conditions must be numbered 0..n in source order, each once; found {seen:?}"));
            }
        }
        Ok(Decision { conditions: seen.len(), expr })
    }

    /// Walk the decision under the evaluation rule, reading each condition's
    /// value from `value` only when the rule evaluates it. `value(i)` returns
    /// `None` when nothing observed condition `i`; `Some((v, fixed))` otherwise.
    ///
    /// The returned vector marks every condition the rule did not reach as
    /// [`Val::NotEvaluated`], whatever `value` would have said for it: a value
    /// the object code computed off the path does not enter the vector
    /// (BF-OMCDC-051; its safety is BF-OMCDC-022's business, not this one's).
    pub fn walk<F>(&self, mut value: F) -> Result<Walk, WalkError>
    where
        F: FnMut(usize) -> Option<(bool, bool)>,
    {
        let mut values = vec![Val::NotEvaluated; self.conditions];
        let outcome = eval(&self.expr, &mut value, &mut values)?;
        Ok(Walk { values, outcome })
    }

    /// Walk with every condition known (a test oracle, or a source-level
    /// observation): `inputs[i]` is condition `i`'s value if it is evaluated.
    pub fn walk_inputs(&self, inputs: &[bool]) -> Result<Walk, WalkError> {
        self.walk(|i| inputs.get(i).map(|&v| (v, false)))
    }

    /// The outcome the tree gives for `values`, which must hold a value for
    /// every condition the rule evaluates. Used by the outcome check
    /// (BF-OMCDC-052.1).
    pub fn outcome_of(&self, values: &[Val]) -> Result<bool, WalkError> {
        self.walk(|i| values.get(i).and_then(|v| v.value().map(|b| (b, false)))).map(|w| w.outcome)
    }
}

fn collect(e: &Expr, out: &mut Vec<usize>) {
    match e {
        Expr::Cond(i) => out.push(*i),
        Expr::Not(x) => collect(x, out),
        Expr::And(l, r) | Expr::Or(l, r) | Expr::EagerAnd(l, r) | Expr::EagerOr(l, r) | Expr::EagerXor(l, r) => {
            collect(l, out);
            collect(r, out);
        }
    }
}

fn eval<F>(e: &Expr, value: &mut F, values: &mut [Val]) -> Result<bool, WalkError>
where
    F: FnMut(usize) -> Option<(bool, bool)>,
{
    match e {
        Expr::Cond(i) => {
            let slot = values.get_mut(*i).ok_or(WalkError::OutOfRange(*i))?;
            let (v, fixed) = value(*i).ok_or(WalkError::Missing(*i))?;
            *slot = if fixed { Val::Fixed(v) } else { Val::Observed(v) };
            Ok(v)
        }
        Expr::Not(x) => Ok(!eval(x, value, values)?),
        Expr::And(l, r) => Ok(eval(l, value, values)? && eval(r, value, values)?),
        Expr::Or(l, r) => Ok(eval(l, value, values)? || eval(r, value, values)?),
        Expr::EagerAnd(l, r) => {
            let a = eval(l, value, values)?;
            let b = eval(r, value, values)?;
            Ok(a & b)
        }
        Expr::EagerOr(l, r) => {
            let a = eval(l, value, values)?;
            let b = eval(r, value, values)?;
            Ok(a | b)
        }
        Expr::EagerXor(l, r) => {
            let a = eval(l, value, values)?;
            let b = eval(r, value, values)?;
            Ok(a ^ b)
        }
    }
}

/// A small parser for decision text, for tests and fixtures: conditions are
/// single lowercase letters numbered in order of appearance (`a` is 0 only if
/// it comes first). Operators: `!`, `&&`, `||`, `&`, `^`, `|`, parentheses.
/// Precedence follows Rust: `!` > `&` > `^` > `|` > `&&` > `||`. Whitespace
/// separates tokens: `a & & b` is two `&`, not `&&` (M7).
pub fn parse(text: &str) -> Result<Decision, String> {
    let toks = tokenize(text)?;
    let mut p = Parser { toks, pos: 0, names: Vec::new() };
    let e = p.lazy_or()?;
    if p.pos != p.toks.len() {
        return Err(format!("unexpected {:?} at token {}", p.toks[p.pos], p.pos));
    }
    Decision::new(e)
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Name(char),
    Not,
    AndAnd,
    OrOr,
    And,
    Xor,
    Or,
    Open,
    Close,
}

fn tokenize(s: &str) -> Result<Vec<Tok>, String> {
    let c: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if c[i].is_whitespace() {
            i += 1;
            continue;
        }
        // Two-character operators only when the characters are adjacent.
        let two = (c[i], c.get(i + 1).copied());
        let t = match two {
            ('&', Some('&')) => {
                i += 1;
                Tok::AndAnd
            }
            ('|', Some('|')) => {
                i += 1;
                Tok::OrOr
            }
            ('&', _) => Tok::And,
            ('^', _) => Tok::Xor,
            ('|', _) => Tok::Or,
            ('!', _) => Tok::Not,
            ('(', _) => Tok::Open,
            (')', _) => Tok::Close,
            (ch, _) if ch.is_ascii_lowercase() => Tok::Name(ch),
            (ch, _) => return Err(format!("unexpected character {ch:?}")),
        };
        out.push(t);
        i += 1;
    }
    Ok(out)
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
    names: Vec<char>,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }
    fn eat(&mut self, t: &Tok) -> bool {
        if self.peek() == Some(t) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn lazy_or(&mut self) -> Result<Expr, String> {
        let mut l = self.lazy_and()?;
        while self.eat(&Tok::OrOr) {
            l = Expr::Or(Box::new(l), Box::new(self.lazy_and()?));
        }
        Ok(l)
    }
    fn lazy_and(&mut self) -> Result<Expr, String> {
        let mut l = self.eager_or()?;
        while self.eat(&Tok::AndAnd) {
            l = Expr::And(Box::new(l), Box::new(self.eager_or()?));
        }
        Ok(l)
    }
    fn eager_or(&mut self) -> Result<Expr, String> {
        let mut l = self.eager_xor()?;
        while self.eat(&Tok::Or) {
            l = Expr::EagerOr(Box::new(l), Box::new(self.eager_xor()?));
        }
        Ok(l)
    }
    fn eager_xor(&mut self) -> Result<Expr, String> {
        let mut l = self.eager_and()?;
        while self.eat(&Tok::Xor) {
            l = Expr::EagerXor(Box::new(l), Box::new(self.eager_and()?));
        }
        Ok(l)
    }
    fn eager_and(&mut self) -> Result<Expr, String> {
        let mut l = self.unary()?;
        while self.eat(&Tok::And) {
            l = Expr::EagerAnd(Box::new(l), Box::new(self.unary()?));
        }
        Ok(l)
    }
    fn unary(&mut self) -> Result<Expr, String> {
        if self.eat(&Tok::Not) {
            return Ok(Expr::Not(Box::new(self.unary()?)));
        }
        if self.eat(&Tok::Open) {
            let e = self.lazy_or()?;
            if !self.eat(&Tok::Close) {
                return Err("missing ')'".into());
            }
            return Ok(e);
        }
        match self.peek().cloned() {
            Some(Tok::Name(c)) => {
                self.pos += 1;
                if self.names.contains(&c) {
                    return Err(format!("condition {c:?} appears twice; give each condition its own letter"));
                }
                self.names.push(c);
                Ok(Expr::Cond(self.names.len() - 1))
            }
            other => Err(format!("expected a condition, found {other:?}")),
        }
    }
}

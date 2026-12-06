//! A minimum fuzz test of the whole pipeline (local only, like the
//! milestone): random decisions → rustc `-O0` → static mapping → QEMU with
//! the plugin → sealed trace → binding → reconstruction → pairs, against a
//! source-level oracle.
//!
//! Operators exercised (12):
//! - boolean: `&&`, `||`, `!`, `&`, `|`, `^`;
//! - relational: `<`, `<=`, `>`, `>=`, `==`, `!=`.
//!
//! Each decision has 2–4 conditions `pJ <rel> K` on its own `i32` parameter,
//! so the conditions are independent. Every truth assignment of every
//! decision is one Monarch-style test.
//!
//! The properties, which are the design's safety claims, not its coverage
//! claims:
//! 1. **No wrong credit.** For every *accepted* decision:
//!    - each traced evaluation's vector and outcome equal the oracle's
//!      (Rust's own operators on the test's inputs, walked under source
//!      semantics);
//!    - the pairs from the trace equal the pairs from the oracle, under both
//!      forms;
//!    - nothing is contradicted, incomplete or orphaned.
//! 2. **Honest refusal.** Every *refused* decision carries a §5.5 reason
//!    code.
//! 3. **Positive cases exist** (§8.1b). The pure `&&`/`||`/`!` decisions,
//!    branchy at `-O0`, must be accepted.
//!
//! Seed and size: `OMCDC_FUZZ_SEED` (default 20261202) and `OMCDC_FUZZ_N`
//! (default 40 decisions).

use butterfly_omcdc::cc::{IntTy, Rel};
use butterfly_omcdc::decision::{parse, Decision, Expr};
use butterfly_omcdc::map::{map, parse_objdump, CondSpec, DecisionSpec};
use butterfly_omcdc::pairs::{pairs, EvalId, Evaluation, Form};
use butterfly_omcdc::reconstruct::{reconstruct, ImageRegion, Plan};
use butterfly_omcdc::trace::{bind, sha256_hex, Manifest, ResultRecord, Results};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

mod common;

// ---- a tiny deterministic generator ----------------------------------------

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

#[derive(Clone, Copy, Debug)]
struct Cond {
    param: usize,
    rel: Rel,
    k: i32,
}

#[derive(Clone, Debug)]
enum Tree {
    C(usize),
    Not(Box<Tree>),
    Bin(&'static str, Box<Tree>, Box<Tree>),
}

const BOOL_OPS: [&str; 5] = ["&&", "||", "&", "|", "^"];
const RELS: [(Rel, &str); 6] = [(Rel::Lt, "<"), (Rel::Le, "<="), (Rel::Gt, ">"), (Rel::Ge, ">="), (Rel::Eq, "=="), (Rel::Ne, "!=")];

/// A tree over conditions `next..next+n`, numbered left to right.
fn gen_tree(rng: &mut Rng, n: usize, next: &mut usize, lazy_only: bool) -> Tree {
    let t = if n == 1 {
        let c = *next;
        *next += 1;
        Tree::C(c)
    } else {
        let left = 1 + rng.below(n as u64 - 1) as usize;
        let l = gen_tree(rng, left, next, lazy_only);
        let r = gen_tree(rng, n - left, next, lazy_only);
        let ops = if lazy_only { &BOOL_OPS[..2] } else { &BOOL_OPS[..] };
        Tree::Bin(ops[rng.below(ops.len() as u64) as usize], Box::new(l), Box::new(r))
    };
    if rng.below(5) == 0 {
        Tree::Not(Box::new(t))
    } else {
        t
    }
}

/// Render the Rust source (conditions in parentheses, so `&`/`|`/`^` never
/// meet a comparison unbracketed) and the parser text (letters a, b, …),
/// recording each condition's byte span in the Rust text.
fn render(t: &Tree, conds: &[Cond], rust: &mut String, ours: &mut String, spans: &mut BTreeMap<usize, (usize, usize)>) {
    match t {
        Tree::C(i) => {
            let c = conds[*i];
            let rel = RELS.iter().find(|(r, _)| *r == c.rel).unwrap().1;
            let start = rust.len();
            write!(rust, "(p{} {} {})", c.param, rel, c.k).unwrap();
            spans.insert(*i, (start, rust.len() - 1));
            ours.push((b'a' + *i as u8) as char);
        }
        Tree::Not(x) => {
            rust.push('!');
            ours.push('!');
            let wrap = !matches!(**x, Tree::C(_));
            if wrap {
                rust.push('(');
                ours.push('(');
            }
            render(x, conds, rust, ours, spans);
            if wrap {
                rust.push(')');
                ours.push(')');
            }
        }
        Tree::Bin(op, l, r) => {
            rust.push('(');
            ours.push('(');
            render(l, conds, rust, ours, spans);
            write!(rust, " {op} ").unwrap();
            write!(ours, " {op} ").unwrap();
            render(r, conds, rust, ours, spans);
            rust.push(')');
            ours.push(')');
        }
    }
}

fn holds(rel: Rel, x: i32, k: i32) -> bool {
    match rel {
        Rel::Lt => x < k,
        Rel::Le => x <= k,
        Rel::Gt => x > k,
        Rel::Ge => x >= k,
        Rel::Eq => x == k,
        Rel::Ne => x != k,
    }
}

/// A parameter value making `x <rel> k` equal to `want`.
fn value_for(rel: Rel, k: i32, want: bool) -> i32 {
    let v = match (rel, want) {
        (Rel::Lt, true) | (Rel::Ge, false) => k - 1,
        (Rel::Lt, false) | (Rel::Ge, true) | (Rel::Le, true) | (Rel::Eq, true) | (Rel::Gt, false) | (Rel::Ne, false) => k,
        (Rel::Le, false) | (Rel::Gt, true) | (Rel::Eq, false) | (Rel::Ne, true) => k + 1,
    };
    assert_eq!(holds(rel, v, k), want);
    v
}

struct Gen {
    name: String,
    rust_expr: String,
    ours: String,
    conds: Vec<Cond>,
    spans: BTreeMap<usize, (usize, usize)>,
    ops: Vec<&'static str>,
}

fn ops_of(t: &Tree, out: &mut Vec<&'static str>) {
    match t {
        Tree::C(_) => {}
        Tree::Not(x) => {
            out.push("!");
            ops_of(x, out);
        }
        Tree::Bin(op, l, r) => {
            out.push(op);
            ops_of(l, out);
            ops_of(r, out);
        }
    }
}

fn generate(seed: u64, count: usize) -> Vec<Gen> {
    let mut rng = Rng(seed | 1);
    (0..count)
        .map(|k| {
            let n = 2 + rng.below(3) as usize;
            // Every third decision is lazy-only (&&, ||, !): the positive cases.
            let lazy_only = k % 3 == 0;
            let mut next = 0;
            let tree = gen_tree(&mut rng, n, &mut next, lazy_only);
            let conds: Vec<Cond> = (0..n).map(|i| Cond { param: i, rel: RELS[rng.below(6) as usize].0, k: rng.below(40) as i32 - 10 }).collect();
            let (mut rust, mut ours, mut spans) = (String::new(), String::new(), BTreeMap::new());
            render(&tree, &conds, &mut rust, &mut ours, &mut spans);
            let mut ops = Vec::new();
            ops_of(&tree, &mut ops);
            Gen { name: format!("d{k}"), rust_expr: rust, ours, conds, spans, ops }
        })
        .collect()
}

// ---- an independent pair oracle ----------------------------------------------
//
// Written from the spec text (BF-OMCDC-054), sharing no code with `pairs`:
// each test is a full input vector; the source walk decides which conditions
// were evaluated; the outcome is Rust's own operators via `walk_inputs`.

/// For each condition: is there a pair of tests proving it under `form`?
fn independent_proven(form: Form, d: &Decision, inputs: &[Vec<bool>]) -> Vec<bool> {
    let n = d.conditions;
    let f = |x: &[bool]| d.walk_inputs(x).unwrap().outcome;
    let evaluated = |x: &[bool]| -> Vec<bool> { d.walk_inputs(x).unwrap().values.iter().map(|v| v.value().is_some()).collect() };
    // Masking at the witness values: flipping i alone flips f, where a
    // condition this half short-circuited takes the other half's value, and
    // one neither evaluated takes every value.
    let flips = |x: &[bool], ex: &[bool], y: &[bool], ey: &[bool], i: usize| -> bool {
        let free: Vec<usize> = (0..n).filter(|&j| j != i && !ex[j] && !ey[j]).collect();
        (0..1u32 << free.len()).all(|bits| {
            let mut z: Vec<bool> = (0..n)
                .map(|j| {
                    if ex[j] {
                        x[j]
                    } else if ey[j] {
                        y[j]
                    } else {
                        false
                    }
                })
                .collect();
            for (k, &j) in free.iter().enumerate() {
                z[j] = bits >> k & 1 == 1;
            }
            let a = f(&z);
            z[i] = !z[i];
            a != f(&z)
        })
    };
    // Does flipping j at this half change the outcome for SOME completion?
    let flips_any = |x: &[bool], ex: &[bool], y: &[bool], ey: &[bool], j: usize| -> bool {
        let free: Vec<usize> = (0..n).filter(|&k| k != j && !ex[k] && !ey[k]).collect();
        (0..1u32 << free.len()).any(|bits| {
            let mut z: Vec<bool> = (0..n)
                .map(|k| {
                    if ex[k] {
                        x[k]
                    } else if ey[k] {
                        y[k]
                    } else {
                        false
                    }
                })
                .collect();
            for (b, &k) in free.iter().enumerate() {
                z[k] = bits >> b & 1 == 1;
            }
            let a = f(&z);
            z[j] = !z[j];
            a != f(&z)
        })
    };
    (0..n)
        .map(|i| {
            inputs.iter().enumerate().any(|(pi, p)| {
                inputs.iter().skip(pi + 1).any(|q| {
                    let (ep, eq) = (evaluated(p), evaluated(q));
                    if f(p) == f(q) || !ep[i] || !eq[i] || p[i] == q[i] {
                        return false;
                    }
                    let agree = |j: usize| !ep[j] || !eq[j] || p[j] == q[j];
                    match form {
                        Form::UniqueCause => (0..n).filter(|&j| j != i).all(agree),
                        // Both formulations (v1 credits only when they agree):
                        // gate level by an explicit path walk, and per
                        // condition (i flips the outcome in both halves, every
                        // other changed condition never does).
                        Form::Masking => {
                            gate_level(&d.expr, i, p, &ep, q, &eq)
                                && flips(p, &ep, q, &eq, i)
                                && flips(q, &eq, p, &ep, i)
                                && (0..n).filter(|&j| j != i && ep[j] && eq[j] && p[j] != q[j]).all(|j| !flips_any(p, &ep, q, &eq, j) && !flips_any(q, &eq, p, &ep, j))
                        }
                    }
                })
            })
        })
        .collect()
}

/// Gate-level masking, written as an explicit walk: collect the (operator,
/// sibling) pairs from the root down to condition i, then require each
/// sibling to pass i through in both halves. A sibling's value at a half is
/// computed from that half's evaluated conditions; a sibling one half
/// short-circuited takes the other half's value.
fn gate_level(root: &Expr, i: usize, p: &[bool], ep: &[bool], q: &[bool], eq: &[bool]) -> bool {
    fn leaves(e: &Expr, out: &mut Vec<usize>) {
        match e {
            Expr::Cond(j) => out.push(*j),
            Expr::Not(x) => leaves(x, out),
            Expr::And(l, r) | Expr::Or(l, r) | Expr::EagerAnd(l, r) | Expr::EagerOr(l, r) | Expr::EagerXor(l, r) => {
                leaves(l, out);
                leaves(r, out)
            }
        }
    }
    fn sub_value(e: &Expr, x: &[bool], ex: &[bool]) -> Option<bool> {
        match e {
            Expr::Cond(j) => ex[*j].then_some(x[*j]),
            Expr::Not(a) => sub_value(a, x, ex).map(|v| !v),
            Expr::And(l, r) => match sub_value(l, x, ex)? {
                false => Some(false),
                true => sub_value(r, x, ex),
            },
            Expr::Or(l, r) => match sub_value(l, x, ex)? {
                true => Some(true),
                false => sub_value(r, x, ex),
            },
            Expr::EagerAnd(l, r) => Some(sub_value(l, x, ex)? & sub_value(r, x, ex)?),
            Expr::EagerOr(l, r) => Some(sub_value(l, x, ex)? | sub_value(r, x, ex)?),
            Expr::EagerXor(l, r) => Some(sub_value(l, x, ex)? ^ sub_value(r, x, ex)?),
        }
    }
    let mut path: Vec<(&Expr, &Expr)> = Vec::new(); // (operator node, sibling)
    let mut at = root;
    loop {
        match at {
            Expr::Cond(_) => break,
            Expr::Not(x) => at = x,
            Expr::And(l, r) | Expr::Or(l, r) | Expr::EagerAnd(l, r) | Expr::EagerOr(l, r) | Expr::EagerXor(l, r) => {
                let mut ll = Vec::new();
                leaves(l, &mut ll);
                let (on, sib) = if ll.contains(&i) { (&**l, &**r) } else { (&**r, &**l) };
                path.push((at, sib));
                at = on;
            }
        }
    }
    path.iter().all(|(op, sib)| {
        let (a, b) = match (sub_value(sib, p, ep), sub_value(sib, q, eq)) {
            (Some(a), Some(b)) => (a, b),
            (Some(a), None) | (None, Some(a)) => (a, a),
            (None, None) => return false,
        };
        match op {
            Expr::And(..) | Expr::EagerAnd(..) => a && b,
            Expr::Or(..) | Expr::EagerOr(..) => !a && !b,
            _ => a == b,
        }
    })
}

// ---- tools -------------------------------------------------------------------

fn tool_ok(cmd: &str, args: &[&str]) -> bool {
    Command::new(cmd).args(args).output().map(|o| o.status.success()).unwrap_or(false)
}

fn sysroot() -> PathBuf {
    PathBuf::from(String::from_utf8(Command::new("rustc").args(["--print", "sysroot"]).output().unwrap().stdout).unwrap().trim())
}

fn llvm(tool: &str) -> PathBuf {
    let vv = String::from_utf8(Command::new("rustc").arg("-vV").output().unwrap().stdout).unwrap();
    let host = vv.lines().find_map(|l| l.strip_prefix("host: ")).unwrap().to_string();
    sysroot().join("lib/rustlib").join(host).join("bin").join(tool)
}

fn dwarfdump() -> Option<Vec<String>> {
    if tool_ok("llvm-dwarfdump", &["--version"]) {
        Some(vec!["llvm-dwarfdump".into()])
    } else if tool_ok("xcrun", &["llvm-dwarfdump", "--version"]) {
        Some(vec!["xcrun".into(), "llvm-dwarfdump".into()])
    } else {
        None
    }
}

fn prerequisites() -> Result<Vec<String>, String> {
    if !tool_ok("qemu-system-aarch64", &["--version"]) {
        return Err("qemu-system-aarch64 not found".into());
    }
    if !tool_ok("pkg-config", &["--exists", "glib-2.0"]) {
        return Err("pkg-config with glib-2.0 not found".into());
    }
    if !sysroot().join("lib/rustlib/aarch64-unknown-none-softfloat/lib").is_dir() {
        return Err("rust target aarch64-unknown-none-softfloat not installed".into());
    }
    dwarfdump().ok_or_else(|| "llvm-dwarfdump not found".to_string())
}

/// (address → (line, column)) from the whole DWARF line table.
fn line_table(dd: &[String], elf: &Path) -> BTreeMap<u64, (u32, u32)> {
    let out = Command::new(&dd[0]).args(&dd[1..]).arg("--debug-line").arg(elf).output().unwrap();
    let mut rows = BTreeMap::new();
    for l in String::from_utf8_lossy(&out.stdout).lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 3 || !f[0].starts_with("0x") || l.contains("end_sequence") {
            continue;
        }
        if let (Ok(a), Ok(line), Ok(col)) = (u64::from_str_radix(&f[0][2..], 16), f[1].parse(), f[2].parse()) {
            rows.insert(a, (line, col)); // later rows at one address win
        }
    }
    rows
}

fn lookup(rows: &BTreeMap<u64, (u32, u32)>, addr: u64) -> Option<(u32, u32)> {
    rows.range(..=addr).next_back().map(|(_, &v)| v)
}

// ---- the test -----------------------------------------------------------------

#[test]
fn fuzz_whole_pipeline_against_the_source_oracle() {
    let dd = match prerequisites() {
        Ok(dd) => dd,
        Err(why) => {
            eprintln!("SKIPPED: fuzz_whole_pipeline_against_the_source_oracle: {why}");
            return;
        }
    };
    let seed: u64 = std::env::var("OMCDC_FUZZ_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(20261202);
    let count: usize = std::env::var("OMCDC_FUZZ_N").ok().and_then(|s| s.parse().ok()).unwrap_or(40);
    let gens = generate(seed, count);
    let dir = std::env::temp_dir().join(format!("omcdc-fuzz-{}-{seed}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    // ---- the image: decisions, a test campaign, the boundary ------------------
    let mut src = String::from("#![no_std]\n#![no_main]\n#![allow(unused_parens)]\n\n");
    let mut lines_of_if: BTreeMap<String, u32> = BTreeMap::new();
    for g in &gens {
        src.push_str("#[inline(never)]\n#[no_mangle]\n");
        writeln!(src, "pub fn {}(p0: i32, p1: i32, p2: i32, p3: i32) -> u32 {{", g.name).unwrap();
        src.push_str("    let _ = (p0, p1, p2, p3);\n");
        lines_of_if.insert(g.name.clone(), src.lines().count() as u32 + 1);
        writeln!(src, "    if {} {{\n        1\n    }} else {{\n        7\n    }}\n}}\n", g.rust_expr).unwrap();
    }
    src.push_str(
        "static mut BOUNDARY_LOG: [u64; 2] = [0; 2];\n\
         #[inline(never)]\n#[no_mangle]\n\
         pub extern \"C\" fn monarch_test_boundary(kind: u64, ordinal: u64) {\n\
         \x20   unsafe {\n\
         \x20       let p = core::ptr::addr_of_mut!(BOUNDARY_LOG) as *mut u64;\n\
         \x20       core::ptr::write_volatile(p, kind);\n\
         \x20       core::ptr::write_volatile(p.add(1), ordinal);\n\
         \x20   }\n\
         \x20   core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::SeqCst);\n\
         }\n\n",
    );
    // Tests: every truth assignment of every decision.
    struct T {
        ordinal: u32,
        name: String,
        decision: usize,
        truths: Vec<bool>,
    }
    let mut tests: Vec<T> = Vec::new();
    src.push_str("fn campaign() -> i32 {\n    let mut fails = 0;\n");
    for (di, g) in gens.iter().enumerate() {
        let d = parse(&g.ours).unwrap();
        for bits in 0..(1u32 << g.conds.len()) {
            let truths: Vec<bool> = (0..g.conds.len()).map(|i| bits >> i & 1 == 1).collect();
            let mut args = [0i32; 4];
            for (i, c) in g.conds.iter().enumerate() {
                args[c.param] = value_for(c.rel, c.k, truths[i]);
            }
            let expect = if d.walk_inputs(&truths).unwrap().outcome { 1 } else { 7 };
            let ordinal = tests.len() as u32 + 1;
            writeln!(
                src,
                "    monarch_test_boundary(0, {ordinal}); let r = {}({}, {}, {}, {}); monarch_test_boundary(1, {ordinal}); if r != {expect} {{ fails += 1; }}",
                g.name, args[0], args[1], args[2], args[3]
            )
            .unwrap();
            tests.push(T { ordinal, name: format!("{}#{bits:04b}", g.name), decision: di, truths });
        }
    }
    src.push_str(
        "    monarch_test_boundary(2, 0);\n    fails\n}\n\n\
         core::arch::global_asm!(\".section .text._start,\\\"ax\\\"\", \".global _start\", \"_start:\", \"  adrp x0, __stack_top\", \"  add  x0, x0, :lo12:__stack_top\", \"  mov  sp, x0\", \"  bl   kmain\", \"0: wfe\", \"  b    0b\");\n\
         fn semihost_exit(status: i32) -> ! {\n\
         \x20   let block: [u64; 2] = [0x20026, status as u64];\n\
         \x20   unsafe { core::arch::asm!(\"hlt #0xf000\", in(\"x0\") 0x18u64, in(\"x1\") block.as_ptr()); }\n\
         \x20   loop {}\n}\n\
         #[no_mangle]\npub extern \"C\" fn kmain() -> ! { semihost_exit(campaign()) }\n\
         #[panic_handler]\nfn panic(_: &core::panic::PanicInfo) -> ! { semihost_exit(101) }\n",
    );
    let main_rs = dir.join("fuzz.rs");
    std::fs::write(&main_rs, &src).unwrap();
    let elf = dir.join("fuzz.elf");
    let link = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/object-mcdc/milestone/link.ld");
    let st = Command::new("rustc")
        .args(["--edition", "2021", "--crate-name", "fuzz", "--target", "aarch64-unknown-none-softfloat", "-g", "-Copt-level=0", "-Cpanic=abort"])
        .arg(format!("-Clink-arg=-T{}", link.display()))
        .arg(&main_rs)
        .arg("-o")
        .arg(&elf)
        .status()
        .unwrap();
    assert!(st.success(), "the generated image did not compile: {}", main_rs.display());

    // ---- static side: map every decision ---------------------------------------
    let rows = line_table(&dd, &elf);
    let objdump = llvm("llvm-objdump");
    let mut plan = Plan::default();
    let mut verdicts: BTreeMap<String, Result<(), String>> = BTreeMap::new();
    for g in &gens {
        let text =
            String::from_utf8(Command::new(&objdump).args(["-d", "--no-show-raw-insn", &format!("--disassemble-symbols={}", g.name)]).arg(&elf).output().unwrap().stdout).unwrap();
        let line = lines_of_if[&g.name];
        // Columns are 1-based bytes; "    if " is 7 bytes before the expression.
        let conds: Vec<CondSpec> = g
            .conds
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let (s, e) = g.spans[&i];
                CondSpec { line, cols: (s as u32 + 8, e as u32 + 8), ty: IntTy::I32, rel: c.rel, k: c.k as i64 as u64 }
            })
            .collect();
        let spec = DecisionSpec { copy: g.name.clone(), text: g.ours.clone(), conds };
        match map(&spec, &parse_objdump(&text), |a| lookup(&rows, a)) {
            Ok(p) => {
                plan.merge(p).expect("plans of distinct copies merge");
                verdicts.insert(g.name.clone(), Ok(()));
            }
            Err(r) => {
                verdicts.insert(g.name.clone(), Err(r.code.to_string()));
            }
        }
    }
    let known = [
        "not-analysed",
        "absent-in-object",
        "inventory-disagreement",
        "merged-condition",
        "dwarf-conflict",
        "dwarf-missing",
        "slice-unknown",
        "outcome-unobservable",
        "outcome-check-dependent",
        "unsafe-speculation",
        "hoisted-condition",
        "shared-code",
        "not-flight-code",
        "not-traced",
        "indirect-jump",
        "suspension-point",
        "shape-differs",
        "not-branch-observable",
    ];
    for (name, v) in &verdicts {
        if let Err(code) = v {
            assert!(known.contains(&code.as_str()), "{name}: refusal without a §5.5 reason code: {code}");
        }
    }

    // ---- run: QEMU + plugin, then the runner's results and manifest ------------
    let plugin_src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("plugin/butterfly_cond_trace.c");
    let plugin = dir.join(if cfg!(target_os = "macos") { "bct.dylib" } else { "bct.so" });
    let cflags = String::from_utf8(Command::new("pkg-config").args(["--cflags", "glib-2.0"]).output().unwrap().stdout).unwrap();
    let libs = String::from_utf8(Command::new("pkg-config").args(["--libs", "glib-2.0"]).output().unwrap().stdout).unwrap();
    let mut cc = Command::new("cc");
    cc.args(["-shared", "-fPIC", "-O2"]).args(cflags.split_whitespace());
    for inc in ["/opt/homebrew/include", "/usr/local/include", "/usr/include/qemu"] {
        cc.arg(format!("-I{inc}"));
    }
    cc.arg(&plugin_src).arg("-o").arg(&plugin).args(libs.split_whitespace());
    if cfg!(target_os = "macos") {
        cc.args(["-undefined", "dynamic_lookup"]);
    }
    assert!(cc.status().unwrap().success());
    let syms = String::from_utf8(Command::new(&objdump).arg("-t").arg(&elf).output().unwrap().stdout).unwrap();
    let boundary = syms.lines().find(|l| l.ends_with(" monarch_test_boundary")).and_then(|l| u64::from_str_radix(l.split_whitespace().next()?, 16).ok()).unwrap();
    let hdrs = String::from_utf8(Command::new(&objdump).arg("-h").arg(&elf).output().unwrap().stdout).unwrap();
    let f: Vec<&str> = hdrs.lines().find(|l| l.split_whitespace().nth(1) == Some(".text")).unwrap().split_whitespace().collect();
    let (text_addr, text_len) = (u64::from_str_radix(f[3], 16).unwrap(), u64::from_str_radix(f[2], 16).unwrap());
    let bin = dir.join("text.bin");
    assert!(Command::new(llvm("llvm-objcopy")).args(["-O", "binary", "--only-section=.text"]).arg(&elf).arg(&bin).status().unwrap().success());
    plan.image = Some(ImageRegion { sha256: sha256_hex(&std::fs::read(&bin).unwrap()), addr: text_addr, len: text_len });
    let plan_file = dir.join("plan.txt");
    std::fs::write(&plan_file, plan.file_text()).unwrap();
    let trace_path = dir.join("fuzz.trace");
    let st = Command::new("qemu-system-aarch64")
        .args(["-M", "virt", "-cpu", "cortex-a57"])
        .args(common::LAUNCH)
        .arg("-kernel")
        .arg(&elf)
        .arg("-plugin")
        .arg(format!("{},plan={},boundary={boundary:x},text={text_addr:x}:{text_len},out={},run=fuzz-{seed}", plugin.display(), plan_file.display(), trace_path.display()))
        .status()
        .unwrap();
    assert!(st.success(), "the generated tests failed under QEMU ({st}): rustc and the oracle disagree on an outcome");
    let trace = std::fs::read(&trace_path).unwrap();
    let results = Results {
        run_id: format!("fuzz-{seed}"),
        records: tests.iter().map(|t| ResultRecord { ordinal: t.ordinal, test: t.name.clone(), status: "pass".into(), requirements: vec!["LLR-FUZZ".into()] }).collect(),
    };
    let results_bytes = serde_json::to_vec(&results).unwrap();
    let manifest = Manifest {
        run_id: results.run_id.clone(),
        trace_sha256: sha256_hex(&trace),
        results_sha256: sha256_hex(&results_bytes),
        plan_digest: plan.digest(),
        map: tests.iter().map(|t| (t.ordinal, t.name.clone())).collect(),
        seal: String::new(),
    }
    .sealed();
    let bound = bind(&trace, &results_bytes, Some(&manifest)).expect("the run binds");
    let (t, res) = (bound.trace(), bound.results());
    let rec = reconstruct(&plan, &bound, &[common::qualified(&plugin)]).expect("reconstructs");
    assert!(rec.contradicted.is_empty(), "contradicted: {:?}", rec.contradicted);
    assert!(rec.orphans.is_empty() && rec.incomplete.is_empty(), "{:?} {:?}", rec.orphans, rec.incomplete);

    // ---- the oracle: every accepted decision, every test -----------------------
    let mut by_copy: BTreeMap<&str, Vec<&Evaluation>> = BTreeMap::new();
    for e in &rec.evaluations {
        by_copy.entry(e.id.copy.as_str()).or_default().push(e);
    }
    let mut accepted = 0;
    let mut proven = [0usize; 2];
    for (di, g) in gens.iter().enumerate() {
        if verdicts[&g.name].is_err() {
            assert!(!by_copy.contains_key(g.name.as_str()), "{}: refused, yet evaluated", g.name);
            continue;
        }
        accepted += 1;
        let d: Decision = parse(&g.ours).unwrap();
        let mine: Vec<&T> = tests.iter().filter(|t| t.decision == di).collect();
        let traced = &by_copy[g.name.as_str()];
        assert_eq!(traced.len(), mine.len(), "{}: one evaluation per test", g.name);
        let mut oracle_evals = Vec::new();
        for (e, t) in traced.iter().zip(&mine) {
            // The oracle: Rust's own relational operators on the inputs.
            let truths: Vec<bool> = g.conds.iter().zip(&t.truths).map(|(c, &want)| holds(c.rel, value_for(c.rel, c.k, want), c.k)).collect();
            let w = d.walk_inputs(&truths).unwrap();
            assert_eq!(e.id.test, t.name);
            assert_eq!((e.values.clone(), e.outcome), (w.values.clone(), w.outcome), "{}: {} = `{}`", t.name, g.ours, g.rust_expr);
            oracle_evals.push(Evaluation {
                id: EvalId { run: res.run_id.clone(), ordinal: t.ordinal, test: t.name.clone(), copy: g.name.clone(), records: e.id.records },
                values: w.values,
                outcome: w.outcome,
                passed: true,
                traced: true,
            });
        }
        for (fi, form) in [Form::UniqueCause, Form::Masking].into_iter().enumerate() {
            let traced_pairs = pairs(form, &d, &traced.iter().map(|e| (*e).clone()).collect::<Vec<_>>()).unwrap();
            // Which conditions are proven, by an independent brute-force
            // definition (not `pairs()`), from the oracle's own vectors.
            let truths: Vec<Vec<bool>> = mine.iter().map(|t| g.conds.iter().zip(&t.truths).map(|(c, &want)| holds(c.rel, value_for(c.rel, c.k, want), c.k)).collect()).collect();
            let expected = independent_proven(form, &d, &truths);
            let got: Vec<bool> = traced_pairs.iter().map(|p| p.is_some()).collect();
            assert_eq!(got, expected, "{} = `{}`: proven conditions under {form:?}", g.name, g.ours);
            proven[fi] += got.iter().filter(|&&p| p).count();
        }
        drop(oracle_evals);
    }

    // ---- summary ----------------------------------------------------------------
    let mut by_code: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_op: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for g in &gens {
        let ok = verdicts[&g.name].is_ok();
        if let Err(c) = &verdicts[&g.name] {
            *by_code.entry(c.clone()).or_default() += 1;
        }
        let mut ops = g.ops.clone();
        ops.sort();
        ops.dedup();
        for op in ops {
            let e = by_op.entry(op).or_default();
            if ok {
                e.0 += 1
            } else {
                e.1 += 1
            }
        }
        for c in &g.conds {
            let r = RELS.iter().find(|(r, _)| *r == c.rel).unwrap().1;
            let e = by_op.entry(r).or_default();
            if ok {
                e.0 += 1
            } else {
                e.1 += 1
            }
        }
    }
    eprintln!("fuzz seed {seed}: {} decisions, {} tests, {} records", gens.len(), tests.len(), t.records.len());
    eprintln!("  accepted {accepted}, refused {} {by_code:?}", gens.len() - accepted);
    eprintln!("  conditions proven: unique-cause {}, masking {}", proven[0], proven[1]);
    eprintln!("  operator: (in accepted decisions, in refused decisions)");
    for (op, (a, r)) in &by_op {
        eprintln!("    {op:>3}: ({a}, {r})");
    }
    for op in ["&&", "||", "!", "&", "|", "^", "<", "<=", ">", ">=", "==", "!="] {
        assert!(by_op.contains_key(op), "operator {op} was never generated; change the seed or size");
    }
    // Positive cases (§8.1b): the lazy-only decisions are branchy at -O0 and
    // must be accepted, so refusal cannot satisfy this test.
    for (k, g) in gens.iter().enumerate() {
        if k % 3 == 0 {
            assert!(verdicts[&g.name].is_ok(), "{} = `{}` (&&/||/! only) was refused: {:?}", g.name, g.rust_expr, verdicts[&g.name]);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

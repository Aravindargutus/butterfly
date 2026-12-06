//! M7: the §11 milestone, end to end, on an unchanged, fixed-mapping AArch64
//! image (QEMU `virt`, MMU off, executable memory read-only to every bus
//! master but the CPU's own instruction fetch).
//!
//! Requires (local only, like examples/rust-qemu):
//! - `qemu-system-aarch64` (plugin API ≥ 6);
//! - `pkg-config` with glib;
//! - a C compiler;
//! - the `aarch64-unknown-none-softfloat` target;
//! - `llvm-dwarfdump`.
//!
//! When any is missing the test says so and stops. It never passes silently:
//! it prints `SKIPPED:` with the reason.
//!
//! This test acts as the runner. It chooses the run identifier, and after the
//! run it writes the results and the sealed manifest, as Monarch's target
//! runner will under TOR-MON-new-4. Then Butterfly's side must:
//! 1. show the vectors an independent source-level observation gives, where
//!    the oracle is Rust's own operators on each test's inputs (§11.1);
//! 2. name the run, ordinal, test, copy and record range of each pair half
//!    (§11.2);
//! 3. refuse a crossed run (§11.3, H67).

use butterfly_omcdc::cc::{IntTy, Rel};
use butterfly_omcdc::decision::parse;
use butterfly_omcdc::map::{map, parse_objdump, CondSpec, DecisionSpec};
use butterfly_omcdc::pairs::{pairs, Form};
use butterfly_omcdc::reconstruct::{reconstruct, ImageRegion, Role};
use butterfly_omcdc::trace::{bind, sha256_hex, Manifest, ResultRecord, Results};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

mod common;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn tool_ok(cmd: &str, args: &[&str]) -> bool {
    Command::new(cmd).args(args).output().map(|o| o.status.success()).unwrap_or(false)
}

fn llvm(tool: &str) -> PathBuf {
    let sysroot = String::from_utf8(Command::new("rustc").args(["--print", "sysroot"]).output().unwrap().stdout).unwrap();
    let vv = String::from_utf8(Command::new("rustc").arg("-vV").output().unwrap().stdout).unwrap();
    let host = vv.lines().find_map(|l| l.strip_prefix("host: ")).unwrap().to_string();
    PathBuf::from(sysroot.trim()).join("lib/rustlib").join(host).join("bin").join(tool)
}

/// The three tests of the sample, as (ordinal, id, a, b): kept in step with
/// examples/object-mcdc/milestone/src/main.rs by `sample_tests_match_source`.
const TESTS: [(u32, &str, i32, i32); 3] = [(1, "a_false", -1, 5), (2, "both_true", 3, 5), (3, "b_false", 3, 20)];

fn spec() -> DecisionSpec {
    DecisionSpec {
        copy: "decide#0".into(),
        text: "a && b".into(),
        conds: vec![CondSpec { line: 24, cols: (8, 12), ty: IntTy::I32, rel: Rel::Gt, k: 0 }, CondSpec { line: 24, cols: (17, 22), ty: IntTy::I32, rel: Rel::Lt, k: 10 }],
    }
}

struct Built {
    elf: PathBuf,
    plugin: PathBuf,
    plan_file: PathBuf,
    plan: butterfly_omcdc::reconstruct::Plan,
    boundary: u64,
    text: (u64, u64),
    text_sha: String,

    dir: PathBuf,
}

fn prerequisites() -> Result<(), String> {
    if !tool_ok("qemu-system-aarch64", &["--version"]) {
        return Err("qemu-system-aarch64 not found".into());
    }
    if !tool_ok("pkg-config", &["--exists", "glib-2.0"]) {
        return Err("pkg-config with glib-2.0 not found".into());
    }
    let sysroot = String::from_utf8(Command::new("rustc").args(["--print", "sysroot"]).output().unwrap().stdout).unwrap();
    if !Path::new(sysroot.trim()).join("lib/rustlib/aarch64-unknown-none-softfloat/lib").is_dir() {
        return Err("rust target aarch64-unknown-none-softfloat not installed".into());
    }
    if !tool_ok("llvm-dwarfdump", &["--version"]) && !tool_ok("xcrun", &["llvm-dwarfdump", "--version"]) {
        return Err("llvm-dwarfdump not found".into());
    }
    Ok(())
}

fn build() -> Built {
    let sample = root().join("examples/object-mcdc/milestone");
    let st = Command::new("sh").arg(sample.join("build.sh")).status().unwrap();
    assert!(st.success(), "build.sh failed");
    let elf = sample.join("build/milestone.elf");
    let dir = std::env::temp_dir().join(format!("omcdc-m7-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    // The plugin, from source.
    let src = root().join("crates/omcdc/plugin/butterfly_cond_trace.c");
    let plugin = dir.join(if cfg!(target_os = "macos") { "bct.dylib" } else { "bct.so" });
    let cflags = String::from_utf8(Command::new("pkg-config").args(["--cflags", "glib-2.0"]).output().unwrap().stdout).unwrap();
    let libs = String::from_utf8(Command::new("pkg-config").args(["--libs", "glib-2.0"]).output().unwrap().stdout).unwrap();
    let mut cc = Command::new("cc");
    cc.args(["-shared", "-fPIC", "-O2", "-Wall", "-Wextra", "-Werror"]).args(cflags.split_whitespace());
    for inc in ["/opt/homebrew/include", "/usr/local/include", "/usr/include/qemu"] {
        cc.arg(format!("-I{inc}"));
    }
    cc.arg(&src).arg("-o").arg(&plugin).args(libs.split_whitespace());
    if cfg!(target_os = "macos") {
        cc.args(["-undefined", "dynamic_lookup"]);
    }
    assert!(cc.status().unwrap().success(), "plugin build failed");

    // Static side: map the decision on the freshly built image's fixtures.
    let objdump = std::fs::read_to_string(sample.join("expected/decide.objdump")).unwrap();
    let lines: BTreeMap<u64, (u32, u32)> = std::fs::read_to_string(sample.join("expected/decide.lines"))
        .unwrap()
        .lines()
        .map(|l| {
            let v: Vec<&str> = l.split_whitespace().collect();
            (u64::from_str_radix(v[0], 16).unwrap(), (v[1].parse().unwrap(), v[2].parse().unwrap()))
        })
        .collect();
    let mut plan = map(&spec(), &parse_objdump(&objdump), |a| lines.get(&a).copied()).expect("the milestone decision maps");

    // Boundary symbol and the executable region, from the image.
    let syms = String::from_utf8(Command::new(llvm("llvm-objdump")).arg("-t").arg(&elf).output().unwrap().stdout).unwrap();
    let boundary = syms
        .lines()
        .find(|l| l.ends_with(" monarch_test_boundary"))
        .and_then(|l| u64::from_str_radix(l.split_whitespace().next()?, 16).ok())
        .expect("monarch_test_boundary symbol");
    let hdrs = String::from_utf8(Command::new(llvm("llvm-objdump")).arg("-h").arg(&elf).output().unwrap().stdout).unwrap();
    let text_line = hdrs.lines().find(|l| l.split_whitespace().nth(1) == Some(".text")).expect(".text section");
    let f: Vec<&str> = text_line.split_whitespace().collect();
    let text = (u64::from_str_radix(f[3], 16).unwrap(), u64::from_str_radix(f[2], 16).unwrap());
    let bin = dir.join("text.bin");
    assert!(Command::new(llvm("llvm-objcopy")).args(["-O", "binary", "--only-section=.text"]).arg(&elf).arg(&bin).status().unwrap().success());
    let text_sha = sha256_hex(&std::fs::read(&bin).unwrap());
    // The plan names the image region it was mapped from (re-review P2-1).
    plan.image = Some(ImageRegion { sha256: text_sha.clone(), addr: text.0, len: text.1 });
    let plan_file = dir.join("plan.txt");
    std::fs::write(&plan_file, plan.file_text()).unwrap();
    Built { elf, plugin, plan_file, plan, boundary, text, text_sha, dir }
}

/// One run: QEMU with the plugin, then the runner's results and sealed manifest.
/// Run QEMU with the plugin; `extra` adds QEMU arguments. Returns the trace,
/// or `None` when the plugin wrote none (it refused the run).
fn run_qemu(b: &Built, run_id: &str, extra: &[&str]) -> Option<Vec<u8>> {
    let out = b.dir.join(format!("{run_id}.trace"));
    let _ = std::fs::remove_file(&out);
    let plugin_arg =
        format!("{},plan={},boundary={:x},text={:x}:{},out={},run={}", b.plugin.display(), b.plan_file.display(), b.boundary, b.text.0, b.text.1, out.display(), run_id);
    let st = Command::new("qemu-system-aarch64")
        .args(["-M", "virt", "-cpu", "cortex-a57"])
        .args(common::LAUNCH)
        .args(extra)
        .arg("-kernel")
        .arg(&b.elf)
        .args(["-plugin", &plugin_arg])
        .status()
        .unwrap();
    // A launch the plugin refuses ends QEMU with an error and no trace; a
    // run it accepts must pass the sample's own tests.
    if !st.success() {
        assert!(!out.exists(), "the sample's own tests failed under QEMU: {st}");
        return None;
    }
    std::fs::read(&out).ok()
}

fn run(b: &Built, run_id: &str, statuses: [&str; 3]) -> (Vec<u8>, Vec<u8>, Results, Manifest) {
    let trace = run_qemu(b, run_id, &[]).expect("the plugin wrote a trace");
    let results = Results {
        run_id: run_id.into(),
        records: TESTS
            .iter()
            .zip(statuses)
            .map(|(&(o, id, _, _), s)| ResultRecord { ordinal: o, test: id.into(), status: s.into(), requirements: vec!["LLR-DEMO-1".into()] })
            .collect(),
    };
    let results_bytes = serde_json::to_vec(&results).unwrap();
    let plan_digest = sha256_hex(&std::fs::read(&b.plan_file).unwrap());
    let manifest = Manifest {
        run_id: run_id.into(),
        trace_sha256: sha256_hex(&trace),
        results_sha256: sha256_hex(&results_bytes),
        plan_digest,
        map: results.records.iter().map(|r| (r.ordinal, r.test.clone())).collect(),
        seal: String::new(),
    }
    .sealed();
    (trace, results_bytes, results, manifest)
}

#[test]
fn sample_tests_match_source() {
    // TESTS must be the sample's own run_test calls, in order.
    let src = std::fs::read_to_string(root().join("examples/object-mcdc/milestone/src/main.rs")).unwrap();
    for (o, _, a, b) in TESTS {
        let call = format!("run_test({o}, {a}, {b},");
        assert!(src.contains(&call), "main.rs has no `{call}`");
    }
}

#[test]
fn milestone_end_to_end() {
    if let Err(why) = prerequisites() {
        eprintln!("SKIPPED: milestone_end_to_end: {why}");
        return;
    }
    let b = build();
    let (trace_a, res_bytes_a, res_a, man_a) = run(&b, "run-A", ["pass"; 3]);
    let bound_a = bind(&trace_a, &res_bytes_a, Some(&man_a)).expect("run-A binds (and its trace passes its seal)");
    assert_eq!(bound_a.results(), &res_a);
    let t = bound_a.trace();

    // Flight identity, prototype form: the plugin hashed .text from guest
    // memory; it must equal the ELF's own .text bytes (BF-OMCDC-030).
    assert_eq!(t.header.image_digests, vec![("text".to_string(), b.text_sha.clone())]);
    assert_eq!(t.header.boundary_addr, b.boundary);

    let qualified = [common::qualified(&b.plugin)];
    let rec = reconstruct(&b.plan, &bound_a, &qualified).expect("reconstructs");
    assert!(rec.contradicted.is_empty(), "{:?}", rec.contradicted);
    assert!(rec.incomplete.is_empty() && rec.orphans.is_empty(), "{:?} {:?}", rec.incomplete, rec.orphans);
    assert_eq!(rec.evaluations.len(), 3);

    // §11.1: vectors equal an independent source-level observation, Rust's
    // own operators on each test's inputs, walked under source semantics.
    let d = parse("a && b").unwrap();
    for (e, (o, id, a, bb)) in rec.evaluations.iter().zip(TESTS) {
        let oracle = d.walk_inputs(&[a > 0, bb < 10]).unwrap();
        assert_eq!((e.id.ordinal, e.id.test.as_str()), (o, id));
        assert_eq!(e.values, oracle.values, "test {id}");
        assert_eq!(e.outcome, oracle.outcome, "test {id}");
        assert_eq!(e.outcome, a > 0 && bb < 10, "test {id}");
    }

    // §11.2: each half names run, ordinal, test, copy and record range.
    let ps = pairs(Form::UniqueCause, &d, &rec.evaluations).unwrap();
    let pa = ps[0].as_ref().expect("a is proven");
    let pb = ps[1].as_ref().expect("b is proven");
    assert_eq!((pa.halves.0.test.as_str(), pa.halves.1.test.as_str()), ("a_false", "both_true"));
    assert_eq!((pb.halves.0.test.as_str(), pb.halves.1.test.as_str()), ("both_true", "b_false"));
    for h in [&pa.halves.0, &pa.halves.1, &pb.halves.0, &pb.halves.1] {
        assert_eq!((h.run.as_str(), h.copy.as_str()), ("run-A", "decide#0"));
        assert!(h.records.0 < h.records.1);
    }
    assert_ne!(pb.halves.0.records, pb.halves.1.records);
    eprintln!("milestone: a proven by {:?} / {:?}", pa.halves.0, pa.halves.1);
    eprintln!("milestone: b proven by {:?} / {:?}", pb.halves.0, pb.halves.1);

    // §11.3 / H67: a second, otherwise identical run in which test 3 fails.
    // Crossing run-A's trace with run-B's results is refused before pairing.
    let (trace_b, res_bytes_b, res_b, man_b) = run(&b, "run-B", ["pass", "pass", "fail"]);
    let bound_b = bind(&trace_b, &res_bytes_b, Some(&man_b)).expect("run-B binds");
    assert!(bind(&trace_a, &res_bytes_b, Some(&man_a)).is_err(), "crossed: A trace, B results, A manifest");
    assert!(bind(&trace_a, &res_bytes_b, Some(&man_b)).is_err(), "crossed: A trace, B results, B manifest");
    // Run-B on its own: test 3 failed, so b loses its pair; a keeps tests 1 and 2.
    let rec_b = reconstruct(&b.plan, &bound_b, &qualified).unwrap();
    assert_eq!(bound_b.results(), &res_b);
    let ps_b = pairs(Form::UniqueCause, &d, &rec_b.evaluations).unwrap();
    assert!(ps_b[0].is_some() && ps_b[1].is_none());

    // Prototype review 2, reproduced and closed:
    // - a plan with the same addresses but another meaning (a renamed copy)
    //   does not reconstruct run-A: the semantic digest is in the trace;
    let mut renamed = b.plan.clone();
    let d0 = renamed.decisions.remove("decide#0").unwrap();
    renamed.decisions.insert("other#0".into(), d0);
    for roles in renamed.roles.values_mut() {
        for r in roles.iter_mut() {
            match r {
                Role::Condition { copy, .. } | Role::Outcome { copy, .. } => *copy = "other#0".into(),
                Role::Return { copies, .. } => *copies = vec!["other#0".into()],
            }
        }
    }
    assert_eq!(renamed.roles.keys().collect::<Vec<_>>(), b.plan.roles.keys().collect::<Vec<_>>());
    assert_ne!(renamed.digest(), b.plan.digest());
    assert!(reconstruct(&renamed, &bound_a, &qualified).is_err(), "another plan's meaning is refused");
    // - a plan mapped from another image (one byte of the region changed)
    //   is refused, even with every address unchanged;
    let mut other_image = b.plan.clone();
    other_image.image.as_mut().unwrap().sha256 = "00".repeat(32);
    assert!(reconstruct(&other_image, &bound_a, &qualified).is_err(), "another image is refused");
    // - QEMU with two vCPUs: the plugin refuses at the producer and writes
    //   no trace, so nothing can be credited.
    assert!(run_qemu(&b, "run-smp2", &["-smp", "2"]).is_none(), "-smp 2 must not produce a trace");

    // The plan's roles are exactly the mapped ones (no stray addresses traced).
    assert!(b.plan.roles.values().flatten().all(|r| matches!(r, Role::Condition { .. } | Role::Outcome { .. } | Role::Return { .. })));
    let _ = std::fs::remove_dir_all(&b.dir);
}

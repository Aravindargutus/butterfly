//! A real Monarch campaign (BF-OMCDC-045, TOR-MON-new-3/4; design H79).
//!
//! The image is a Monarch test image: Monarch's target agent, the decision
//! `a > 0 && b < 10` and one Monarch test that evaluates it three times
//! (examples/object-mcdc/monarch). Monarch itself runs it: its `monarch`
//! command starts QEMU once to list the tests and once for the test, tells
//! the target its ordinal, writes its own results file, and seals the
//! evidence directory the trace plugin wrote into.
//!
//! Needs a Monarch checkout with `--evidence`: the directory named by
//! `MONARCH_DIR`, or `monarch-public` beside this repository. Without one
//! the test prints SKIPPED.

use butterfly_omcdc::campaign::{CampaignMapping, Declared, Outcome};
use butterfly_omcdc::cc::{IntTy, Rel};
use butterfly_omcdc::elf::FlightElf;
use butterfly_omcdc::map::{map_elf, BuildRecord, CondSpec, DecisionSpec};
use butterfly_omcdc::monarch::{bind_listing, bind_monarch, Evidence, MANIFEST};
use butterfly_omcdc::pairs::Form;
use butterfly_omcdc::reconstruct::{reconstruct, CheckState, Plan};
use butterfly_omcdc::verdict::flight_verdict;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

mod common;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn llvm(tool: &str) -> PathBuf {
    let out = |args: &[&str]| String::from_utf8(Command::new("rustc").args(args).output().unwrap().stdout).unwrap();
    let host = out(&["-vV"]).lines().find_map(|l| l.strip_prefix("host: ").map(str::to_owned)).unwrap();
    PathBuf::from(out(&["--print", "sysroot"]).trim()).join("lib/rustlib").join(host).join("bin").join(tool)
}

fn ok(cmd: &mut Command, what: &str) {
    let out = cmd.output().unwrap_or_else(|e| panic!("{what}: {e}"));
    assert!(out.status.success(), "{what} failed:\n{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

fn build_plugin(dir: &Path) -> PathBuf {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("plugin/butterfly_cond_trace.c");
    let out = dir.join(if cfg!(target_os = "macos") { "bct.dylib" } else { "bct.so" });
    let flags = |a: &str| String::from_utf8(Command::new("pkg-config").args([a, "glib-2.0"]).output().unwrap().stdout).unwrap();
    let mut cc = Command::new("cc");
    cc.args(["-shared", "-fPIC", "-O2"]).args(flags("--cflags").split_whitespace());
    for inc in ["/opt/homebrew/include", "/usr/local/include", "/usr/include/qemu"] {
        cc.arg(format!("-I{inc}"));
    }
    cc.arg(&src).arg("-o").arg(&out).args(flags("--libs").split_whitespace());
    if cfg!(target_os = "macos") {
        cc.args(["-undefined", "dynamic_lookup"]);
    }
    ok(&mut cc, "building the plugin");
    out
}

/// Monarch's checkout, when it has `--evidence`.
fn monarch_dir() -> Option<PathBuf> {
    let dir = std::env::var_os("MONARCH_DIR").map(PathBuf::from).unwrap_or_else(|| repo().join("../monarch-public"));
    let has = std::fs::read_to_string(dir.join("crates/monarch-runner/src/cli.rs")).is_ok_and(|s| s.contains("--evidence"));
    has.then(|| dir.canonicalize().unwrap())
}

/// The decision of examples/object-mcdc/monarch/src/main.rs.
fn spec(source: &str) -> DecisionSpec {
    let line = source.lines().position(|l| l.contains("if a > 0 && b < 10")).unwrap() as u32 + 1;
    let cond = |cols, rel, k| CondSpec { line, cols, ty: IntTy::I32, rel, k };
    DecisionSpec { copy: "in_range#if".into(), text: "a && b".into(), conds: vec![cond((8, 12), Rel::Gt, 0), cond((17, 22), Rel::Lt, 10)] }
}

/// The second decision of the example, `x < 0 || y > 5`.
fn band_spec(source: &str) -> DecisionSpec {
    let line = source.lines().position(|l| l.contains("if x < 0 || y > 5")).unwrap() as u32 + 1;
    DecisionSpec {
        copy: "in_band#if".into(),
        text: "a || b".into(),
        conds: vec![CondSpec { line, cols: (8, 12), ty: IntTy::I32, rel: Rel::Lt, k: 0 }, CondSpec { line, cols: (17, 21), ty: IntTy::I32, rel: Rel::Gt, k: 5 }],
    }
}

/// Build the campaign's image with Monarch at `monarch`, in `dir`.
fn build_image(monarch: &Path, dir: &Path, features: &[&str]) -> PathBuf {
    let example = repo().join("examples/object-mcdc");
    let krate = dir.join("crate");
    std::fs::create_dir_all(&krate).unwrap();
    let manifest = format!(
        "[package]\nname = \"omcdc-monarch-campaign\"\nversion = \"0.0.0\"\nedition = \"2024\"\npublish = false\n\n[[bin]]\nname = \"campaign\"\npath = \"{main}\"\ntest = false\nbench = false\n\n\
         [features]\ndrop_tf = []\npanic_test = []\n\n[dependencies]\nmonarch-test = {{ path = \"{m}/crates/monarch-test\", default-features = false, features = [\"target\"] }}\n\
         monarch-target = {{ path = \"{m}/crates/monarch-target\", features = [\"panic-handler\"] }}\n\n[profile.dev]\npanic = \"abort\"\n\n[workspace]\n",
        main = example.join("monarch/src/main.rs").display(),
        m = monarch.display()
    );
    std::fs::write(krate.join("Cargo.toml"), manifest).unwrap();
    let start = dir.join("start.o");
    let target = "aarch64-unknown-none-softfloat";
    ok(
        Command::new("rustc")
            .args(["--edition", "2021", "--crate-name", "start", "--crate-type", "lib", "--emit", "obj", "-Ccodegen-units=1", "--target", target, "-Copt-level=0", "-Cpanic=abort"])
            .arg(example.join("copies/src/start.rs"))
            .arg("-o")
            .arg(&start),
        "building the entry stub",
    );
    let out = dir.join(format!("target-{}", features.join("-")));
    let mut cargo = Command::new("cargo");
    cargo.current_dir(&krate).args(["build", "--target", target, "--target-dir"]).arg(&out);
    if !features.is_empty() {
        cargo.args(["--features", &features.join(",")]);
    }
    cargo.env("RUSTFLAGS", format!("-Clink-arg=-T{} -Clink-arg={}", example.join("copies/link.ld").display(), start.display()));
    ok(&mut cargo, "building the Monarch test image");
    out.join(target).join("debug/campaign")
}

/// The QEMU options of the runner command, besides the machine, CPU,
/// kernel and plugin: Monarch's channel is the serial port.
const RUNNER_OPTIONS: &str = "-no-user-config -nodefaults -display none -monitor none -serial stdio -no-reboot";

/// One run of Monarch's own `monarch` command on `image`, with the trace
/// plugin recording each start into a fresh evidence directory.
struct Run {
    evidence: PathBuf,
    results: Vec<u8>,
    manifest: Vec<u8>,
    seconds: f64,
}

fn run_monarch(monarch_bin: &Path, image: &Path, plan: &Plan, elf: &FlightElf, plugin: &Path, dir: &Path, name: &str) -> Run {
    run_monarch_expecting(monarch_bin, image, plan, elf, plugin, dir, name, true)
}

/// [`run_monarch`], for a run whose tests may not all pass (`all_pass`
/// false: Monarch then exits with its failure status, and the run's
/// evidence is still sealed).
#[allow(clippy::too_many_arguments)]
fn run_monarch_expecting(monarch_bin: &Path, image: &Path, plan: &Plan, elf: &FlightElf, plugin: &Path, dir: &Path, name: &str, all_pass: bool) -> Run {
    let evidence = dir.join(format!("evidence-{name}"));
    std::fs::create_dir_all(&evidence).unwrap();
    // The plan is part of the evidence: it is in the directory before the run.
    std::fs::write(evidence.join("plan.txt"), plan.file_text()).unwrap();
    let region = plan.image.clone().unwrap();
    let mut plugin_args = format!(
        "{},plan={{evidence}}/plan.txt,boundary={:x},text={:x}:{},out={{evidence}}/{{invocation}}-{{ordinal}}.trace,run={{invocation}}-{{ordinal}}",
        plugin.display(),
        plan.boundary.unwrap(),
        region.addr,
        region.len
    );
    for s in elf.segments() {
        plugin_args.push_str(&format!(",seg={:x}:{}", s.addr, s.len));
    }
    let runner = format!("qemu-system-aarch64 -M {} -cpu {} {RUNNER_OPTIONS} -kernel {{image}} -plugin {plugin_args}", common::MACHINE, common::CPU);
    let results = dir.join(format!("results-{name}.jsonl"));
    let began = Instant::now();
    let mut monarch = Command::new(monarch_bin);
    monarch
        .arg("--target-image")
        .arg(image)
        .args(["--target-runner", &runner, "--environment", "qemu-virt-cortex-a57", "--evidence"])
        .arg(&evidence)
        .arg("--results")
        .arg(&results);
    if all_pass {
        ok(&mut monarch, "the Monarch run");
    } else {
        let out = monarch.output().unwrap();
        assert!(!out.status.success(), "a run with a failing test fails:\n{}", String::from_utf8_lossy(&out.stdout));
    }
    let seconds = began.elapsed().as_secs_f64();
    Run { results: std::fs::read(&results).unwrap(), manifest: std::fs::read(evidence.join(MANIFEST)).unwrap(), evidence, seconds }
}

#[test]
fn one_monarch_test_proves_a_decision_in_one_start() {
    let Some(monarch) = monarch_dir() else {
        eprintln!("SKIPPED: no Monarch checkout with --evidence (set MONARCH_DIR)");
        return;
    };
    let dir = std::env::temp_dir().join(format!("omcdc-monarch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let plugin = build_plugin(&dir);
    let od = llvm("llvm-objdump");
    // Monarch's runner command: the channel on the serial port, and no
    // semihosting.
    let options: Vec<String> = common::machine_cpu().into_iter().chain(RUNNER_OPTIONS.split(' ').map(str::to_owned)).collect();
    let qualified = [common::qualified_with(&plugin, &common::options_of(&options))];
    let source = std::fs::read_to_string(repo().join("examples/object-mcdc/monarch/src/main.rs")).unwrap();
    let o0 = BuildRecord { opt_level: "0".into() };

    // Monarch's own command, built from the checkout.
    // Into a directory of this test's own, whatever CARGO_TARGET_DIR says.
    let monarch_target = dir.join("monarch-target");
    ok(
        Command::new("cargo").current_dir(&monarch).args(["build", "--offline", "-p", "monarch-cli", "--target-dir"]).arg(&monarch_target).env_remove("CARGO_TARGET_DIR"),
        "building Monarch",
    );
    let monarch_bin = monarch_target.join("debug/monarch");

    // The campaign: one test, three evaluations.
    let image = build_image(&monarch, &dir, &[]);
    let elf = FlightElf::parse(&std::fs::read(&image).unwrap()).unwrap();
    let mapping = map_elf(&elf, &od, &o0, "monarch/src/main.rs", &spec(&source), &[]).expect("maps");
    assert_eq!(mapping.plan().copies["in_range#if"].len(), 1);
    assert_eq!(mapping.plan().boundary, elf.function("monarch_test_boundary").unwrap(), "the boundary is Monarch's own");
    let run = run_monarch(&monarch_bin, &image, mapping.plan(), &elf, &plugin, &dir, "full");
    let evidence = Evidence::read(&run.manifest).unwrap();
    // Three tests, each in its own start; their ordinals are Monarch's
    // order, found by name.
    assert_eq!(evidence.tests.len(), 3, "{:?}", evidence.tests);
    let ordinal = |name: &str| evidence.tests.iter().find(|t| t.id.ends_with(name)).map(|t| t.ordinal as u32).unwrap_or_else(|| panic!("no test {name}: {:?}", evidence.tests));
    let (r, nothing) = (ordinal("::in_range_decides"), ordinal("::then_nothing"));
    let test = evidence.tests[r as usize - 1].id.clone();
    let trace_name = format!("{}.trace", evidence.start(r));
    let trace = std::fs::read(run.evidence.join(&trace_name)).unwrap();
    let bound = bind_monarch(&run.manifest, &run.results, r, &trace_name, &trace, "plan.txt", mapping.plan()).expect("binds");
    let rec = reconstruct(mapping.plan(), &bound, &qualified).expect("reconstructs");
    assert!(rec.contradicted.is_empty() && rec.incomplete.is_empty(), "{rec:?}");
    // Three evaluations, in the order the test makes them; each names the
    // Monarch test, at ordinal 1, as its witness.
    let seen: Vec<String> = rec.evaluations.iter().map(|e| e.values.iter().map(|v| v.value().map_or('-', |b| if b { 'T' } else { 'F' })).collect()).collect();
    assert_eq!(seen, ["TT", "TF", "F-"]);
    assert!(rec.evaluations.iter().all(|e| e.id.test == test && e.id.ordinal == r && e.passed && e.traced), "{:?}", rec.evaluations);
    for form in [Form::UniqueCause, Form::Masking] {
        let fv = flight_verdict(&rec, &mapping, &elf, form).unwrap();
        assert_eq!((fv.proven.clone(), fv.exclusions.len()), (vec![true, true], 0), "{form:?}: {fv:?}");
    }
    // Each witness names its boot, test, copy and records.
    for e in &rec.evaluations {
        println!("WITNESS run {} ordinal {} test {} copy {} records {:?}", e.id.run, e.id.ordinal, e.id.test, e.id.copy, e.id.records);
    }
    for form in [Form::UniqueCause, Form::Masking] {
        let fv = flight_verdict(&rec, &mapping, &elf, form).unwrap();
        for (copy, c) in &fv.copies {
            println!("VERDICT {form:?} {copy}: proven {:?}; pairs {:?}", fv.proven, c.pairs);
        }
    }
    // The second boot binds by itself, and reaches no evaluation: a boot
    // never lends its witnesses to another.
    let second_name = format!("{}.trace", evidence.start(nothing));
    let second = std::fs::read(run.evidence.join(&second_name)).unwrap();
    let b2 = bind_monarch(&run.manifest, &run.results, nothing, &second_name, &second, "plan.txt", mapping.plan()).expect("the second boot binds");
    let rec2 = reconstruct(mapping.plan(), &b2, &qualified).unwrap();
    assert!(rec2.evaluations.is_empty());
    assert_eq!(flight_verdict(&rec2, &mapping, &elf, Form::Masking).unwrap().proven, vec![false, false]);
    assert!(b2.results().records[0].test.ends_with("then_nothing"));

    // The whole test map must agree with the results (review of 209f424).
    // Each manifest below is sealed again, with its file digests intact,
    // so the binding reaches the map; each keeps ordinal 1 right.
    let reseal = |mut e: Evidence| {
        e.seal = String::new();
        e.seal = butterfly_omcdc::trace::sha256_hex(&serde_json::to_vec(&e).unwrap());
        serde_json::to_vec(&e).unwrap()
    };
    let entry = |ordinal: u64, id: &str| butterfly_omcdc::monarch::EvidenceTest { ordinal, id: id.to_string() };
    let all: Vec<_> = evidence.tests.clone();
    let n = all.len() as u64;
    let last = all[all.len() - 1].id.clone();
    let with = |f: &dyn Fn(&mut Vec<butterfly_omcdc::monarch::EvidenceTest>)| {
        let mut t = all.clone();
        f(&mut t);
        t
    };
    let maps = [
        (
            "missing",
            with(&|t| {
                t.pop();
            }),
        ),
        ("extra", with(&|t| t.push(entry(n + 1, &last)))),
        ("duplicate", with(&|t| t.push(entry(n, &last)))),
        ("reordered", with(&|t| t.reverse())),
        ("wrong id", with(&|t| *t.last_mut().unwrap() = entry(n, "campaign::someone_else"))),
    ];
    for (what, tests) in maps {
        let edited = reseal(Evidence { tests, ..evidence.clone() });
        assert!(Evidence::read(&edited).is_ok(), "{what}: the seal is valid");
        let e = bind_monarch(&edited, &run.results, r, &trace_name, &trace, "plan.txt", mapping.plan()).map(|_| ()).unwrap_err().0;
        assert!(e.contains("test map") || e.contains("ordinals 1 to"), "{what}: {e}");
        println!("MAP {what}: ordinal {r} refused: {e}");
    }
    // The unchanged map, sealed the same way, still binds.
    assert!(bind_monarch(&reseal(evidence.clone()), &run.results, r, &trace_name, &trace, "plan.txt", mapping.plan()).is_ok());

    // The configuration the campaign ran in, as its own trace header
    // records it, each digest checked against the binary it names.
    let header = &bound.trace().header;
    assert_eq!(header.qemu_sha256, butterfly_omcdc::trace::loaded_code_sha256(&common::qemu_executable()).unwrap());
    assert_eq!(header.plugin_sha256, butterfly_omcdc::trace::loaded_code_sha256(&plugin).unwrap());
    // For a reviewer: the plugin file this campaign loaded, kept where
    // OMCDC_KEEP_PLUGIN names (its digest covers its own path and build ID,
    // so only this file has it).
    if let Some(keep) = std::env::var_os("OMCDC_KEEP_PLUGIN") {
        std::fs::copy(&plugin, &keep).unwrap();
    }
    println!(
        "CAMPAIGN CONFIGURATION qemu_sha256 {} plugin_sha256 {} machine {} cpu {} options {} plugin_api {}",
        header.qemu_sha256, header.plugin_sha256, header.machine, header.cpu, header.options, header.plugin_api
    );
    let records = bound.trace().records.len();
    println!(
        "MONARCH CAMPAIGN: 3 tests, 3 evaluations in in_range_decides; trace {} bytes ({} records); the list start left {} bytes; Monarch run {:.2} s",
        trace.len(),
        records,
        std::fs::metadata(run.evidence.join(format!("{}.trace", evidence.start(0)))).map_or(0, |m| m.len()),
        run.seconds
    );

    // Another run of Monarch on the same image: its trace and its results
    // are of another invocation, and neither can stand in for this run's.
    let again = run_monarch(&monarch_bin, &image, mapping.plan(), &elf, &plugin, &dir, "again");
    let other = Evidence::read(&again.manifest).unwrap();
    assert_ne!(other.invocation, evidence.invocation);
    let other_name = format!("{}.trace", other.start(r));
    let other_trace = std::fs::read(again.evidence.join(&other_name)).unwrap();
    let refused = |r: Result<_, butterfly_omcdc::trace::RunBinding>| r.map(|_: butterfly_omcdc::trace::Bound| ()).unwrap_err().0;
    let e = refused(bind_monarch(&run.manifest, &again.results, r, &trace_name, &trace, "plan.txt", mapping.plan()));
    assert!(e.contains("results are not the ones"), "{e}");
    let e = refused(bind_monarch(&run.manifest, &run.results, r, &trace_name, &other_trace, "plan.txt", mapping.plan()));
    assert!(e.contains("trace is not the"), "{e}");
    let e = refused(bind_monarch(&run.manifest, &run.results, r, &other_name, &other_trace, "plan.txt", mapping.plan()));
    assert!(e.contains("lists no file"), "{e}");
    let e = refused(bind_monarch(&again.manifest, &run.results, r, &other_name, &other_trace, "plan.txt", mapping.plan()));
    assert!(e.contains("results are not the ones"), "{e}");
    // The other run's own evidence binds, and proves the same.
    let b2 = bind_monarch(&again.manifest, &again.results, r, &other_name, &other_trace, "plan.txt", mapping.plan()).unwrap();
    assert_eq!(flight_verdict(&reconstruct(mapping.plan(), &b2, &qualified).unwrap(), &mapping, &elf, Form::Masking).unwrap().proven, vec![true, true]);
    // A manifest edited after sealing is refused.
    let edited = String::from_utf8(run.manifest.clone()).unwrap().replacen(&test, &format!("{test}x"), 1);
    assert!(refused(bind_monarch(edited.as_bytes(), &run.results, r, &trace_name, &trace, "plan.txt", mapping.plan())).contains("seal"));

    // Several decisions, one campaign (object-mcdc-cli-and-viewer.md §4):
    // both decisions mapped and their plans merged, traced in one Monarch
    // run, each judged from its own test's start under the merged plan.
    let (range, band) = (spec(&source), band_spec(&source));
    let declared = |specs: &[&DecisionSpec]| specs.iter().map(|s| Declared { file: "monarch/src/main.rs".into(), spec: (*s).clone() }).collect::<Vec<_>>();
    let campaign = CampaignMapping::map(&elf, &od, &o0, &declared(&[&range, &band]), &[]).expect("both decisions map");
    let reversed = CampaignMapping::map(&elf, &od, &o0, &declared(&[&band, &range]), &[]).unwrap();
    assert_eq!(campaign.plan().digest(), reversed.plan().digest(), "the order the decisions are declared in changes nothing");
    // A declared decision that does not map is kept, refused, with its
    // condition count; the plan is the others'.
    let mut nowhere = band.clone();
    nowhere.copy = "nowhere#if".into();
    for c in &mut nowhere.conds {
        c.line = 1;
    }
    let with_refused = CampaignMapping::map(&elf, &od, &o0, &declared(&[&range, &band, &nowhere]), &[]).unwrap();
    assert!(matches!(with_refused.decisions().find(|d| d.0 == "nowhere#if"), Some((_, 2, Outcome::Refused(_)))));
    assert_eq!(with_refused.plan().digest(), campaign.plan().digest());
    let dup = CampaignMapping::map(&elf, &od, &o0, &declared(&[&range, &range]), &[]).unwrap_err();
    assert_eq!(dup.code, "decision-duplicate");
    let run = run_monarch(&monarch_bin, &image, campaign.plan(), &elf, &plugin, &dir, "campaign");
    let evidence = Evidence::read(&run.manifest).unwrap();
    for (name, id, other) in [("::in_range_decides", "in_range#if", "in_band#if"), ("::in_band_decides", "in_band#if", "in_range#if")] {
        let o = evidence.tests.iter().find(|t| t.id.ends_with(name)).unwrap().ordinal as u32;
        let tn = format!("{}.trace", evidence.start(o));
        let tr = std::fs::read(run.evidence.join(&tn)).unwrap();
        let bound = bind_monarch(&run.manifest, &run.results, o, &tn, &tr, "plan.txt", campaign.plan()).expect("binds");
        let rec = reconstruct(campaign.plan(), &bound, &qualified).expect("reconstructs");
        // The checks this start ran on the decision's copy, and on the other
        // decision's copy, which it never reached.
        let checks = |d: &str| campaign.plan().copies[d].iter().map(|c| rec.checks[c].clone()).collect::<Vec<_>>();
        for c in checks(id) {
            assert_eq!((&c.outcome, &c.path), (&CheckState::Passed(3), &CheckState::Passed(3)), "{id}: {c:?}");
            assert!(matches!(c.entry, CheckState::Passed(_) | CheckState::Inapplicable(_)), "{id}: {c:?}");
            assert!(matches!(c.template, CheckState::Inapplicable(_)), "{id}: {c:?}");
            println!("CHECKS {id} in its own start: {c:?}");
        }
        for c in checks(other) {
            assert!(matches!(c.outcome, CheckState::Unavailable(_)) && matches!(c.path, CheckState::Unavailable(_)), "{other}: {c:?}");
        }
        for form in [Form::UniqueCause, Form::Masking] {
            assert_eq!(campaign.verdict(&rec, &elf, id, form).unwrap().proven, vec![true, true], "{id} {form:?}");
            // The other decision is not evaluated in this test's start.
            assert_eq!(campaign.verdict(&rec, &elf, other, form).unwrap().proven, vec![false, false], "{other} in {name}");
        }
        // The decision's own one-decision plan is not the plan this run was
        // traced with, so the single-decision verdict refuses it.
        assert!(butterfly_omcdc::verdict::flight_verdict(&rec, campaign.mapping(id).unwrap(), &elf, Form::Masking).is_err());
        assert!(with_refused.verdict(&rec, &elf, "nowhere#if", Form::Masking).unwrap_err().contains("refused"));
    }
    println!("CAMPAIGN MAPPING: 2 decisions, 1 merged plan {}, both proven in their own starts", campaign.plan().digest());

    // The listing start, ordinal 0 (object-mcdc-cli-and-viewer.md §6.2): it
    // binds with no test record, in a qualified configuration, and gives no
    // evaluations. bind_monarch has no test there to bind it to.
    let listing_name = format!("{}.trace", evidence.start(0));
    let listing = std::fs::read(run.evidence.join(&listing_name)).unwrap();
    let l = bind_listing(&run.manifest, &run.results, &listing_name, &listing, "plan.txt", campaign.plan(), &qualified).expect("the listing binds");
    assert_eq!((l.run_id.as_str(), l.configuration.as_str()), (evidence.start(0).as_str(), qualified[0].name.as_str()));
    assert!(bind_monarch(&run.manifest, &run.results, 0, &listing_name, &listing, "plan.txt", campaign.plan()).unwrap_err().0.contains("no test with ordinal 0"));
    assert!(bind_listing(&run.manifest, &run.results, &listing_name, &listing, "plan.txt", campaign.plan(), &[]).unwrap_err().0.contains("no qualified one"));
    let first_name = format!("{}.trace", evidence.start(1));
    let first = std::fs::read(run.evidence.join(&first_name)).unwrap();
    assert!(bind_listing(&run.manifest, &run.results, &first_name, &first, "plan.txt", campaign.plan(), &qualified).unwrap_err().0.contains("not of this Monarch run's start"));

    // A listing, passing tests and a panicked test in one run (§6.3): the
    // panicked start binds, keeps its status and has its configuration
    // checked, and is not reconstructed; the passing starts keep their own
    // witnesses.
    let image_p = build_image(&monarch, &dir, &["panic_test"]);
    let elf_p = FlightElf::parse(&std::fs::read(&image_p).unwrap()).unwrap();
    let campaign_p = CampaignMapping::map(&elf_p, &od, &o0, &declared(&[&range, &band]), &[]).expect("maps");
    let run_p = run_monarch_expecting(&monarch_bin, &image_p, campaign_p.plan(), &elf_p, &plugin, &dir, "panic", false);
    let evidence_p = Evidence::read(&run_p.manifest).unwrap();
    let start_p = |name: &str| {
        let o = evidence_p.tests.iter().find(|t| t.id.ends_with(name)).unwrap().ordinal as u32;
        let tn = format!("{}.trace", evidence_p.start(o));
        let tr = std::fs::read(run_p.evidence.join(&tn)).unwrap();
        bind_monarch(&run_p.manifest, &run_p.results, o, &tn, &tr, "plan.txt", campaign_p.plan())
    };
    let listing_p = format!("{}.trace", evidence_p.start(0));
    assert!(bind_listing(&run_p.manifest, &run_p.results, &listing_p, &std::fs::read(run_p.evidence.join(&listing_p)).unwrap(), "plan.txt", campaign_p.plan(), &qualified).is_ok());
    let panicked = start_p("::panics_on_purpose").expect("a panicked start binds");
    assert_eq!(panicked.results().records[0].status, "panic");
    assert_eq!(panicked.configuration(&qualified).unwrap().name, qualified[0].name);
    match reconstruct(campaign_p.plan(), &panicked, &qualified) {
        Err(e) => println!("PANICKED START: not reconstructed; reconstruction would refuse it: {}", e.0),
        Ok(r) => assert!(r.evaluations.iter().all(|e| !e.passed), "a panicked start's evaluations are never credited: {:?}", r.evaluations),
    }
    let passing = start_p("::in_range_decides").unwrap();
    let rec = reconstruct(campaign_p.plan(), &passing, &qualified).expect("the passing start reconstructs");
    for form in [Form::UniqueCause, Form::Masking] {
        assert_eq!(campaign_p.verdict(&rec, &elf_p, "in_range#if", form).unwrap().proven, vec![true, true], "{form:?}");
    }

    // Without the (true, false) call, `b < 10` has no pair: 1 of 2.
    let image = build_image(&monarch, &dir, &["drop_tf"]);
    let elf = FlightElf::parse(&std::fs::read(&image).unwrap()).unwrap();
    let mapping = map_elf(&elf, &od, &o0, "monarch/src/main.rs", &spec(&source), &[]).expect("maps");
    let run = run_monarch(&monarch_bin, &image, mapping.plan(), &elf, &plugin, &dir, "drop");
    let evidence = Evidence::read(&run.manifest).unwrap();
    let r = evidence.tests.iter().find(|t| t.id.ends_with("::in_range_decides")).map(|t| t.ordinal as u32).unwrap();
    let trace_name = format!("{}.trace", evidence.start(r));
    let trace = std::fs::read(run.evidence.join(&trace_name)).unwrap();
    let bound = bind_monarch(&run.manifest, &run.results, r, &trace_name, &trace, "plan.txt", mapping.plan()).unwrap();
    let rec = reconstruct(mapping.plan(), &bound, &qualified).unwrap();
    assert_eq!(rec.evaluations.len(), 2);
    for form in [Form::UniqueCause, Form::Masking] {
        assert_eq!(flight_verdict(&rec, &mapping, &elf, form).unwrap().proven, vec![true, false], "{form:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

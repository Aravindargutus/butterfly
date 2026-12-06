// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Object-code MC/DC through the installed commands
//! (docs/design/object-mcdc-cli-and-viewer.md §2, §10.1): plugin, plan, a
//! real Monarch run with the runner file, configuration, ingest before and
//! after approval, check, replay from a moved archive, and the refusals.
//!
//! Needs QEMU with plugins, the plugin header, llvm-tools and a Monarch
//! checkout with `--evidence` (MONARCH_DIR, or `monarch-public` beside this
//! repository); without them it prints SKIPPED.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn butterfly() -> Command {
    Command::new(env!("CARGO_BIN_EXE_butterfly"))
}

fn run(cmd: &mut Command) -> Output {
    cmd.output().unwrap()
}

fn ok(cmd: &mut Command, what: &str) -> Output {
    let o = run(cmd);
    assert!(o.status.success(), "{what} failed:\n{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    o
}

fn monarch_dir() -> Option<PathBuf> {
    let dir = std::env::var_os("MONARCH_DIR").map(PathBuf::from).unwrap_or_else(|| repo().join("../monarch-public"));
    let has = std::fs::read_to_string(dir.join("crates/monarch-runner/src/cli.rs")).is_ok_and(|s| s.contains("--evidence"));
    has.then(|| dir.canonicalize().unwrap())
}

fn which(tool: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(tool)).find(|c| c.is_file()))
}

/// The Monarch campaign example, built into `dir` with Monarch at `monarch`.
fn build_image(monarch: &Path, dir: &Path) -> PathBuf {
    build_image_jobs(monarch, dir, None)
}

/// [`build_image`], with Cargo's job count (`-j`) when given.
fn build_image_jobs(monarch: &Path, dir: &Path, jobs: Option<&str>) -> PathBuf {
    let example = repo().join("examples/object-mcdc");
    let krate = dir.join("crate");
    std::fs::create_dir_all(&krate).unwrap();
    std::fs::write(
        krate.join("Cargo.toml"),
        format!(
            "[package]\nname = \"omcdc-monarch-campaign\"\nversion = \"0.0.0\"\nedition = \"2024\"\npublish = false\n\n[[bin]]\nname = \"campaign\"\npath = \"{main}\"\ntest = false\nbench = false\n\n\
             [dependencies]\nmonarch-test = {{ path = \"{m}/crates/monarch-test\", default-features = false, features = [\"target\"] }}\n\
             monarch-target = {{ path = \"{m}/crates/monarch-target\", features = [\"panic-handler\"] }}\n\n[profile.dev]\npanic = \"abort\"\n\n[workspace]\n",
            main = example.join("monarch/src/main.rs").display(),
            m = monarch.display()
        ),
    )
    .unwrap();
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
    let out = dir.join("target");
    // Flags one per field: a path with a space stays one argument.
    let flags = [format!("-Clink-arg=-T{}", example.join("copies/link.ld").display()), format!("-Clink-arg={}", start.display())].join("\u{1f}");
    ok(
        Command::new("cargo")
            .current_dir(&krate)
            .args(["build", "--offline", "--target", target])
            .args(jobs.map(|j| vec!["-j", j]).unwrap_or_default())
            .arg("--target-dir")
            .arg(&out)
            .env("CARGO_ENCODED_RUSTFLAGS", flags)
            // Every rustc invocation recorded without loss (BF-OMCDC-083).
            .env("RUSTC_WRAPPER", env!("CARGO_BIN_EXE_butterfly-rustc-record"))
            .env("BUTTERFLY_RUSTC_RECORD", dir.join("rustc-args"))
            .env_remove("RUSTFLAGS")
            .env_remove("CARGO_TARGET_DIR"),
        "building the Monarch test image",
    );
    out.join(target).join("debug/campaign")
}

const CONFIG: &str = "[object_mcdc]\ndecisions = \"omcdc-decisions.toml\"\nopt_level = \"0\"\napprovals = \"omcdc-approved.toml\"\n\n[mcdc]\nsource = \"object-trace\"\nform = \"masking\"\nscope = \"declared\"\nthreshold = 90\n";

/// in_range and in_band from the example, and a decision in a file the
/// image does not hold: refused, kept with its two conditions.
fn decisions(source: &str) -> String {
    let line = |needle: &str| source.lines().position(|l| l.contains(needle)).unwrap() + 1;
    let (r, b) = (line("if a > 0 && b < 10"), line("if x < 0 || y > 5"));
    let cond = |line: usize, cols: (u32, u32), rel: &str, k: i64| {
        format!("[[decision.condition]]\nline = {line}\ncols = [{}, {}]\ntype = \"i32\"\nrel = \"{rel}\"\nk = {k}\n", cols.0, cols.1)
    };
    format!(
        "[[decision]]\nid = \"in_range#if\"\nfile = \"monarch/src/main.rs\"\ntext = \"a && b\"\n{}{}\n[[decision]]\nid = \"in_band#if\"\nfile = \"monarch/src/main.rs\"\ntext = \"a || b\"\n{}{}\n[[decision]]\nid = \"nowhere#if\"\nfile = \"nowhere.rs\"\ntext = \"a && b\"\n{}{}",
        cond(r, (8, 12), ">", 0),
        cond(r, (17, 22), "<", 10),
        cond(b, (8, 12), "<", 0),
        cond(b, (17, 21), ">", 5),
        cond(3, (8, 12), ">", 0),
        cond(3, (17, 22), "<", 10),
    )
}

fn evidence(p: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
}

#[test]
fn object_mcdc_through_the_installed_commands() {
    let (Some(monarch), Some(qemu)) = (monarch_dir(), which("qemu-system-aarch64")) else {
        eprintln!("SKIPPED: needs qemu-system-aarch64 and a Monarch checkout with --evidence (MONARCH_DIR)");
        return;
    };
    // The rest of what the module says it needs (review of 0440d16): the
    // plugin header where `omcdc plugin` looks by default, llvm-tools, and
    // the bare-metal target's standard library.
    let header = ["/opt/homebrew/include", "/usr/local/include", "/usr/include/qemu"].iter().any(|d| Path::new(d).join("qemu-plugin.h").is_file());
    let target_lib = Command::new("rustc")
        .args(["--print", "target-libdir", "--target", "aarch64-unknown-none-softfloat"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| std::fs::read_dir(String::from_utf8_lossy(&o.stdout).trim()).ok())
        .is_some_and(|mut d| d.next().is_some());
    if !header || butterfly_omcdc::tools::default_objdump().is_none() || !target_lib {
        eprintln!("SKIPPED: needs qemu-plugin.h (header {header}), llvm-tools and the aarch64-unknown-none-softfloat target (installed {target_lib})");
        return;
    }
    // A working folder whose path holds a space.
    let base = std::env::temp_dir().join(format!("omcdc e2e {}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let build = base.join("build");
    std::fs::create_dir_all(&build).unwrap();
    let monarch_target = build.join("monarch-target");
    ok(
        Command::new("cargo").current_dir(&monarch).args(["build", "--offline", "-p", "monarch-cli", "--target-dir"]).arg(&monarch_target).env_remove("CARGO_TARGET_DIR"),
        "building Monarch",
    );
    let monarch_bin = monarch_target.join("debug/monarch");
    let image = build_image(&monarch, &build);
    let rustc_args = build.join("rustc-args");
    let source = std::fs::read_to_string(repo().join("examples/object-mcdc/monarch/src/main.rs")).unwrap();
    // The project: its configuration, its declared decisions, no approval yet.
    let proj = base.join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::write(proj.join("butterfly.toml"), CONFIG).unwrap();
    std::fs::write(proj.join("omcdc-decisions.toml"), decisions(&source)).unwrap();
    std::fs::write(proj.join("omcdc-approved.toml"), "").unwrap();
    std::fs::write(base.join("build-info.txt"), "RUSTFLAGS=-Copt-level=0\n").unwrap();
    // A source root for ingest: the example's source as monarch/src/main.rs.
    let root = base.join("src root");
    std::fs::create_dir_all(root.join("monarch/src")).unwrap();
    std::fs::write(root.join("monarch/src/main.rs"), &source).unwrap();

    // §2 step 0: the plugin, once.
    let plugin = base.join("plugins/bct-1");
    ok(butterfly().args(["omcdc", "plugin", "--out"]).arg(&plugin), "omcdc plugin");

    // Step 1: plan.
    let ev_dir = base.join("run 1");
    let runner = base.join("run 1.runner");
    let o = ok(
        butterfly()
            .args(["omcdc", "plan", "--image"])
            .arg(&image)
            .arg("--config")
            .arg(proj.join("butterfly.toml"))
            .arg("--plugin")
            .arg(&plugin)
            .arg("--out")
            .arg(&ev_dir)
            .arg("--runner-file")
            .arg(&runner),
        "omcdc plan",
    );
    let said = String::from_utf8_lossy(&o.stdout);
    assert!(said.contains("in_range#if: mapped") && said.contains("in_band#if: mapped") && said.contains("nowhere#if: refused"), "{said}");
    let mut files: Vec<String> = std::fs::read_dir(&ev_dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    files.sort();
    assert_eq!(files, ["bct", "campaign.json", "plan.txt"], "flat, three files");
    // A non-empty folder and a comma are refused.
    assert!(!run(butterfly()
        .args(["omcdc", "plan", "--image"])
        .arg(&image)
        .arg("--config")
        .arg(proj.join("butterfly.toml"))
        .arg("--plugin")
        .arg(&plugin)
        .arg("--out")
        .arg(&ev_dir)
        .arg("--runner-file")
        .arg(base.join("x")))
    .status
    .success());
    let comma = run(butterfly()
        .args(["omcdc", "plan", "--image"])
        .arg(&image)
        .arg("--config")
        .arg(proj.join("butterfly.toml"))
        .arg("--plugin")
        .arg(&plugin)
        .arg("--out")
        .arg(base.join("a,b"))
        .arg("--runner-file")
        .arg(base.join("y")));
    assert!(String::from_utf8_lossy(&comma.stderr).contains("comma"), "{}", String::from_utf8_lossy(&comma.stderr));

    // A note put in the folder before Monarch runs: Monarch seals it, and it
    // has no replay role, so it is never read or archived (A5.4, A9.1).
    std::fs::write(ev_dir.join("notes.txt"), b"review fixture note, sealed").unwrap();

    // Step 2: Monarch, with the runner file exactly as plan wrote it.
    let results = base.join("run 1 results.jsonl");
    let line = std::fs::read_to_string(&runner).unwrap();
    ok(
        Command::new(&monarch_bin)
            .arg("--target-image")
            .arg(&image)
            .arg("--target-runner")
            .arg(line.trim())
            .args(["--environment", "qemu-virt-cortex-a57", "--evidence"])
            .arg(&ev_dir)
            .arg("--results")
            .arg(&results),
        "the Monarch run",
    );
    let manifest: Value = serde_json::from_slice(&std::fs::read(ev_dir.join("monarch-evidence.json")).unwrap()).unwrap();
    let sealed: Vec<&str> = manifest["files"].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap()).collect();
    for f in ["bct", "campaign.json", "plan.txt", "notes.txt"] {
        assert!(sealed.contains(&f), "{f} sealed: {sealed:?}");
    }
    assert_eq!(sealed.iter().filter(|f| f.ends_with(".trace")).count(), 4, "the listing and three tests: {sealed:?}");

    // Step 3: the configuration, as an approval entry to review.
    let o = ok(butterfly().args(["omcdc", "configuration"]).arg(&ev_dir).arg("--qemu").arg(&qemu).args(["--name", "qemu-virt-a57"]), "omcdc configuration");
    let entry = String::from_utf8(o.stdout).unwrap();
    // The QEMU this run used, whatever its version (review of 0440d16: 11.x
    // was written in).
    let version = String::from_utf8(Command::new(&qemu).arg("--version").output().unwrap().stdout).unwrap();
    let version = version.split_whitespace().skip_while(|w| *w != "version").nth(1).unwrap_or_default().to_string();
    assert!(!version.is_empty(), "qemu --version names no version");
    assert!(entry.contains("[[qualified]]") && entry.contains(&format!("qemu_version = \"{version}")), "{version}: {entry}");

    // Step 4: ingest before approval: the run is checked, no credit.
    let ingest = |out: &Path| {
        let mut c = butterfly();
        c.args(["ingest", "--object"])
            .arg(&image)
            .arg("--build-info")
            .arg(base.join("build-info.txt"))
            .arg("--rustc-args")
            .arg(&rustc_args)
            .arg("--source-root")
            .arg(&root)
            .arg("--config")
            .arg(proj.join("butterfly.toml"))
            .arg("--monarch-results")
            .arg(&results)
            .arg("--object-mcdc")
            .arg(&ev_dir)
            .arg("-o")
            .arg(out);
        c
    };
    // The same output path before and after approval, and again (A2.1, A9.4).
    let approved = base.join("evidence.json");
    let unapproved = base.join("unapproved copy.json");
    ok(&mut ingest(&approved), "ingest without approval");
    std::fs::copy(&approved, &unapproved).unwrap();
    let e = evidence(&unapproved);
    let om = &e["objectMcdc"];
    assert_eq!(e["schema"], "butterfly-evidence/2");
    assert!(om["configuration"].get("approval").is_none(), "{}", om["configuration"]);
    assert_eq!((om["deciding"]["numerator"].as_u64(), om["deciding"]["denominator"].as_u64()), (Some(0), Some(6)));

    let digests_before: Vec<(String, Vec<u8>)> =
        std::fs::read_dir(&ev_dir).unwrap().map(|e| e.unwrap()).map(|e| (e.file_name().into_string().unwrap(), std::fs::read(e.path()).unwrap())).collect();
    // Approve it, and ingest the same run again to the same output: credit, no new run.
    std::fs::write(proj.join("omcdc-approved.toml"), &entry).unwrap();
    let o = ok(&mut ingest(&approved), "ingest after approval");
    let first_index = evidence(&approved)["objectMcdc"]["campaign"]["archiveIndexSha256"].as_str().unwrap().to_string();
    ok(&mut ingest(&approved), "the approved ingest repeated");
    assert_eq!(evidence(&approved)["objectMcdc"]["campaign"]["archiveIndexSha256"], first_index.as_str(), "the same inputs, the same archive index");
    for (name, bytes) in &digests_before {
        assert_eq!(&std::fs::read(ev_dir.join(name)).unwrap(), bytes, "ingest leaves the campaign's {name} as it was");
    }
    // The earlier (unapproved) evidence still replays against the same archive.
    let o0 = ok(butterfly().args(["omcdc", "replay"]).arg(&unapproved).arg("--archive").arg(approved.with_extension("archive")), "replay the earlier evidence");
    assert!(String::from_utf8_lossy(&o0.stdout).contains("deciding fraction reproduced: 0/6"), "{}", String::from_utf8_lossy(&o0.stdout));
    println!("{}", String::from_utf8_lossy(&o.stdout).lines().filter(|l| l.starts_with("omcdc")).collect::<Vec<_>>().join("\n"));
    let e = evidence(&approved);
    let om = &e["objectMcdc"];
    assert_eq!(om["configuration"]["approval"], "qemu-virt-a57");
    // 2 + 2 proven of 2 + 2 + 2: the refused decision stays in the denominator.
    assert_eq!((om["deciding"]["numerator"].as_u64(), om["deciding"]["denominator"].as_u64()), (Some(4), Some(6)));
    let refused = om["decisions"].as_array().unwrap().iter().find(|d| d["id"] == "nowhere#if").unwrap();
    assert_eq!(refused["refused"]["code"], "not-branch-observable");
    assert_eq!(om["boots"].as_array().unwrap().len(), 4);
    let index_id = om["campaign"]["archiveIndexSha256"].as_str().unwrap().to_string();
    let index = std::fs::read_to_string(approved.with_extension("archive").join(&index_id)).unwrap();
    // The sealed note: not a member, not a blob; and not an ignored file.
    assert!(!index.contains("notes.txt"), "{index}");
    for e in std::fs::read_dir(approved.with_extension("archive")).unwrap() {
        assert_ne!(std::fs::read(e.unwrap().path()).unwrap(), b"review fixture note, sealed");
    }
    assert_eq!(om["ignoredFiles"], serde_json::json!([]));

    // Step 5: check. The saved 90% fails at 4/6; --min-mcdc 60 passes.
    let check = |extra: &[&str]| run(butterfly().arg("check").arg(&approved).arg("--no-resolutions").args(extra));
    let saved = check(&[]);
    assert_eq!(saved.status.code(), Some(3), "{}", String::from_utf8_lossy(&saved.stderr));
    assert!(String::from_utf8_lossy(&saved.stderr).contains("threshold 90% (the saved [mcdc] policy)"));
    let lower = check(&["--min-mcdc", "60"]);
    assert!(lower.status.success(), "{}", String::from_utf8_lossy(&lower.stderr));
    assert!(String::from_utf8_lossy(&lower.stderr).contains("threshold 60% (--min-mcdc)"));
    // A project whose [mcdc] changed since ingest fails the check.
    let changed = base.join("changed.toml");
    std::fs::write(&changed, CONFIG.replace("form = \"masking\"", "form = \"unique-cause\"")).unwrap();
    let c = check(&["--min-mcdc", "60", "--config", changed.to_str().unwrap()]);
    assert_eq!(c.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&c.stderr).contains("policy-changed"), "{}", String::from_utf8_lossy(&c.stderr));

    // Replay, from a fresh folder with the build and the project gone.
    let moved = base.join("moved place");
    std::fs::create_dir_all(&moved).unwrap();
    std::fs::rename(&approved, moved.join("evidence.json")).unwrap();
    std::fs::rename(approved.with_extension("archive"), moved.join("evidence.archive")).unwrap();
    std::fs::rename(&proj, base.join("proj gone")).unwrap();
    let o = ok(butterfly().args(["omcdc", "replay"]).arg(moved.join("evidence.json")), "omcdc replay");
    let said = String::from_utf8_lossy(&o.stdout);
    assert!(said.contains("deciding fraction reproduced: 4/6"), "{said}");
    // A relied-on list that disagrees with the archived mapping: consistent
    // in itself, so it loads, and refused at replay (§4.5).
    let mut ev: butterfly_model::Evidence = serde_json::from_slice(&std::fs::read(moved.join("evidence.json")).unwrap()).unwrap();
    let o = ev.object_mcdc.as_mut().unwrap();
    let added = butterfly_omcdc::map::Exclusion {
        addr: 0x4008_0000,
        len: 4,
        sha256: "cd".repeat(32),
        reason: "added after ingest".into(),
        evidence: "none".into(),
        author: "a".into(),
        reviewer: "b".into(),
        date: "2026-12-03".into(),
    };
    let id = butterfly_omcdc::project::exclusion_identity(&added);
    o.exclusions.push(butterfly_model::object_mcdc::Exclusion {
        identity: id.clone(),
        addr: added.addr,
        len: added.len,
        sha256: added.sha256.clone(),
        reason: added.reason.clone(),
        evidence: added.evidence.clone(),
        author: added.author.clone(),
        reviewer: added.reviewer.clone(),
        date: added.date.clone(),
    });
    let d = o.decisions.iter_mut().find(|d| d.id == "in_range#if").unwrap();
    d.relied_on = vec![id];
    d.results = butterfly_model::object_mcdc::ObjectMcdc::derive(d, true, false);
    o.deciding = o.deciding_of();
    assert_eq!((o.deciding.numerator, o.deciding.conditionally_witnessed), (2, 2));
    ev.validate().expect("consistent in itself, it loads");
    let edited = moved.join("edited.json");
    std::fs::write(&edited, serde_json::to_vec(&ev).unwrap()).unwrap();
    let o = run(butterfly().args(["omcdc", "replay"]).arg(&edited).arg("--archive").arg(moved.join("evidence.archive")));
    let said = String::from_utf8_lossy(&o.stderr);
    assert!(!o.status.success() && said.contains("does not give the object-code MC/DC") && said.contains("decisions"), "{said}");
    std::fs::rename(base.join("proj gone"), &proj).unwrap();

    // Tampered evidence is refused on load: a refused decision made proven.
    let mut t = evidence(&moved.join("evidence.json"));
    for d in t["objectMcdc"]["decisions"].as_array_mut().unwrap() {
        if d["id"] == "nowhere#if" {
            for r in d["results"].as_array_mut().unwrap() {
                r["result"] = Value::String("proven".into());
            }
        }
    }
    let tampered = base.join("tampered.json");
    std::fs::write(&tampered, serde_json::to_vec(&t).unwrap()).unwrap();
    let o = run(butterfly().arg("summary").arg(&tampered));
    assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains("stored results are not the ones"), "{}", String::from_utf8_lossy(&o.stderr));

    // Evidence written before the archive index was recorded (8c0fbef): it
    // loads, and replay asks for a new ingest.
    let mut old = evidence(&moved.join("evidence.json"));
    old["objectMcdc"]["campaign"].as_object_mut().unwrap().remove("archiveIndexSha256");
    let older = moved.join("older.json");
    std::fs::write(&older, serde_json::to_vec(&old).unwrap()).unwrap();
    ok(butterfly().arg("summary").arg(&older), "summary of evidence with no archive index");
    let o = run(butterfly().args(["omcdc", "replay"]).arg(&older).arg("--archive").arg(moved.join("evidence.archive")));
    assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains("ingest the campaign again"), "{}", String::from_utf8_lossy(&o.stderr));

    // Each pinned input substituted, in a copy of the folder: the whole
    // input is refused before any credit (§4.4, §6.1).
    let refused_with = |prepare: &dyn Fn(&Path), extra: &dyn Fn(&mut Command), says: &str| {
        let copy = base.join("copy of run");
        let _ = std::fs::remove_dir_all(&copy);
        std::fs::create_dir_all(&copy).unwrap();
        for e in std::fs::read_dir(&ev_dir).unwrap() {
            let e = e.unwrap();
            std::fs::copy(e.path(), copy.join(e.file_name())).unwrap();
        }
        prepare(&copy);
        let out = base.join("refused.json");
        let _ = std::fs::remove_file(&out);
        let _ = std::fs::remove_dir_all(out.with_extension("archive"));
        let mut c = butterfly();
        c.args(["ingest", "--source-root"])
            .arg(&root)
            .arg("--config")
            .arg(proj.join("butterfly.toml"))
            .arg("--monarch-results")
            .arg(&results)
            .arg("--object-mcdc")
            .arg(&copy)
            .arg("-o")
            .arg(&out);
        extra(&mut c);
        ok(&mut c, says);
        let om = evidence(&out)["objectMcdc"].clone();
        let why = om["refusedInput"].as_str().unwrap_or("").to_string();
        assert!(why.contains(says), "{says}: {why}");
        assert!(om["deciding"]["unknown"].is_string(), "{says}: no fraction is attested");
    };
    let with_image = |c: &mut Command| {
        c.arg("--object").arg(&image).arg("--build-info").arg(base.join("build-info.txt")).arg("--rustc-args").arg(&rustc_args);
    };
    let edit = |name: &'static str| {
        move |dir: &Path| {
            let mut b = std::fs::read(dir.join(name)).unwrap();
            b.push(b'\n');
            std::fs::write(dir.join(name), b).unwrap();
        }
    };
    refused_with(&edit("campaign.json"), &with_image, "campaign.json is not the file the Monarch manifest seals");
    refused_with(&edit("plan.txt"), &with_image, "plan.txt is not the file the Monarch manifest seals");
    let first_trace = sealed.iter().find(|f| f.ends_with("-1.trace")).unwrap().to_string();
    refused_with(&move |dir: &Path| std::fs::remove_file(dir.join(&first_trace)).unwrap(), &with_image, "is missing");
    refused_with(&|dir: &Path| std::fs::remove_file(dir.join("monarch-evidence.json")).unwrap(), &with_image, "no monarch-evidence.json");
    // Another ELF given as the object: none of this ingest's objects is the campaign's.
    // Monarch's own binary: a real object of this ingest, not the campaign's ELF.
    let other_elf = monarch_bin.clone();
    refused_with(
        &|_: &Path| {},
        &|c: &mut Command| {
            c.arg("--object").arg(&other_elf).arg("--build-info").arg(base.join("build-info.txt")).arg("--rustc-args").arg(&rustc_args);
        },
        "no object of this ingest is the campaign's flight ELF",
    );
    // The build's optimisation level comes only from the recorded rustc
    // invocations bound to the image (BF-OMCDC-083; review of 73e328e).
    // Without them, whatever build-info.txt says, it is not established, and
    // the gate fails at 0% and at 100%.
    std::fs::write(base.join("build-info-ambiguous.txt"), "RUSTFLAGS=-Copt-level=0\nNOTE=second -O\n").unwrap();
    refused_with(
        &|_: &Path| {},
        &|c: &mut Command| {
            c.arg("--object").arg(&image).arg("--build-info").arg(base.join("build-info-ambiguous.txt"));
        },
        "no record of its rustc arguments was given",
    );
    for floor in ["0", "100"] {
        let c = run(butterfly().arg("check").arg(base.join("refused.json")).arg("--no-resolutions").args(["--min-mcdc", floor]));
        assert_eq!(c.status.code(), Some(3), "{floor}%: {}", String::from_utf8_lossy(&c.stderr));
    }
    // The records, edited in a copy: the image's own invocation found by the
    // ELF's digest, and each crate it links.
    let elf_sha = evidence(&moved.join("evidence.json"))["objectMcdc"]["campaign"]["elfSha256"].as_str().unwrap().to_string();
    let records: Vec<(std::path::PathBuf, Value)> = std::fs::read_dir(&rustc_args)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .map(|p| (p.clone(), serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap()))
        .collect();
    let outputs = |v: &Value| v["outputs"].as_array().cloned().unwrap_or_default();
    let is_image = |v: &Value| outputs(v).iter().any(|o| o["emit"] == "link" && o["sha256"] == elf_sha.as_str());
    let (image_record, image_value) = records.iter().find(|(_, v)| is_image(v)).cloned().expect("the image's invocation is recorded");
    // The Rust libraries its linker command read, outside the toolchain.
    let sysroot = image_value["compiler"]["sysroot"].as_str().unwrap().to_string();
    let linked: Vec<Value> = image_value["linked"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|l| l["path"].as_str().unwrap().ends_with(".rlib") && !l["path"].as_str().unwrap().starts_with(&sysroot))
        .cloned()
        .collect();
    assert!(!linked.is_empty(), "the image links recorded crates");
    let dep_record = records
        .iter()
        .find(|(_, v)| linked.iter().any(|l| outputs(v).iter().any(|o| o["emit"] == "link" && o["sha256"] == l["sha256"])))
        .map(|(p, _)| p.clone())
        .expect("a linked crate's invocation is recorded");
    let edited = base.join("edited rustc-args");
    let with_records = |change: &dyn Fn(&Path)| {
        let _ = std::fs::remove_dir_all(&edited);
        std::fs::create_dir_all(&edited).unwrap();
        for (p, _) in &records {
            std::fs::copy(p, edited.join(p.file_name().unwrap())).unwrap();
        }
        change(&edited);
    };
    let add_flags = |file: &Path, flags: &[&str]| {
        let mut v: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        for f in flags {
            v["argv"].as_array_mut().unwrap().push(Value::String(f.to_string()));
        }
        std::fs::write(file, serde_json::to_vec(&v).unwrap()).unwrap();
    };
    let with_edited = |c: &mut Command| {
        c.arg("--object").arg(&image).arg("--build-info").arg(base.join("build-info.txt")).arg("--rustc-args").arg(&edited);
    };
    let set_argv = |file: &Path, argv: &[&str]| {
        let mut v: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        v["argv"] = serde_json::json!(argv);
        std::fs::write(file, serde_json::to_vec(&v).unwrap()).unwrap();
    };
    let set_driver = |file: &Path, kind: &str| {
        let mut v: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        v["compiler"]["driver"]["kind"] = serde_json::json!(kind);
        std::fs::write(file, serde_json::to_vec(&v).unwrap()).unwrap();
    };
    let drop_field = |file: &Path, field: &str| {
        let mut v: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        v.as_object_mut().unwrap().remove(field);
        std::fs::write(file, serde_json::to_vec(&v).unwrap()).unwrap();
    };
    for (what, change, says) in [
        // Every record at O3: an all-O3 build (review of be7eb22).
        (
            "all at O3",
            &(|d: &Path| {
                for e in std::fs::read_dir(d).unwrap() {
                    add_flags(&e.unwrap().path(), &["-O"]);
                }
            }) as &dyn Fn(&Path),
            "the build was made at opt-level 3",
        ),
        // The image alone at O3, its crates at O0: mixed.
        ("image at O3", &|d: &Path| add_flags(&d.join(image_record.file_name().unwrap()), &["-O"]), "different optimisation levels"),
        // Incomplete records (review of be7eb22).
        ("image record without linked libraries", &|d: &Path| drop_field(&d.join(image_record.file_name().unwrap()), "linked"), "no linker command"),
        ("image record without argv", &|d: &Path| drop_field(&d.join(image_record.file_name().unwrap()), "argv"), "no argv"),
        // A record that cannot have written the image (review of 795bdd6).
        ("image record of a compiler probe", &|d: &Path| set_argv(&d.join(image_record.file_name().unwrap()), &["-vV"]), "cannot have"),
        ("complete version query", &|d: &Path| add_flags(&d.join(image_record.file_name().unwrap()), &["--version"]), "compiler query"),
        (
            "image record with empty library inventory",
            &|d: &Path| {
                let f = d.join(image_record.file_name().unwrap());
                let mut r: Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
                r["linked"] = serde_json::json!([]);
                std::fs::write(f, serde_json::to_vec(&r).unwrap()).unwrap();
            },
            "disagrees",
        ),
        ("image record of flags alone", &|d: &Path| set_argv(&d.join(image_record.file_name().unwrap()), &["-Copt-level=0"]), "cannot have"),
        // A driver other than the toolchain's rustc or a rustup proxy.
        ("another driver", &|d: &Path| set_driver(&d.join(image_record.file_name().unwrap()), "sdk-wrapper"), "is not the toolchain's rustc or a rustup proxy"),
        ("image invocation missing", &|d: &Path| std::fs::remove_file(d.join(image_record.file_name().unwrap())).unwrap(), "writing the flight ELF"),
        ("linked crate missing", &|d: &Path| std::fs::remove_file(d.join(dep_record.file_name().unwrap())).unwrap(), "no recorded invocation writing the library"),
        ("linked crate at O3", &|d: &Path| add_flags(&d.join(dep_record.file_name().unwrap()), &["-Copt-level=3"]), "different optimisation levels"),
        ("a value the target refuses", &|d: &Path| add_flags(&d.join(dep_record.file_name().unwrap()), &["-Csplit-debuginfo=packed"]), "not a value rustc accepts"),
        (
            "a record the recorder refused",
            &|d: &Path| std::fs::write(d.join("x.json"), br#"{"schema":"butterfly-rustc-args/4","refused":"an argument is not UTF-8"}"#).unwrap(),
            "could not be recorded exactly",
        ),
    ] {
        with_records(change);
        refused_with(&|_: &Path| {}, &with_edited, says);
        let c = run(butterfly().arg("check").arg(base.join("refused.json")).arg("--no-resolutions").args(["--min-mcdc", "100"]));
        assert_eq!(c.status.code(), Some(3), "{what}: {}", String::from_utf8_lossy(&c.stderr));
    }
    // The control: the unedited copy gives 4/6, its level from the records.
    with_records(&|_: &Path| {});
    let control = base.join("records control.json");
    let mut c = butterfly();
    c.args(["ingest", "--source-root"])
        .arg(&root)
        .arg("--config")
        .arg(proj.join("butterfly.toml"))
        .arg("--monarch-results")
        .arg(&results)
        .arg("--object-mcdc")
        .arg(&ev_dir)
        .arg("-o")
        .arg(&control);
    with_edited(&mut c);
    ok(&mut c, "ingest with the copied records");
    let om = evidence(&control)["objectMcdc"].clone();
    assert_eq!(om["deciding"]["numerator"].as_u64(), Some(4));
    assert!(om["campaign"]["optLevelFrom"].as_str().unwrap().contains("crate(s) linked into the flight ELF"), "{}", om["campaign"]["optLevelFrom"]);

    // configuration refuses a trace that is not the sealed one.
    let changed = base.join("changed trace");
    std::fs::create_dir_all(&changed).unwrap();
    for e in std::fs::read_dir(&ev_dir).unwrap() {
        let e = e.unwrap();
        std::fs::copy(e.path(), changed.join(e.file_name())).unwrap();
    }
    let t = sealed.iter().find(|f| f.ends_with("-0.trace")).unwrap();
    let mut b = std::fs::read(changed.join(t)).unwrap();
    b.push(0);
    std::fs::write(changed.join(t), b).unwrap();
    let o = run(butterfly().args(["omcdc", "configuration"]).arg(&changed).arg("--qemu").arg(&qemu).args(["--name", "x"]));
    assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains("not the trace the Monarch manifest sealed"), "{}", String::from_utf8_lossy(&o.stderr));
    // plan refuses a runner file inside the evidence folder.
    let o = run(butterfly()
        .args(["omcdc", "plan", "--image"])
        .arg(&image)
        .arg("--config")
        .arg(proj.join("butterfly.toml"))
        .arg("--plugin")
        .arg(&plugin)
        .arg("--out")
        .arg(base.join("run 9"))
        .arg("--runner-file")
        .arg(base.join("run 9").join("r")));
    assert!(!o.status.success(), "the runner file's folder does not exist yet");
    std::fs::create_dir_all(base.join("run 9")).unwrap();
    let o = run(butterfly()
        .args(["omcdc", "plan", "--image"])
        .arg(&image)
        .arg("--config")
        .arg(proj.join("butterfly.toml"))
        .arg("--plugin")
        .arg(&plugin)
        .arg("--out")
        .arg(base.join("run 9"))
        .arg("--runner-file")
        .arg(base.join("run 9").join("r")));
    assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains("inside the evidence folder"), "{}", String::from_utf8_lossy(&o.stderr));
    // The runner file as a hard link to an input, or a link: refused, and the
    // input keeps its bytes (A1.3).
    let decisions_file = proj.join("omcdc-decisions.toml");
    let before = std::fs::read(&decisions_file).unwrap();
    std::fs::hard_link(&decisions_file, base.join("hard runner")).unwrap();
    std::os::unix::fs::symlink(&decisions_file, base.join("soft runner")).unwrap();
    for (r, says) in [("hard runner", "is one of the plan's inputs"), ("soft runner", "is a link or not a regular file")] {
        let _ = std::fs::remove_dir_all(base.join("run 8"));
        let o = run(butterfly()
            .args(["omcdc", "plan", "--image"])
            .arg(&image)
            .arg("--config")
            .arg(proj.join("butterfly.toml"))
            .arg("--plugin")
            .arg(&plugin)
            .arg("--out")
            .arg(base.join("run 8"))
            .arg("--runner-file")
            .arg(base.join(r)));
        assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains(says), "{r}: {}", String::from_utf8_lossy(&o.stderr));
        assert!(!base.join("run 8").exists(), "{r}: refused before anything is written");
    }
    assert_eq!(std::fs::read(&decisions_file).unwrap(), before);
    // A file added after Monarch sealed the folder is reported, and ignored.
    let copy = base.join("stray");
    std::fs::create_dir_all(&copy).unwrap();
    for e in std::fs::read_dir(&ev_dir).unwrap() {
        let e = e.unwrap();
        std::fs::copy(e.path(), copy.join(e.file_name())).unwrap();
    }
    std::fs::write(copy.join("added-later.trace"), b"not a trace").unwrap();
    let out = base.join("stray.json");
    let mut c = butterfly();
    c.args(["ingest", "--object"])
        .arg(&image)
        .arg("--build-info")
        .arg(base.join("build-info.txt"))
        .arg("--rustc-args")
        .arg(&rustc_args)
        .arg("--source-root")
        .arg(&root)
        .arg("--config")
        .arg(proj.join("butterfly.toml"))
        .arg("--monarch-results")
        .arg(&results)
        .arg("--object-mcdc")
        .arg(&copy)
        .arg("-o")
        .arg(&out);
    ok(&mut c, "ingest with a stray file");
    let om = evidence(&out)["objectMcdc"].clone();
    assert_eq!(om["ignoredFiles"], serde_json::json!(["added-later.trace"]));
    assert_eq!(om["deciding"]["numerator"].as_u64(), Some(4), "the stray file changes nothing");
    // It is reported, never archived: not in the index, not among the files.
    let archive = out.with_extension("archive");
    let index = std::fs::read_to_string(archive.join(om["campaign"]["archiveIndexSha256"].as_str().unwrap())).unwrap();
    assert!(!index.contains("added-later"), "{index}");
    for e in std::fs::read_dir(&archive).unwrap() {
        assert_ne!(std::fs::read(e.unwrap().path()).unwrap(), b"not a trace");
    }

    // Under an LLVM policy, replay says the deciding fraction was not replayed.
    std::fs::write(proj.join("butterfly-llvm.toml"), CONFIG.replace("source = \"object-trace\"", "source = \"llvm\"")).unwrap();
    let llvm = base.join("llvm.json");
    let mut c = butterfly();
    c.args(["ingest", "--object"])
        .arg(&image)
        .arg("--build-info")
        .arg(base.join("build-info.txt"))
        .arg("--rustc-args")
        .arg(&rustc_args)
        .arg("--source-root")
        .arg(&root)
        .arg("--config")
        .arg(proj.join("butterfly-llvm.toml"))
        .arg("--monarch-results")
        .arg(&results)
        .arg("--object-mcdc")
        .arg(&ev_dir)
        .arg("-o")
        .arg(&llvm);
    ok(&mut c, "ingest under an LLVM policy");
    let o = ok(butterfly().args(["omcdc", "replay"]).arg(&llvm), "replay under an LLVM policy");
    assert!(String::from_utf8_lossy(&o.stdout).contains("the deciding (LLVM) fraction was not replayed"), "{}", String::from_utf8_lossy(&o.stdout));
    // The saved 90% applies to the LLVM source the policy selects: plain
    // check is gated (review of 4566559).
    let c = run(butterfly().arg("check").arg(&llvm).arg("--no-resolutions"));
    let said = String::from_utf8_lossy(&c.stderr);
    assert_eq!(c.status.code(), Some(3), "{said}");
    assert!(said.contains("threshold 90% (the saved [mcdc] policy)") && said.contains("llvm decides"), "{said}");
    // An object-trace policy ingested without a campaign fails from the
    // evidence alone; it never falls back to LLVM.
    std::fs::write(base.join("empty-coverage.json"), r#"{"data":[{"files":[],"functions":[],"totals":{}}],"type":"llvm.coverage.json.export","version":"2.0.1"}"#).unwrap();
    let none = base.join("no-campaign.json");
    ok(
        butterfly()
            .args(["ingest", "--coverage"])
            .arg(base.join("empty-coverage.json"))
            .arg("--object")
            .arg(&image)
            .arg("--config")
            .arg(proj.join("butterfly.toml"))
            .arg("-o")
            .arg(&none),
        "ingest with no campaign",
    );
    let c = run(butterfly().arg("check").arg(&none).arg("--no-resolutions").args(["--min-mcdc", "0"]));
    let said = String::from_utf8_lossy(&c.stderr);
    assert_eq!(c.status.code(), Some(3), "{said}");
    assert!(said.contains("no-object-evidence"), "{said}");
    // build-info.txt is read as before, one `key=value` per line, whatever
    // the order (review of 73e328e): both orders save the same provenance.
    let saved = |name: &str, text: &str| {
        let info = base.join(format!("{name}.txt"));
        std::fs::write(&info, text).unwrap();
        let out = base.join(format!("{name}.json"));
        ok(butterfly().args(["ingest", "--coverage"]).arg(base.join("empty-coverage.json")).arg("--build-info").arg(&info).arg("-o").arg(&out), name);
        evidence(&out)["provenance"]["buildInfo"].clone()
    };
    let one = saved("order-a", "RUSTFLAGS=-Copt-level=0\ntool.version=1.97.1\n");
    let two = saved("order-b", "tool.version=1.97.1\nRUSTFLAGS=-Copt-level=0\n");
    assert_eq!(one, two);
    assert_eq!((one["tool.version"].as_str(), one["RUSTFLAGS"].as_str()), (Some("1.97.1"), Some("-Copt-level=0")));

    // Removing the refused decision after the run: the old campaign is
    // refused whole, whatever its merged plan.
    let fewer: String = decisions(&source).split("[[decision]]").filter(|d| !d.contains("nowhere#if")).collect::<Vec<_>>().join("[[decision]]");
    std::fs::write(proj.join("omcdc-decisions.toml"), fewer).unwrap();
    let after = base.join("after.json");
    ok(&mut ingest(&after), "ingest with a changed decision file");
    let om = evidence(&after)["objectMcdc"].clone();
    assert!(om["refusedInput"].as_str().unwrap().contains("decision file is not the one"), "{}", om["refusedInput"]);
    assert!(om["deciding"]["unknown"].is_string());
    let c = run(butterfly().arg("check").arg(&after).arg("--no-resolutions").args(["--min-mcdc", "0"]));
    assert_eq!(c.status.code(), Some(3), "no fraction attested, even at 0%");
    // Against the prior evidence, the removed declared decision is named.
    let c = run(butterfly().arg("check").arg(&after).arg("--no-resolutions").arg("--no-regression").arg(moved.join("evidence.json")));
    let said = String::from_utf8_lossy(&c.stderr);
    assert!(said.contains("regression-declared-set") && said.contains("nowhere#if"), "{said}");

    // A serial build (-j1) of the same firmware from a clean target folder,
    // recorded afresh in the same place: the same ELF, and its records give
    // the same 4/6 (review of 795bdd6).
    std::fs::write(proj.join("omcdc-decisions.toml"), decisions(&source)).unwrap();
    let parallel = std::fs::read(&image).unwrap();
    std::fs::remove_dir_all(build.join("target")).unwrap();
    std::fs::remove_dir_all(&rustc_args).unwrap();
    let serial_image = build_image_jobs(&monarch, &build, Some("1"));
    assert_eq!(std::fs::read(&serial_image).unwrap(), parallel, "the serial build is the same ELF");
    let serial = base.join("serial.json");
    ok(&mut ingest(&serial), "ingest with the serial build's records");
    assert_eq!(evidence(&serial)["objectMcdc"]["deciding"]["numerator"].as_u64(), Some(4));

    let _ = std::fs::remove_dir_all(&base);
}

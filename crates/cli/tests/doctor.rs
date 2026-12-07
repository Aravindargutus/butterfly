// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `butterfly doctor` over real build directories.
//!
//! Runs only when the examples have been built; skipped otherwise.

use std::path::PathBuf;
use std::process::Command;

fn doctor(dir: &std::path::Path) -> (Option<i32>, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_butterfly")).arg("doctor").arg(dir).output().expect("doctor");
    (o.status.code(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
}

fn example(name: &str) -> Option<PathBuf> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples").join(name).join("build");
    if p.join("coverage.json").exists() {
        Some(p)
    } else {
        butterfly_testsupport::fixture_missing(&format!("build examples/{name} first"));
        None
    }
}

/// A complete clang build passes, and says which instrumented binary it
/// ignored rather than staying quiet about it.
#[test]
fn a_complete_clang_build_passes_and_names_what_it_skipped() {
    let Some(d) = example("c") else { return };
    let (code, out) = doctor(&d);
    assert_eq!(code, Some(0), "{out}");
    assert!(out.contains("instrumented object(s) ignored"), "{out}");
    assert!(out.contains("demo-instr"), "names it: {out}");
}

/// A copy of `from`, a directory, at `to`, without the entries named in `skip`.
fn copy_tree(from: &std::path::Path, to: &std::path::Path, skip: &[&str]) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let name = e.file_name();
        if skip.iter().any(|s| name == *s) {
            continue;
        }
        if e.file_type().unwrap().is_dir() {
            copy_tree(&e.path(), &to.join(&name), &[]);
        } else {
            std::fs::copy(e.path(), to.join(&name)).unwrap();
        }
    }
}

/// Where the coverage comes from is the command line's to say, and doctor
/// takes ingest's options for it: an export given with --coverage stands in
/// for the directory's own, and --object-mcdc needs none. Ingest itself took
/// --coverage only from a directory that held an export already, though the
/// option says it overrides discovery.
#[test]
fn the_coverage_options_ingest_takes_are_the_ones_doctor_checks() {
    let Some(src) = example("c") else { return };
    let d = butterfly_testsupport::scratch_dir("doctor-cov-elsewhere");
    let build = d.join("build");
    copy_tree(&src, &build, &["coverage.json"]);
    let export = d.join("coverage.json");
    std::fs::copy(src.join("coverage.json"), &export).unwrap();

    let (code, out) = doctor(&build);
    assert_eq!(code, Some(3), "{out}");
    assert!(out.contains("WRONG     no coverage export"), "{out}");

    let o = Command::new(env!("CARGO_BIN_EXE_butterfly")).arg("doctor").arg(&build).arg("--coverage").arg(&export).output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(o.status.code(), Some(0), "{out}");
    assert!(out.contains(&format!("coverage  : {}", export.display())) && !out.contains("WRONG"), "{out}");

    // with --object-mcdc no export is needed; the profile data left here
    // unexported is said, as weaker, since it is about to be left out
    let o = Command::new(env!("CARGO_BIN_EXE_butterfly")).arg("doctor").arg(&build).arg("--object-mcdc").arg(&d).output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(o.status.code(), Some(0), "{out}");
    assert!(out.contains("WEAKER    raw profile data is here but no export") && out.contains("with --object-mcdc the evidence then holds no source coverage"), "{out}");

    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/c");
    let ingest = |extra: &[&std::ffi::OsStr]| {
        Command::new(env!("CARGO_BIN_EXE_butterfly")).arg("ingest").arg(&build).arg("--source-root").arg(&root).args(extra).arg("-o").arg(d.join("ev.json")).output().unwrap()
    };
    let o = ingest(&["--coverage".as_ref(), export.as_os_str()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));

    // an export in the directory as well: --coverage is the one taken, by
    // doctor and by ingest. The directory's own begins as an export does, so
    // discovery takes it for one, and does not parse: taken in place of
    // --coverage, it would be named on doctor's coverage line, and would fail
    // ingest
    let own = build.join("coverage.json");
    std::fs::write(&own, r#"{"type":"llvm.coverage.json.export","version":"2.0.1","data":"#).unwrap();
    let (_, out) = doctor(&build);
    assert!(out.contains(&format!("coverage  : {}", own.display())), "without --coverage the directory's own is found: {out}");
    let o = Command::new(env!("CARGO_BIN_EXE_butterfly")).arg("doctor").arg(&build).arg("--coverage").arg(&export).output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(o.status.code(), Some(0), "{out}");
    assert!(out.contains(&format!("coverage  : {}", export.display())) && !out.contains(&own.display().to_string()) && !out.contains("WRONG"), "{out}");
    let o = ingest(&["--coverage".as_ref(), export.as_os_str()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let o = ingest(&[]);
    let e = String::from_utf8_lossy(&o.stderr);
    assert!(!o.status.success() && !e.contains("no coverage export"), "without --coverage the directory's own is taken, and does not parse: {e}");
    std::fs::remove_file(&own).unwrap();

    let o = ingest(&[]);
    let e = String::from_utf8_lossy(&o.stderr);
    assert!(!o.status.success() && e.contains(&format!("no coverage export in {}: build one there or give --coverage", build.display())), "{e}");
    assert!(e.contains("(--monarch-profiles with --monarch-results)") && e.contains("object-code MC/DC alone (--object-mcdc)"), "the refusal names the other ways: {e}");

    // --object-mcdc gives the coverage, so the directory's missing export is
    // not refused: what stops this ingest is what --object-mcdc itself needs
    let o = ingest(&["--object-mcdc".as_ref(), d.as_os_str()]);
    let e = String::from_utf8_lossy(&o.stderr);
    assert!(!o.status.success() && !e.contains("no coverage export"), "{e}");
    assert!(e.contains("coverage : none (object-code MC/DC only)") && e.contains("--object-mcdc needs the campaign's Monarch results (--monarch-results)"), "{e}");
}

/// The GCC fixture, which exists only where a real GCC does: CI builds it
/// on Linux only, because a Mac's `gcc` is Apple clang and its gcov cannot
/// write the JSON the front end reads.
///
/// Absent here, this is a **failure, not a skip**. The two tests below are
/// compiled only on Linux precisely so that this fixture is guaranteed --
/// so a missing one means the fixture contract broke, and skipping would
/// let the gcov front end go untested while the suite still said "ok"
/// (#89).
#[cfg(target_os = "linux")]
fn gcc_example() -> PathBuf {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/c-gcc/build");
    assert!(p.join("coverage.json").exists(), "examples/c-gcc is not built, and on this host it is mandatory: run ./examples/c-gcc/build.sh (#89)");
    p
}

/// The GCC example: proves the instrumented-object detection is not
/// clang-only. A `gcc --coverage` binary has no `__llvm_covmap` section at
/// all -- only `__gcov0.<fn>` counter symbols -- so a section-only test waved
/// it through and butterfly analysed the counters as the delivered code.
#[cfg(target_os = "linux")]
#[test]
fn a_gcc_instrumented_binary_is_recognised_and_not_analysed() {
    let d = gcc_example();
    let (code, out) = doctor(&d);
    assert_eq!(code, Some(0), "the analysis binary is there, so this passes: {out}");
    assert!(out.contains("instrumented object(s) ignored"), "{out}");
    assert!(out.contains("limits-instr"), "the GCC-instrumented binary is named: {out}");
    // and the one actually chosen is the clean build
    assert!(out.contains("object    :") && out.contains("/limits"), "{out}");
}

/// A directory holding only the instrumented binary is the failure this
/// command exists for: it must exit 3 rather than produce evidence.
#[cfg(target_os = "linux")]
#[test]
fn only_an_instrumented_binary_exits_three_with_a_fix_per_build_system() {
    let src = gcc_example();
    let d = butterfly_testsupport::scratch_dir("doctor-instr");
    for f in ["coverage.json", "limits-instr"] {
        let from = src.join(f);
        if from.exists() {
            std::fs::copy(&from, d.join(f)).unwrap();
        }
    }

    let (code, out) = doctor(&d);
    assert_eq!(code, Some(3), "this must fail the check: {out}");
    assert!(out.contains("WRONG"), "{out}");
    for system in ["build.sh", "make", "cmake", "bazel"] {
        assert!(out.contains(system), "a fix for {system}: {out}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

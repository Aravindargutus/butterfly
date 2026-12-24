// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `butterfly init DIR --starter c|c++` (Module 01B, ON-13 to ON-16;
//! BF-SETUP-083, and BF-SETUP-082 for ON-15): a new C or C++ project, built
//! with CMake and tested with CTest, in a new or empty folder. Fixture N is
//! a new or empty folder. The separate configure, build and test runs (the
//! engineer's, not init's) need cmake and an LLVM clang (LLVM_BIN).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn bf(cwd: &Path, args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_butterfly")).current_dir(cwd).args(args).stdin(Stdio::null()).output().expect("run butterfly");
    (out.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn llvm() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("LLVM_BIN").map(PathBuf::from).into_iter().collect();
    dirs.extend(["/opt/homebrew/opt/llvm/bin", "/usr/local/opt/llvm/bin", "/usr/lib/llvm-18/bin", "/usr/lib/llvm-19/bin", "/usr/lib/llvm-20/bin"].map(PathBuf::from));
    dirs.into_iter().find(|d| ["clang", "clang++", "llvm-profdata", "llvm-cov"].iter().all(|t| d.join(t).is_file()))
}

fn config_digest(out: &str) -> String {
    out.lines().find_map(|l| l.strip_prefix("configuration ")).map(|d| d.trim().to_string()).unwrap_or_else(|| panic!("no configuration digest: {out}"))
}

/// Every path under `d` with its bytes, mode and modification time.
fn snapshot(d: &Path) -> BTreeMap<String, String> {
    use std::os::unix::fs::MetadataExt;
    let mut all = BTreeMap::new();
    let mut todo = vec![d.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let p = e.path();
            let m = std::fs::symlink_metadata(&p).unwrap();
            let rel = p.strip_prefix(d).unwrap().display().to_string();
            let what = if m.is_dir() {
                todo.push(p.clone());
                "dir".to_string()
            } else {
                format!("file {:x?}", std::fs::read(&p).unwrap())
            };
            all.insert(rel, format!("{what} mode {:o} mtime {}.{}", m.mode(), m.mtime(), m.mtime_nsec()));
        }
    }
    all
}

/// Preview, then approve by the configuration digest: the output of both.
fn create(cwd: &Path, args: &[&str]) -> String {
    let (code, preview) = bf(cwd, &[args, &["--preview"]].concat());
    assert_eq!(code, 0, "{preview}");
    let (code, out) = bf(cwd, &[args, &["--approve-config", &config_digest(&preview)]].concat());
    assert_eq!(code, 0, "{out}");
    format!("{preview}{out}")
}

/// The engineer's own configure and build of `src` into `build`, with an
/// LLVM clang and coverage, as init's next steps say; `None` without the
/// tools.
fn configure_and_build(src: &Path, build: &Path, cxx: bool) -> Option<()> {
    let Some(llvm) = llvm() else {
        butterfly_testsupport::fixture_missing("an LLVM clang and clang++ with llvm-profdata and llvm-cov (set LLVM_BIN)");
        return None;
    };
    let (lang, cc) = if cxx { ("CXX", "clang++") } else { ("C", "clang") };
    let mut args = vec![
        "-S".to_string(),
        src.display().to_string(),
        "-B".into(),
        build.display().to_string(),
        format!("-DCMAKE_{lang}_COMPILER={}", llvm.join(cc).display()),
        format!("-DCMAKE_{lang}_FLAGS=-fprofile-instr-generate -fcoverage-mapping -O0 -g"),
    ];
    if cfg!(target_os = "macos") {
        let out = Command::new("xcrun").arg("--show-sdk-path").output().unwrap();
        args.push(format!("-DCMAKE_OSX_SYSROOT={}", String::from_utf8_lossy(&out.stdout).trim()));
    }
    for a in [args, vec!["--build".into(), build.display().to_string()]] {
        let o = Command::new("cmake").args(&a).output().unwrap();
        assert!(o.status.success(), "cmake {a:?}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    }
    Some(())
}

fn files_under(d: &Path) -> Vec<String> {
    snapshot(d).keys().cloned().collect()
}

#[test]
fn on13_a_c_starter_in_a_new_folder_with_samples() {
    let t = tempfile::tempdir().unwrap();
    let args = ["init", "new proj", "--starter", "c", "--sample-tests", "--sample-tags", "--ignore-file"];
    let (code, preview) = bf(t.path(), &[&args[..], &["--preview"]].concat());
    assert_eq!(code, 0, "{preview}");
    assert!(!t.path().join("new proj").exists(), "a preview creates nothing");
    for f in ["CMakeLists.txt", "include/new_proj_lib.h", "src/new_proj_lib.c", "tests/new_proj_sample_tests.c", ".gitignore", "butterfly.toml"] {
        assert!(preview.contains(&format!("create     new proj/{f}   (")), "{f} shown with its bytes: {preview}");
    }
    create(t.path(), &args);
    let p = t.path().join("new proj");
    assert_eq!(
        files_under(&p),
        [".gitignore", "CMakeLists.txt", "butterfly.toml", "include", "include/new_proj_lib.h", "src", "src/new_proj_lib.c", "tests", "tests/new_proj_sample_tests.c"]
    );
    // nothing configured, built, run, committed, or traced
    assert!(!p.join(".git").exists() && !p.join("build").exists());
    let toml = std::fs::read_to_string(p.join("butterfly.toml")).unwrap();
    assert!(toml.lines().all(|l| l.starts_with('#')), "no setting, no [trace]: {toml}");
    // samples say what they are
    let cml = std::fs::read_to_string(p.join("CMakeLists.txt")).unwrap();
    assert!(cml.lines().filter(|l| l.starts_with("add_test(")).all(|l| l.starts_with("add_test(NAME sample_")), "{cml}");
    for f in ["src/new_proj_lib.c", "include/new_proj_lib.h", "tests/new_proj_sample_tests.c"] {
        assert!(std::fs::read_to_string(p.join(f)).unwrap().contains("SAMPLE"), "{f}");
    }
    assert!(std::fs::read_to_string(p.join("src/new_proj_lib.c")).unwrap().contains("@satisfies SAMPLE-LLR-1"));

    // the engineer's separate configure, build and test run
    let b = p.join("build");
    let Some(()) = configure_and_build(&p, &b, false) else { return };
    let o = Command::new("ctest").arg("--test-dir").arg(&b).output().unwrap();
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success() && text.contains("100% tests passed, 0 tests failed out of 3"), "{text}");
    // and setup on the built project finds the three sample tests
    Command::new("git").current_dir(&p).args(["init", "-q"]).status().unwrap();
    let (code, out) = bf(&p, &["init", "--build", "build", "--out", "out", "--trace", "skip"]);
    assert_eq!(code, 0, "{out}");
    for n in ["sample_clamp_in_range", "sample_clamp_below", "sample_clamp_above"] {
        assert!(out.contains(&format!("  test     {n}\n")), "{out}");
    }
    assert!(out.contains("out        out (collect creates it)"), "the starter's ignore file ignores out/ as a whole: {out}");
    // nothing to write, so nothing approved: the command names the
    // collection it checks, and no plan (review of 0bc1acf)
    assert!(out.contains("next       butterfly collect --build build --out out --operation sha256:") && !out.contains("--plan"), "{out}");
    // from the folder the starter was made in, the same commands go to the
    // project first: they are written from its root (01A)
    let (code, out) = bf(t.path(), &["init", "new proj", "--build", "new proj/build", "--out", "new proj/out", "--trace", "skip"]);
    assert_eq!(code, 0, "{out}");
    let root = std::fs::canonicalize(&p).unwrap();
    let next: Vec<&str> = out.lines().filter_map(|l| l.strip_prefix("next       ")).collect();
    assert_eq!(next[0], format!("cd '{}'", root.display()), "{out}");
    assert!(next[1].starts_with("butterfly collect --build build --out out --operation sha256:"), "{out}");
}

#[test]
fn on14_a_cxx_starter_in_an_empty_folder_without_samples() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("empty");
    std::fs::create_dir(&p).unwrap();
    let out = create(t.path(), &["init", "empty", "--starter", "c++"]);
    assert!(out.contains("folder     exists, empty"), "{out}");
    assert_eq!(files_under(&p), ["CMakeLists.txt", "butterfly.toml", "include", "include/empty_lib.hpp", "src", "src/empty_lib.cpp", "tests", "tests/README.md"]);
    let all: String = ["CMakeLists.txt", "include/empty_lib.hpp", "src/empty_lib.cpp"].iter().map(|f| std::fs::read_to_string(p.join(f)).unwrap()).collect();
    assert!(all.contains("LANGUAGES CXX") && all.contains("CMAKE_CXX_STANDARD 17"), "{all}");
    assert!(!all.contains("add_test(NAME") && !all.contains("@satisfies") && !all.contains("SAMPLE"), "no invented test, tag or behaviour: {all}");
    // a separate build succeeds; there is no test, so nothing to collect
    let b = t.path().join("empty-build");
    let Some(()) = configure_and_build(&p, &b, true) else { return };
    let o = Command::new("ctest").arg("--test-dir").arg(&b).output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    assert!(said.contains("No tests were found"), "{said}");
    let (code, out) = bf(&p, &["init", "--build", "../empty-build", "--trace", "skip"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("(CMake, 0 registered test(s))") && out.contains("the build registers no test (add_test): there is nothing for collect to run"), "{out}");
    assert!(!out.contains("butterfly collect"), "no collect command, so no coverage or trace claim: {out}");
}

#[test]
fn on15_a_folder_with_anything_in_it_is_never_seeded() {
    for (name, is_dir) in [(".hidden", false), ("CMakeLists.txt", false), (".gitignore", false), ("sub", true)] {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("proj");
        std::fs::create_dir(&p).unwrap();
        if is_dir {
            std::fs::create_dir(p.join(name)).unwrap();
        } else {
            std::fs::write(p.join(name), "theirs\n").unwrap();
        }
        let before = snapshot(t.path());
        let (code, out) = bf(t.path(), &["init", "proj", "--starter", "c", "--sample-tests"]);
        assert_eq!(code, 2, "{name}: {out}");
        assert!(out.contains(&format!("proj: it is not empty (it holds {name})")) && out.contains("run `butterfly init proj` without --starter"), "{name}: {out}");
        assert_eq!(snapshot(t.path()), before, "{name}");
    }
    // a file that appears between the preview and the approval
    let t = tempfile::tempdir().unwrap();
    std::fs::create_dir(t.path().join("proj")).unwrap();
    let args = ["init", "proj", "--starter", "c"];
    let (_, preview) = bf(t.path(), &[&args[..], &["--preview"]].concat());
    std::fs::write(t.path().join("proj/late.txt"), "theirs\n").unwrap();
    let before = snapshot(t.path());
    let (code, out) = bf(t.path(), &[&args[..], &["--approve-config", &config_digest(&preview)]].concat());
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("it is not empty (it holds late.txt)") && out.contains("nothing was written"), "{out}");
    assert_eq!(snapshot(t.path()), before);
}

#[test]
fn on16_each_option_is_chosen_on_its_own_and_nothing_else_is_switched_to() {
    let t = tempfile::tempdir().unwrap();
    // tags without tests: sample code with its tag, no test
    create(t.path(), &["init", "tags", "--starter", "c", "--sample-tags"]);
    assert_eq!(files_under(&t.path().join("tags")), ["CMakeLists.txt", "butterfly.toml", "include", "include/tags_lib.h", "src", "src/tags_lib.c", "tests", "tests/README.md"]);
    assert!(std::fs::read_to_string(t.path().join("tags/src/tags_lib.c")).unwrap().contains("@satisfies SAMPLE-LLR-1"));
    assert!(!std::fs::read_to_string(t.path().join("tags/CMakeLists.txt")).unwrap().contains("add_test(NAME"));
    // the ignore file alone: no sample anywhere
    create(t.path(), &["init", "ignore", "--starter", "c", "--ignore-file"]);
    assert!(t.path().join("ignore/.gitignore").is_file());
    assert!(!std::fs::read_to_string(t.path().join("ignore/src/ignore_lib.c")).unwrap().contains("SAMPLE"));
    // record templates: inactive, and no [trace]
    create(t.path(), &["init", "records", "--starter", "c", "--template", "cases", "--template", "low-level"]);
    let r = t.path().join("records");
    assert!(r.join("verification/cases/cases.yaml.in").is_file() && r.join("requirements/LLR/llr.yaml.in").is_file());
    assert!(std::fs::read_to_string(r.join("butterfly.toml")).unwrap().lines().all(|l| l.starts_with('#')), "no [trace], no setting");

    // what the starter does not do is refused, never switched
    let before = snapshot(t.path());
    for (args, says) in [
        (&["init", "x", "--starter", "c", "--generator", "make"][..], "--generator make: the starter writes a CMake project only"),
        (&["init", "x", "--starter", "c", "--runner", "monarch"][..], "--runner monarch: the starter's tests are CTest tests"),
        (&["init", "x", "--starter", "rust"][..], "--starter rust: the starter makes a C or a C++ project"),
        (&["init", "x", "--starter", "c", "--build", "b"][..], "--build: these set Butterfly up on a project that exists"),
        (&["init", "x", "--starter", "c", "--template", "cases=x.yaml.in"][..], "templates go to their default places"),
        (&["init", "x", "--sample-tests"][..], "--sample-tests: these choose what a new project starts with, and need --starter"),
    ] {
        std::fs::create_dir_all(t.path().join("x")).unwrap();
        let (code, out) = bf(t.path(), args);
        assert_eq!(code, 2, "{args:?}: {out}");
        assert!(out.contains(says), "{args:?}: {out}");
        std::fs::remove_dir(t.path().join("x")).unwrap();
    }
    assert_eq!(snapshot(t.path()), before, "nothing written by a refusal");
}

/// The PATH and Git settings the printed commands run with: this
/// butterfly, an LLVM clang where they name it (on macOS through Homebrew),
/// and a Git identity of the test's own; `None` without the tools.
fn printed_env() -> Option<Vec<(String, String)>> {
    let Some(llvm) = llvm() else {
        butterfly_testsupport::fixture_missing("an LLVM clang and clang++ with llvm-profdata and llvm-cov (set LLVM_BIN)");
        return None;
    };
    if cfg!(target_os = "macos")
        && !Command::new("brew")
            .args(["--prefix", "llvm"])
            .output()
            .map(|o| o.status.success() && Path::new(String::from_utf8_lossy(&o.stdout).trim()).join("bin/clang").is_file())
            .unwrap_or(false)
    {
        butterfly_testsupport::fixture_missing("Homebrew's LLVM (`brew --prefix llvm`), which the printed commands name on macOS");
        return None;
    }
    let bin = Path::new(env!("CARGO_BIN_EXE_butterfly")).parent().unwrap().to_path_buf();
    let path = format!("{}:{}:{}", bin.display(), llvm.display(), std::env::var("PATH").unwrap_or_default());
    let mut env = vec![("PATH".to_string(), path), ("GIT_CONFIG_GLOBAL".into(), "/dev/null".into()), ("GIT_CONFIG_NOSYSTEM".into(), "1".into())];
    for k in ["GIT_AUTHOR_NAME", "GIT_COMMITTER_NAME"] {
        env.push((k.into(), "t".into()));
    }
    for k in ["GIT_AUTHOR_EMAIL", "GIT_COMMITTER_EMAIL"] {
        env.push((k.into(), "t@example.invalid".into()));
    }
    Some(env)
}

/// The `next` lines `create` printed when it applied the plan (the
/// preview prints the same).
fn applied_next(out: &str) -> Vec<String> {
    let at = out.rfind("\napplied ").unwrap_or_else(|| panic!("not applied: {out}"));
    next_lines(&out[at..])
}

/// The `next` lines of butterfly's output.
fn next_lines(out: &str) -> Vec<String> {
    out.lines().filter_map(|l| l.strip_prefix("next       ")).map(str::to_string).collect()
}

/// Run `lines` exactly as printed, one after another in one shell started
/// in `cwd`, stopping at the first that fails: the output of all.
fn run_printed(cwd: &Path, lines: &[String], env: &[(String, String)]) -> String {
    let script = format!("set -ex\n{}\n", lines.join("\n"));
    let o = Command::new("sh").arg("-c").arg(&script).current_dir(cwd).envs(env.iter().map(|(k, v)| (k, v))).stdin(Stdio::null()).output().unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    assert!(
        o.status.success(),
        "the printed commands, run from {}, failed ({}):\n--- stdout\n{}\n--- stderr\n{}",
        cwd.display(),
        o.status,
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    text
}

#[test]
fn c59998e_p2_01_02_the_printed_steps_run_as_printed_from_any_spelling_of_the_folder() {
    // every step the starter prints, then every step the init it ends with
    // prints, run exactly as printed: through collection and ingest, from
    // the folder named by a bare name, a trailing slash, an absolute path
    // or `.`, with and without the ignore file (review of c59998e, P2-01
    // and P2-02)
    let Some(env) = printed_env() else { return };
    for (spelling, ignore, lang) in [("bare", true, "c"), ("slash", false, "c"), ("absolute", false, "c++"), ("dot", false, "c"), ("dot", true, "c++")] {
        let t = tempfile::tempdir().unwrap();
        let parent = std::fs::canonicalize(t.path()).unwrap();
        let dest = parent.join("Flight Controller");
        let (cwd, given) = match spelling {
            "bare" => (parent.clone(), "Flight Controller".to_string()),
            "slash" => (parent.clone(), "Flight Controller/".to_string()),
            "absolute" => {
                std::fs::create_dir(parent.join("elsewhere")).unwrap();
                (parent.join("elsewhere"), dest.display().to_string())
            }
            _ => {
                std::fs::create_dir(&dest).unwrap();
                (dest.clone(), ".".to_string())
            }
        };
        let case = format!("{spelling}, ignore file {ignore}, {lang}");
        let mut args = vec!["init", given.as_str(), "--starter", lang, "--sample-tests"];
        if ignore {
            args.push("--ignore-file");
        }
        let out = create(&cwd, &args);
        let steps = applied_next(&out);
        assert_eq!(steps[0], format!("cd '{}'", dest.display()), "{case}: {out}");
        let last = steps.last().unwrap();
        let (b, o) = if ignore { ("build", "out") } else { ("'../Flight Controller-build'", "'../Flight Controller-out'") };
        assert_eq!(last, &format!("butterfly init --build {b} --out {o} --trace skip"), "{case}: {out}");
        let ran = run_printed(&cwd, &steps, &env);
        assert!(ran.contains("100% tests passed, 0 tests failed out of 3"), "{case}: {ran}");
        assert!(ran.contains("(CMake, 3 registered test(s))"), "{case}: {ran}");
        // then the collection and ingest that init printed, from where its
        // commands are written: the project folder
        let then = next_lines(&ran);
        assert!(then[0].starts_with("butterfly collect --build "), "{case}: {ran}");
        let ran2 = run_printed(&dest, &then, &env);
        assert!(!ran2.contains("withheld"), "{case}: a committed, clean checkout is credited: {ran2}");
        // the build and run folders are where the plan said, whatever the
        // spelling: inside under the ignore file, or beside the project
        let (build, run) = if ignore { (dest.join("build"), dest.join("out")) } else { (parent.join("Flight Controller-build"), parent.join("Flight Controller-out")) };
        assert!(build.join("CMakeCache.txt").is_file() && run.is_dir() && dest.join("evidence.json").is_file(), "{case}");
        let top: Vec<String> = std::fs::read_dir(&dest).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert!(!top.iter().any(|n| n.contains("-build") || n.contains("-out")), "{case}: {top:?}");
        let status = Command::new("git").current_dir(&dest).args(["status", "--porcelain"]).output().unwrap();
        let status = String::from_utf8_lossy(&status.stdout).into_owned();
        // evidence.json is generated output: ignored by the starter's
        // ignore file, and otherwise the one untracked file, as noted
        assert_eq!(status, if ignore { "" } else { "?? evidence.json\n" }, "{case}");
        if !ignore {
            assert!(out.contains("evidence.json in the project: it is generated output"), "{case}: {out}");
        }
    }
}

#[test]
fn c59998e_p2_01_without_tests_the_printed_steps_show_none_and_offer_no_collection() {
    let Some(env) = printed_env() else { return };
    let t = tempfile::tempdir().unwrap();
    let out = create(t.path(), &["init", "No Tests", "--starter", "c++"]);
    let steps = applied_next(&out);
    assert!(!steps.iter().any(|s| s.starts_with("ctest")), "{out}");
    let ran = run_printed(t.path(), &steps, &env);
    assert!(ran.contains("(CMake, 0 registered test(s))") && ran.contains("the build registers no test (add_test): there is nothing for collect to run"), "{ran}");
    assert!(!next_lines(&ran).iter().any(|s| s.contains("butterfly collect") || s.contains("trace")), "no collection, coverage or trace: {ran}");
}

#[test]
fn c59998e_p2_03_folder_names_that_are_cmake_targets_or_standard_headers_build() {
    // `test` is a target CMake reserves, `string` and `stdio` are standard
    // headers, and a space is no identifier: each builds and tests, in C
    // and C++, with samples and without (review of c59998e, P2-03)
    if llvm().is_none() {
        butterfly_testsupport::fixture_missing("an LLVM clang and clang++ (set LLVM_BIN)");
        return;
    }
    let t = tempfile::tempdir().unwrap();
    for name in ["test", "string", "stdio", "my sensor"] {
        for (lang, cxx) in [("c", false), ("c++", true)] {
            for samples in [true, false] {
                if !samples && (name == "stdio" || name == "my sensor") {
                    continue;
                }
                let dir = format!("{name} {lang} {samples}");
                let mut args = vec!["init", dir.as_str(), "--starter", lang];
                if samples {
                    args.push("--sample-tests");
                }
                let out = create(t.path(), &args);
                let mut n = dir.replace([' ', '+'], "_");
                while n.contains("__") {
                    n = n.replace("__", "_");
                }
                assert!(out.contains(&format!("target     {n}_lib (library: include/{n}_lib.")), "{dir}: {out}");
                let b = t.path().join(format!("{dir}-build"));
                let Some(()) = configure_and_build(&t.path().join(&dir), &b, cxx) else { return };
                let o = Command::new("ctest").arg("--test-dir").arg(&b).output().unwrap();
                let said = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
                if samples {
                    assert!(o.status.success() && said.contains("100% tests passed, 0 tests failed out of 3"), "{dir}: {said}");
                } else {
                    assert!(said.contains("No tests were found"), "{dir}: {said}");
                }
            }
        }
    }
}

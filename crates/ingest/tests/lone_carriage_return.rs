// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! A source file with a lone carriage return: a `\r` not followed by `\n`.
//!
//! clang and GCC end a line there, as they do at `\n` and `\r\n`, and number
//! every line after it accordingly -- in the coverage export and in the line
//! table alike. butterfly split the text with `str::lines`, which ends a line
//! at `\n` alone, so in such a file every coverage count after the first lone
//! `\r` sat on the wrong line, and a function whose lines ran past the file's
//! `\n` count stopped the ingest. rustc numbers at `\n` alone, so a Rust file
//! keeps that numbering.
//!
//! The fixtures under `data/lone_cr/` are real exports, with only the source
//! path replaced by `@SRC@`: `clang.json` from Apple clang 21.0.0
//! (clang-2100.4.1.1) through its `llvm-cov export`, `rustc.json` from rustc
//! 1.97.1 through its llvm-tools. The live tests build the same sources with
//! the clang, and on Linux the GCC, that this host has.

use butterfly_ingest::IngestOptions;
use butterfly_model::{Evidence, Function, SourceFile};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The C source both fixtures and live builds compile. Its first `\n` line
/// holds eight of the compiler's lines; `\n\r` is two line ends, `\r\n` one
/// and `\r\r` two. As clang numbers it: `f` on 4-8, `main` on 10-13.
const C_SRC: &str = "/* a\rb\rc */ int g;\rint f(int x) {\r  if (x > 0)\r    return 1;\r  return 0;\r}\n\rint main(void) {\r\n  return f(1) - 1;\r\r}\n";

/// The Rust source of `rustc.json`: rustc puts `a` on line 1, `main` on 2-3.
const RUST_SRC: &str = "fn a(x: i32) -> i32 {\r    if x > 0 { 1 } else { 0 }\r}\nfn main() {\n    std::process::exit(a(1) - 1);\n}\n";

/// Write `src` as `dir/name` and ingest `export` for it.
fn ingest(dir: &Path, name: &str, src: &str, export: &str) -> Evidence {
    let path = dir.join(name);
    fs::write(&path, src).unwrap();
    let export = export.replace("\"@SRC@\"", &serde_json::to_string(&path.display().to_string()).unwrap());
    fs::write(dir.join("coverage.json"), export).unwrap();
    butterfly_ingest::ingest(&IngestOptions { coverage_json: dir.join("coverage.json"), source_root: Some(dir.to_path_buf()), ..Default::default() }).expect("ingest")
}

fn func<'a>(ev: &'a Evidence, name: &str) -> &'a Function {
    ev.functions
        .iter()
        .find(|f| f.name == name || f.name.ends_with(&format!("::{name}")))
        .unwrap_or_else(|| panic!("no function {name}: {:?}", ev.functions.iter().map(|f| &f.name).collect::<Vec<_>>()))
}

/// The line count of line `n`.
fn count(file: &SourceFile, n: usize) -> Option<u64> {
    file.lines.get(n - 1).and_then(|l| l.count)
}

/// What every compiler of C agrees on for `C_SRC`: its lines, its functions'
/// lines, and the counts on the lines that tell the branches apart.
fn assert_c_numbering(ev: &Evidence, via: &str) {
    let file = &ev.files[0];
    assert_eq!(file.text.len(), 13, "{via}: the compiler's thirteen lines, not four: {:?}", file.text);
    assert_eq!(file.text[3], "int f(int x) {", "{via}");
    assert_eq!(file.text[9], "int main(void) {", "{via}");
    assert!(file.text.iter().all(|l| !l.contains('\r')), "{via}: no line keeps a carriage return: {:?}", file.text);
    // the `\n` lines start on lines 1, 9 and 11
    assert_eq!(file.newline_lines, vec![1, 9, 11], "{via}");
    let (f, main) = (func(ev, "f"), func(ev, "main"));
    assert_eq!((f.line_start, f.line_end), (4, 8), "{via}: f");
    assert_eq!((main.line_start, main.line_end), (10, 13), "{via}: main");
    // each count on the line the compiler counted it for: the `return 1`
    // that ran, the `return 0` that did not, and main's body
    assert_eq!(count(file, 6), Some(1), "{via}: `return 1;` ran");
    assert_eq!(count(file, 7), Some(0), "{via}: `return 0;` never ran");
    assert_eq!(count(file, 11), Some(1), "{via}: main's return ran");
    assert!(file.lines.len() <= file.text.len(), "{via}");
    // and the reader is told why the numbering differs from git's
    assert!(
        ev.provenance.caveats.iter().any(|c| c.contains("lone carriage return") && c.contains(&file.display)),
        "{via}: no caveat names {}: {:?}",
        file.display,
        ev.provenance.caveats
    );
}

/// llvm-cov's own line totals for the file, from the export's summary.
fn summary_lines(export: &str) -> (usize, usize) {
    let v: serde_json::Value = serde_json::from_str(export).unwrap();
    let l = &v["data"][0]["files"][0]["summary"]["lines"];
    (l["count"].as_u64().unwrap() as usize, l["covered"].as_u64().unwrap() as usize)
}

/// Apple clang's export of `C_SRC`: every count lands on the line clang
/// counted it for, and the file's totals are llvm-cov's own. Before, the
/// ingest stopped: `f` spans lines 4-8 of a file of four `\n` lines.
#[test]
fn clangs_export_of_a_lone_carriage_return_file_lands_on_the_compilers_lines() {
    let d = butterfly_testsupport::scratch_dir("lone-cr-clang").canonicalize().unwrap();
    let export = include_str!("data/lone_cr/clang.json");
    let ev = ingest(&d, "t.c", C_SRC, export);
    assert_c_numbering(&ev, "Apple clang 21 export");
    let file = &ev.files[0];
    assert_eq!((file.lines_total, file.lines_covered), (9, 8));
    assert_eq!((file.lines_total, file.lines_covered), summary_lines(export), "the totals llvm-cov reports for the file");
    ev.validate().expect("the evidence is valid");
    let _ = fs::remove_dir_all(d);
}

/// rustc ends a line at `\n` alone, so a Rust file with a lone `\r` keeps
/// it inside its line, keeps its `\n` numbering, and is not called out.
#[test]
fn rustcs_export_of_a_lone_carriage_return_file_keeps_the_newline_numbering() {
    let d = butterfly_testsupport::scratch_dir("lone-cr-rustc").canonicalize().unwrap();
    let export = include_str!("data/lone_cr/rustc.json");
    let ev = ingest(&d, "r.rs", RUST_SRC, export);
    let file = &ev.files[0];
    assert_eq!(file.text.len(), 4, "{:?}", file.text);
    assert_eq!(file.text[0], "fn a(x: i32) -> i32 {\r    if x > 0 { 1 } else { 0 }\r}");
    assert!(file.newline_lines.is_empty());
    let (a, main) = (func(&ev, "a"), func(&ev, "main"));
    assert_eq!((a.line_start, a.line_end), (1, 1), "a");
    assert_eq!((main.line_start, main.line_end), (2, 3), "main");
    assert_eq!((file.lines_total, file.lines_covered), summary_lines(export), "the totals llvm-cov reports for the file");
    assert!(!ev.provenance.caveats.iter().any(|c| c.contains("lone carriage return")), "{:?}", ev.provenance.caveats);
    ev.validate().expect("the evidence is valid");
    let _ = fs::remove_dir_all(d);
}

/// ctags counts lines at `\n` alone. Its definitions in a lone-`\r` file are
/// moved onto the evidence's lines, so a jump from the index lands on the
/// definition, not on the start of the `\n` line that holds it.
#[test]
fn ctags_definitions_in_a_lone_carriage_return_file_land_on_the_compilers_lines() {
    let Some(ctags) = butterfly_ingest::tags::find_ctags(None) else {
        butterfly_testsupport::fixture_missing("universal-ctags not installed");
        return;
    };
    let d = butterfly_testsupport::scratch_dir("lone-cr-ctags").canonicalize().unwrap();
    let ev = ingest(&d, "t.c", C_SRC, include_str!("data/lone_cr/clang.json"));
    let ev_path = d.join("e.json");
    fs::write(&ev_path, serde_json::to_string(&ev).unwrap()).unwrap();
    let tags = butterfly_ingest::tags::produce(&ev, &ev_path, &d, &ctags).expect("produce").tags;
    let at = |name: &str| tags.entries.iter().find(|t| t.name == name).map(|t| (t.line, t.end)).unwrap_or_else(|| panic!("no tag {name}: {:?}", tags.entries));
    // ctags says f is on line 1, ending on 1, main on 2-3, g on 1
    assert_eq!(at("f"), (4, Some(8)), "f");
    assert_eq!(at("main"), (10, Some(13)), "main");
    assert_eq!(at("g").0, 3, "g");
    let _ = fs::remove_dir_all(d);
}

/// llvm-profdata and llvm-cov of the clang that compiles, as the examples
/// find them.
fn llvm_tools() -> Option<(PathBuf, PathBuf)> {
    let env = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/llvm-env.sh");
    let o = Command::new("sh").arg("-c").arg(format!(". '{}' && printf '%s\\n%s' \"$LLVM_PROFDATA\" \"$LLVM_COV\"", env.display())).env("LLVM_FROM", "clang").output().ok()?;
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    let (pd, cov) = out.split_once('\n')?;
    (o.status.success() && Path::new(pd).exists() && Path::new(cov).exists()).then(|| (PathBuf::from(pd), PathBuf::from(cov)))
}

fn run(cmd: &mut Command, what: &str) -> Vec<u8> {
    let o = cmd.output().unwrap_or_else(|e| panic!("{what}: {e}"));
    assert!(o.status.success(), "{what}: {}", String::from_utf8_lossy(&o.stderr));
    o.stdout
}

/// This host's clang, built and run now: the same numbering as the fixture.
#[test]
fn this_hosts_clang_numbers_a_lone_carriage_return_file_as_butterfly_does() {
    let Some((profdata, cov)) = llvm_tools() else {
        butterfly_testsupport::fixture_missing("clang with its own llvm-profdata and llvm-cov (examples/llvm-env.sh)");
        return;
    };
    let d = butterfly_testsupport::scratch_dir("lone-cr-live-clang").canonicalize().unwrap();
    let src = d.join("t.c");
    fs::write(&src, C_SRC).unwrap();
    let exe = d.join("t");
    run(Command::new("clang").args(["-O0", "-fprofile-instr-generate", "-fcoverage-mapping"]).arg(&src).arg("-o").arg(&exe), "clang");
    run(Command::new(&exe).env("LLVM_PROFILE_FILE", d.join("t.profraw")), "the program exits 0");
    run(Command::new(&profdata).arg("merge").arg("-o").arg(d.join("t.profdata")).arg(d.join("t.profraw")), "llvm-profdata merge");
    let export = String::from_utf8(run(Command::new(&cov).arg("export").arg(&exe).arg(format!("-instr-profile={}", d.join("t.profdata").display())), "llvm-cov export")).unwrap();
    fs::write(d.join("coverage.json"), &export).unwrap();
    let ev = butterfly_ingest::ingest(&IngestOptions { coverage_json: d.join("coverage.json"), source_root: Some(d.clone()), ..Default::default() }).expect("ingest");
    assert_c_numbering(&ev, "this host's clang");
    let file = &ev.files[0];
    assert_eq!((file.lines_total, file.lines_covered), summary_lines(&export), "the totals llvm-cov reports for the file");
    let _ = fs::remove_dir_all(d);
}

/// GCC, built and run now, read back through gcov's JSON: GCC numbers the
/// file as clang does. Linux only, as the other GCC suites are (#92); CI and
/// `scripts/ci-local.sh` provide a real GCC there.
#[cfg(target_os = "linux")]
#[test]
fn this_hosts_gcc_numbers_a_lone_carriage_return_file_as_butterfly_does() {
    let gcc = [std::env::var("CC_GCC").unwrap_or_default(), "gcc-16".into(), "gcc-15".into(), "gcc-14".into(), "gcc".into()].into_iter().filter(|c| !c.is_empty()).find(|c| {
        // a `gcc` that is really clang has no gcov that writes JSON
        Command::new(c).arg("--version").output().is_ok_and(|o| o.status.success() && !String::from_utf8_lossy(&o.stdout).to_lowercase().contains("clang"))
    });
    let Some(gcc) = gcc else {
        butterfly_testsupport::fixture_missing("a real GCC with its gcov (set CC_GCC)");
        return;
    };
    // the gcov of this gcc, as examples/c-gcc/build.sh finds it: GCOV if
    // set, else where the compiler says, else its sibling by name
    // (`gcc-14` -> `gcov-14`, `x86_64-linux-gnu-gcc-14` ->
    // `x86_64-linux-gnu-gcov-14`), beside it if it was named with a directory
    let named = String::from_utf8_lossy(&Command::new(&gcc).arg("-print-prog-name=gcov").output().unwrap().stdout).trim().to_string();
    let gcov = match std::env::var_os("GCOV").filter(|v| !v.is_empty()) {
        Some(v) => PathBuf::from(v),
        None if named.starts_with('/') => PathBuf::from(named),
        None => {
            let cc = Path::new(&gcc);
            let base = cc.file_name().and_then(|n| n.to_str()).unwrap_or(&gcc);
            let sibling = match base.rsplit_once("gcc") {
                Some((pre, suf)) if pre.is_empty() || pre.ends_with('-') => format!("{pre}gcov{suf}"),
                _ => "gcov".to_string(),
            };
            cc.parent().filter(|d| !d.as_os_str().is_empty()).map(|d| d.join(&sibling)).filter(|p| p.exists()).unwrap_or_else(|| PathBuf::from(sibling))
        }
    };
    let d = butterfly_testsupport::scratch_dir("lone-cr-live-gcc").canonicalize().unwrap();
    let src = d.join("t.c");
    fs::write(&src, C_SRC).unwrap();
    // compiled to an object first, so the notes are named after the source
    run(Command::new(&gcc).args(["-O0", "--coverage", "-c"]).arg(&src).arg("-o").arg(d.join("t.o")).current_dir(&d), "gcc -c");
    run(Command::new(&gcc).arg("--coverage").arg(d.join("t.o")).arg("-o").arg(d.join("t")).current_dir(&d), "gcc link");
    run(Command::new(d.join("t")).current_dir(&d), "the program exits 0");
    let export = run(Command::new(&gcov).args(["-b", "--json-format", "--stdout", "t.gcda"]).current_dir(&d), "gcov");
    fs::write(d.join("coverage.json"), export).unwrap();
    let ev = butterfly_ingest::ingest(&IngestOptions { coverage_json: d.join("coverage.json"), source_root: Some(d.clone()), ..Default::default() }).expect("ingest");
    assert_c_numbering(&ev, "this host's GCC");
    let _ = fs::remove_dir_all(d);
}

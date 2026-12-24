// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! `butterfly record-step`: the compiler and linker launcher of the builds
//! `butterfly prepare` makes (`CMAKE_<LANG>_COMPILER_LAUNCHER`,
//! `CMAKE_<LANG>_LINKER_LAUNCHER`). It runs the step it is given, unchanged,
//! and when the step succeeds records what it was: the program that ran, by
//! its SHA-256; its arguments (response files read in place, nested ones
//! too); every input it read with its SHA-256 at that
//! moment, and its output's SHA-256. A compile's inputs are the ones its
//! dependency file lists; a link's are the files its arguments name, each
//! `-l` resolved as the compiler driver resolves it, and each archive's
//! members. What it cannot establish is recorded as such, so the proof
//! made from the record is unavailable rather than silently incomplete.
//!
//! Each step is written to its own file in the folder it is given, named
//! after its output, so the steps of a parallel build never share a file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};

use butterfly_ingest::equivalence::{
    archive_members, code_names, depfile_inputs, has_code, measurement, object_code_digest, profile_runtime_references, shell_words, FileDigest, Step, INSTRUMENTATION, PATH_NEXT,
    VALUE_NEXT,
};

/// Run `argv` as a step of kind `kind`, recording it in `dir` when it
/// succeeds: `compile` (the reference build's: its object code digested),
/// `compile-shadow` (the coverage build's: compiled once more without the
/// coverage options, that object code digested) or `link`. Returns the
/// step's exit status.
pub fn run(kind: &str, dir: &Path, argv: &[String]) -> Result<i32> {
    if !["compile", "compile-shadow", "link"].contains(&kind) {
        bail!("record-step records a compile or a link, not {kind:?}");
    }
    let Some((program, args)) = argv.split_first() else { bail!("record-step: no command to run") };
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    // a link reports every file the linker loaded -- what the object files
    // ask for themselves and what a driver option adds included (review of
    // 52dc4e1, P1-1, P1-2); a linker that cannot is run as given, and the
    // step says so
    let report = dir.join(format!(".{}.{}.linked", std::process::id(), crate::collect::sha256_hex(argv.join("\0").as_bytes()).get(..16).unwrap_or_default()));
    let mut reported = None;
    // a link that asks for its own linker dependency file (CMake does, with
    // GNU ld) is run as given and that file is read: a second request would
    // replace it, and the build would find its own file missing
    let own = if kind == "link" && !cfg!(target_os = "macos") { requested_dependency_file(args) } else { None };
    let status = if let Some(own) = own {
        let status = Command::new(program).args(args).status().with_context(|| format!("cannot run {program}"))?;
        let path = absolute(&std::env::current_dir().context("the folder the step ran in")?, &own);
        reported = Some(std::fs::read(&path).map_err(|e| format!("the link's own dependency file {}: {e}", path.display())));
        status
    } else if kind == "link" {
        let option = if cfg!(target_os = "macos") { format!("-Wl,-dependency_info,{}", report.display()) } else { format!("-Wl,--dependency-file={}", report.display()) };
        let with = Command::new(program).args(args).arg(&option).output().with_context(|| format!("cannot run {program}"))?;
        if with.status.success() {
            reported = Some(std::fs::read(&report).map_err(|e| e.to_string()));
            use std::io::Write;
            let _ = std::io::stdout().write_all(&with.stdout);
            let _ = std::io::stderr().write_all(&with.stderr);
            with.status
        } else {
            reported = Some(Err(format!("the linker did not accept {option}")));
            Command::new(program).args(args).status().with_context(|| format!("cannot run {program}"))?
        }
    } else {
        Command::new(program).args(args).status().with_context(|| format!("cannot run {program}"))?
    };
    let _ = std::fs::remove_file(&report);
    if !status.success() {
        return Ok(status.code().unwrap_or(1));
    }
    let cwd = std::env::current_dir().context("the folder the step ran in")?;
    let mut step = record(if kind == "link" { "link" } else { "compile" }, &cwd, argv);
    match reported {
        Some(Ok(bytes)) => {
            for p in linked_files(&bytes) {
                let p = absolute(&cwd, &p);
                if !step.inputs.iter().any(|i| Path::new(&i.path) == p) {
                    add_input(&mut step, p);
                }
            }
        }
        Some(Err(e)) => step.unresolved.push(format!("what the linker loaded is not known: {e}")),
        None => {}
    }
    let name = &crate::collect::sha256_hex(step.output.path.as_bytes())[..32];
    match kind {
        _ if [".pch", ".gch", ".pcm"].iter().any(|x| step.output.path.ends_with(x)) => {
            step.unresolved.push("it makes a precompiled header, which this version does not compare (target_precompile_headers: build without it to transfer coverage)".into())
        }
        "compile" => match std::fs::read(&step.output.path).map_err(|e| e.to_string()).and_then(|b| Ok((object_code_digest(&b)?, profile_runtime_references(&b)?))) {
            Ok((d, refs)) => {
                step.code_sha256 = Some(d);
                step.profile_references = refs;
            }
            Err(e) => step.unresolved.push(format!("its object code cannot be digested ({e})")),
        },
        "compile-shadow" => {
            // the same compile without the coverage options: its object code,
            // and whether it has code at all (the options add a function of
            // their own, so only this object can show a unit has none)
            let shadow_names = match shadow(&cwd, &step.argv, &dir.join(format!("{name}.shadow.o"))) {
                Ok((d, code, names)) => {
                    step.shadow_code_sha256 = Some(d);
                    step.has_code = Some(code);
                    Ok(names)
                }
                Err(e) => {
                    step.unresolved.push(format!("it cannot be compiled again without the coverage options ({e})"));
                    Err(e)
                }
            };
            // the coverage records of its object, and what each function it
            // defines is (the profile names read from the same compile made
            // with them uncompressed)
            // with them uncompressed); and once more with functions from
            // system headers given counters, which Clang otherwise gives
            // none: such a function is the system's, not one left out
            let named_object = named(&cwd, &step.argv, &dir.join(format!("{name}.named.o")), false);
            let system = system_or_named(&named_object, named(&cwd, &step.argv, &dir.join(format!("{name}.system.o")), true));
            match std::fs::read(&step.output.path).map_err(|e| e.to_string()).and_then(|b| measurement(&b, &named_object?, &system?, &shadow_names?)) {
                Ok(m) => {
                    step.coverage_mapped = Some(m.mapped);
                    step.unmeasured_functions = m.unmeasured;
                    step.unaccounted_functions = m.unaccounted;
                    step.profile_names = m.names;
                }
                Err(e) => step.unresolved.push(format!("its coverage records cannot be read ({e})")),
            }
            match (preprocessed(&cwd, &step.argv, true, &dir.join(format!("{name}.with.i"))), preprocessed(&cwd, &step.argv, false, &dir.join(format!("{name}.without.i")))) {
                (Ok(a), Ok(b)) => step.preprocessed_equal = Some(a == b),
                (Err(e), _) | (_, Err(e)) => step.unresolved.push(format!("it cannot be preprocessed with and without the coverage options ({e})")),
            }
        }
        _ => {}
    }
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    std::fs::write(&tmp, serde_json::to_vec(&step)?).with_context(|| format!("cannot write {}", tmp.display()))?;
    std::fs::rename(&tmp, dir.join(format!("{name}.json"))).with_context(|| format!("cannot record the step in {}", dir.display()))?;
    Ok(0)
}

/// The files a linker's report says it loaded: ld64's dependency info
/// (records of an opcode byte and a NUL-terminated string, 0x10 an input),
/// or a make-style dependency file.
fn linked_files(bytes: &[u8]) -> Vec<String> {
    if cfg!(target_os = "macos") {
        bytes.split(|&b| b == 0).filter(|r| r.first() == Some(&0x10)).map(|r| String::from_utf8_lossy(&r[1..]).into_owned()).collect()
    } else {
        depfile_inputs(&String::from_utf8_lossy(bytes))
    }
}

/// `p` among a step's inputs, by its digest, with an archive's members.
fn add_input(step: &mut Step, p: PathBuf) {
    match std::fs::read(&p) {
        Ok(bytes) => {
            if let Some(m) = archive_members(&bytes) {
                step.members.insert(p.display().to_string(), m.iter().map(|(_, b)| crate::collect::sha256_hex(b)).collect());
            }
            step.inputs.push(FileDigest { path: p.display().to_string(), sha256: crate::collect::sha256_hex(&bytes) });
        }
        Err(e) => step.unresolved.push(format!("its input {} cannot be read ({e})", p.display())),
    }
}

/// The compile with system-header functions given counters, or, where the
/// compiler has no such option (LLVM before 16: clang 14 on Ubuntu 22.04),
/// the plain named compile. Then a function from a system header has no
/// counter in either, so it reads as left out of measurement and the
/// coverage build is refused naming it: never credited (#49 CI,
/// ubuntu-22.04).
fn system_or_named(named: &Result<Vec<u8>, String>, system: Result<Vec<u8>, String>) -> Result<Vec<u8>, String> {
    match system {
        Err(e) if e.contains("Unknown command line argument '-system-headers-coverage'") => named.clone(),
        r => r,
    }
}

/// The object `argv` makes with its profile names uncompressed, compiled
/// again in `cwd` into `out` (removed after).
fn named(cwd: &Path, argv: &[String], out: &Path, system_headers: bool) -> Result<Vec<u8>, String> {
    let mut args = rewritten(argv, out, false);
    args.extend(["-mllvm".to_string(), "-enable-name-compression=false".to_string()]);
    if system_headers {
        args.extend(["-mllvm".to_string(), "-system-headers-coverage".to_string()]);
    }
    let (program, rest) = args.split_first().ok_or("no command")?;
    let o = Command::new(program).current_dir(cwd).args(rest).output().map_err(|e| e.to_string())?;
    let bytes =
        if o.status.success() { std::fs::read(out).map_err(|e| e.to_string()) } else { Err(format!("it exited with {}: {}", o.status, String::from_utf8_lossy(&o.stderr).trim())) };
    let _ = std::fs::remove_file(out);
    bytes
}

/// The digest of what the compiler sees of `argv`'s source -- preprocessed,
/// with or without the coverage options -- written to `out` (removed after).
fn preprocessed(cwd: &Path, argv: &[String], with: bool, out: &Path) -> Result<String, String> {
    let mut args = rewritten(argv, out, !with);
    args.retain(|a| a != "-c");
    // the tokens the compiler sees, at the lines and files they come from:
    // a statement chosen from another line is another program (its line is
    // its `__LINE__`, its `__builtin_LINE()`, its place in the line table;
    // review of f687ced, P1 A). The coverage options add a predefined
    // macro, which moves only the markers of the compiler's own `<built-in>`
    // and `<command line>` text: those are left out
    // A project's -P (or --no-line-commands) only changes what -E prints,
    // never the compile: it is left out here, and output with no markers at
    // all (-P in a response file) establishes no location and is refused
    // below (review of 72971a3, P1 A)
    args.retain(|a| a != "-P" && a != "--no-line-commands");
    args.insert(1, "-E".to_string());
    let (program, rest) = args.split_first().ok_or("no command")?;
    // both runs see one date and time: __DATE__ and __TIME__ differ by when
    // they ran, never by what was compiled (the builds' own expansions are
    // compared through their object code)
    let o = Command::new(program).current_dir(cwd).args(rest).env("SOURCE_DATE_EPOCH", "0").output().map_err(|e| e.to_string())?;
    let digest = if o.status.success() {
        std::fs::read(out).map_err(|e| e.to_string()).and_then(|b| location_digest(&b))
    } else {
        Err(format!("it exited with {}: {}", o.status, String::from_utf8_lossy(&o.stderr).trim()))
    };
    let _ = std::fs::remove_file(out);
    digest
}

/// The digest of preprocessed text with every line's place ([`located`]);
/// text with no line markers at all, by whatever route, establishes no
/// place and is refused (matrix C12).
fn location_digest(text: &[u8]) -> Result<String, String> {
    let text = located(text);
    if !text.split(|c| *c == b'\n').any(|l| l.starts_with(b"# ") || l.starts_with(b"#line ")) {
        return Err(
            "its preprocessed text carries no line markers (an option the project passes that this version does not see), so the lines its tokens come from cannot be compared"
                .into(),
        );
    }
    Ok(crate::collect::sha256_hex(&text))
}

/// Preprocessed text without the line markers of the compiler's own
/// `<built-in>` and `<command line>` text; every other marker, and every
/// line's place, kept.
fn located(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for line in text.split_inclusive(|b| *b == b'\n') {
        let marker = line.starts_with(b"# ") || line.starts_with(b"#line ");
        let own = |name: &[u8]| line.windows(name.len()).any(|w| w == name);
        if marker && (own(b"\"<built-in>\"") || own(b"\"<command line>\"")) {
            continue;
        }
        out.extend_from_slice(line);
    }
    out
}

/// `argv` writing `out` and no dependency file, the coverage options and
/// their `-fno-` forms removed when `strip`.
fn rewritten(argv: &[String], out: &Path, strip: bool) -> Vec<String> {
    let mut args: Vec<String> = Vec::with_capacity(argv.len());
    let mut it = argv.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            a if strip && INSTRUMENTATION.iter().any(|f| a == *f || a.starts_with(&format!("{f}=")) || a == format!("-fno-{}", &f[2..])) => {}
            "-MD" | "-MMD" => {}
            "-MF" | "-MT" | "-MQ" | "--serialize-diagnostics" => {
                it.next();
            }
            "-o" => {
                it.next();
                args.extend(["-o".to_string(), out.display().to_string()]);
            }
            a if a.starts_with("-MF") || a.starts_with("-MT") || a.starts_with("-MQ") => {}
            _ => args.push(a.clone()),
        }
    }
    args
}

/// The digest of the object code `argv` makes without the coverage
/// options, compiled again in `cwd` into `out` (removed after), writing no
/// dependency file; whether that object has code; and the names of what it
/// defines in its code.
fn shadow(cwd: &Path, argv: &[String], out: &Path) -> Result<(String, bool, Vec<String>), String> {
    let args = rewritten(argv, out, true);
    let (program, rest) = args.split_first().ok_or("no command")?;
    let o = Command::new(program).current_dir(cwd).args(rest).output().map_err(|e| e.to_string())?;
    let digest = if o.status.success() {
        std::fs::read(out).map_err(|e| e.to_string()).and_then(|b| Ok((object_code_digest(&b)?, has_code(&b)?, code_names(&b)?)))
    } else {
        Err(format!("it exited with {}: {}", o.status, String::from_utf8_lossy(&o.stderr).trim()))
    };
    let _ = std::fs::remove_file(out);
    digest
}

/// Linker arguments, as `-Wl,` and `-Xlinker` pass them, that read no
/// file; any other is a step this version does not interpret.
const LINKER_FLAGS: [&str; 20] = [
    "-search_paths_first",
    "-headerpad_max_install_names",
    "-dead_strip",
    "-dead_strip_dylibs",
    "-force_load",
    "-all_load",
    "-export_dynamic",
    "-pie",
    "-no_pie",
    "--as-needed",
    "--no-as-needed",
    "--gc-sections",
    "--no-gc-sections",
    "--whole-archive",
    "--no-whole-archive",
    "--export-dynamic",
    "--eh-frame-hdr",
    "--no-undefined",
    "--enable-new-dtags",
    "--disable-new-dtags",
];
/// Linker arguments followed by one value that names no input.
const LINKER_VALUE: [&str; 9] = ["-rpath", "-install_name", "-soname", "-z", "-undefined", "-compatibility_version", "-current_version", "-macos_version_min", "-arch"];

/// The linker options a driver's arguments pass through (`-Wl,a,b` and
/// `-Xlinker a`), in order.
fn linker_options(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut k = 0;
    while k < args.len() {
        if args[k] == "-Xlinker" {
            out.extend(args.get(k + 1).cloned());
            k += 1;
        } else if let Some(rest) = args[k].strip_prefix("-Wl,") {
            out.extend(rest.split(',').map(str::to_string));
        }
        k += 1;
    }
    out
}

/// The dependency file a link asks GNU ld to write itself
/// (`--dependency-file=f` or `--dependency-file f`), the last one if
/// several, as ld takes it.
fn requested_dependency_file(args: &[String]) -> Option<String> {
    let opts = linker_options(args);
    let mut found = None;
    for (i, t) in opts.iter().enumerate() {
        if let Some(f) = t.strip_prefix("--dependency-file=") {
            found = Some(f.to_string());
        } else if t == "--dependency-file" {
            found = opts.get(i + 1).cloned();
        }
    }
    found
}

/// `p` as the step named it, made absolute against its folder and resolved
/// as the file system resolves it where it exists.
fn absolute(cwd: &Path, p: &str) -> PathBuf {
    let p = cwd.join(p);
    std::fs::canonicalize(&p).unwrap_or(p)
}

fn digest(p: &Path) -> std::io::Result<String> {
    std::fs::read(p).map(|b| crate::collect::sha256_hex(&b))
}

/// What a successful step was.
fn record(kind: &str, cwd: &Path, given: &[String]) -> Step {
    let mut unresolved = Vec::new();
    // response files read in place, nested ones too: what the step was given
    // is what they say (review of d43d765, 03-C)
    let mut argv = Vec::with_capacity(given.len());
    expand(cwd, given, 0, &mut argv, &mut unresolved);
    let after = |flag: &str| argv.iter().position(|a| a == flag).and_then(|i| argv.get(i + 1)).cloned();
    let output = match after("-o") {
        Some(o) => {
            let p = absolute(cwd, &o);
            match digest(&p) {
                Ok(sha256) => FileDigest { path: p.display().to_string(), sha256 },
                Err(e) => {
                    unresolved.push(format!("its output {} cannot be read ({e})", p.display()));
                    FileDigest { path: p.display().to_string(), sha256: String::new() }
                }
            }
        }
        None => {
            unresolved.push("it names no output (-o)".into());
            FileDigest { path: String::new(), sha256: String::new() }
        }
    };
    let mut inputs = Vec::new();
    let mut members = BTreeMap::new();
    let mut add = |p: PathBuf, inputs: &mut Vec<FileDigest>, unresolved: &mut Vec<String>| match std::fs::read(&p) {
        Ok(bytes) => {
            if let Some(m) = archive_members(&bytes) {
                members.insert(p.display().to_string(), m.iter().map(|(_, b)| crate::collect::sha256_hex(b)).collect::<Vec<_>>());
            }
            inputs.push(FileDigest { path: p.display().to_string(), sha256: crate::collect::sha256_hex(&bytes) });
        }
        Err(e) => unresolved.push(format!("its input {} cannot be read ({e})", p.display())),
    };
    if kind == "compile" {
        match after("-MF") {
            Some(dep) => match std::fs::read_to_string(absolute(cwd, &dep)) {
                Ok(text) => {
                    let listed = depfile_inputs(&text);
                    if listed.is_empty() {
                        unresolved.push(format!("its dependency file {dep} lists nothing"));
                    }
                    for i in listed {
                        add(absolute(cwd, &i), &mut inputs, &mut unresolved);
                    }
                    // the source it compiled is among what it read
                    if let Some(src) = after("-c") {
                        let src = absolute(cwd, &src).display().to_string();
                        if !inputs.iter().any(|i| i.path == src) {
                            unresolved.push(format!("its dependency file {dep} does not list its source {src}"));
                        }
                    }
                }
                Err(e) => unresolved.push(format!("its dependency file {dep} cannot be read ({e})")),
            },
            None => unresolved.push("it writes no dependency file (-MF), so what it read is not known".into()),
        }
    } else {
        let mut dirs: Vec<PathBuf> = Vec::new();
        let mut libs: Vec<String> = Vec::new();
        let mut files: Vec<String> = Vec::new();
        let mut linker: Vec<String> = Vec::new();
        // the compiler driver's arguments
        let mut k = 1;
        while k < argv.len() {
            let a = argv[k].as_str();
            let next = argv.get(k + 1).cloned().unwrap_or_default();
            k += 1;
            if a == "-Xlinker" {
                linker.push(next);
                k += 1;
            } else if let Some(rest) = a.strip_prefix("-Wl,") {
                linker.extend(rest.split(',').map(str::to_string));
            } else if a == "-L" {
                dirs.push(absolute(cwd, &next));
                k += 1;
            } else if a == "-l" {
                libs.push(next);
                k += 1;
            } else if a == "-framework" {
                unresolved.push(format!("it links the framework {next}, which this version does not resolve"));
                k += 1;
            } else if PATH_NEXT.contains(&a) || VALUE_NEXT.contains(&a) {
                k += 1;
            } else if let Some(d) = a.strip_prefix("-L") {
                dirs.push(absolute(cwd, d));
            } else if let Some(l) = a.strip_prefix("-l") {
                libs.push(l.to_string());
            } else if a == "--config" {
                files.push(next);
                k += 1;
            } else if let Some(c) = a.strip_prefix("--config=") {
                files.push(c.to_string());
            } else if a.starts_with("-T")
                || a.starts_with("-specs=")
                || a.starts_with("--specs=")
                || a.starts_with('@')
                || a.starts_with("-B")
                || a.starts_with("--ld-path=")
                || (a.starts_with("-fuse-ld=") && a.contains('/'))
            {
                // the driver reads a file or runs a program named here
                // (review of 52dc4e1, P1-2)
                unresolved.push(format!("it reads a file or runs a program through {a}, which this version does not resolve"));
            } else if !a.starts_with('-') {
                files.push(a.to_string());
            }
        }
        // the linker's own, passed through the driver: only those known to
        // read no file, or the files and libraries they name (review of
        // 2492bfb, P1-B)
        let mut j = 0;
        while j < linker.len() {
            let t = linker[j].as_str();
            let next = linker.get(j + 1).cloned().unwrap_or_default();
            j += 1;
            if LINKER_FLAGS.contains(&t) || t.starts_with("--hash-style=") || t.starts_with("--build-id") || (t.starts_with("-O") && t.len() <= 3) {
            } else if t.starts_with("--dependency-file=") {
                // GNU ld writes it; it reads no file
            } else if LINKER_VALUE.contains(&t) || t == "--dependency-file" {
                j += 1;
            } else if t == "-platform_version" {
                j += 3;
            } else if t == "-L" {
                dirs.push(absolute(cwd, &next));
                j += 1;
            } else if let Some(d) = t.strip_prefix("-L") {
                dirs.push(absolute(cwd, d));
            } else if t == "-l" {
                libs.push(next);
                j += 1;
            } else if let Some(l) = t.strip_prefix("-l") {
                libs.push(l.to_string());
            } else if !t.starts_with('-') && !t.starts_with('@') && !t.is_empty() {
                files.push(t.to_string());
            } else {
                unresolved.push(format!("it passes {t} to the linker, which this version does not interpret"));
            }
        }
        for a in files {
            let p = absolute(cwd, &a);
            if p.is_file() {
                add(p, &mut inputs, &mut unresolved);
            } else {
                unresolved.push(format!("it names {a}, which is not a file"));
            }
        }
        for l in libs {
            match resolve_library(&argv[0], &dirs, &l) {
                Some(p) => add(p, &mut inputs, &mut unresolved),
                None => unresolved.push(format!("-l{l} cannot be resolved to a file")),
            }
        }
    }
    Step {
        kind: kind.into(),
        cwd: cwd.display().to_string(),
        argv,
        output,
        inputs,
        members,
        unresolved,
        code_sha256: None,
        shadow_code_sha256: None,
        preprocessed_equal: None,
        has_code: None,
        coverage_mapped: None,
        unmeasured_functions: Vec::new(),
        unaccounted_functions: Vec::new(),
        profile_references: Vec::new(),
        profile_names: Vec::new(),
        tool: given.first().and_then(|p| tool(cwd, p)),
    }
}

/// How deep response files are read inside response files: deeper is not
/// established.
const RESPONSE_DEPTH: usize = 8;

/// `args` with each response file (`@file`) read in place, as Clang reads
/// them: every one, nested or not, relative to the folder the step ran in
/// (`cwd`). A file nested deeper than
/// [`RESPONSE_DEPTH`], or one that cannot be read, leaves the step
/// unresolved; Clang itself refuses a cycle, so a step that succeeded has
/// none.
fn expand(cwd: &Path, args: &[String], depth: usize, out: &mut Vec<String>, unresolved: &mut Vec<String>) {
    for a in args {
        match a.strip_prefix('@').map(|r| cwd.join(r)) {
            Some(rsp) if rsp.is_file() => {
                if depth >= RESPONSE_DEPTH {
                    unresolved.push(format!("its response file {} is nested deeper than {RESPONSE_DEPTH} response files, which this version does not read", rsp.display()));
                    out.push(a.clone());
                    continue;
                }
                match std::fs::read_to_string(&rsp) {
                    Ok(text) => expand(cwd, &shell_words(&text), depth + 1, out, unresolved),
                    Err(e) => {
                        unresolved.push(format!("its response file {} cannot be read ({e})", rsp.display()));
                        out.push(a.clone());
                    }
                }
            }
            _ => out.push(a.clone()),
        }
    }
}

/// The program `argv` ran, as the file system resolves it, and its SHA-256:
/// a bare name is looked up on `PATH`.
fn tool(cwd: &Path, program: &str) -> Option<FileDigest> {
    let p = if program.contains('/') {
        cwd.join(program)
    } else {
        std::env::var_os("PATH").and_then(|path| std::env::split_paths(&path).map(|d| d.join(program)).find(|p| p.is_file()))?
    };
    let p = std::fs::canonicalize(&p).ok()?;
    Some(FileDigest { sha256: digest(&p).ok()?, path: p.display().to_string() })
}

/// The file `-l<name>` names: in the `-L` folders, else where the compiler
/// driver finds it.
fn resolve_library(driver: &str, dirs: &[PathBuf], name: &str) -> Option<PathBuf> {
    let files = ["dylib", "tbd", "so", "a"].map(|x| format!("lib{name}.{x}"));
    for d in dirs {
        if let Some(p) = files.iter().map(|f| d.join(f)).find(|p| p.is_file()) {
            return std::fs::canonicalize(&p).ok();
        }
    }
    for f in &files {
        let out = Command::new(driver).arg(format!("-print-file-name={f}")).output().ok()?;
        let p = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
        if out.status.success() && p.is_absolute() && p.is_file() {
            return std::fs::canonicalize(&p).ok();
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only a compiler that lacks `-system-headers-coverage` falls back to
    /// the plain named compile; any other failure stays a failure.
    #[test]
    fn a_link_that_writes_its_own_dependency_file_is_read_from_it_and_not_refused() {
        let s = |v: &[&str]| v.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        // CMake 3.27+ with GNU ld, as on Ubuntu 24.04
        assert_eq!(requested_dependency_file(&s(&["main.o", "-Wl,--dependency-file=CMakeFiles/t.dir/link.d", "-o", "t"])), Some("CMakeFiles/t.dir/link.d".into()));
        assert_eq!(requested_dependency_file(&s(&["-Xlinker", "--dependency-file", "-Xlinker", "a.d", "-Wl,--dependency-file,b.d"])), Some("b.d".into()));
        assert_eq!(requested_dependency_file(&s(&["main.o", "-Wl,--gc-sections", "-o", "t"])), None);
        assert_eq!(requested_dependency_file(&s(&["--dependency-file=x.d"])), None, "only an option passed to the linker");
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("main.o"), b"o").unwrap();
        let step = record("link", d.path(), &s(&["cc", "main.o", "-Wl,--dependency-file=CMakeFiles/t.dir/link.d", "-Xlinker", "--dependency-file", "-Xlinker", "x.d", "-o", "t"]));
        assert!(!step.unresolved.iter().any(|u| u.contains("dependency-file")), "{:?}", step.unresolved);
    }

    #[test]
    fn a_compiler_without_system_headers_coverage_falls_back_to_the_named_compile() {
        let named: Result<Vec<u8>, String> = Ok(b"named".to_vec());
        let llvm14 =
            "it exited with exit status: 1: clang (LLVM option parsing): Unknown command line argument '-system-headers-coverage'.  Try: 'clang (LLVM option parsing) --help'";
        assert_eq!(system_or_named(&named, Err(llvm14.into())), Ok(b"named".to_vec()));
        assert_eq!(system_or_named(&named, Ok(b"system".to_vec())), Ok(b"system".to_vec()));
        assert_eq!(system_or_named(&named, Err("controller.c:1: error: expected ';'".into())), Err("controller.c:1: error: expected ';'".into()));
        let broken: Result<Vec<u8>, String> = Err("no compiler".into());
        assert_eq!(system_or_named(&broken, Err(llvm14.into())), Err("no compiler".into()));
    }

    fn expanded(cwd: &Path, args: &[&str]) -> (Vec<String>, Vec<String>) {
        let (mut out, mut unresolved) = (Vec::new(), Vec::new());
        expand(cwd, &args.iter().map(|a| a.to_string()).collect::<Vec<_>>(), 0, &mut out, &mut unresolved);
        (out, unresolved)
    }

    /// Matrix C11, C11c (decision D2): response files are read in full, each
    /// nested one relative to the folder the step ran in, as Clang reads
    /// them; one read twice gives its words twice; eight deep is read, nine
    /// is not; one that cannot be read is named.
    #[test]
    fn response_files_are_read_eight_deep_as_clang_reads_them() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        std::fs::create_dir_all(d.join("a folder/inner")).unwrap();
        // nested, relative to the step's folder, not the including file's
        std::fs::write(d.join("a folder/outer.rsp"), "-DOUTER @\"a folder/inner/in.rsp\"").unwrap();
        std::fs::write(d.join("a folder/inner/in.rsp"), "-P -I'a b'").unwrap();
        assert_eq!(expanded(d, &["cc", "@a folder/outer.rsp", "-c", "x.c"]), (vec!["cc".into(), "-DOUTER".into(), "-P".into(), "-Ia b".into(), "-c".into(), "x.c".into()], vec![]));
        std::fs::write(d.join("twice.rsp"), "@once.rsp @once.rsp").unwrap();
        std::fs::write(d.join("once.rsp"), "-P").unwrap();
        assert_eq!(expanded(d, &["@twice.rsp"]).0, ["-P", "-P"]);
        for (depth, read) in [(8, true), (9, false)] {
            for k in 1..=depth {
                let body = if k == depth { "-P".to_string() } else { format!("@d{depth}-{}.rsp", k + 1) };
                std::fs::write(d.join(format!("d{depth}-{k}.rsp")), body).unwrap();
            }
            let first = format!("@d{depth}-1.rsp");
            let (out, unresolved) = expanded(d, &[first.as_str()]);
            if read {
                assert_eq!((out, unresolved), (vec!["-P".to_string()], vec![]));
            } else {
                assert!(
                    !out.contains(&"-P".to_string()) && unresolved.len() == 1 && unresolved[0].contains("d9-9.rsp is nested deeper than 8 response files"),
                    "{out:?} {unresolved:?}"
                );
            }
        }
        // a name that is no file is the compiler's to refuse: passed on
        assert_eq!(expanded(d, &["@missing.rsp"]), (vec!["@missing.rsp".into()], vec![]));
    }

    /// Matrix C12: preprocessed text with no line markers, by whatever
    /// route, is refused; the compiler's own markers do not count.
    #[test]
    fn preprocessed_text_without_line_markers_is_refused() {
        assert!(location_digest(b"# 1 \"x.c\"\nint a;\n").is_ok());
        assert!(location_digest(b"#line 1 \"x.c\"\nint a;\n").is_ok());
        for text in [&b"int a;\n"[..], b"# 1 \"<built-in>\" 1\n# 1 \"<command line>\" 1\nint a;\n"] {
            let e = location_digest(text).unwrap_err();
            assert!(e.contains("carries no line markers"), "{e}");
        }
    }

    /// Matrix S11 (B05.13): a compile writing no dependency file has no
    /// record of what it read.
    #[test]
    fn a_compile_without_its_dependency_listing_is_unresolved() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("x.o"), b"obj").unwrap();
        std::fs::write(t.path().join("x.c"), b"int a;").unwrap();
        let s = record("compile", t.path(), &["cc".into(), "-c".into(), "x.c".into(), "-o".into(), "x.o".into()]);
        assert!(s.unresolved.iter().any(|u| u.contains("it writes no dependency file (-MF)")), "{:?}", s.unresolved);
    }
}

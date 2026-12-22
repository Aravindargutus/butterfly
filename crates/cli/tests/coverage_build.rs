// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Module 03, prepare coverage: Butterfly's own reference and coverage
//! builds of an analysis build, and ingest's equivalence check before the
//! coverage is transferred to the analysis build (cases B01.1.1, B05.01,
//! B05.03, B05.11, B06.1 and B07; BF-SETUP-010, -023, -028, -033, -047),
//! with the shapes of the review of dca5b00 (P1.1 to P1.5, P2).
//!
//! The fixture is a C project with a custom definition, a generated header,
//! a library in its own CMake folder and two tests. Its analysis build is
//! configured with an LLVM clang, Debug, a non-default flag, a string with
//! spaces and a semicolon, an explicit OFF option and the compile-commands
//! export. Each robustness case makes one controlled difference appear only
//! in the coverage build, keyed on the coverage options CMake sees, as the
//! procedure's LINK fixture does; the review's shapes change the analysis
//! build or its sources instead. Every case needs cmake and an LLVM clang
//! (LLVM_BIN).

use serde_json::Value;

mod common;
use std::path::{Path, PathBuf};
use std::process::Command;

const BF: &str = env!("CARGO_BIN_EXE_butterfly");

fn llvm() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("LLVM_BIN").map(PathBuf::from).into_iter().collect();
    dirs.extend(["/opt/homebrew/opt/llvm/bin", "/usr/local/opt/llvm/bin", "/usr/lib/llvm-18/bin", "/usr/lib/llvm-19/bin", "/usr/lib/llvm-20/bin"].map(PathBuf::from));
    dirs.into_iter().find(|d| ["clang", "llvm-profdata", "llvm-cov"].iter().all(|t| d.join(t).is_file()))
}

fn bf(cwd: &Path, args: &[&str]) -> (i32, String) {
    let mut c = Command::new(BF);
    c.current_dir(cwd).args(args);
    if let Some(l) = llvm() {
        c.env("LLVM_BIN", l);
    }
    let out = c.output().expect("run butterfly");
    (out.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// [`bf`] with more of the environment.
fn bf_env(cwd: &Path, args: &[&str], env: &[(&str, &str)]) -> (i32, String) {
    let mut c = Command::new(BF);
    c.current_dir(cwd).args(args).envs(env.iter().copied());
    if let Some(l) = llvm() {
        c.env("LLVM_BIN", l);
    }
    let out = c.output().expect("run butterfly");
    (out.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn git(p: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(p)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false", "-c", "init.defaultBranch=main"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

fn write(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// The fixture's CMakeLists: `VARIANT` names the one difference the
/// coverage build gets, `none` for none.
const CMAKE: &str = r#"cmake_minimum_required(VERSION 3.21)
project(sensor C)
enable_testing()
set(VARIANT none CACHE STRING "the difference the coverage build gets")
option(SENSOR_EXTRA "an option left OFF" OFF)
set(SENSOR_NOTE "" CACHE STRING "a string with spaces; and a semicolon")
set(COVERAGE OFF)
if(CMAKE_C_FLAGS MATCHES "fcoverage-mapping")
  set(COVERAGE ON)
endif()
set(LIMIT 100)
if(COVERAGE AND VARIANT STREQUAL "header")
  set(LIMIT 101)
endif()
set(DATA "")
if(VARIANT STREQUAL "bdir")
  # the build folder's own path, in the program
  set(DATA "${CMAKE_BINARY_DIR}/data")
endif()
configure_file(limits.h.in "${CMAKE_BINARY_DIR}/generated/limits.h" @ONLY)
if(EXISTS "${CMAKE_SOURCE_DIR}/write-source")
  # a configuration that writes into the source tree
  configure_file(limits.h.in "${CMAKE_SOURCE_DIR}/config.h" @ONLY)
endif()
# a custom command writing inside the build
add_custom_command(OUTPUT "${CMAKE_BINARY_DIR}/stamp.txt" COMMAND ${CMAKE_COMMAND} -E touch "${CMAKE_BINARY_DIR}/stamp.txt")
add_custom_target(stamp ALL DEPENDS "${CMAKE_BINARY_DIR}/stamp.txt")
add_subdirectory(lib)
set(EXTRA_SOURCES "")
if(VARIANT MATCHES "^incbin")
  # a file the assembler reads, which no dependency file lists: another one
  # for coverage, or the same (incbin-same)
  set(V 0)
  if(COVERAGE AND VARIANT STREQUAL "incbin")
    set(V 1)
  endif()
  file(WRITE "${CMAKE_BINARY_DIR}/blob.bin" "${V}")
  set(EXTRA_SOURCES blob.c)
endif()
if(VARIANT MATCHES "^(asmname|asmexcluded|twin|twin-reverse|constmacro|date|syshdr)$")
  # one source of the variant's name
  list(APPEND EXTRA_SOURCES ${VARIANT}.c)
endif()
if(VARIANT STREQUAL "copied")
  # an object copied into the build by no step Butterfly records
  configure_file(prebuilt.o "${CMAKE_BINARY_DIR}/prebuilt.o" COPYONLY)
  list(APPEND EXTRA_SOURCES "${CMAKE_BINARY_DIR}/prebuilt.o")
endif()
add_executable(sensor_tests tests/main.c ${EXTRA_SOURCES})
set(TESTED sensor_tests)
if(VARIANT STREQUAL "syshdr")
  # an inline function of a header on a system include path
  target_include_directories(sensor_tests SYSTEM PRIVATE "${CMAKE_SOURCE_DIR}/sys")
endif()
if(VARIANT STREQUAL "tool")
  # the tests run another executable of the project
  add_executable(sensor_tool tests/main.c)
  target_link_libraries(sensor_tool PRIVATE sensor_lib)
  set(TESTED sensor_tool)
endif()
if(COVERAGE AND VARIANT STREQUAL "extra")
  # a unit the coverage build compiles and the analysis build does not
  target_sources(sensor_tests PRIVATE control.c)
endif()
if(VARIANT STREQUAL "include")
  # the build folder written onto -include
  target_compile_options(sensor_tests PRIVATE "-include${CMAKE_BINARY_DIR}/generated/limits.h")
endif()
if(VARIANT STREQUAL "prsp")
  # an equivalent program given -P in a response file
  target_compile_options(sensor_tests PRIVATE "@${CMAKE_SOURCE_DIR}/pp.rsp")
endif()
foreach(r rsp8 rsp9 rsp-space rsp-twice)
  if(VARIANT STREQUAL "location-${r}")
    target_compile_options(sensor_tests PRIVATE "@${CMAKE_SOURCE_DIR}/rsp/${r}.rsp")
  endif()
endforeach()
foreach(r cycle missing)
  if(EXISTS "${CMAKE_SOURCE_DIR}/use-${r}")
    # a response file the compiler refuses, in Butterfly's builds only
    target_compile_options(sensor_tests PRIVATE "@${CMAKE_SOURCE_DIR}/rsp/${r}.rsp")
  endif()
endforeach()
if(VARIANT STREQUAL "wlunknown")
  # a linker option this version does not interpret, naming no file
  if(APPLE)
    target_link_options(sensor_tests PRIVATE "-Wl,-why_load")
  else()
    target_link_options(sensor_tests PRIVATE "-Wl,--warn-common")
  endif()
endif()
if(VARIANT STREQUAL "ldscript")
  # a linker script adding a section to the default layout (matrix U3)
  target_link_options(sensor_tests PRIVATE "-Wl,-T,${CMAKE_SOURCE_DIR}/sensor.ld")
endif()
if(COVERAGE AND VARIANT STREQUAL "ldopt")
  # another supported linker option for coverage
  if(APPLE)
    target_link_options(sensor_tests PRIVATE "-Wl,-dead_strip")
  else()
    target_link_options(sensor_tests PRIVATE "-Wl,--gc-sections")
  endif()
endif()
if(VARIANT STREQUAL "clangmode")
  # a source that reads the macro Clang defines under the coverage options
  target_sources(sensor_tests PRIVATE mode.c)
endif()
if(VARIANT STREQUAL "excluded")
  # the unit's only function is left out of measurement by an attribute
  target_sources(sensor_tests PRIVATE excluded.c)
elseif(VARIANT STREQUAL "partial")
  # one of the unit's two functions is left out
  target_sources(sensor_tests PRIVATE partial.c)
elseif(VARIANT STREQUAL "listed")
  # a profile list for one source leaves its function out
  target_sources(sensor_tests PRIVATE control.c)
  set_source_files_properties(control.c PROPERTIES COMPILE_OPTIONS "-fprofile-list=${CMAKE_SOURCE_DIR}/selection.txt")
elseif(VARIANT STREQUAL "listall")
  # a profile list for the whole target leaves every function out
  target_sources(sensor_tests PRIVATE control.c)
  target_compile_options(sensor_tests PRIVATE "-fprofile-list=${CMAKE_SOURCE_DIR}/skip-all.txt")
elseif(VARIANT MATCHES "^location")
  # the same statement, at another line under the coverage options
  target_sources(sensor_tests PRIVATE location.c)
  if(VARIANT STREQUAL "location-target")
    # -P in the target's own options
    target_compile_options(sensor_tests PRIVATE -P)
  elseif(VARIANT STREQUAL "location-rsp")
    # -P in a response file
    target_compile_options(sensor_tests PRIVATE "@${CMAKE_SOURCE_DIR}/pp.rsp")
  endif()
endif()
if(VARIANT STREQUAL "selective")
  # one source turns the coverage options off for itself
  target_sources(sensor_tests PRIVATE control.c)
  set_source_files_properties(control.c PROPERTIES COMPILE_OPTIONS "-fno-profile-instr-generate;-fno-coverage-mapping")
endif()
if(VARIANT STREQUAL "outbin")
  set_target_properties(sensor_tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_SOURCE_DIR}/bin")
endif()
if(COVERAGE AND VARIANT MATCHES "^(link|link-fail)$")
  target_link_libraries(sensor_tests PRIVATE sensor_alternate)
elseif(NOT COVERAGE AND VARIANT STREQUAL "link-pass")
  target_link_libraries(sensor_tests PRIVATE sensor_alternate)
elseif(VARIANT STREQUAL "order")
  # two libraries, in another order for coverage
  add_library(sensor_more STATIC more.c)
  if(COVERAGE)
    target_link_libraries(sensor_tests PRIVATE sensor_more sensor_lib)
  else()
    target_link_libraries(sensor_tests PRIVATE sensor_lib sensor_more)
  endif()
else()
  target_link_libraries(sensor_tests PRIVATE sensor_lib)
endif()
if(VARIANT MATCHES "^(vendor|wl|autolink|config)$")
  # a prebuilt archive, copied in under one name: another one for coverage
  set(v 0)
  if(COVERAGE)
    set(v 1)
  endif()
  configure_file(vendor${v}.a "${CMAKE_BINARY_DIR}/vendor.a" COPYONLY)
  configure_file(vendor${v}.a "${CMAKE_BINARY_DIR}/libvendor.a" COPYONLY)
  if(VARIANT STREQUAL "autolink")
    # the object asks the linker for the library itself
    target_sources(sensor_tests PRIVATE autolink.c)
    target_link_directories(sensor_tests PRIVATE "${CMAKE_BINARY_DIR}")
  elseif(VARIANT STREQUAL "config")
    # a driver configuration file naming the library
    file(WRITE "${CMAKE_BINARY_DIR}/link.cfg" "libvendor.a\n")
    target_link_options(sensor_tests PRIVATE "--config=./link.cfg")
  elseif(VARIANT STREQUAL "vendor")
    target_link_libraries(sensor_tests PRIVATE "${CMAKE_BINARY_DIR}/vendor.a")
  elseif(APPLE)
    # named only to the linker, through the driver
    target_link_options(sensor_tests PRIVATE "-Wl,-force_load" "-Wl,vendor.a")
  else()
    target_link_options(sensor_tests PRIVATE "-Wl,--whole-archive" "-Wl,vendor.a" "-Wl,--no-whole-archive")
  endif()
endif()
if(VARIANT STREQUAL "probe")
  # another target built for coverage: the tested one is not
  add_executable(cov_probe tests/main.c)
  target_link_libraries(cov_probe PRIVATE sensor_lib)
  target_compile_options(cov_probe PRIVATE -fprofile-instr-generate -fcoverage-mapping)
  target_link_options(cov_probe PRIVATE -fprofile-instr-generate)
endif()
if(COVERAGE AND EXISTS "${CMAKE_SOURCE_DIR}/fail-coverage")
  message(FATAL_ERROR "the coverage configuration fails while fail-coverage exists")
endif()
if(VARIANT STREQUAL "dup")
  # the same source compiled in a second target: equal objects
  add_executable(sensor_tool tests/main.c)
  target_link_libraries(sensor_tool PRIVATE sensor_lib)
endif()
if(VARIANT STREQUAL "fetch")
  # CMake's own module names a folder in the build
  include(FetchContent)
  file(WRITE "${FETCHCONTENT_BASE_DIR}/note.txt" "fetched\n")
endif()
if(EXISTS "${CMAKE_SOURCE_DIR}/shared")
  # a write through a link in the checkout
  file(WRITE "${CMAKE_SOURCE_DIR}/shared/mode.h" "${COVERAGE}\n")
endif()
if(EXISTS "${CMAKE_SOURCE_DIR}/write-analysis")
  # a build step that writes into the analysis build
  add_custom_command(TARGET sensor_tests POST_BUILD COMMAND ${CMAKE_COMMAND} -E touch "${CMAKE_SOURCE_DIR}/build/stamp")
endif()
add_test(NAME nominal COMMAND ${TESTED} nominal)
add_test(NAME fault COMMAND ${TESTED} fault)
"#;

const LIB: &str = r#"if(VARIANT STREQUAL "bareflags")
  # a vendored library that sets its own flags over the cached ones
  set(CMAKE_C_FLAGS "-Wall")
endif()
if(VARIANT STREQUAL "launcher")
  # a launcher of the project's own, as ccache is set
  set(CMAKE_C_COMPILER_LAUNCHER env)
endif()
set(SOURCES sensor.c spare.c)
if(COVERAGE AND VARIANT STREQUAL "unit")
  set(SOURCES sensor.c)
endif()
add_library(sensor_lib STATIC ${SOURCES})
add_library(sensor_alternate STATIC sensor.c)
foreach(t sensor_lib sensor_alternate)
  # the build folder itself, written onto -I: relocated, and compared equal
  target_include_directories(${t} PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}" "${CMAKE_BINARY_DIR}/generated" "${CMAKE_BINARY_DIR}")
  if(COVERAGE AND VARIANT MATCHES "^(define|hidden)$")
    target_compile_definitions(${t} PRIVATE SENSOR_MODE=2)
  else()
    target_compile_definitions(${t} PRIVATE SENSOR_MODE=1)
  endif()
  if(VARIANT MATCHES "^link-")
    # the alternate library answers the other way: the tests' outcome
    # differs between the builds
    target_compile_definitions(sensor_alternate PRIVATE SENSOR_INVERT)
  endif()
  if(VARIANT STREQUAL "pathdefine")
    target_compile_definitions(${t} PRIVATE "SENSOR_DATA=\"${CMAKE_BINARY_DIR}/data\"")
  endif()
endforeach()
if(VARIANT STREQUAL "pch")
  target_precompile_headers(sensor_lib PRIVATE <string.h>)
endif()
if(VARIANT STREQUAL "hidden")
  # not in compile_commands.json: the launcher still sees each compile
  set_property(TARGET sensor_lib sensor_alternate PROPERTY EXPORT_COMPILE_COMMANDS OFF)
endif()
"#;

/// A built analysis build of the fixture with `variant`, committed.
fn project(t: &Path, variant: &str) -> Option<PathBuf> {
    project_with(t, variant, &[])
}

/// The same, configured with `extra` arguments too.
fn project_with(t: &Path, variant: &str, extra: &[String]) -> Option<PathBuf> {
    let Some(llvm) = llvm() else {
        butterfly_testsupport::fixture_missing("an LLVM clang with llvm-profdata and llvm-cov (set LLVM_BIN)");
        return None;
    };
    if Command::new("cmake").arg("--version").output().map(|o| !o.status.success()).unwrap_or(true) {
        butterfly_testsupport::fixture_missing("cmake 3.21 or later");
        return None;
    }
    let p = t.join("sensor project");
    write(&p.join("CMakeLists.txt"), CMAKE);
    write(&p.join("lib/CMakeLists.txt"), LIB);
    write(&p.join("limits.h.in"), "#define SENSOR_LIMIT @LIMIT@\n#define SENSOR_DATA \"@DATA@\"\n");
    write(&p.join("mode.c"), "#ifdef __LLVM_INSTR_PROFILE_GENERATE\nint sensor_mode(void) { return 1; }\n#else\nint sensor_mode(void) { return 0; }\n#endif\n");
    write(&p.join("control.c"), "int control(int a) { if (a) return 1; return 0; }\n");
    write(&p.join("autolink.c"), "__asm__(\".linker_option \\\"-lvendor\\\"\");\n");
    // the blob is data: in a data section, the unit has no code (review of
    // f687ced, P1 B: only an object with no code needs no coverage record)
    write(
        &p.join("blob.c"),
        "#ifdef __APPLE__\n__asm__(\".section __DATA,__const\\n.incbin \\\"blob.bin\\\"\\n\");\n#else\n__asm__(\".section .rodata\\n.incbin \\\"blob.bin\\\"\\n\");\n#endif\n",
    );
    write(&p.join("excluded.c"), "__attribute__((no_profile_instrument_function)) int control(int a) { if (a) return 1; return 0; }\n");
    write(&p.join("partial.c"), "int kept(int a) { return a + 1; }\n__attribute__((no_profile_instrument_function)) int control(int a) { if (a) return 1; return 0; }\n");
    write(&p.join("selection.txt"), "fun:control=skip\n");
    write(&p.join("pp.rsp"), "-P\n");
    write(&p.join("skip-all.txt"), "fun:*=skip\n");
    write(&p.join("location.c"), "int sensor_line(void) {\n#ifdef __LLVM_INSTR_PROFILE_GENERATE\n    return __builtin_LINE();\n#else\n\n    return __builtin_LINE();\n#endif\n}\n");
    write(&p.join("lib/sensor.h"), SENSOR_H);
    write(&p.join("lib/sensor_gain.h"), SENSOR_GAIN_H);
    write(&p.join("lib/sensor.c"), SENSOR_C);
    write(&p.join("more.c"), "int sensor_more(void) { return 3; }\n");
    write(&p.join("sensor.ld"), "SECTIONS\n{\n  .sensor_note : { KEEP(*(.sensor_note)) }\n}\nINSERT AFTER .text;\n");
    // an explicit assembler name: measured; left out of measurement
    write(&p.join("asmname.c"), "int raw_reading(int a) __asm__(\"raw_reading_fn\");\nint raw_reading(int a) { return a > 0 ? a : -a; }\n");
    write(
        &p.join("asmexcluded.c"),
        "int raw_reading(int a) __asm__(\"raw_reading_fn\");\n__attribute__((no_profile_instrument_function)) int raw_reading(int a) { return a > 0 ? a : -a; }\n",
    );
    // Mach-O: `_twin` and the assembler name `twin` may both own the counter
    // `twin`; one of them is left out (review of the matrix r1, I12)
    write(
        &p.join("twin.c"),
        "int twin(int a) { return a + 1; }\nint other(int a) __asm__(\"twin\");\n__attribute__((no_profile_instrument_function)) int other(int a) { return a + 2; }\n",
    );
    write(
        &p.join("twin-reverse.c"),
        "__attribute__((no_profile_instrument_function)) int twin(int a) { return a + 1; }\nint other(int a) __asm__(\"twin\");\nint other(int a) { return a + 2; }\n",
    );
    // the same tokens at the same line on both branches (review of the
    // matrix r1, K2)
    write(&p.join("constmacro.c"), "#ifdef __LLVM_INSTR_PROFILE_GENERATE\n#define K 3\n#else\n#define K 3\n#endif\nint constant(void) { return K; }\n");
    // a system header's inline function: counters, no coverage records, and
    // no exclusion (matrix I10)
    write(&p.join("sys/clamp.h"), "static inline int clamp_reading(int a) { return a < 0 ? 0 : a; }\n");
    write(&p.join("syshdr.c"), "#include <clamp.h>\nint clamped(int a) { return clamp_reading(a) + 1; }\n");
    write(&p.join("date.c"), "const char *built(void) { return __DATE__ \" \" __TIME__; }\n");
    // response files: -P eight files deep, nine deep, through a folder with
    // spaces, and one file read twice; a cycle; one that does not exist.
    // Clang reads each relative to the folder the compile runs in, so they
    // name each other by their full paths
    let rsp = std::fs::canonicalize(t).unwrap().join("sensor project/rsp");
    let at = |name: &str| format!("@\"{}\"", rsp.join(name).display());
    for (chain, depth) in [("rsp8", 8), ("rsp9", 9)] {
        for k in 1..=depth {
            let body = if k == depth { "-P\n".to_string() } else { format!("{}\n", at(&format!("{chain}-{}.rsp", k + 1))) };
            write(&rsp.join(if k == 1 { format!("{chain}.rsp") } else { format!("{chain}-{k}.rsp") }), &body);
        }
    }
    write(&rsp.join("rsp-space.rsp"), &format!("{}\n", at("a folder with spaces/inner.rsp")));
    write(&rsp.join("a folder with spaces/inner.rsp"), "-P\n");
    write(&rsp.join("rsp-twice.rsp"), &format!("{} {}\n", at("once.rsp"), at("once.rsp")));
    write(&rsp.join("once.rsp"), "-P\n");
    write(&rsp.join("cycle.rsp"), &format!("{}\n", at("cycle-back.rsp")));
    write(&rsp.join("cycle-back.rsp"), &format!("{}\n", at("cycle.rsp")));
    write(&rsp.join("missing.rsp"), &format!("{}\n", at("not-there.rsp")));
    // two prebuilt archives with one member of the same name
    for v in [0, 1] {
        let dir = p.join(format!("vendor{v}"));
        write(&dir.join("vendor.c"), &format!("int vendor_gain(void) {{ return {v}; }}\n"));
        let o = Command::new(llvm.join("clang")).current_dir(&dir).args(["-c", "vendor.c", "-o", "vendor.o"]).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let o = Command::new("ar").current_dir(&dir).args(["rcs", &format!("../vendor{v}.a"), "vendor.o"]).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        std::fs::remove_dir_all(&dir).unwrap();
    }
    write(&p.join("lib/spare.c"), "int sensor_spare(void) { return 7; }\n");
    // an object built outside the project, copied into its build
    let o = Command::new(llvm.join("clang")).current_dir(&p).args(["-c", "more.c", "-o", "prebuilt.o"]).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    write(
        &p.join("tests/main.c"),
        "#include <ctype.h>\n#include <string.h>\n#include \"sensor.h\"\n#ifdef SENSOR_UPPER\n#define SENSOR_CASE toupper\n#else\n#define SENSOR_CASE tolower\n#endif\nint main(int argc, char **argv) {\n    volatile int c = SENSOR_CASE('a');\n    (void)c;\n    if (argc > 1 && strcmp(argv[1], \"fault\") == 0)\n        return sensor_check(-1) == 0 ? 0 : 1;\n    return sensor_check(42) == 1 ? 0 : 1;\n}\n",
    );
    write(&p.join(".gitignore"), "/build/\n/*.json\n/bin/\n/config.h\n/write-*\n/use-*\n/shared\n");
    git(&p, &["init", "-q"]);
    git(&p, &["add", "-A"]);
    git(&p, &["commit", "-qm", "fixture"]);
    let mut configure = vec![
        "-S".to_string(),
        ".".into(),
        "-B".into(),
        "build".into(),
        "-G".into(),
        "Unix Makefiles".into(),
        format!("-DCMAKE_C_COMPILER={}", llvm.join("clang").display()),
        "-DCMAKE_BUILD_TYPE=Debug".into(),
        "-DCMAKE_C_FLAGS=-Wall".into(),
        "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON".into(),
        "-DSENSOR_NOTE=a b; c".into(),
        "-DSENSOR_EXTRA=OFF".into(),
        "-DSENSOR_EMPTY=".into(),
        format!("-DVARIANT={variant}"),
    ];
    configure.extend(extra.iter().cloned());
    if cfg!(target_os = "macos") {
        let sdk = Command::new("xcrun").arg("--show-sdk-path").output().unwrap();
        configure.push(format!("-DCMAKE_OSX_SYSROOT={}", String::from_utf8_lossy(&sdk.stdout).trim()));
    }
    for a in [configure, vec!["--build".into(), "build".into()]] {
        let o = Command::new("cmake").current_dir(&p).args(&a).output().unwrap();
        assert!(o.status.success(), "cmake {a:?}: {}", String::from_utf8_lossy(&o.stderr));
    }
    Some(std::fs::canonicalize(&p).unwrap())
}

const SENSOR_H: &str = "#ifndef SENSOR_OFFSET\n#define SENSOR_OFFSET 0\n#endif\n#include \"sensor_gain.h\"\nint sensor_check(int reading);\n";
/// A header the sources reach only through another one.
const SENSOR_GAIN_H: &str = "#define SENSOR_GAIN 1\n";
const SENSOR_C: &str = "#include \"sensor.h\"\n#include \"limits.h\"\nconst char *sensor_data(void) { return SENSOR_DATA; }\nint sensor_check(int reading) {\n    if (reading < 0 || reading > SENSOR_LIMIT * SENSOR_MODE * SENSOR_GAIN + SENSOR_OFFSET)\n        return 0;\n#ifdef SENSOR_INVERT\n    return 0;\n#else\n    return 1;\n#endif\n}\n";

/// `prepare`, then collect from the coverage build and ingest the run: the
/// coverage build, and the evidence.
fn prepared_run(p: &Path) -> (PathBuf, Value, String) {
    prepared_run_into(p, "run")
}

fn prepared_run_into(p: &Path, run: &str) -> (PathBuf, Value, String) {
    let (code, out) = bf(p, &["prepare", "--analysis-build", "build"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("recorded   ") && out.contains("of the reference build") && out.contains("of the coverage build"), "{out}");
    let cov = PathBuf::from(out.lines().find_map(|l| l.strip_prefix("prepared   ")).and_then(|l| l.split(" from ").next()).unwrap_or_else(|| panic!("{out}")));
    let run = p.parent().unwrap().join(run);
    let (code, out) = bf(p, &["collect", "--build", &cov.display().to_string(), "--out", &run.display().to_string()]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("analysis   ") && out.contains("ingest checks the two are equivalent"), "{out}");
    let (ev, said) = ingest(p, &run);
    (cov, ev, said)
}

fn ingest(p: &Path, run: &Path) -> (Value, String) {
    let _ = std::fs::remove_file(p.join("evidence.json"));
    let (code, out) = bf(p, &["ingest", "--run", &run.display().to_string(), "-o", "evidence.json"]);
    assert_eq!(code, 0, "{out}");
    (serde_json::from_str(&std::fs::read_to_string(p.join("evidence.json")).unwrap()).unwrap(), out)
}

/// The cache entries of a build, by name: type and value.
fn cache(build: &Path) -> std::collections::BTreeMap<String, (String, String)> {
    std::fs::read_to_string(build.join("CMakeCache.txt"))
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("//"))
        .filter_map(|l| {
            let (k, v) = l.split_once('=')?;
            let (n, ty) = k.split_once(':')?;
            Some((n.to_string(), (ty.to_string(), v.to_string())))
        })
        .collect()
}

/// A withheld transfer: the status, a finding saying `says`, the object code
/// the coverage build's, the tests still the run's, and a caveat.
fn assert_withheld(ev: &Value, said: &str, status: &str, says: &str) {
    let e = &ev["provenance"]["buildEquivalence"];
    assert_eq!(e["status"], status, "{e}");
    assert!(e["findings"].as_array().unwrap().iter().any(|f| f.as_str().unwrap().contains(says)), "{says}: {e}");
    assert!(said.contains("the coverage is NOT transferred to the analysis build"), "{said}");
    // never the affirmative line, which "NOT transferred" does not contain
    // either; and the object code said is the evidence's (review of the
    // matrix r1, K5)
    assert!(!said.contains("the coverage is transferred to"), "{said}");
    assert_eq!(objects_said(said), vec![ev["image"]["path"].as_str().unwrap().to_string()], "{said}");
    assert!(!ev["image"]["path"].as_str().unwrap().contains("/build/"), "the object code is the coverage build's: {}", ev["image"]["path"]);
    let caveats = ev["provenance"]["caveats"].as_array().unwrap();
    assert!(caveats.iter().any(|c| c.as_str().unwrap().starts_with("The coverage build is not shown equivalent to the analysis build")));
    // and no caveat says the object code is a non-instrumented build
    // (self-review of dca5b00, P2-9)
    assert!(!caveats.iter().any(|c| c.as_str().unwrap().contains("non-instrumented build")), "{caveats:?}");
    assert!(caveats.iter().any(|c| c.as_str().unwrap().starts_with("Source coverage and the object code shown both come from the instrumented executable")), "{caveats:?}");
    // a passing test does not override it: the tests are the run's, and
    // passed, and still the transfer is withheld
    assert_eq!(ev["tests"].as_array().unwrap().len(), 2, "{}", ev["tests"]);
}

#[test]
fn b01_1_1_the_coverage_build_keeps_every_setting_and_only_coverage_differs() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "none") else { return };
    let (cov, ev, said) = prepared_run(&p);
    // beside the checkout, named by the seed, nothing written in the project
    assert_eq!(cov.parent().unwrap(), t.path().canonicalize().unwrap().join("sensor project-builds"));
    assert!(cov.file_name().unwrap().to_string_lossy().starts_with("cov-") && cov.file_name().unwrap().len() == 16, "{}", cov.display());
    // every eligible setting kept; only the coverage options and the export
    // added
    let (a, c) = (cache(&p.join("build")), cache(&cov));
    for (name, (ty, value)) in a.iter().filter(|(_, (ty, _))| ty != "INTERNAL" && ty != "STATIC") {
        let want = match name.as_str() {
            "CMAKE_C_FLAGS" => format!("{value} -fprofile-instr-generate -fcoverage-mapping"),
            "CMAKE_EXE_LINKER_FLAGS" | "CMAKE_SHARED_LINKER_FLAGS" | "CMAKE_MODULE_LINKER_FLAGS" if value.is_empty() => "-fprofile-instr-generate".into(),
            "CMAKE_EXE_LINKER_FLAGS" | "CMAKE_SHARED_LINKER_FLAGS" | "CMAKE_MODULE_LINKER_FLAGS" => format!("{value} -fprofile-instr-generate"),
            _ => value.clone(),
        };
        assert_eq!(c.get(name).map(|(_, v)| v), Some(&want), "{name} ({ty})");
    }
    assert_eq!(c["SENSOR_NOTE"].1, "a b; c");
    assert_eq!(c["SENSOR_EXTRA"].1, "OFF");
    assert_eq!(c["SENSOR_EMPTY"].1, "", "an empty value is kept empty");
    assert!(c["CMAKE_C_FLAGS"].1.starts_with("-Wall "), "the user's flags first: {:?}", c["CMAKE_C_FLAGS"]);
    assert_eq!(c["CMAKE_GENERATOR"].1, "Unix Makefiles");
    assert_eq!(c["CMAKE_C_COMPILER"], a["CMAKE_C_COMPILER"]);
    // the reference build: the same settings, nothing added but the export
    // and the launcher that records its steps
    let reference = cov.parent().unwrap().join(cov.file_name().unwrap().to_string_lossy().replace("cov-", "ref-"));
    let r = cache(&reference);
    for (name, (ty, value)) in a.iter().filter(|(_, (ty, _))| ty != "INTERNAL" && ty != "STATIC") {
        assert_eq!(r.get(name).map(|(_, v)| v), Some(value), "{name} ({ty})");
    }
    assert!(r["CMAKE_C_COMPILER_LAUNCHER"].1.contains(";record-step;compile;"), "{:?}", r["CMAKE_C_COMPILER_LAUNCHER"]);
    // proven, and the coverage is on the analysis build's object code
    let e = &ev["provenance"]["buildEquivalence"];
    assert_eq!(e["status"], "proven", "{e}");
    assert_eq!(e["units"], 4, "sensor.c twice, spare.c and main.c: {e}");
    assert_eq!(e["analysisLibraries"], e["coverageLibraries"]);
    let analysis_exe = p.join("build/sensor_tests");
    assert_eq!(ev["image"]["path"], analysis_exe.display().to_string().as_str(), "{said}");
    assert!(said.contains("the coverage is transferred to"), "{said}");
    // the -I<build> control: each build's folder written onto -I is
    // relocated, so the compiles compare equal
    let steps: Value = serde_json::from_slice(&std::fs::read(cov.join("butterfly-steps.json")).unwrap()).unwrap();
    assert!(
        steps["steps"].as_array().unwrap().iter().any(|s| s["argv"].as_array().unwrap().iter().any(|a| a.as_str() == Some(&format!("-I{}", cov.display())))),
        "the fixture writes its build folder onto -I: {steps}"
    );
    // B07: proven although the instrumented executable naturally differs
    let sha = |f: &Path| format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(std::fs::read(f).unwrap()));
    assert_ne!(sha(&analysis_exe), sha(&cov.join("sensor_tests")));
    assert_eq!(e["analysisExecutableSha256"], sha(&analysis_exe).as_str());
    assert!(
        ev["provenance"]["caveats"].as_array().unwrap().iter().any(|c| c.as_str().unwrap().contains("the object code shown is the non-instrumented build")),
        "transferred: the object code is the analysis build's"
    );
    let covered = ev["image"]["textBytesCovered"].as_u64().unwrap();
    assert!(covered > 0, "{}", ev["image"]);

    // the same analysis build again: the folder is used again, as it is
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(&format!("coverage   {} (reused: its cache holds every seeded entry with the seeded value)", cov.display())), "{out}");
    // and what it records after the reuse proves the transfer as before
    // (review of the matrix r1, N1)
    let run = t.path().join("run-reused");
    let (code, out) = bf(&p, &["collect", "--build", &cov.display().to_string(), "--out", &run.display().to_string()]);
    assert_eq!(code, 0, "{out}");
    let (ev, said) = ingest(&p, &run);
    assert_eq!(ev["provenance"]["buildEquivalence"]["status"], "proven", "{}", ev["provenance"]["buildEquivalence"]);
    assert_eq!(ev["image"]["path"], analysis_exe.display().to_string().as_str(), "{said}");
    assert_eq!(said.matches("the coverage is transferred to").count(), 1, "{said}");
    // a coverage cache changed outside Butterfly is named and left alone
    let cc = cov.join("CMakeCache.txt");
    let text = std::fs::read_to_string(&cc).unwrap();
    std::fs::write(&cc, text.replace("SENSOR_NOTE:STRING=a b; c", "SENSOR_NOTE:STRING=changed")).unwrap();
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("holds a cache other than its seed (SENSOR_NOTE is \"changed\", the seed says \"a b; c\")") && out.contains("Give --builds another folder"), "{out}");
    assert_eq!(std::fs::read_to_string(&cc).unwrap(), text.replace("SENSOR_NOTE:STRING=a b; c", "SENSOR_NOTE:STRING=changed"), "left as it is");
}

#[test]
fn b05_01_a_translation_unit_missing_from_the_coverage_build_withholds_the_transfer() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "unit") else { return };
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "mismatch", "<build>/lib/CMakeFiles/sensor_lib.dir/spare.c.o is compiled in the reference build only");
}

#[test]
fn b05_03_a_differing_definition_withholds_the_transfer() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "define") else { return };
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "mismatch", "the reference build has \"-DSENSOR_MODE=1\" and the coverage build \"-DSENSOR_MODE=2\"");
}

/// Review of dca5b00, P1.3: a target left out of compile_commands.json is
/// still compiled under the launcher, and its difference is found.
#[test]
fn p1_3_a_unit_left_out_of_the_compilation_database_is_compared_all_the_same() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "hidden") else { return };
    let db = std::fs::read_to_string(p.join("build/compile_commands.json")).unwrap();
    assert!(!db.contains("sensor.c"), "the fixture leaves the library out of the database: {db}");
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "mismatch", "<build>/lib/CMakeFiles/sensor_lib.dir/sensor.c.o is compiled with other arguments");
}

/// Review of dca5b00, P1.5: a definition naming each build's folder is
/// compared as written, never relocated into equality.
#[test]
fn p1_5_a_definition_naming_the_build_folder_is_a_difference() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "pathdefine") else { return };
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "mismatch", "-DSENSOR_DATA=");
    let e = &ev["provenance"]["buildEquivalence"];
    assert!(!e["findings"].as_array().unwrap().iter().any(|f| f.as_str().unwrap().contains("does not relocate")), "a definition is the program's: {e}");
}

#[test]
fn b05_11_a_changed_generated_header_with_equal_arguments_withholds_the_transfer() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "header") else { return };
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "mismatch", "reads <build>/generated/limits.h with other content");
    // the arguments were equal: only the header's bytes differ
    let findings = ev["provenance"]["buildEquivalence"]["findings"].as_array().unwrap();
    assert!(findings.iter().all(|f| !f.as_str().unwrap().contains("other arguments")), "{findings:?}");
    // review of dca5b00, P1.2: the header made equal after the run does not
    // make the run's builds equal; the proof is the run's records
    let cov = PathBuf::from(ev["provenance"]["buildEquivalence"]["coverageBuild"].as_str().unwrap());
    let reference = cov.parent().unwrap().join(cov.file_name().unwrap().to_string_lossy().replace("cov-", "ref-"));
    std::fs::copy(reference.join("generated/limits.h"), cov.join("generated/limits.h")).unwrap();
    let (ev, said) = ingest(&p, &p.parent().unwrap().join("run"));
    assert_withheld(&ev, &said, "mismatch", "reads <build>/generated/limits.h with other content");
}

/// Review of dca5b00, P1.2: an analysis build that is not the program its
/// sources and settings make now -- a shared header changed since it was
/// built, or the build reconfigured and not built again -- is a mismatch,
/// whatever its files say now.
#[test]
fn p1_2_an_analysis_build_older_than_its_sources_or_settings_is_a_mismatch() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "none") else { return };
    let says = "is not the program its build's settings and sources make now";
    std::fs::write(p.join("lib/sensor.h"), SENSOR_H.replace("SENSOR_OFFSET 0", "SENSOR_OFFSET 5")).unwrap();
    let (_, ev, said) = prepared_run_into(&p, "run-header");
    assert_withheld(&ev, &said, "mismatch", says);
    assert!(said.contains("Build it again (cmake --build), then prepare and collect again"), "{said}");
    // the reference and coverage builds agree with each other: the one
    // difference is the analysis build's
    assert_eq!(ev["provenance"]["buildEquivalence"]["findings"].as_array().unwrap().len(), 1, "{}", ev["provenance"]["buildEquivalence"]);
    std::fs::write(p.join("lib/sensor.h"), SENSOR_H).unwrap();
    let o = Command::new("cmake").current_dir(&p).args(["-S", ".", "-B", "build", "-DCMAKE_C_FLAGS=-Wall -DSENSOR_OFFSET=7"]).output().unwrap();
    assert!(o.status.success());
    let (_, ev, said) = prepared_run_into(&p, "run-stale");
    assert_withheld(&ev, &said, "mismatch", says);
}

/// Review of dca5b00, P1.4: two archives of one name, with one member of
/// one name, are compared by their bytes; and the build folders' link
/// manifests, removed after the run, change nothing.
#[test]
fn p1_4_a_prebuilt_archive_of_the_same_name_is_compared_by_its_bytes() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "vendor") else { return };
    let (cov, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "mismatch", "<build>/sensor_tests links <build>/vendor.a with other content");
    for link in [p.join("build/CMakeFiles/sensor_tests.dir/link.txt"), cov.join("CMakeFiles/sensor_tests.dir/link.txt")] {
        std::fs::remove_file(&link).unwrap();
    }
    let (ev, said) = ingest(&p, &p.parent().unwrap().join("run"));
    assert_withheld(&ev, &said, "mismatch", "<build>/sensor_tests links <build>/vendor.a with other content");
}

#[test]
fn b06_1_a_different_library_linked_withholds_the_transfer_and_names_both() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "link") else { return };
    let (_, ev, said) = prepared_run(&p);
    // every translation unit and header agrees; only the link differs
    assert_withheld(&ev, &said, "mismatch", "<build>/sensor_tests is linked differently");
    let e = &ev["provenance"]["buildEquivalence"];
    assert!(e["findings"].as_array().unwrap().iter().all(|f| f.as_str().unwrap().starts_with("<build>/sensor_tests ")), "{e}");
    assert_eq!(e["analysisLibraries"], serde_json::json!(["<build>/lib/libsensor_lib.a"]), "{e}");
    assert_eq!(e["coverageLibraries"], serde_json::json!(["<build>/lib/libsensor_alternate.a"]), "{e}");
}

/// What the run does not hold is not taken from anywhere else: a coverage
/// build prepared by an earlier version (no records) is proof unavailable,
/// and the live build folders, changed after the run, change nothing.
#[test]
fn b05_what_the_run_does_not_hold_makes_the_proof_unavailable() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "none") else { return };
    let (cov, ev, _) = prepared_run(&p);
    assert_eq!(ev["provenance"]["buildEquivalence"]["status"], "proven");
    // the records in the build folders, gone after the run: the run's
    // copies are what ingest reads
    let reference = cov.parent().unwrap().join(cov.file_name().unwrap().to_string_lossy().replace("cov-", "ref-"));
    for f in [cov.join("butterfly-steps.json"), reference.join("butterfly-steps.json"), reference.join("sensor_tests")] {
        std::fs::remove_file(f).unwrap();
    }
    let (ev, _) = ingest(&p, &p.parent().unwrap().join("run"));
    assert_eq!(ev["provenance"]["buildEquivalence"]["status"], "proven", "{}", ev["provenance"]["buildEquivalence"]);
    // the reference build gone when collecting: the tests are collected
    // all the same, and the transfer is unavailable (review of 2492bfb,
    // P2-2)
    std::fs::rename(&reference, reference.with_extension("moved")).unwrap();
    let run = p.parent().unwrap().join("run-noref");
    let (code, out) = bf(&p, &["collect", "--build", &cov.display().to_string(), "--out", &run.display().to_string()]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("the coverage cannot be transferred to the analysis build from this run"), "{out}");
    let (ev, said) = ingest(&p, &run);
    assert_withheld(&ev, &said, "unavailable", "Prepare and collect again");
    std::fs::rename(reference.with_extension("moved"), &reference).unwrap();
    // a coverage build an earlier version prepared
    let marker = cov.join("butterfly-coverage.json");
    let m: Value = serde_json::from_slice(&std::fs::read(&marker).unwrap()).unwrap();
    std::fs::write(&marker, serde_json::to_vec(&serde_json::json!({"schema": "butterfly-coverage-build/1", "analysis_build": m["analysis_build"]})).unwrap()).unwrap();
    let run = p.parent().unwrap().join("run-v1");
    let (code, out) = bf(&p, &["collect", "--build", &cov.display().to_string(), "--out", &run.display().to_string()]);
    assert_eq!(code, 0, "{out}");
    let (ev, said) = ingest(&p, &run);
    assert_withheld(&ev, &said, "unavailable", "Prepare and collect again");
}

/// Every file under `d`, not following links: size, mode, modification
/// time and digest.
fn state(d: &Path) -> Vec<(String, u64, u32, std::time::SystemTime, String)> {
    use std::os::unix::fs::MetadataExt;
    let mut out = Vec::new();
    let mut stack = vec![d.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let m = std::fs::symlink_metadata(e.path()).unwrap();
            if m.is_dir() {
                stack.push(e.path());
                continue;
            }
            let sha = format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(std::fs::read(e.path()).unwrap_or_default()));
            out.push((e.path().display().to_string(), m.len(), m.mode(), m.modified().unwrap(), sha));
        }
    }
    out.sort();
    out
}

fn assert_untouched(p: &Path, before: &[(String, u64, u32, std::time::SystemTime, String)], when: &str) {
    let after = state(p);
    let changed: Vec<_> = after.iter().filter(|e| !before.contains(e)).chain(before.iter().filter(|e| !after.contains(e))).collect();
    assert!(changed.is_empty(), "{when}: the checkout and the analysis build are as they were: {changed:?}");
}

fn nothing_prepared(t: &Path) -> bool {
    !std::fs::read_dir(t.join("sensor project-builds")).map(|d| d.flatten().any(|e| e.path().join("butterfly-coverage.json").exists())).unwrap_or(false)
}

/// Review of dca5b00, P1.1, and of 2492bfb, P1-E: a setting that names
/// the analysis build is refused before anything is configured; a target
/// that writes outside the build CMake is given is refused before anything
/// is built; the analysis build and the checkout untouched, on a fresh
/// preparation and on a reuse.
#[test]
fn p1_1_outputs_outside_the_build_are_refused_and_nothing_of_the_engineers_is_touched() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap().join("sensor project");
    let outdir = format!("-DCMAKE_RUNTIME_OUTPUT_DIRECTORY:PATH={}/build/bin", root.display());
    let Some(p) = project_with(t.path(), "none", &[outdir]) else { return };
    assert!(p.join("build/bin/sensor_tests").is_file(), "the analysis build writes there itself");
    // the output folder each of Butterfly's builds gets is its own (review
    // of 52dc4e1, P2-1)
    let before = state(&p);
    for attempt in ["fresh", "reuse"] {
        let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
        assert_eq!(code, 0, "{attempt}: {out}");
        assert_untouched(&p, &before, attempt);
    }
    let cov = std::fs::read_dir(t.path().join("sensor project-builds"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|e| e.file_name().unwrap().to_string_lossy().starts_with("cov-"))
        .unwrap();
    assert!(cov.join("bin/sensor_tests").is_file(), "{}", cov.display());
    let named = PathBuf::from(&cache(&cov)["CMAKE_RUNTIME_OUTPUT_DIRECTORY"].1);
    assert_eq!(named.canonicalize().unwrap(), cov.join("bin").canonicalize().unwrap(), "CMake may spell it through a link");
    // and the transfer to the analysis build's own output folder is proven
    // (review of the matrix r1, N3)
    let run = t.path().join("run");
    let (code, out) = bf(&p, &["collect", "--build", &cov.display().to_string(), "--out", &run.display().to_string()]);
    assert_eq!(code, 0, "{out}");
    let (ev, said) = ingest(&p, &run);
    assert_eq!(ev["provenance"]["buildEquivalence"]["status"], "proven", "{}", ev["provenance"]["buildEquivalence"]);
    assert_eq!(ev["image"]["path"], p.join("build/bin/sensor_tests").display().to_string().as_str(), "{said}");

    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap().join("sensor project");
    let Some(p) = project(t.path(), "outbin") else { return };
    assert!(p.join("bin/sensor_tests").is_file(), "the analysis build writes into the checkout itself");
    let before = state(&p);
    for attempt in ["fresh", "reuse"] {
        let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
        assert_eq!(code, 2, "{attempt}: {out}");
        assert!(
            out.contains(&format!("the project writes outside the reference build Butterfly makes: target sensor_tests writes {}/bin/sensor_tests", root.display()))
                && out.contains("nothing was built"),
            "{attempt}: {out}"
        );
        assert_untouched(&p, &before, attempt);
    }
    assert!(nothing_prepared(t.path()));
}

/// Review of dca5b00, P1.1, and of 2492bfb, P1-E and P2-1: what the File
/// API cannot show -- a configuration writing into the source tree, a build
/// step writing into the analysis build -- is kept from writing there, the
/// preparation fails, and a coverage build prepared before is no longer
/// marked prepared.
#[test]
fn p1_1_writes_into_the_checkout_or_the_analysis_build_are_stopped() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "none") else { return };
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
    assert_eq!(code, 0, "{out}");
    assert!(!nothing_prepared(t.path()), "prepared");
    // a build step writing into the analysis build
    write(&p.join("write-analysis"), "");
    let before = state(&p);
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
    assert_eq!(code, 3, "{out}");
    assert!(out.contains("Operation not permitted") && out.contains("is the project writing where it must not"), "{out}");
    assert_untouched(&p, &before, "a write into the analysis build");
    assert!(!p.join("build/stamp").exists());
    assert!(nothing_prepared(t.path()), "the earlier preparation is no longer marked prepared");
    std::fs::remove_file(p.join("write-analysis")).unwrap();
    // a configuration writing into the source tree, over a file the
    // analysis build's own configuration wrote there
    write(&p.join("write-source"), "");
    let o = Command::new("cmake").current_dir(&p).args(["-S", ".", "-B", "build"]).output().unwrap();
    assert!(o.status.success() && p.join("config.h").is_file());
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let before = state(&p);
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
    assert_eq!(code, 3, "{out}");
    assert_untouched(&p, &before, "a write into the checkout");
    assert!(nothing_prepared(t.path()));
}

/// Review of dca5b00, P2: the sole compiling target with no record of what
/// it compiled is refused, not taken for a build with nothing to bind.
#[test]
fn p2_the_sole_target_without_its_dependency_record_is_refused() {
    let t = tempfile::tempdir().unwrap();
    let Some(llvm) = llvm() else {
        butterfly_testsupport::fixture_missing("an LLVM clang with llvm-profdata and llvm-cov (set LLVM_BIN)");
        return;
    };
    let p = t.path().canonicalize().unwrap().join("single");
    write(&p.join("CMakeLists.txt"), "cmake_minimum_required(VERSION 3.21)\nproject(single C)\nenable_testing()\nadd_executable(app main.c)\nadd_test(NAME app COMMAND app)\n");
    write(&p.join("main.c"), "int main(void) { return 0; }\n");
    write(&p.join(".gitignore"), "/build/\n");
    git(&p, &["init", "-q"]);
    git(&p, &["add", "-A"]);
    git(&p, &["commit", "-qm", "fixture"]);
    let cc = format!("-DCMAKE_C_COMPILER={}", llvm.join("clang").display());
    let flags = "-DCMAKE_C_FLAGS=-fprofile-instr-generate -fcoverage-mapping".to_string();
    for a in [vec!["-S", ".", "-B", "build", "-G", "Unix Makefiles", cc.as_str(), "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON", flags.as_str()], vec!["--build", "build"]] {
        let o = Command::new("cmake").current_dir(&p).args(&a).output().unwrap();
        assert!(o.status.success(), "cmake {a:?}: {}", String::from_utf8_lossy(&o.stderr));
    }
    std::fs::remove_file(p.join("build/CMakeFiles/app.dir/DependInfo.cmake")).unwrap();
    let (code, out) = bf(&p, &["init", "--build", "build", "--out", "../run", "--trace", "skip"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("the build's record of what it compiled is incomplete") && out.contains("build/CMakeFiles/app.dir/DependInfo.cmake is missing"), "{out}");
}

#[test]
fn prepare_refuses_a_build_it_cannot_prepare_and_writes_nothing() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "none") else { return };
    let builds = t.path().canonicalize().unwrap().join("sensor project-builds");
    // no compilation database: an actionable refusal
    let o = Command::new("cmake").current_dir(&p).args(["-S", ".", "-B", "build", "-DCMAKE_EXPORT_COMPILE_COMMANDS=OFF"]).output().unwrap();
    assert!(o.status.success());
    let _ = std::fs::remove_file(p.join("build/compile_commands.json"));
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("exports no compile commands") && out.contains("-DCMAKE_EXPORT_COMPILE_COMMANDS=ON") && out.contains("nothing was written"), "{out}");
    // init says so as a refusal, not "nothing to write" (self-review of
    // dca5b00, P2-6)
    let (code, out) = bf(&p, &["init", "--build", "build", "--out", "../run", "--trace", "skip"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("is not built for coverage, and Butterfly cannot prepare a coverage build of it") && !out.contains("nothing to write"), "{out}");
    // a build already built for coverage
    let o = Command::new("cmake")
        .current_dir(&p)
        .args(["-S", ".", "-B", "build", "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON", "-DCMAKE_C_FLAGS=-fprofile-instr-generate -fcoverage-mapping"])
        .output()
        .unwrap();
    assert!(o.status.success());
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("already built for coverage"), "{out}");
    // a coverage folder inside the checkout
    let o = Command::new("cmake").current_dir(&p).args(["-S", ".", "-B", "build", "-DCMAKE_C_FLAGS=-Wall"]).output().unwrap();
    assert!(o.status.success());
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build", "--builds", "inside"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("is inside") && out.contains("coverage builds are kept outside the checkout"), "{out}");
    // a folder that names the analysis build through '..' (self-review of
    // dca5b00, P1-2)
    let around = format!("{}/nowhere/../sensor project/build", t.path().canonicalize().unwrap().display());
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build", "--builds", &around]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("contains '..'"), "{out}");
    assert!(
        !t.path().join("nowhere").exists() && !std::fs::read_dir(p.join("build")).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("cov-")),
        "nothing made"
    );
    // a build with a compiler launcher of its own
    let o = Command::new("cmake").current_dir(&p).args(["-S", ".", "-B", "build", "-DCMAKE_C_COMPILER_LAUNCHER=/usr/bin/env"]).output().unwrap();
    assert!(o.status.success());
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("the analysis build sets CMAKE_C_COMPILER_LAUNCHER (/usr/bin/env)") && out.contains("prepare from a build without one"), "{out}");
    assert!(!builds.exists() && !p.join("inside").exists(), "nothing written");
}

/// The guided route: init on the analysis build plans `prepare` and names
/// the coverage build; init there plans the checked collection; the
/// printed commands, run as printed, end in evidence on the analysis
/// build's object code.
#[test]
fn init_on_an_analysis_build_plans_prepare_then_a_checked_collection() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "none") else { return };
    let words = |cmd: &str| -> Vec<String> {
        let mut w = Vec::new();
        let (mut cur, mut q, mut any) = (String::new(), false, false);
        for c in cmd.chars() {
            match c {
                '\'' => {
                    q = !q;
                    any = true;
                }
                ' ' if !q => {
                    if any || !cur.is_empty() {
                        w.push(std::mem::take(&mut cur));
                    }
                    any = false;
                }
                c => cur.push(c),
            }
        }
        if any || !cur.is_empty() {
            w.push(cur);
        }
        w
    };
    let next = |out: &str| -> Vec<String> { out.lines().filter_map(|l| l.strip_prefix("next       ")).map(str::to_string).collect() };
    let (code, out) = bf(&p, &["init", "--build", "build", "--out", "../run", "--trace", "skip"]);
    assert_eq!(code, 0, "{out}");
    let cov = t.path().canonicalize().unwrap().join("sensor project-builds");
    assert!(out.contains("coverage   build is not built for coverage: Butterfly prepares its own coverage build of it in ") && out.contains(&cov.display().to_string()), "{out}");
    let steps = next(&out);
    assert!(steps[0].starts_with("butterfly prepare --analysis-build build --seed 'sha256:"), "{out}");
    assert!(!out.contains("butterfly collect"), "nothing is collected from a build that is not built for coverage: {out}");
    assert!(!cov.exists(), "init prepares nothing");
    let (code, out) = bf(&p, &words(&steps[0])[1..].iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!(code, 0, "{out}");
    let built = std::fs::read_dir(&cov).unwrap().flatten().map(|e| e.path()).find(|e| e.file_name().unwrap().to_string_lossy().starts_with("cov-")).unwrap();
    assert!(steps[1].starts_with(&format!("butterfly init --build '{}'", built.display())), "the coverage build init named is the one prepared: {steps:?}");
    let (code, out) = bf(&p, &["init", "--build", &built.display().to_string(), "--out", "../run", "--trace", "skip"]);
    assert_eq!(code, 0, "{out}");
    let steps = next(&out);
    assert!(steps[0].starts_with("butterfly collect --build ") && steps[0].contains(" --operation sha256:"), "{out}");
    for s in &steps[..2] {
        let w = words(s);
        let (code, out) = bf(&p, &w[1..].iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(code, 0, "{s}: {out}");
    }
    let ev: Value = serde_json::from_str(&std::fs::read_to_string(p.join("evidence.json")).unwrap()).unwrap();
    assert_eq!(ev["provenance"]["buildEquivalence"]["status"], "proven");
    assert!(ev["provenance"]["setupOperation"].as_str().unwrap().starts_with("sha256:"));
    assert_eq!(ev["image"]["path"], p.join("build/sensor_tests").display().to_string().as_str());
}

/// Self-review of dca5b00, P1-1: a unit the project compiles with flags of
/// its own, over the cached ones, is not instrumented; prepare refuses and
/// names it, and nothing is marked prepared.
#[test]
fn a_unit_the_coverage_build_does_not_instrument_is_refused() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "bareflags") else { return };
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
    assert_eq!(code, 2, "{out}");
    assert!(
        out.contains("the coverage build does not instrument every unit") && out.contains("lib/CMakeFiles/sensor_lib.dir/sensor.c.o (-fprofile-instr-generate -fcoverage-mapping)"),
        "{out}"
    );
    assert!(!std::fs::read_dir(t.path().join("sensor project-builds")).unwrap().flatten().any(|e| e.path().join("butterfly-coverage.json").exists()), "nothing marked prepared");
}

/// Self-review of dca5b00, P2-7 and P2-8: init decides from the tested
/// executable whether it is built for coverage, not from another target;
/// and the preparation it plans is bound to the settings it planned from.
#[test]
fn init_decides_from_the_tested_executable_and_binds_the_seed() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "probe") else { return };
    let (code, out) = bf(&p, &["init", "--build", "build", "--target", "build/sensor_tests", "--out", "../run", "--trace", "skip"]);
    assert_eq!(code, 0, "{out}");
    let prepare = out.lines().filter_map(|l| l.strip_prefix("next       ")).next().unwrap_or_else(|| panic!("{out}")).to_string();
    assert!(prepare.starts_with("butterfly prepare --analysis-build build --seed 'sha256:"), "cov_probe is built for coverage, sensor_tests is not: {out}");
    let seed = prepare.rsplit(' ').next().unwrap().trim_matches('\'').to_string();
    let o = Command::new("cmake").current_dir(&p).args(["-S", ".", "-B", "build", "-DSENSOR_NOTE=other"]).output().unwrap();
    assert!(o.status.success());
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build", "--seed", &seed]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("the analysis build's settings changed since the plan was made") && out.contains("run butterfly init again"), "{out}");
    assert!(!t.path().join("sensor project-builds").exists(), "nothing written");
}

/// Self-review of dca5b00, P2-5: a configuration that failed leaves a
/// folder the next preparation configures again, once the cause is gone.
#[test]
fn a_failed_configuration_is_configured_again_by_the_next_preparation() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "none") else { return };
    write(&p.join("fail-coverage"), "");
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
    assert_eq!(code, 3, "{out}");
    std::fs::remove_file(p.join("fail-coverage")).unwrap();
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("(reused: its cache holds every seeded entry with the seeded value)") && out.contains("prepared   "), "{out}");
}

/// Review of 2492bfb, P1-A: an analysis build reconfigured and not built
/// again, whose program differs from what its settings make now only in
/// the library function it imports, is a mismatch.
#[test]
fn an_analysis_executable_importing_another_function_is_a_mismatch() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project_with(t.path(), "none", &["-DCMAKE_C_FLAGS=-Wall -DSENSOR_UPPER".into()]) else { return };
    let o = Command::new("cmake").current_dir(&p).args(["-S", ".", "-B", "build", "-DCMAKE_C_FLAGS=-Wall"]).output().unwrap();
    assert!(o.status.success());
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "mismatch", "is not the program its build's settings and sources make now");
}

/// Review of 2492bfb, P1-B: an archive named only to the linker, through
/// the compiler driver, is read and compared by its bytes.
#[test]
fn an_archive_passed_through_to_the_linker_is_compared() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "wl") else { return };
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "mismatch", "<build>/sensor_tests links <build>/vendor.a with other content");
}

/// Review of 2492bfb, P1-C: a file the assembler reads, which the
/// dependency file does not list, is found by compiling the coverage
/// build's unit again without the coverage options.
#[test]
fn a_compile_input_no_dependency_file_lists_is_found_by_the_object_code() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "incbin") else { return };
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(
        &ev,
        &said,
        "mismatch",
        "<build>/CMakeFiles/sensor_tests.dir/blob.c.o: the coverage build's compile, made again without the coverage options, makes other object code",
    );
}

/// Review of 2492bfb, P1-D: a library compiled outside Butterfly's
/// launcher (a project's own) is not shown to be the measured code.
#[test]
fn a_unit_compiled_outside_the_launcher_is_not_proven() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "launcher") else { return };
    let (_, ev, said) = prepared_run(&p);
    let e = &ev["provenance"]["buildEquivalence"];
    assert_ne!(e["status"], "proven", "{e}");
    assert!(said.contains("the coverage is NOT transferred to the analysis build"), "{said}");
    assert!(
        e["findings"].as_array().unwrap().iter().any(|f| f.as_str().unwrap().contains("<build>/lib/libsensor_lib.a, which a step Butterfly did not record made inside the build")),
        "{e}"
    );
}

/// Review of 2492bfb, P2-3: a program holding its build folder's path can
/// equal no build elsewhere: proof unavailable, not "build it again".
#[test]
fn a_program_holding_its_build_folder_is_not_told_to_build_again() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "bdir") else { return };
    let (_, ev, said) = prepared_run(&p);
    let e = &ev["provenance"]["buildEquivalence"];
    assert!(e["findings"].as_array().unwrap().iter().any(|f| f.as_str().unwrap().contains("holds its build folder's path")), "{e}");
    assert!(!said.contains("Build it again"), "{said}");
    // the configured header differs between the two builds too: a mismatch
    assert_eq!(e["status"], "mismatch", "{e}");
}

/// Review of 52dc4e1, P1-1: a library an object asks the linker for itself
/// is among what the linker loaded, and is compared.
#[test]
fn a_library_the_object_asks_for_itself_is_compared() {
    if !cfg!(target_os = "macos") {
        return; // LC_LINKER_OPTION is Mach-O's
    }
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "autolink") else { return };
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "mismatch", "<build>/sensor_tests links <build>/libvendor.a with other content");
}

/// Review of 52dc4e1, P1-2: a library a driver configuration file names is
/// among what the linker loaded, and is compared.
#[test]
fn a_library_a_driver_configuration_names_is_compared() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "config") else { return };
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "mismatch", "<build>/sensor_tests links <build>/libvendor.a with other content");
}

/// Review of 52dc4e1, P1-3: a write through a link in the checkout, to a
/// folder outside it, is stopped too.
#[test]
fn a_write_through_a_link_in_the_checkout_is_stopped() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "none") else { return };
    let shared = t.path().canonicalize().unwrap().join("shared-dir");
    std::fs::create_dir(&shared).unwrap();
    std::os::unix::fs::symlink(&shared, p.join("shared")).unwrap();
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
    assert_eq!(code, 3, "{out}");
    assert!(out.contains("Operation not permitted"), "{out}");
    assert!(!shared.join("mode.h").exists(), "nothing written through the link");
    assert!(nothing_prepared(t.path()));
}

/// Review of 52dc4e1, P2-1, P2-2: a project using CMake's FetchContent, and
/// one compiling a source in two targets, are prepared and proven.
#[test]
fn fetch_content_and_a_source_in_two_targets_are_proven() {
    for variant in ["fetch", "dup"] {
        let t = tempfile::tempdir().unwrap();
        let Some(p) = project(t.path(), variant) else { return };
        let before = state(&p);
        let (cov, ev, said) = prepared_run(&p);
        assert_eq!(ev["provenance"]["buildEquivalence"]["status"], "proven", "{variant}: {} {said}", ev["provenance"]["buildEquivalence"]);
        if variant == "fetch" {
            assert!(cov.join("_deps/note.txt").is_file());
            let after = state(&p);
            assert!(before.iter().filter(|e| e.0.contains("/build/")).all(|e| after.contains(e)), "the analysis build is as it was");
        }
    }
}

/// Review of 52dc4e1, P2-3: precompiled headers are named as what this
/// version does not compare.
#[test]
fn precompiled_headers_make_the_proof_unavailable_and_say_so() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "pch") else { return };
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "unavailable", "it makes a precompiled header, which this version does not compare");
}

/// Review of 52dc4e1, P1 A: Clang defines __LLVM_INSTR_PROFILE_GENERATE under
/// the coverage options; a source reading it is another program when
/// measured, and the transfer is withheld.
#[test]
fn a_source_reading_the_profile_macro_is_another_program_when_measured() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "clangmode") else { return };
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "mismatch", "mode.c.o: the coverage options change what the compiler sees in its sources");
}

/// Review of 52dc4e1, P1 B: a source whose own options turn the coverage
/// options off after the cached ones is not instrumented: prepare names it
/// and marks nothing prepared.
#[test]
fn a_source_turning_the_coverage_options_off_is_refused() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "selective") else { return };
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("the coverage build does not instrument every unit") && out.contains("control.c.o (-fprofile-instr-generate -fcoverage-mapping)"), "{out}");
    assert!(!std::fs::read_dir(t.path().join("sensor project-builds")).unwrap().flatten().any(|e| e.path().join("butterfly-coverage.json").exists()), "nothing marked prepared");
}

/// The object code ingest says it read: its `object   :` lines.
fn objects_said(said: &str) -> Vec<String> {
    said.lines().filter_map(|l| l.strip_prefix("object   : ")).map(String::from).collect()
}

/// The projected outcome of each instruction of `function`, with its line,
/// and that it agrees with the measured count of that line of the source.
fn projections(ev: &Value, function: &str) -> Vec<(u64, String)> {
    let f = ev["functions"].as_array().unwrap().iter().find(|f| f["name"] == function).unwrap_or_else(|| panic!("{function}"));
    let file = ev["files"].as_array().unwrap().iter().find(|x| x["id"] == f["fileId"]).unwrap();
    let mut out = Vec::new();
    for i in f["object"]["blocks"].as_array().unwrap().iter().flat_map(|b| b["instrs"].as_array().unwrap()) {
        let (Some(line), Some(projected)) = (i["line"].as_u64(), i["projected"].as_str()) else { continue };
        if line == 0 || i["fileId"] != f["fileId"] {
            continue;
        }
        let count = file["lines"][(line - 1) as usize]["count"].as_u64();
        let want = match count {
            Some(0) => "uncovered",
            Some(_) => "covered",
            None => "unknown",
        };
        assert_eq!(projected, want, "{function} line {line} ({}): {}", file["text"][(line - 1) as usize], i);
        out.push((line, projected.to_string()));
    }
    out
}

/// Review of 52dc4e1, P1 C: an analysis executable whose code is the
/// measured program's, but whose line table describes another text of the
/// source (a line inserted after it was built), does not take the
/// coverage: its instructions would land on the wrong lines. Built again,
/// it takes it, and the executed function's entry is covered while the
/// function no test calls is not.
#[test]
fn a_line_table_of_other_text_keeps_the_coverage_on_the_coverage_build() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "none") else { return };
    let src = p.join("lib/sensor.c");
    let text = std::fs::read_to_string(&src).unwrap();
    write(&src, &format!("\n{text}"));
    git(&p, &["commit", "-qam", "a blank line"]);
    let (cov, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "unavailable", "the analysis executable's line table does not describe the sources the run measured");
    let e = &ev["provenance"]["buildEquivalence"];
    assert!(e["findings"][0].as_str().unwrap().contains("lib/sensor.c: it is not the file the executable was compiled from"), "{e}");
    // one outcome, printed once, naming the object code the evidence holds
    // (review of f687ced, P2)
    assert!(!said.contains("the coverage is transferred to"), "{said}");
    assert_eq!(objects_said(&said), vec![ev["image"]["path"].as_str().unwrap().to_string()], "{said}");
    // the coverage build's own instructions, on their own lines
    for f in ["sensor_check", "sensor_data"] {
        assert!(!projections(&ev, f).is_empty(), "{f}");
    }

    // the analysis build built again: the same prepared coverage build
    // (clean first: make's one-second times can take the edit, made in the
    // second the build finished, for older than the object)
    let o = Command::new("cmake").current_dir(&p).args(["--build", "build", "--clean-first"]).output().unwrap();
    assert!(o.status.success());
    let run = t.path().join("run-again");
    let (code, out) = bf(&p, &["collect", "--build", &cov.display().to_string(), "--out", &run.display().to_string()]);
    assert_eq!(code, 0, "{out}");
    let (ev, said) = ingest(&p, &run);
    assert_eq!(ev["provenance"]["buildEquivalence"]["status"], "proven", "{}", ev["provenance"]["buildEquivalence"]);
    assert_eq!(said.matches("the coverage is transferred to").count(), 1, "{said}");
    assert!(!said.contains("NOT transferred"), "{said}");
    assert_eq!(objects_said(&said), vec![ev["image"]["path"].as_str().unwrap().to_string()], "{said}");
    assert!(ev["image"]["path"].as_str().unwrap().contains("/build/"), "{}", ev["image"]["path"]);
    let check = projections(&ev, "sensor_check");
    let data = projections(&ev, "sensor_data");
    assert_eq!(check.first().map(|c| (c.0, c.1.as_str())), Some((5, "covered")), "the executed function's entry: {check:?}");
    assert!(data.iter().all(|d| d.0 == 4 && d.1 == "uncovered"), "the function no test calls: {data:?}");
}

/// Review of f687ced, P1 A: the same statement at another line under the
/// coverage options is another program (`__builtin_LINE()` differs), though
/// the tokens are the same: the analysis executable is never chosen.
#[test]
fn the_same_text_at_another_line_is_another_program_when_measured() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "location") else { return };
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "mismatch", "location.c.o: the coverage options change what the compiler sees in its sources");
    assert!(!said.contains("the coverage is transferred to"), "{said}");
}

/// Review of f687ced, P1 B: a function left out of measurement -- by an
/// attribute, by a profile list for its source, beside a measured function
/// of the same unit, or every function of a target -- leaves code no
/// coverage record covers: prepare names it, marks nothing prepared, and
/// so nothing is collected.
#[test]
fn a_function_left_out_of_measurement_is_refused() {
    for variant in ["excluded", "partial", "listed", "listall"] {
        let t = tempfile::tempdir().unwrap();
        let Some(p) = project(t.path(), variant) else { return };
        let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
        assert_eq!(code, 2, "{variant}: {out}");
        assert!(out.contains("the coverage build does not instrument every unit") && out.contains("measurement of control, left out of it"), "{variant}: {out}");
        assert!(out.contains("no_profile_instrument_function, -fprofile-list"), "{variant}: {out}");
        assert!(
            !std::fs::read_dir(t.path().join("sensor project-builds")).unwrap().flatten().any(|e| e.path().join("butterfly-coverage.json").exists()),
            "{variant}: nothing marked prepared"
        );
    }
}

/// Review of 72971a3, P1 A, and of d43d765, 03-C (matrix C11 to C11d): a -P
/// the project passes does not take the location check away. Response files
/// are read in full, nested ones too: wherever the -P is -- the flags, the
/// target's options, a response file, one eight files deep, one through a
/// folder with spaces, one read twice -- Butterfly's own preprocessing
/// leaves it out and the line still counts: a mismatch, never the analysis
/// executable. An equivalent program given -P is proven. Nine files deep is
/// not read: unavailable. A cycle, or a file that is not there, fails the
/// compile itself: prepare exits 3 and marks nothing prepared.
#[test]
fn a_projects_p_option_does_not_hide_the_line_a_token_comes_from() {
    let moved = "location.c.o: the coverage options change what the compiler sees in its sources";
    let cases: [(&str, &[&str], &str, &str); 7] = [
        ("location", &["-DCMAKE_C_FLAGS=-Wall -P"], "mismatch", moved),
        ("location-target", &[], "mismatch", moved),
        ("location-rsp", &[], "mismatch", moved),
        ("location-rsp8", &[], "mismatch", moved),
        ("location-rsp-space", &[], "mismatch", moved),
        ("location-rsp-twice", &[], "mismatch", moved),
        ("location-rsp9", &[], "unavailable", "is nested deeper than 8 response files"),
    ];
    for (variant, extra, status, says) in cases {
        let t = tempfile::tempdir().unwrap();
        let extra: Vec<String> = extra.iter().map(|e| e.to_string()).collect();
        let Some(p) = project_with(t.path(), variant, &extra) else { return };
        let (_, ev, said) = prepared_run(&p);
        assert_withheld(&ev, &said, status, says);
    }
    // an equivalent program given -P, in its flags and in a response file
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project_with(t.path(), "prsp", &["-DCMAKE_C_FLAGS=-Wall -P".into()]) else { return };
    let (_, ev, said) = prepared_run(&p);
    assert_eq!(ev["provenance"]["buildEquivalence"]["status"], "proven", "{} {said}", ev["provenance"]["buildEquivalence"]);
    assert_eq!(said.matches("the coverage is transferred to").count(), 1, "{said}");
    // what the compiler itself refuses
    for (what, clang_says) in [("cycle", "recursive expansion of"), ("missing", "no such file or directory")] {
        let t = tempfile::tempdir().unwrap();
        let Some(p) = project(t.path(), "none") else { return };
        write(&p.join(format!("use-{what}")), "");
        let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
        assert_eq!(code, 3, "{what}: {out}");
        assert!(out.contains(clang_says) && out.contains("failed     "), "{what}: {out}");
        assert!(nothing_prepared(t.path()), "{what}");
    }
}

/// Compiles `source` (`lang` `c` or `c++`) for `target` (`None`: the host)
/// with the coverage options, again with the profile names uncompressed, and
/// without them; and reads it as the launcher does: the coverage record of
/// a compile.
fn measured_object(clang: &Path, dir: &Path, lang: &str, source: &str, target: Option<&str>) -> butterfly_ingest::equivalence::Step {
    use butterfly_ingest::equivalence::{code_names, has_code, measurement};
    let src = dir.join(if lang == "c" { "unit.c" } else { "unit.cpp" });
    write(&src, source);
    let compile = |name: &str, extra: &[&str]| -> Vec<u8> {
        let out = dir.join(name);
        let mut c = Command::new(clang);
        c.args(["-x", lang, "-c", "-g"]).arg(&src).arg("-o").arg(&out).args(extra);
        match target {
            Some(t) => {
                c.arg(format!("--target={t}"));
            }
            None if cfg!(target_os = "macos") => {
                let sdk = Command::new("xcrun").arg("--show-sdk-path").output().unwrap();
                c.arg("-isysroot").arg(String::from_utf8_lossy(&sdk.stdout).trim());
            }
            None => {}
        }
        let o = c.output().unwrap();
        assert!(o.status.success(), "{target:?} {name}: {}", String::from_utf8_lossy(&o.stderr));
        std::fs::read(&out).unwrap()
    };
    let cov = ["-fprofile-instr-generate", "-fcoverage-mapping"];
    let object = compile("cov.o", &cov);
    let named = compile("named.o", &[cov[0], cov[1], "-mllvm", "-enable-name-compression=false"]);
    let system = compile("system.o", &[cov[0], cov[1], "-mllvm", "-enable-name-compression=false", "-mllvm", "-system-headers-coverage"]);
    let plain = compile("plain.o", &[]);
    let m = measurement(&object, &named, &system, &code_names(&plain).unwrap()).unwrap();
    let mut step: butterfly_ingest::equivalence::Step = serde_json::from_value(
        serde_json::json!({"kind": "compile", "cwd": "/", "argv": ["clang", cov[0], cov[1], "-c", "unit"], "output": {"path": "/unit.o", "sha256": ""}, "inputs": []}),
    )
    .unwrap();
    step.has_code = Some(has_code(&plain).unwrap());
    step.coverage_mapped = Some(m.mapped);
    step.unmeasured_functions = m.unmeasured;
    step.unaccounted_functions = m.unaccounted;
    step.profile_names = m.names;
    step
}

/// Review of 72971a3, P1 B and P2 D, and of d43d765, 03-B (matrix I5 to I13,
/// U2), on real objects: Mach-O on this host, and ELF for x86-64 and
/// AArch64 Linux. Each function is told by its symbol's type and owns a
/// counter by its own name: a function left out of measurement is named
/// whatever it is called, an explicit assembler name included; one that
/// alone owns its counter is measured; a symbol in code not known to be a
/// function, a C++ entry point with no counter of its own and a helper of
/// the compiler's are not shown measured (unaccounted); the assembler's own
/// labels and the profile runtime's hook are nothing.
#[test]
fn functions_are_told_by_symbol_type_and_entry_points_by_their_base_variant() {
    use butterfly_ingest::equivalence::missing_instrumentation;
    let Some(llvm) = llvm() else {
        butterfly_testsupport::fixture_missing("an LLVM clang with llvm-profdata and llvm-cov (set LLVM_BIN)");
        return;
    };
    let clang = llvm.join("clang");
    let excluded = "__attribute__((no_profile_instrument_function)) int LoadSensor(int a) { return a + 1; }\n\
                    __attribute__((no_profile_instrument_function)) int loadSensor(int a) { return a + 3; }\n\
                    __attribute__((no_profile_instrument_function)) int l_control(int a) { return a * 2; }\n\
                    int kept(int a) { return a > 0 ? LoadSensor(a) + loadSensor(a) : l_control(a); }\n";
    let measured = "int kept(int a) { return a + 1; }\n";
    let asm_measured = "int raw(int) __asm__(\"raw_fn\");\nint raw(int a) { return a > 0 ? a : -a; }\n";
    let asm_excluded = "int raw(int) __asm__(\"raw_fn\");\n__attribute__((no_profile_instrument_function)) int raw(int a) { return a; }\nint kept(int a) { return raw(a) + 1; }\n";
    // `_twin` and the assembler name `twin` are two names on ELF and on
    // Mach-O alike: the excluded one owns no counter (matrix I12b)
    let twins = "int _twin(int a) { return a + 1; }\nint other(int) __asm__(\"twin\");\n__attribute__((no_profile_instrument_function)) int other(int a) { return a + 2; }\n";
    // a label in code that no type says is a function, and one spelled as
    // the Mach-O assembler's own but not at its section's start
    let labels = "__asm__(\".text\\n nop\\nlabel_in_code:\\n nop\\nltmp7:\\n nop\\n\");\nint kept(int a) { return a + 1; }\n";
    let cpp = "struct Reading { int v; Reading(int x) : v(x) {} ~Reading() { v = 0; } bool ok() const { return v > 0; } };\n\
               struct Plain { int v; bool ok() const { return v > 0; } };\n\
               struct Ex { __attribute__((no_profile_instrument_function)) int skip() const { return 1; } int run() const { return skip(); } };\n\
               int use(int x) { Reading r(x); Plain p{x}; Ex e; return r.ok() + p.ok() + e.run(); }\n";
    let entry_points = "template<class T> struct G { template<class U> G(U u) : t(u) {} T t; };\nG<int> make(double d) { return G<int>(d); }\n\
                        struct A { virtual int a() { return 1; } virtual ~A() {} };\nstruct B { virtual int b() { return 2; } virtual ~B() {} };\n\
                        struct C : A, B { int b() override { return 3; } };\nint call(C &c) { return c.b(); }\nC *made() { return new C; }\n";
    let global = "struct R { R(int); int v; };\nR::R(int a) : v(a) {}\nR boot(1);\nint read() { return boot.v; }\n";
    for target in [None, Some("x86_64-unknown-linux-gnu"), Some("aarch64-unknown-linux-gnu")] {
        let object = |lang: &str, source: &str| {
            let t = tempfile::tempdir().unwrap();
            measured_object(&clang, t.path(), lang, source, target)
        };
        // I5
        let step = object("c", excluded);
        let mut left = step.unmeasured_functions.clone();
        left.sort();
        assert_eq!(left, ["LoadSensor", "l_control", "loadSensor"], "{target:?}: {step:?}");
        let missing = missing_instrumentation(&step);
        assert!(missing.iter().any(|m| m.contains("LoadSensor") && m.contains("loadSensor") && m.contains("l_control")), "{target:?}: {missing:?}");
        // a function left out of measurement in a section of its own
        let placed = if target.is_some() { "__attribute__((section(\".text.placed\")))" } else { "__attribute__((section(\"__TEXT,__placed,regular,pure_instructions\")))" };
        let step =
            object("c", &format!("{placed} __attribute__((no_profile_instrument_function)) int placed(int a) {{ return a; }}\nint kept(int a) {{ return placed(a) + 1; }}\n"));
        assert_eq!(step.unmeasured_functions, ["placed"], "{target:?}: {step:?}");
        // I11 (the labels the assembler makes, the profile runtime's hook)
        // and N7: nothing
        for source in [measured, asm_measured] {
            let step = object("c", source);
            assert!(missing_instrumentation(&step).is_empty() && step.unaccounted_functions.is_empty(), "{target:?}: a measured unit: {step:?}");
        }
        // I6, I12b
        assert_eq!(object("c", asm_excluded).unmeasured_functions, ["raw_fn"], "{target:?}");
        let step = object("c", twins);
        assert_eq!((step.unmeasured_functions.as_slice(), step.unaccounted_functions.as_slice()), (&["twin".to_string()][..], &[][..]), "{target:?}: {step:?}");
        // I9
        let step = object("c", labels);
        assert!(step.unmeasured_functions.is_empty(), "{target:?}: a label is not known to be a function, so not refused: {step:?}");
        for label in ["label_in_code", "ltmp7"] {
            assert!(step.unaccounted_functions.iter().any(|u| u.starts_with(&format!("{label} ("))), "{target:?}: {label}: {step:?}");
        }
        // I7
        let step = object("c++", cpp);
        assert_eq!(step.unmeasured_functions, ["_ZNK2Ex4skipEv"], "{target:?}: {step:?}");
        assert!(step.unaccounted_functions.is_empty(), "{target:?}: constructor and destructor are measured through C2 and D2: {step:?}");
        // U2
        let step = object("c++", entry_points);
        assert!(step.unmeasured_functions.is_empty(), "{target:?}: {step:?}");
        assert!(step.unaccounted_functions.iter().any(|u| u.starts_with("_ZThn8_N1C1bEv (a C++ entry point")), "{target:?}: the thunk: {step:?}");
        // the constructors and destructors the compiler defines implicitly
        // for polymorphic classes have no counter: named, never refused
        assert!(step.unaccounted_functions.iter().any(|u| u.starts_with("_ZN1CC2Ev (a C++ constructor or destructor with no counter")), "{target:?}: {step:?}");
        // I10: the standard library's functions have no counter (Clang
        // instruments no system header), and are no exclusion; the helper
        // Clang makes for exceptions, __clang_call_terminate, is named
        // (review of the matrix r1: helpers without counters are
        // unavailable), so such a unit is not proven
        if target.is_none() {
            let step = object("c++", "#include <vector>\nint total(int n) { std::vector<int> v(n, 1); int s = 0; for (int x : v) s += x; return s; }\n");
            assert!(step.unmeasured_functions.is_empty(), "{step:?}");
            let (helper, others): (Vec<&String>, Vec<&String>) = step.unaccounted_functions.iter().partition(|u| u.starts_with("__clang_call_terminate"));
            assert_eq!(helper, ["__clang_call_terminate (a helper the compiler makes, which Clang does not instrument)"], "{step:?}");
            // libstdc++'s implicit members (`_Vector_impl`'s destructor) are
            // named too: whose they are is not established by a name
            assert!(others.iter().all(|u| u.starts_with("_ZNSt") && u.contains("(a C++ constructor or destructor with no counter")), "{step:?}");
        }
        // I13
        let step = object("c++", global);
        assert!(step.unmeasured_functions.is_empty(), "{target:?}: {step:?}");
        assert!(step.unaccounted_functions.iter().any(|u| u.starts_with("__cxx_global_var_init (a helper the compiler makes")), "{target:?}: {step:?}");
    }
    // I12, Mach-O only (an ELF object cannot define `twin` twice): `_twin`
    // and the assembler name `twin` may both own the counter `twin`, one of
    // them excluded, either way round: neither is shown measured
    if cfg!(target_os = "macos") {
        for source in [
            "int twin(int a) { return a + 1; }\nint other(int a) __asm__(\"twin\");\n__attribute__((no_profile_instrument_function)) int other(int a) { return a + 2; }\n",
            "__attribute__((no_profile_instrument_function)) int twin(int a) { return a + 1; }\nint other(int a) __asm__(\"twin\");\nint other(int a) { return a + 2; }\n",
        ] {
            let t = tempfile::tempdir().unwrap();
            let step = measured_object(&clang, t.path(), "c", source, None);
            assert!(step.unmeasured_functions.is_empty(), "{step:?}");
            assert!(step.unaccounted_functions.iter().any(|u| u.contains("_twin and twin share the profile counter twin")), "{step:?}");
        }
    }
}

// ---------------------------------------------------------------------------
// The frozen Module 03 V1 matrix (outputs/module03-v1-freeze, revision 3):
// the rows this file did not hold before it was frozen.

/// A committed, built analysis build of a small project of `files`, with an
/// LLVM clang and clang++, Debug and the compile-commands export, and
/// `extra` configure arguments.
fn small_project(t: &Path, name: &str, files: &[(&str, String)], extra: &[String]) -> Option<PathBuf> {
    small_project_under(t, name, false, files, extra)
}

/// [`small_project`], at `t/repo/<name>` with the Git working copy at
/// `t/repo` when `nested`: a project in a folder of a larger repository.
fn small_project_under(t: &Path, name: &str, nested: bool, files: &[(&str, String)], extra: &[String]) -> Option<PathBuf> {
    let Some(llvm) = llvm() else {
        butterfly_testsupport::fixture_missing("an LLVM clang with llvm-profdata and llvm-cov (set LLVM_BIN)");
        return None;
    };
    if Command::new("cmake").arg("--version").output().map(|o| !o.status.success()).unwrap_or(true) {
        butterfly_testsupport::fixture_missing("cmake 3.21 or later");
        return None;
    }
    let (p, repo) = if nested {
        let repo = t.canonicalize().unwrap().join("repo");
        (repo.join(name), repo)
    } else {
        let p = t.canonicalize().unwrap().join(name);
        (p.clone(), p)
    };
    for (f, text) in files {
        write(&p.join(f), text);
    }
    write(&p.join(".gitignore"), "/build/\n/*.json\n");
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "fixture"]);
    let mut configure = vec![
        "-S".to_string(),
        ".".into(),
        "-B".into(),
        "build".into(),
        "-G".into(),
        "Unix Makefiles".into(),
        format!("-DCMAKE_C_COMPILER={}", llvm.join("clang").display()),
        format!("-DCMAKE_CXX_COMPILER={}", llvm.join("clang++").display()),
        "-DCMAKE_BUILD_TYPE=Debug".into(),
        "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON".into(),
    ];
    if cfg!(target_os = "macos") {
        let sdk = Command::new("xcrun").arg("--show-sdk-path").output().unwrap();
        configure.push(format!("-DCMAKE_OSX_SYSROOT={}", String::from_utf8_lossy(&sdk.stdout).trim()));
    }
    configure.extend(extra.iter().cloned());
    for a in [configure, vec!["--build".into(), "build".into()]] {
        let o = Command::new("cmake").current_dir(&p).args(&a).output().unwrap();
        assert!(o.status.success(), "cmake {a:?}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    }
    Some(p)
}

/// `prepare` alone: the coverage build.
fn prepare_only(p: &Path) -> PathBuf {
    let (code, out) = bf(p, &["prepare", "--analysis-build", "build"]);
    assert_eq!(code, 0, "{out}");
    PathBuf::from(out.lines().find_map(|l| l.strip_prefix("prepared   ")).and_then(|l| l.split(" from ").next()).unwrap_or_else(|| panic!("{out}")))
}

/// collect from `cov` into a new run beside the checkout, and ingest it.
fn collect_and_ingest(p: &Path, cov: &Path, run: &str) -> (Value, String) {
    let run = p.parent().unwrap().join(run);
    let (code, out) = bf(p, &["collect", "--build", &cov.display().to_string(), "--out", &run.display().to_string()]);
    assert_eq!(code, 0, "{out}");
    ingest(p, &run)
}

fn status(ev: &Value) -> &Value {
    &ev["provenance"]["buildEquivalence"]["status"]
}

/// The reference build beside a coverage build.
fn reference_of(cov: &Path) -> PathBuf {
    cov.parent().unwrap().join(cov.file_name().unwrap().to_string_lossy().replace("cov-", "ref-"))
}

/// The coverage build's record of its steps, changed by `edit`.
fn edit_steps(cov: &Path, edit: impl FnOnce(&mut Value)) {
    let path = cov.join("butterfly-steps.json");
    let mut v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    edit(&mut v);
    std::fs::write(&path, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
}

/// The compile step of the unit whose object path ends with `object`.
fn compile_of<'a>(steps: &'a mut Value, object: &str) -> &'a mut Value {
    steps["steps"].as_array_mut().unwrap().iter_mut().find(|s| s["kind"] == "compile" && s["output"]["path"].as_str().unwrap().ends_with(object)).unwrap()
}

/// N1b: Release with debug information is proven, its flags kept in both
/// builds; a plain Release has no line table, and no debug option is added
/// to it: unavailable.
#[test]
fn n1b_release_with_debug_information_is_proven_and_without_it_is_not() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project_with(t.path(), "none", &["-DCMAKE_BUILD_TYPE=RelWithDebInfo".into()]) else { return };
    let (cov, ev, said) = prepared_run(&p);
    assert_eq!(status(&ev), "proven", "{} {said}", ev["provenance"]["buildEquivalence"]);
    assert_eq!(said.matches("the coverage is transferred to").count(), 1, "{said}");
    let (a, c, r) = (cache(&p.join("build")), cache(&cov), cache(&reference_of(&cov)));
    assert_eq!(c["CMAKE_BUILD_TYPE"].1, "RelWithDebInfo");
    assert!(a["CMAKE_C_FLAGS_RELWITHDEBINFO"].1.contains("-O2") && a["CMAKE_C_FLAGS_RELWITHDEBINFO"].1.contains("-g"), "{:?}", a["CMAKE_C_FLAGS_RELWITHDEBINFO"]);
    assert_eq!(c["CMAKE_C_FLAGS_RELWITHDEBINFO"], a["CMAKE_C_FLAGS_RELWITHDEBINFO"]);
    assert_eq!(r["CMAKE_C_FLAGS_RELWITHDEBINFO"], a["CMAKE_C_FLAGS_RELWITHDEBINFO"]);

    let t = tempfile::tempdir().unwrap();
    let Some(p) = project_with(t.path(), "none", &["-DCMAKE_BUILD_TYPE=Release".into()]) else { return };
    let (cov, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "unavailable", "no line table");
    let c = cache(&cov);
    let words = |k: &str| butterfly_ingest::equivalence::shell_words(&c[k].1);
    assert!(
        !words("CMAKE_C_FLAGS_RELEASE").iter().chain(&words("CMAKE_C_FLAGS")).any(|w| w.starts_with("-g")),
        "no debug option added: {:?} {:?}",
        c["CMAKE_C_FLAGS"],
        c["CMAKE_C_FLAGS_RELEASE"]
    );
}

/// N4, N7, K2, K3 and C3 with ingest: measured units of other shapes are
/// proven -- a data-only unit whose data is the same in both builds, a
/// function with an explicit assembler name, a constant macro written alike
/// on both branches, an optimised build of several files with inline
/// functions, the build folder written onto -include, an inline function of
/// a system header (I10).
#[test]
fn measured_units_of_other_shapes_are_proven() {
    let cases: [(&str, &[&str]); 6] = [("incbin-same", &[]), ("asmname", &[]), ("constmacro", &[]), ("none", &["-DCMAKE_C_FLAGS=-Wall -O2"]), ("include", &[]), ("syshdr", &[])];
    for (variant, extra) in cases {
        let t = tempfile::tempdir().unwrap();
        let extra: Vec<String> = extra.iter().map(|e| e.to_string()).collect();
        let Some(p) = project_with(t.path(), variant, &extra) else { return };
        let (_, ev, said) = prepared_run(&p);
        assert_eq!(status(&ev), "proven", "{variant}: {} {said}", ev["provenance"]["buildEquivalence"]);
        assert_eq!(said.matches("the coverage is transferred to").count(), 1, "{variant}: {said}");
        assert_eq!(ev["image"]["path"], p.join("build/sensor_tests").display().to_string().as_str(), "{variant}");
    }
}

/// Two sources of one base name in two folders, `a/sensor.c` and
/// `b/sensor.c`, each with a static function; the test `left` calls a's,
/// `right` b's. `same`: both functions are `limit`, so both units give the
/// profile name `sensor.c:limit`; otherwise b's is `limit_b`. `reverse`: b
/// is linked first. `substitute`: the coverage build compiles another
/// `sensor.c` in b's place.
fn pair(t: &Path, same: bool, reverse: bool, substitute: bool) -> Option<PathBuf> {
    let right = if same { "limit" } else { "limit_b" };
    let sources = if reverse { "main.c b/sensor.c a/sensor.c" } else { "main.c a/sensor.c b/sensor.c" };
    let cmake = format!(
        "cmake_minimum_required(VERSION 3.21)\nproject(pair C)\nenable_testing()\nset(SOURCES {sources})\n\
         if(CMAKE_C_FLAGS MATCHES \"fcoverage-mapping\" AND {})\n  list(TRANSFORM SOURCES REPLACE \"^b/\" \"b2/\")\nendif()\n\
         add_executable(pair ${{SOURCES}})\nadd_test(NAME left COMMAND pair left)\nadd_test(NAME right COMMAND pair right)\n",
        if substitute { "TRUE" } else { "FALSE" }
    );
    let body = |name: &str, entry: &str, cap: u32| {
        format!("static int {name}(int x) {{\n    if (x > {cap})\n        return {cap};\n    return x;\n}}\nint {entry}(int x) {{ return {name}(x); }}\n")
    };
    let files = [
        ("CMakeLists.txt", cmake),
        ("a/sensor.c", body("limit", "left", 10)),
        ("b/sensor.c", body(right, "right", 10)),
        ("b2/sensor.c", body(right, "right", 20)),
        ("main.c", "int left(int);\nint right(int);\nint main(int argc, char **argv) {\n    if (argc > 1 && argv[1][0] == 'l')\n        return left(3) == 3 ? 0 : 1;\n    return right(4) == 4 ? 0 : 1;\n}\n".to_string()),
    ];
    small_project(t, "pair project", &files, &[])
}

fn function<'a>(ev: &'a Value, name: &str, file: &str) -> Option<&'a Value> {
    ev["functions"].as_array().unwrap().iter().find(|f| {
        let n = f["name"].as_str().unwrap();
        let path = ev["files"].as_array().unwrap().iter().find(|x| x["id"] == f["fileId"]).map(|x| x["path"].as_str().unwrap().to_string()).unwrap_or_default();
        (n == name || n.ends_with(&format!(":{name}"))) && path.ends_with(file)
    })
}

fn test_id(ev: &Value, name: &str) -> Value {
    ev["tests"].as_array().unwrap().iter().find(|t| t["name"] == name).unwrap_or_else(|| panic!("{name}: {}", ev["tests"]))["id"].clone()
}

/// N8: two sources of one base name, with distinct profile names: proven,
/// each function measured on its own file, by its own test.
#[test]
fn n8_two_sources_of_one_base_name_are_each_measured_on_their_own_file() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = pair(t.path(), false, false, false) else { return };
    let (_, ev, said) = prepared_run(&p);
    assert_eq!(status(&ev), "proven", "{} {said}", ev["provenance"]["buildEquivalence"]);
    for (name, file, test) in [("limit", "a/sensor.c", "left"), ("limit_b", "b/sensor.c", "right")] {
        let f = function(&ev, name, file).unwrap_or_else(|| panic!("{name} in {file}: {}", ev["functions"]));
        assert_eq!(f["count"], 1, "{name}: {f}");
        assert_eq!(f["tests"], serde_json::json!([test_id(&ev, test)]), "{name}: only its own test reaches it: {f}");
    }
}

/// N8b (review of the matrix r2, P1): two linked static functions of one
/// profile name -- `limit` in `a/sensor.c` and in `b/sensor.c` -- are
/// counted as one by LLVM, whichever is linked first: unavailable, both
/// sources named, neither function shown with a count or reached by a
/// test, and the run credits nothing.
#[test]
fn n8b_two_functions_sharing_one_profile_name_are_measured_as_neither() {
    for reverse in [false, true] {
        let t = tempfile::tempdir().unwrap();
        let Some(p) = pair(t.path(), true, reverse, false) else { return };
        let (_, ev, said) = prepared_run(&p);
        assert_withheld(&ev, &said, "unavailable", "two functions of the program share the profile name sensor.c:limit (");
        let e = &ev["provenance"]["buildEquivalence"];
        let finding = e["findings"].as_array().unwrap().iter().map(|f| f.as_str().unwrap()).find(|f| f.contains("share the profile name")).unwrap();
        assert!(finding.contains("/a/sensor.c") && finding.contains("/b/sensor.c"), "{reverse}: both sources: {finding}");
        assert_eq!(e["sharedProfileNames"], serde_json::json!(["sensor.c:limit"]), "{e}");
        for file in ["a/sensor.c", "b/sensor.c"] {
            assert!(function(&ev, "limit", file).is_none(), "{reverse}: no count for {file}'s limit: {}", ev["functions"]);
            let f = ev["files"].as_array().unwrap().iter().find(|x| x["path"].as_str().unwrap().ends_with(file)).unwrap();
            for line in 1..=5 {
                assert!(f["lines"][line - 1]["count"].is_null(), "{reverse}: {file} line {line} is not measured, neither covered nor missed: {}", f["lines"][line - 1]);
            }
            for test in ev["tests"].as_array().unwrap() {
                let reached = test["lines"][f["id"].to_string()].as_array().cloned().unwrap_or_default();
                assert!(reached.iter().all(|r| r[0].as_u64().unwrap() > 5), "{reverse}: no test reaches {file}'s limit: {test}");
            }
        }
        // the run credits nothing: its tests are not bound to its executions
        assert!(ev["tests"].as_array().unwrap().iter().all(|t| t["execution"].is_null()), "{}", ev["tests"]);
        assert!(
            ev["provenance"]["caveats"].as_array().unwrap().iter().any(|c| c.as_str().unwrap().contains("share the profile name sensor.c:limit")),
            "{}",
            ev["provenance"]["caveats"]
        );
    }
}

/// The claims check of `evidence.json` against the requirements `yaml`:
/// its JSON, its exit and all it printed.
fn claims_of(p: &Path, yaml: &str) -> (Value, i32, String) {
    let (code, out) = bf(p, &["requirements", yaml, "-o", "req.json"]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = bf(p, &["claims", "evidence.json", "--requirements", "req.json", "--json"]);
    let c = serde_json::Deserializer::from_str(&out).into_iter::<Value>().next().unwrap_or_else(|| panic!("{out}")).unwrap_or_else(|e| panic!("{e}: {out}"));
    (c, code, out)
}

/// A requirement claiming `code` and the test `right`.
fn claim_yaml(code: &str) -> String {
    format!(
        "requirements:\n  - id: LLR-SENSOR-01\n    type: low-level\n    status: implemented\n    text: Limit the left reading.\n    traceability:\n      code: [\"{code}\"]\n      tests: [\"right\"]\n"
    )
}

/// The report of `evidence.json` against `claims.yaml`: the requirement is
/// not measured, never covered and never a definite miss. The evidence was
/// ingested without a requirements universe: the matrix keeps the
/// requirement all the same (review of 9b767ed, P1).
fn report_says_not_measured(p: &Path, what: &str) {
    let (code, out) = bf(p, &["requirements", "claims.yaml", "-o", "req.json"]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = bf(p, &["report", "evidence.json", "--requirements", "req.json", "-o", "report.html"]);
    assert_eq!(code, 0, "{what}: {out}");
    let html = std::fs::read_to_string(p.join("report.html")).unwrap();
    let row = html.split("<tr>").find(|r| r.contains("<code>LLR-SENSOR-01</code>")).unwrap_or_else(|| panic!("{what}: no row for the requirement"));
    assert!(row.contains("not measured — tagged in a source whose function the measurement left out"), "{what}: {row}");
    assert!(!row.contains("1/1") && !row.contains("0/1") && !row.contains("class=bad"), "{what}: neither covered nor missed: {row}");
    let ev: Value = serde_json::from_str(&std::fs::read_to_string(p.join("evidence.json")).unwrap()).unwrap();
    let tagged: Vec<&Value> = ev["provenance"]["unmeasuredFunctions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|u| u["requirements"].as_array().is_some_and(|r| r.contains(&Value::from("LLR-SENSOR-01"))))
        .collect();
    assert!(!tagged.is_empty(), "{what}: the tag is kept by its exact identity: {}", ev["provenance"]["unmeasuredFunctions"]);
}

fn kinds(c: &Value) -> Vec<&str> {
    c["notChecked"].as_array().unwrap().iter().chain(c["disagreements"].as_array().unwrap()).map(|x| x["kind"].as_str().unwrap()).collect()
}

/// N8b with E8 and E4 (review of 8fe66b8, P1): the requirement is tagged on
/// the left helper, and its one test reaches only the right one. Whether
/// the run says which functions own its counters does not depend on the
/// builds' records: with the reference gone before collect, with records of
/// an earlier proof format, and with the records whole, neither helper is
/// measured, the claim is not checked, and nothing is credited. A run that
/// does not say is diagnostic.
#[test]
fn n8b_a_shared_profile_name_credits_nothing_whatever_the_builds_records_say() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = pair(t.path(), true, false, false) else { return };
    let a = p.join("a/sensor.c");
    write(&a, &std::fs::read_to_string(&a).unwrap().replacen("{\n", "{ /* @satisfies LLR-SENSOR-01 */\n", 1));
    // a measured function of the same short name in a third source of the
    // same base name: a global, so not under the shared profile name
    // (review of e073c8f)
    write(&p.join("c/sensor.c"), "int limit(int x) { return x; }\n");
    let cmake = p.join("CMakeLists.txt");
    write(&cmake, &std::fs::read_to_string(&cmake).unwrap().replace("a/sensor.c b/sensor.c", "a/sensor.c b/sensor.c c/sensor.c"));
    // the claim as the evidence names the static, by its short name, on the
    // other possible owner, and on a source that is not there
    for (file, code) in [
        ("claims.yaml", "a/sensor.c::sensor.c:limit"),
        ("claims-short.yaml", "a/sensor.c::limit"),
        ("claims-right.yaml", "b/sensor.c::limit"),
        ("claims-absent.yaml", "missing/sensor.c::sensor.c:limit"),
        // a source of the base name that is not analysed
        ("claims-other.yaml", "d/sensor.c::limit"),
        // every source of the base name: the left-out helpers and the
        // measured one; and the measured one by its own path
        ("claims-suffix.yaml", "sensor.c::limit"),
        ("claims-measured.yaml", "c/sensor.c::limit"),
    ] {
        write(&p.join(file), &claim_yaml(code));
    }
    git(&p, &["add", "-A"]);
    git(&p, &["commit", "-qm", "tag the left helper"]);
    let o = Command::new("cmake").args(["--build", "build", "--clean-first"]).current_dir(&p).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let check = |ev: &Value, said: &str, what: &str| {
        assert!(said.lines().any(|l| l.contains("LLR-SENSOR-01") && l.contains("NOT MEASURED")), "{what}: the summary keeps the requirement: {said}");
        assert_eq!(status(ev), "unavailable", "{what}");
        assert_eq!(ev["provenance"]["unmeasuredFunctions"][0]["name"], "sensor.c:limit", "{what}: {}", ev["provenance"]);
        for file in ["a/sensor.c", "b/sensor.c"] {
            assert!(function(ev, "limit", file).is_none(), "{what}: no count for {file}'s limit");
            let f = ev["files"].as_array().unwrap().iter().find(|x| x["path"].as_str().unwrap().ends_with(file)).unwrap();
            for line in 1..=5 {
                assert!(f["lines"][line - 1]["count"].is_null(), "{what}: {file} line {line}: {}", f["lines"][line - 1]);
            }
        }
        assert!(ev["tests"].as_array().unwrap().iter().all(|t| t["execution"].is_null()), "{what}: no test bound: {}", ev["tests"]);
        let (c, code, out) = claims_of(&p, "claims.yaml");
        assert_eq!(code, 0, "{what}: unchecked, nothing disagreed: {out}");
        assert!(!c["agreed"].as_array().unwrap().iter().any(|r| r == "LLR-SENSOR-01"), "{what}: not agreed: {c}");
        assert_eq!(kinds(&c), ["measurement-ambiguous", "run-diagnostic"], "{what}: an unchecked ambiguity, no missing code and no test-does-not-reach: {c}");
        assert!(c["notChecked"][0]["reason"].as_str().unwrap().contains("the function is in the program"), "{c}");
        assert!(!out.contains("butterfly collect"), "{what}: no advice to collect a collected run, in the JSON or the notes: {out}");
        for yaml in ["claims-short.yaml", "claims-right.yaml"] {
            let (s, code, out) = claims_of(&p, yaml);
            assert_eq!((kinds(&s), code), (vec!["measurement-ambiguous", "run-diagnostic"], 0), "{what}, {yaml}: {out}");
            assert!(!out.contains("butterfly collect"), "{what}, {yaml}: {out}");
        }
        // the owners as the build's records name them, or not known
        let u = &ev["provenance"]["unmeasuredFunctions"][0];
        let known = u["ownersKnown"] == true;
        assert_eq!(known, what.starts_with("current"), "{what}: {u}");
        let files: Vec<&str> = u["files"].as_array().unwrap().iter().map(|f| f.as_str().unwrap()).collect();
        if known {
            assert!(files.iter().any(|f| f.ends_with("/a/sensor.c")) && files.iter().any(|f| f.ends_with("/b/sensor.c")), "{what}: both owners recorded: {u}");
        }
        assert_eq!(u["requirements"], serde_json::json!(["LLR-SENSOR-01"]), "{what}: the tag of its own code, by its identity: {u}");
        let (s, code, out) = claims_of(&p, "claims-absent.yaml");
        assert_eq!((kinds(&s), code), (vec!["run-diagnostic", "code-not-found"], 3), "{what}: a source that is not there is missing code: {out}");
        // another source of the base name, not analysed: not there
        let (s, code, out) = claims_of(&p, "claims-other.yaml");
        assert_eq!((kinds(&s), code), (vec!["run-diagnostic", "code-not-found"], 3), "{what}: {out}");
        // a claim that may name a left-out helper is not credited to the
        // measured function it also resolves to
        let (s, code, out) = claims_of(&p, "claims-suffix.yaml");
        assert_eq!((kinds(&s), code), (vec!["measurement-ambiguous", "run-diagnostic"], 0), "{what}: {out}");
        // the measured one by its own path resolves as any measured function:
        // it carries no tag for the requirement
        if ev["functions"].as_array().unwrap().iter().any(|f| f["name"] == "limit") {
            let (s, code, out) = claims_of(&p, "claims-measured.yaml");
            assert_eq!((kinds(&s), code), (vec!["run-diagnostic", "claimed-not-tagged"], 3), "{what}: {out}");
        }
        report_says_not_measured(&p, what);
        c
    };
    // the records whole; then ingested a second time
    let (cov, ev, said) = prepared_run(&p);
    let run = p.parent().unwrap().join("run");
    let first = check(&ev, &said, "current");
    let (ev, said) = ingest(&p, &run);
    assert_eq!(check(&ev, &said, "current, again"), first);
    // E8: the reference build gone when the tests ran
    let r = reference_of(&cov);
    std::fs::rename(&r, p.parent().unwrap().join("away")).unwrap();
    let (ev, said) = collect_and_ingest(&p, &cov, "noref");
    std::fs::rename(p.parent().unwrap().join("away"), &r).unwrap();
    check(&ev, &said, "no reference");
    let (ev, said) = ingest(&p, &p.parent().unwrap().join("noref"));
    check(&ev, &said, "no reference, again");
    // E4: both records of an earlier proof format
    make_old(&cov, as_schema_1);
    make_old(&r, as_schema_1);
    let (ev, said) = collect_and_ingest(&p, &cov, "old");
    assert!(said.contains("Prepare both builds again"), "the proof-format finding is kept: {said}");
    check(&ev, &said, "old records");
    let (ev, said) = ingest(&p, &p.parent().unwrap().join("old"));
    check(&ev, &said, "old records, again");
    // a run record that does not say which functions own the counters,
    // sealed as collect seals one: diagnostic
    let path = p.parent().unwrap().join("noref/run-record.json");
    let mut record: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(record["ownership"], serde_json::json!({ "shared_profile_names": ["sensor.c:limit"] }));
    let o = record.as_object_mut().unwrap();
    o.remove("ownership");
    o.remove("closure_sha256");
    let closure = format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(serde_json::to_vec(&record).unwrap()));
    record["closure_sha256"] = closure.into();
    std::fs::write(&path, serde_json::to_vec_pretty(&record).unwrap()).unwrap();
    // as a run collected by an earlier version: read from its own raw
    // profiles at ingest (review of 6210b60, P1)
    let (ev, said) = ingest(&p, &p.parent().unwrap().join("noref"));
    assert!(said.contains("read now from its 2 raw profile(s) with"), "{said}");
    check(&ev, &said, "earlier collection");
    // what every fallback below keeps: the named tests and their verdicts
    // (freeze review of 7be943a, O-12)
    let tests_of = |ev: &Value| -> Vec<String> {
        let mut t: Vec<String> = ev["tests"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
        t.sort();
        t
    };
    let named = tests_of(&ev);
    assert!(!named.is_empty(), "the run names its tests: {}", ev["tests"]);
    let verdicts_path = p.parent().unwrap().join("noref").join("results.jsonl");
    let verdicts = std::fs::read(&verdicts_path).unwrap();
    assert!(!verdicts.is_empty(), "the run holds its verdicts");
    // a tool that names an LLVM version, but another one (contract O-12-version)
    let other = p.parent().unwrap().join("other-llvm-profdata");
    write(&other, "#!/bin/sh\necho 'Homebrew LLVM version 1.0.0'\n");
    std::fs::set_permissions(&other, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let other = other.display().to_string();
    // nothing to read the raw profiles with, a tool that names no version,
    // and one of another version. Module 04 (A3, "no fallback") supersedes
    // the earlier fallback here: a recorded tool that is missing or not the
    // one the run was collected with (by its digest) refuses the whole run,
    // naming the tool, and the previous evidence and the verdicts stand
    let previous = std::fs::read(p.join("evidence.json")).unwrap();
    for tool in ["/nonexistent/llvm-profdata", "/bin/echo", other.as_str()] {
        record["tools"]["llvm_profdata"] = tool.into();
        let o = record.as_object_mut().unwrap();
        o.remove("closure_sha256");
        let closure = format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(serde_json::to_vec(&record).unwrap()));
        record["closure_sha256"] = closure.into();
        std::fs::write(&path, serde_json::to_vec_pretty(&record).unwrap()).unwrap();
        let (code, said) = bf(&p, &["ingest", "--run", &p.parent().unwrap().join("noref").display().to_string(), "-o", "evidence.json"]);
        assert_eq!(code, 3, "{tool}: {said}");
        assert!(said.contains("llvm-profdata") && said.contains(tool), "{tool}: the tool named: {said}");
        assert_eq!(std::fs::read(p.join("evidence.json")).unwrap(), previous, "{tool}: the previous evidence stands");
        assert_eq!(std::fs::read(&verdicts_path).unwrap(), verdicts, "{tool}: the verdicts stand");
    }
    // a tool of another LLVM version recorded with its own digest: the
    // digest holds, and the version check refuses it (contract O-12-version)
    let bytes = std::fs::read(&other).unwrap();
    record["tools"]["llvm_profdata"] = other.as_str().into();
    record["tools"]["llvm_profdata_sha256"] = format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(&bytes)).into();
    let o = record.as_object_mut().unwrap();
    o.remove("closure_sha256");
    let closure = format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(serde_json::to_vec(&record).unwrap()));
    record["closure_sha256"] = closure.into();
    std::fs::write(&path, serde_json::to_vec_pretty(&record).unwrap()).unwrap();
    let (code, said) = bf(&p, &["ingest", "--run", &p.parent().unwrap().join("noref").display().to_string(), "-o", "evidence.json"]);
    assert_eq!(code, 3, "{said}");
    assert!(said.contains("is of LLVM 1.0.0") && said.contains("not known to be the llvm-profdata that wrote its profiles"), "{said}");
    assert_eq!(std::fs::read(p.join("evidence.json")).unwrap(), previous, "the previous evidence stands");
    assert!(!named.is_empty());
}

/// N8c (B05.09): another source of the same base name compiled by the
/// coverage build in place of the analysis build's: a mismatch.
#[test]
fn n8c_another_source_of_the_same_base_name_is_a_mismatch() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = pair(t.path(), false, false, true) else { return };
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "mismatch", "<build>/CMakeFiles/pair.dir/b/sensor.c.o is compiled in the reference build only");
    assert_withheld(&ev, &said, "mismatch", "<build>/CMakeFiles/pair.dir/b2/sensor.c.o is compiled in the coverage build only");
}

/// A C++ project: a class with a constructor, destructor and method, a class
/// without them; with `global`, an object built by a dynamic initialiser;
/// with `vector`, a function of the standard library's templates.
fn cxx(t: &Path, global: bool, vector: bool, extra: &[String]) -> Option<PathBuf> {
    let mut sensor = "#include \"sensor.hpp\"\nReading::Reading(int v) : v_(v) {}\nReading::~Reading() { v_ = 0; }\nbool Reading::ok() const { return v_ >= 0 && v_ <= 100; }\n\
                      struct Plain { int v; bool ok() const { return v > 0; } };\nint plain(int v) { Plain p{v}; return p.ok(); }\n"
        .to_string();
    if global {
        sensor.push_str("Reading boot(1);\nbool booted() { return boot.ok(); }\n");
    }
    if vector {
        sensor.push_str("#include <vector>\nint total(int n) { std::vector<int> v(n, 1); int s = 0; for (int x : v) s += x; return s; }\n");
    }
    // the unit's checksums are what the rows turn on: where this header was
    // seen to leave the unit without any (macOS), the rows need that; the
    // proven row on Linux needs them recorded
    let header = if cfg!(target_os = "macos") { "<cstring>" } else { "<string.h>" };
    let files = [
        ("CMakeLists.txt", "cmake_minimum_required(VERSION 3.21)\nproject(cxx CXX)\nenable_testing()\nadd_executable(cxx_tests main.cpp sensor.cpp)\nadd_test(NAME nominal COMMAND cxx_tests nominal)\nadd_test(NAME fault COMMAND cxx_tests fault)\n".to_string()),
        ("sensor.hpp", "class Reading {\npublic:\n    explicit Reading(int v);\n    ~Reading();\n    bool ok() const;\nprivate:\n    int v_;\n};\n".to_string()),
        ("sensor.cpp", sensor),
        ("main.cpp", format!("#include \"sensor.hpp\"\n#include {header}\nint main(int argc, char **argv) {{\n    bool fault = argc > 1 && strcmp(argv[1], \"fault\") == 0;\n    Reading r(fault ? -1 : 42);\n    return r.ok() != fault ? 0 : 1;\n}}\n")),
    ];
    small_project(t, "cxx project", &files, extra)
}

/// N5, I10 and I13 on Linux: ordinary C++ is proven; the standard
/// library's functions are no exclusion (the exception helper Clang makes
/// with them is named: unavailable); and a global's dynamic
/// initialiser, which Clang does not instrument, is named: unavailable. U9
/// on macOS (decision D1): readable debug information is unavailable
/// ("C++ on macOS is not proven"); a DWARF 5 line table it cannot read stops
/// ingest with exit 2, and evidence written before stays as it was.
#[test]
fn cxx_is_proven_on_linux_and_a_documented_limit_on_macos() {
    if cfg!(target_os = "macos") {
        let t = tempfile::tempdir().unwrap();
        let Some(p) = cxx(t.path(), false, false, &["-DCMAKE_CXX_FLAGS_DEBUG=-g -gdwarf-4".into()]) else { return };
        let (_, ev, said) = prepared_run(&p);
        assert_withheld(&ev, &said, "unavailable", "C++ on macOS is not proven in this version");

        let t = tempfile::tempdir().unwrap();
        let Some(p) = cxx(t.path(), false, false, &["-DCMAKE_CXX_FLAGS_DEBUG=-g -gdwarf-5".into()]) else { return };
        let cov = prepare_only(&p);
        let run = p.parent().unwrap().join("run");
        let (code, out) = bf(&p, &["collect", "--build", &cov.display().to_string(), "--out", &run.display().to_string()]);
        assert_eq!(code, 0, "{out}");
        write(&p.join("evidence.json"), "written before\n");
        let (code, out) = bf(&p, &["ingest", "--run", &run.display().to_string(), "-o", "evidence.json"]);
        if code == 0 {
            // this LLVM's DWARF 5 reads: the documented limit still holds
            let ev: Value = serde_json::from_str(&std::fs::read_to_string(p.join("evidence.json")).unwrap()).unwrap();
            assert_withheld(&ev, &out, "unavailable", "C++ on macOS is not proven in this version");
        } else {
            assert_eq!(code, 2, "{out}");
            assert!(out.contains("stopped  : the debug information cannot be read") && out.contains("Build with -gdwarf-4"), "{out}");
            assert_eq!(std::fs::read_to_string(p.join("evidence.json")).unwrap(), "written before\n", "nothing written");
        }
        return;
    }
    let t = tempfile::tempdir().unwrap();
    let Some(p) = cxx(t.path(), false, false, &[]) else { return };
    let (_, ev, said) = prepared_run(&p);
    assert_eq!(status(&ev), "proven", "{} {said}", ev["provenance"]["buildEquivalence"]);
    assert_eq!(said.matches("the coverage is transferred to").count(), 1, "{said}");
    // a documented limit: a unit whose debug information records no checksum
    // of its source, here with a C++ standard library header, is not proven
    // to be compiled from it, and nothing is transferred
    let t = tempfile::tempdir().unwrap();
    let std_header = ["-DCMAKE_CXX_FLAGS=-include cstring".to_string()];
    let Some(p) = cxx(t.path(), false, false, &std_header) else { return };
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "unavailable", "the debug information records no checksum of it");
    // the standard library's functions are no exclusion: prepared; the
    // helper Clang makes for exceptions is named
    let t = tempfile::tempdir().unwrap();
    let Some(p) = cxx(t.path(), false, true, &[]) else { return };
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "unavailable", "__clang_call_terminate (a helper the compiler makes");
    let t = tempfile::tempdir().unwrap();
    let Some(p) = cxx(t.path(), true, false, &[]) else { return };
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "unavailable", "__cxx_global_var_init (a helper the compiler makes, which Clang does not instrument)");
}

/// The ownership rule (review of 41ef1d9): a name of namespace `std` does not
/// say whose a function is. A project's own `std::hash<Sensor>` has a
/// constructor and destructor named like the standard library's implicit
/// ones; left out of measurement, they withhold the transfer, named, and are
/// never passed over. No standard library header is included.
#[test]
fn a_projects_own_function_in_namespace_std_without_a_counter_withholds_the_transfer() {
    let t = tempfile::tempdir().unwrap();
    let files = [
        ("CMakeLists.txt", "cmake_minimum_required(VERSION 3.21)\nproject(own CXX)\nenable_testing()\nadd_executable(own_tests main.cpp)\nadd_test(NAME nominal COMMAND own_tests)\nadd_test(NAME again COMMAND own_tests)\n".to_string()),
        (
            "main.cpp",
            "struct Sensor { int v; };\nnamespace std {\ntemplate <class T> struct hash;\ntemplate <> struct hash<Sensor> {\n    int seed;\n    __attribute__((noinline, no_profile_instrument_function)) hash() : seed(1) {}\n    __attribute__((noinline, no_profile_instrument_function)) ~hash() { seed = 0; }\n    int operator()(const Sensor &s) const { return s.v + seed; }\n};\n}\nint main() {\n    std::hash<Sensor> h;\n    return h(Sensor{41}) == 42 ? 0 : 1;\n}\n".to_string(),
        ),
    ];
    let Some(p) = small_project(t.path(), "own project", &files, &[]) else { return };
    let (_, ev, said) = prepared_run(&p);
    for (name, what) in [("_ZNSt4hashI6SensorEC2Ev", "constructor"), ("_ZNSt4hashI6SensorED2Ev", "destructor")] {
        let e = &ev["provenance"]["buildEquivalence"];
        assert!(e["findings"].as_array().unwrap().iter().any(|f| f.as_str().unwrap().contains(name)), "the {what} is named: {e}");
    }
    assert_withheld(&ev, &said, "unavailable", "(a C++ constructor or destructor with no counter");
}

/// I6: a function with an explicit assembler name, alone owning no counter,
/// is refused by name. I12 (Mach-O): `_twin` and the assembler name `twin`
/// may both own the counter `twin`, one of them left out, either way round:
/// prepared, and unavailable with both named.
#[test]
fn an_explicit_assembler_name_owns_a_counter_only_alone() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "asmexcluded") else { return };
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("measurement of raw_reading_fn, left out of it"), "{out}");
    assert!(nothing_prepared(t.path()));
    if !cfg!(target_os = "macos") {
        return; // an ELF object cannot define `twin` twice
    }
    for variant in ["twin", "twin-reverse"] {
        let t = tempfile::tempdir().unwrap();
        let Some(p) = project(t.path(), variant) else { return };
        let (_, ev, said) = prepared_run(&p);
        assert_withheld(&ev, &said, "unavailable", "_twin and twin share the profile counter twin");
    }
}

/// I14: a current, valid record of a compile holding a function left out of
/// measurement, written before the run closed: ingest withholds the
/// transfer on its own.
#[test]
fn i14_ingest_withholds_a_record_with_an_excluded_function_on_its_own() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "none") else { return };
    let cov = prepare_only(&p);
    edit_steps(&cov, |s| compile_of(s, "main.c.o")["unmeasured_functions"] = serde_json::json!(["main"]));
    let (ev, said) = collect_and_ingest(&p, &cov, "run");
    assert_withheld(&ev, &said, "unavailable", "measurement of main, left out of it");
}

/// C3b: the coverage build's recorded arguments of one compile, changed
/// before the run closes -- include folders in another order, another
/// optimisation, language standard or CPU -- are each a mismatch naming the
/// argument.
#[test]
fn c3b_each_changed_compile_argument_is_named() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "none") else { return };
    let cov = prepare_only(&p);
    let original = std::fs::read(cov.join("butterfly-steps.json")).unwrap();
    for (k, added) in ["", "-O2", "-std=c99", "-mcpu=cortex-a53"].iter().enumerate() {
        std::fs::write(cov.join("butterfly-steps.json"), &original).unwrap();
        edit_steps(&cov, |s| {
            let argv = compile_of(s, "main.c.o")["argv"].as_array_mut().unwrap();
            if added.is_empty() {
                let at: Vec<usize> = argv.iter().enumerate().filter(|(_, a)| a.as_str().unwrap().starts_with("-I")).map(|(i, _)| i).take(2).collect();
                argv.swap(at[0], at[1]);
            } else {
                argv.insert(1, Value::from(*added));
            }
        });
        let (ev, said) = collect_and_ingest(&p, &cov, &format!("run-{k}"));
        let says = if added.is_empty() { "and the coverage build \"-I".to_string() } else { format!("the coverage build \"{added}\"") };
        assert_withheld(&ev, &said, "mismatch", "main.c.o is compiled with other arguments");
        assert!(
            ev["provenance"]["buildEquivalence"]["findings"].as_array().unwrap().iter().any(|f| f.as_str().unwrap().contains(&says)),
            "{says}: {}",
            ev["provenance"]["buildEquivalence"]
        );
    }
}

/// C3d: an analysis build built at -O0, then configured for -O2 and not
/// built again: its program is not what its settings make now.
#[test]
fn c3d_an_analysis_build_configured_for_another_optimisation_and_not_built_is_a_mismatch() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "none") else { return };
    let o = Command::new("cmake").current_dir(&p).args(["-S", ".", "-B", "build", "-DCMAKE_C_FLAGS=-Wall -O2"]).output().unwrap();
    assert!(o.status.success());
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "mismatch", "is not the program its build's settings and sources make now");
}

/// C4 and C4b: another library linked whichever build's tests pass (B06.1,
/// B06.2); the same libraries in another order; another supported linker
/// option: each a mismatch.
#[test]
fn c4_links_that_differ_are_mismatches_whatever_the_tests_say() {
    for (variant, says) in [
        ("link-fail", "<build>/sensor_tests is linked differently"),
        ("link-pass", "<build>/sensor_tests is linked differently"),
        ("order", "<build>/sensor_tests is linked differently"),
        ("ldopt", "<build>/sensor_tests is linked differently"),
    ] {
        let t = tempfile::tempdir().unwrap();
        let Some(p) = project(t.path(), variant) else { return };
        let (_, ev, said) = prepared_run(&p);
        assert_withheld(&ev, &said, "mismatch", says);
        if variant.starts_with("link-") {
            let e = &ev["provenance"]["buildEquivalence"];
            assert_ne!(e["analysisLibraries"], e["coverageLibraries"], "{variant}: both named: {e}");
        }
    }
}

/// Another program, compiled from a source in `scratch`, written to `exe`.
fn another_program(scratch: &Path, exe: &Path) {
    let other = scratch.join("other.c");
    write(&other, "int main(void) { return 0; }\n");
    let mut c = Command::new(llvm().unwrap().join("clang"));
    c.arg(&other).arg("-o").arg(exe);
    if cfg!(target_os = "macos") {
        let sdk = Command::new("xcrun").arg("--show-sdk-path").output().unwrap();
        c.arg("-isysroot").arg(String::from_utf8_lossy(&sdk.stdout).trim());
    }
    assert!(c.output().unwrap().status.success());
}

/// C8b (B06.6): the tests run another executable of the project, whose
/// counterpart in the analysis build is not the reference build's program
/// (the analysis build's file replaced, both records unchanged): a
/// mismatch.
#[test]
fn c8b_another_executable_whose_counterpart_differs_is_a_mismatch() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "tool") else { return };
    let tool = p.join("build/sensor_tool");
    assert!(tool.is_file());
    another_program(t.path(), &tool);
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "mismatch", "sensor_tool is not the program its build's settings and sources make now");
}

/// S1 (B05.12, B05.15): a header reached only through another one, changed
/// after the analysis build was built; the source's own bytes changed at the
/// same path: each a mismatch. S1b (B05.02): a unit the coverage build
/// alone compiles is a mismatch. S9 (B06.8): an object copied into the
/// build by no recorded step is not shown to be measured.
#[test]
fn sources_and_link_inputs_the_builds_do_not_share_withhold_the_transfer() {
    for (what, path, text) in [("header", "lib/sensor_gain.h", SENSOR_GAIN_H.replace('1', "2")), ("source", "lib/sensor.c", SENSOR_C.replace("reading < 0", "reading < 1"))] {
        let t = tempfile::tempdir().unwrap();
        let Some(p) = project(t.path(), "none") else { return };
        write(&p.join(path), &text);
        git(&p, &["commit", "-qam", what]);
        let (_, ev, said) = prepared_run(&p);
        assert_withheld(&ev, &said, "mismatch", "is not the program its build's settings and sources make now");
    }
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "extra") else { return };
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "mismatch", "<build>/CMakeFiles/sensor_tests.dir/control.c.o is compiled in the coverage build only");
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "copied") else { return };
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "unavailable", "links <build>/prebuilt.o, which a step Butterfly did not record made inside the build");
}

/// Each build's record of its steps made a record of another proof format.
fn make_old(dir: &Path, edit: impl Fn(&mut Value)) {
    edit_steps(dir, edit);
}

fn as_schema_1(v: &mut Value) {
    v["schema"] = "butterfly-build-steps/1".into();
    v.as_object_mut().unwrap().remove("proof_revision");
}

/// E2 and E4: old step records -- genuine schema /1 under a current marker,
/// and old prepared folders under a fresh collect -- are carried into the
/// run as they are, never upgraded, and are the single proof-format
/// finding. E3 (one fixture): the revision absent on the reference side
/// only names that side.
#[test]
fn records_of_another_proof_format_are_carried_as_they_are_and_prove_nothing() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "none") else { return };
    let cov = prepare_only(&p);
    let reference = reference_of(&cov);
    let before = (std::fs::read(cov.join("butterfly-steps.json")).unwrap(), std::fs::read(reference.join("butterfly-steps.json")).unwrap());
    for dir in [&cov, &reference] {
        make_old(dir, as_schema_1);
    }
    let (ev, said) = collect_and_ingest(&p, &cov, "run-old");
    assert_withheld(&ev, &said, "unavailable", "Prepare both builds again (butterfly prepare --analysis-build");
    let e = &ev["provenance"]["buildEquivalence"];
    assert_eq!(e["findings"].as_array().unwrap().len(), 1, "the one finding: {e}");
    let f = e["findings"][0].as_str().unwrap();
    assert!(f.contains("the reference build's record of its steps is a \"butterfly-build-steps/1\" record") && f.contains("the coverage build's record"), "{f}");
    let run = p.parent().unwrap().join("run-old/equivalence");
    for (copy, built) in [("coverage-steps.json", &cov), ("reference-steps.json", &reference)] {
        assert_eq!(std::fs::read(run.join(copy)).unwrap(), std::fs::read(built.join("butterfly-steps.json")).unwrap(), "{copy}: carried as it is");
    }
    // the revision absent on the reference side only
    std::fs::write(cov.join("butterfly-steps.json"), &before.0).unwrap();
    std::fs::write(reference.join("butterfly-steps.json"), &before.1).unwrap();
    make_old(&reference, |v| {
        v.as_object_mut().unwrap().remove("proof_revision");
    });
    let (ev, said) = collect_and_ingest(&p, &cov, "run-reference");
    assert_withheld(&ev, &said, "unavailable", "the reference build's record of its steps names no proof revision");
    let e = &ev["provenance"]["buildEquivalence"];
    assert_eq!(e["findings"].as_array().unwrap().len(), 1, "{e}");
    assert!(!e["findings"][0].as_str().unwrap().contains("the coverage build's record"), "{e}");
}

/// E5: init on a coverage build prepared by an earlier check plans a fresh
/// `prepare` of its analysis build, not a collect. E6: prepared again in
/// the same folders, both builds' records are made anew, and what they
/// prove is this version's -- the ordinary project proven, its -P control a
/// mismatch.
#[test]
fn an_earlier_preparation_is_prepared_again_and_proves_what_this_version_does() {
    for (variant, extra, proven) in [("none", vec![], true), ("location", vec!["-DCMAKE_C_FLAGS=-Wall -P".to_string()], false)] {
        let t = tempfile::tempdir().unwrap();
        let Some(p) = project_with(t.path(), variant, &extra) else { return };
        let cov = prepare_only(&p);
        let reference = reference_of(&cov);
        for dir in [&cov, &reference] {
            make_old(dir, as_schema_1);
        }
        let marker = cov.join("butterfly-coverage.json");
        let mut m: Value = serde_json::from_slice(&std::fs::read(&marker).unwrap()).unwrap();
        m.as_object_mut().unwrap().remove("proof_revision");
        std::fs::write(&marker, serde_json::to_vec(&m).unwrap()).unwrap();
        let (code, out) = bf(&p, &["init", "--build", &cov.display().to_string(), "--out", "../run", "--trace", "skip"]);
        assert_eq!(code, 0, "{variant}: {out}");
        assert!(out.contains("was prepared by an earlier check than this version's"), "{variant}: {out}");
        let next: Vec<&str> = out.lines().filter_map(|l| l.strip_prefix("next       ")).collect();
        assert!(next[0].starts_with("butterfly prepare --analysis-build "), "{variant}: a fresh preparation first: {out}");
        assert!(!next[0].starts_with("butterfly collect"), "{variant}: {out}");
        assert_eq!(prepare_only(&p), cov, "{variant}: the same folders");
        for dir in [&cov, &reference] {
            let v: Value = serde_json::from_slice(&std::fs::read(dir.join("butterfly-steps.json")).unwrap()).unwrap();
            assert_eq!((v["schema"].as_str(), v["proof_revision"].as_u64()), (Some("butterfly-build-steps/2"), Some(1)), "{variant}: made anew");
        }
        let (ev, said) = collect_and_ingest(&p, &cov, "run-again");
        if proven {
            assert_eq!(status(&ev), "proven", "{} {said}", ev["provenance"]["buildEquivalence"]);
        } else {
            assert_withheld(&ev, &said, "mismatch", "location.c.o: the coverage options change what the compiler sees in its sources");
        }
    }
}

/// E10: the analysis build changed after init's plan, its settings -- and so
/// the seed -- unchanged: its generated header written over and the build
/// run again, or its executable replaced. The plan is accepted, and the
/// transfer is a mismatch.
#[test]
fn e10_an_analysis_build_changed_after_the_plan_with_its_seed_unchanged_is_a_mismatch() {
    for change in ["header", "binary"] {
        let t = tempfile::tempdir().unwrap();
        let Some(p) = project(t.path(), "none") else { return };
        let (code, out) = bf(&p, &["init", "--build", "build", "--out", "../run", "--trace", "skip"]);
        assert_eq!(code, 0, "{out}");
        let plan = out.lines().find_map(|l| l.strip_prefix("next       ")).unwrap().to_string();
        let seed = plan.rsplit(' ').next().unwrap().trim_matches('\'').to_string();
        if change == "header" {
            // a second later than the build, for make to see it newer
            std::thread::sleep(std::time::Duration::from_millis(1100));
            let h = p.join("build/generated/limits.h");
            let text = std::fs::read_to_string(&h).unwrap();
            std::fs::write(&h, text.replace("SENSOR_LIMIT 100", "SENSOR_LIMIT 90")).unwrap();
            assert_ne!(std::fs::read_to_string(&h).unwrap(), text);
            let o = Command::new("cmake").current_dir(&p).args(["--build", "build"]).output().unwrap();
            assert!(o.status.success());
        } else {
            // another program in its place (bytes appended past what the
            // loader reads would be the same program)
            another_program(t.path(), &p.join("build/sensor_tests"));
        }
        let (code, out) = bf(&p, &["prepare", "--analysis-build", "build", "--seed", &seed]);
        assert_eq!(code, 0, "{change}: the seed is unchanged: {out}");
        let cov = PathBuf::from(out.lines().find_map(|l| l.strip_prefix("prepared   ")).and_then(|l| l.split(" from ").next()).unwrap());
        let (ev, said) = collect_and_ingest(&p, &cov, "run");
        assert_withheld(&ev, &said, "mismatch", "is not the program its build's settings and sources make now");
    }
}

/// E11 (B04.1–B04.5): the coverage folder's name taken by a folder that is
/// no configured build; a cached folder with a seeded entry missing; a
/// marker naming another full seed of the same short name; another
/// generator cached. Each refused, exit 2, the difference named, the
/// folder's contents untouched.
#[test]
fn e11_a_folder_that_is_not_the_seeds_is_refused_and_left_as_it_is() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "none") else { return };
    let cov = prepare_only(&p);
    let cache_file = cov.join("CMakeCache.txt");
    let original = std::fs::read_to_string(&cache_file).unwrap();
    let marker = cov.join("butterfly-coverage.json");
    let marked = std::fs::read(&marker).unwrap();
    type Change<'a> = Box<dyn Fn() + 'a>;
    let cases: [(&str, Change, &str); 3] = [
        (
            "missing",
            Box::new(|| std::fs::write(&cache_file, original.lines().filter(|l| !l.starts_with("SENSOR_EXTRA:")).collect::<Vec<_>>().join("\n")).unwrap()),
            "SENSOR_EXTRA is missing (the seed says",
        ),
        (
            "seed",
            Box::new(|| {
                let mut m: Value = serde_json::from_slice(&marked).unwrap();
                let s = m["seed_sha256"].as_str().unwrap().to_string();
                m["seed_sha256"] = format!("{}{}", &s[..12], "0".repeat(s.len() - 12)).into();
                std::fs::write(&marker, serde_json::to_vec(&m).unwrap()).unwrap();
            }),
            "it was prepared from the seed SHA-256",
        ),
        (
            "generator",
            Box::new(|| std::fs::write(&cache_file, original.replace("CMAKE_GENERATOR:INTERNAL=Unix Makefiles", "CMAKE_GENERATOR:INTERNAL=Ninja")).unwrap()),
            "it is generated for \"Ninja\", not \"Unix Makefiles\"",
        ),
    ];
    for (what, change, says) in cases {
        std::fs::write(&cache_file, &original).unwrap();
        std::fs::write(&marker, &marked).unwrap();
        change();
        let before = state(&cov);
        let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
        assert_eq!(code, 2, "{what}: {out}");
        assert!(out.contains("holds a cache other than its seed") && out.contains(says), "{what}: {out}");
        assert_eq!(state(&cov), before, "{what}: left as it is");
    }
    // a folder of the coverage folder's name that is no configured build
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "none") else { return };
    let builds = t.path().canonicalize().unwrap().join("sensor project-builds");
    // the folder's name, from a preparation removed again
    let cov = prepare_only(&p);
    std::fs::remove_dir_all(&builds).unwrap();
    std::fs::create_dir_all(&cov).unwrap();
    std::fs::write(cov.join("notes.txt"), "someone else's").unwrap();
    let before = state(&cov);
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("exists and is not a configured build") && out.contains("nothing was built"), "{out}");
    assert_eq!(state(&cov), before, "left as it is");
}

/// U3: an option passed to the linker that this version does not
/// interpret is named: unavailable. (One naming an output file, such as a
/// map, also makes that file a link input that differs between the builds:
/// a mismatch, which outranks it.)
#[test]
fn u3_a_linker_option_not_interpreted_is_named() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "wlunknown") else { return };
    let (_, ev, said) = prepared_run(&p);
    let option = if cfg!(target_os = "macos") {
        "it passes -why_load to the linker, which this version does not interpret"
    } else {
        "it passes --warn-common to the linker, which this version does not interpret"
    };
    assert_withheld(&ev, &said, "unavailable", option);
}

/// U3 with its own fixture (review of 8fe66b8): a successful link through a
/// GNU linker script. The script is read, and what it lays out is not
/// interpreted: unavailable, the option named.
#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "a GNU linker script: Linux only")]
fn u3_a_link_through_a_linker_script_is_named() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "ldscript") else { return };
    let (_, ev, said) = prepared_run(&p);
    assert_withheld(&ev, &said, "unavailable", "it passes -T to the linker, which this version does not interpret");
}

/// U7 and L3 (review of 8fe66b8): Linux without bubblewrap. Prepare is
/// refused, says what to install, and writes nothing.
#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "bubblewrap: Linux only")]
fn u7_prepare_without_bubblewrap_is_refused_and_writes_nothing() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "none") else { return };
    // every program on the PATH but bwrap
    let shadow = t.path().join("path");
    std::fs::create_dir_all(&shadow).unwrap();
    for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap()) {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let to = shadow.join(e.file_name());
            if e.file_name() != "bwrap" && std::fs::symlink_metadata(&to).is_err() {
                std::os::unix::fs::symlink(e.path(), &to).unwrap();
            }
        }
    }
    assert!(!shadow.join("bwrap").exists());
    let (code, out) = bf_env(&p, &["prepare", "--analysis-build", "build"], &[("PATH", shadow.to_str().unwrap())]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("on Linux install bubblewrap (bwrap)"), "{out}");
    assert!(!t.path().canonicalize().unwrap().join("sensor project-builds").exists(), "nothing written: {out}");
}

/// U8 with a genuine non-LLVM compiler (review of 8fe66b8): a build GCC
/// compiles is refused, and nothing is written.
#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "GCC: Linux only (on macOS gcc is Apple's clang)")]
fn u8_a_build_gcc_compiles_is_refused() {
    if Command::new("gcc").arg("--version").output().map(|o| !o.status.success()).unwrap_or(true) {
        butterfly_testsupport::fixture_missing("gcc");
        return;
    }
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project_with(t.path(), "none", &["-DCMAKE_C_COMPILER=gcc".to_string()]) else { return };
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("which is not an LLVM clang: automatic coverage needs Clang"), "{out}");
    assert!(!t.path().canonicalize().unwrap().join("sensor project-builds").exists(), "nothing written: {out}");
}

/// U4: a Ninja build is prepared, and its proof is unavailable with the
/// generator named; a multi-configuration generator, compile commands and
/// all, is refused by its own guard.
#[test]
fn u4_ninja_is_prepared_and_unavailable_and_multi_configuration_is_refused() {
    if Command::new("ninja").arg("--version").output().map(|o| !o.status.success()).unwrap_or(true) {
        butterfly_testsupport::fixture_missing("ninja");
        return;
    }
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "none") else { return };
    for (dir, generator) in [("build-ninja", "Ninja"), ("build-multi", "Ninja Multi-Config")] {
        let o = Command::new("cmake")
            .current_dir(&p)
            .args(["-S", ".", "-B", dir, "-G", generator, "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON", &format!("-DCMAKE_C_COMPILER={}", llvm().unwrap().join("clang").display())])
            .output()
            .unwrap();
        assert!(o.status.success(), "{generator}: {}", String::from_utf8_lossy(&o.stderr));
        let o = Command::new("cmake").current_dir(&p).args(["--build", dir]).output().unwrap();
        assert!(o.status.success(), "{generator}: {}", String::from_utf8_lossy(&o.stderr));
    }
    assert!(p.join("build-multi/compile_commands.json").is_file(), "the multi-configuration build exports compile commands");
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build-multi"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("uses the \"Ninja Multi-Config\" generator") && out.contains("single-configuration"), "{out}");
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build-ninja"]);
    assert_eq!(code, 0, "{out}");
    let cov = PathBuf::from(out.lines().find_map(|l| l.strip_prefix("prepared   ")).and_then(|l| l.split(" from ").next()).unwrap());
    let (ev, said) = collect_and_ingest(&p, &cov, "run");
    assert_withheld(&ev, &said, "unavailable", "uses the \"Ninja\" generator: this version shows equivalence for Unix Makefiles builds only");
}

/// U5, U6: a cross-compiling build (a toolchain file naming another
/// system); a linker launcher; a script as the compiler; a link named as
/// the compiler that leads to a compiler cache: each refused, by its own
/// reason, before anything is written.
#[test]
fn unsupported_toolchains_are_refused_each_by_its_own_reason() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "none") else { return };
    let clang = llvm().unwrap().join("clang");
    let tools = t.path().canonicalize().unwrap().join("tools");
    write(&tools.join("toolchain.cmake"), "set(CMAKE_SYSTEM_NAME Generic)\nset(CMAKE_TRY_COMPILE_TARGET_TYPE STATIC_LIBRARY)\n");
    write(&tools.join("cc-script"), &format!("#!/bin/sh\nexec '{}' \"$@\"\n", clang.display()));
    write(&tools.join("cache/ccache"), &format!("#!/bin/sh\nexec '{}' \"$@\"\n", clang.display()));
    std::fs::create_dir_all(tools.join("link")).unwrap();
    std::os::unix::fs::symlink(tools.join("cache/ccache"), tools.join("link/clang")).unwrap();
    for f in ["cc-script", "cache/ccache"] {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(tools.join(f), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let cc = |c: &Path| format!("-DCMAKE_C_COMPILER={}", c.display());
    let cases = [
        ("build-cross", vec![cc(&clang), format!("-DCMAKE_TOOLCHAIN_FILE={}", tools.join("toolchain.cmake").display())], "the analysis build cross-compiles"),
        ("build-linker", vec![cc(&clang), "-DCMAKE_C_LINKER_LAUNCHER=/usr/bin/env".into()], "the analysis build sets CMAKE_C_LINKER_LAUNCHER (/usr/bin/env)"),
        ("build-script", vec![cc(&tools.join("cc-script"))], "CMAKE_C_COMPILER is a script"),
        ("build-ccache", vec![cc(&tools.join("link/clang"))], "CMAKE_C_COMPILER is ccache"),
    ];
    for (dir, args, says) in cases {
        let mut a = vec!["-S".to_string(), ".".into(), "-B".into(), dir.into(), "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON".into()];
        a.extend(args);
        let o = Command::new("cmake").current_dir(&p).args(&a).output().unwrap();
        assert!(o.status.success(), "{dir}: {}", String::from_utf8_lossy(&o.stderr));
        let (code, out) = bf(&p, &["prepare", "--analysis-build", dir]);
        assert_eq!(code, 2, "{dir}: {out}");
        assert!(out.contains(says), "{dir}: {says}: {out}");
    }
    assert!(!t.path().join("sensor project-builds").exists(), "nothing written");
}

/// U8 (B08): an analysis build exporting no compile commands is refused;
/// once the export is turned on and the build built again, the fresh
/// database is found and the preparation proceeds.
#[test]
fn u8_the_export_turned_on_after_a_refusal_is_found_and_prepared() {
    let t = tempfile::tempdir().unwrap();
    let Some(p) = project(t.path(), "none") else { return };
    let o = Command::new("cmake").current_dir(&p).args(["-S", ".", "-B", "build", "-DCMAKE_EXPORT_COMPILE_COMMANDS=OFF"]).output().unwrap();
    assert!(o.status.success());
    let _ = std::fs::remove_file(p.join("build/compile_commands.json"));
    let (code, out) = bf(&p, &["prepare", "--analysis-build", "build"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("exports no compile commands"), "{out}");
    for a in [vec!["-S", ".", "-B", "build", "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON"], vec!["--build", "build"]] {
        let o = Command::new("cmake").current_dir(&p).args(&a).output().unwrap();
        assert!(o.status.success());
    }
    let (_, ev, said) = prepared_run(&p);
    assert_eq!(status(&ev), "proven", "{} {said}", ev["provenance"]["buildEquivalence"]);
}

/// U11: a unit reading `__DATE__` and `__TIME__`, the analysis build built
/// under SOURCE_DATE_EPOCH=X: prepared under Y, a mismatch; under X, the
/// control, proven. No result depends on when the test runs.
#[test]
fn u11_the_build_date_is_the_programs() {
    for (prepare_under, proven) in [("1600000000", true), ("1700000000", false)] {
        let t = tempfile::tempdir().unwrap();
        let Some(p) = project(t.path(), "date") else { return };
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(p.join("date.c"), std::fs::read(p.join("date.c")).unwrap()).unwrap();
        let o = Command::new("cmake").current_dir(&p).args(["--build", "build"]).env("SOURCE_DATE_EPOCH", "1600000000").output().unwrap();
        assert!(o.status.success());
        git(&p, &["status", "--short"]);
        let env = [("SOURCE_DATE_EPOCH", prepare_under)];
        let (code, out) = bf_env(&p, &["prepare", "--analysis-build", "build"], &env);
        assert_eq!(code, 0, "{out}");
        let cov = PathBuf::from(out.lines().find_map(|l| l.strip_prefix("prepared   ")).and_then(|l| l.split(" from ").next()).unwrap());
        let run = p.parent().unwrap().join("run");
        let (code, out) = bf_env(&p, &["collect", "--build", &cov.display().to_string(), "--out", &run.display().to_string()], &env);
        assert_eq!(code, 0, "{out}");
        let (ev, said) = ingest(&p, &run);
        if proven {
            assert_eq!(status(&ev), "proven", "{} {said}", ev["provenance"]["buildEquivalence"]);
        } else {
            assert_withheld(&ev, &said, "mismatch", "is not the program its build's settings and sources make now");
        }
    }
}

#[test]
fn reviewer_tagged_measured_and_two_unmeasured() {
    let t = tempfile::tempdir().unwrap();
    let p = pair(t.path(), true, false, false).unwrap();
    write(&p.join("c/sensor.c"), "/* @satisfies LLR-SENSOR-01 */\nint limit(int x) { return x; }\n");
    let cmake = p.join("CMakeLists.txt");
    write(&cmake, &std::fs::read_to_string(&cmake).unwrap().replace("a/sensor.c b/sensor.c", "a/sensor.c b/sensor.c c/sensor.c"));
    for (file, name) in [("exact.yaml", "c/sensor.c::limit"), ("suffix.yaml", "sensor.c::limit")] {
        write(&p.join(file), &claim_yaml(name).replace("      tests: [\"right\"]\n", ""));
    }
    git(&p, &["add", "-A"]);
    git(&p, &["commit", "-qm", "real suffix probe"]);
    assert!(Command::new("cmake").args(["--build", "build", "--clean-first"]).current_dir(&p).status().unwrap().success());
    let (_, ev, _) = prepared_run(&p);
    assert_eq!(status(&ev), "unavailable");
    for file in ["exact.yaml", "suffix.yaml"] {
        let (c, code, _) = claims_of(&p, file);
        eprintln!("{file} exit={code} {c}");
        if file == "exact.yaml" {
            assert_eq!(c["agreed"], serde_json::json!(["LLR-SENSOR-01"]));
        } else {
            assert_eq!((kinds(&c), code), (vec!["measurement-ambiguous"], 0));
        }
    }
}

// ---------------------------------------------------------------------------
// Module 03 ownership contract, draft 3. The reviewer's real-C runner
// (module03-ownership-review-d89d91f, scripts/reviewer_ownership.py) ported
// row for row, with the implementer's rows (O-06-absent, O-07 advice,
// O-11-none). One test per fixture. Each test gathers every failed check of
// every row before it fails, so its message is that fixture's red/green
// record. `code-ambiguous` is decision D-C.

const OA: &str = "measurement-ambiguous";
const OD: &str = "run-diagnostic";

/// What the ingest summary and the report say of the requirement.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Shown {
    Measured,
    Withheld,
    Partial,
    Untagged,
}

struct Row {
    id: &'static str,
    fixture: &'static str,
    req: &'static str,
    claim: &'static str,
    /// the claim names the test `right`
    named: bool,
    /// the claims exit; `None` when the row judges trace only (a scope row)
    exit: Option<i32>,
    unchecked: &'static [&'static str],
    disagreements: &'static [&'static str],
    /// O-LLR-CODE under `code_link = "either"`, in both profiles
    outcome: &'static str,
    /// the YAML edge's resolution; empty without a claim
    edge: &'static str,
    /// the requirement's TR-K findings; `None`: not judged
    codes: Option<&'static [&'static str]>,
    /// where the obligation's credit comes from: "by claim", "by tag" or ""
    credit: &'static str,
    shown: Shown,
    exclude: &'static str,
    unknown_only: bool,
    known_only: bool,
    /// the code the claim names, as `file::symbol` with the file relative to
    /// the project and a static's symbol in its short form: the resolved
    /// place, or every candidate of an ambiguous claim joined by commas;
    /// empty: not judged
    place: &'static str,
}

const fn row(id: &'static str, fixture: &'static str, req: &'static str, claim: &'static str) -> Row {
    Row {
        id,
        fixture,
        req,
        claim,
        named: false,
        exit: Some(0),
        unchecked: &[],
        disagreements: &[],
        outcome: "satisfied",
        edge: "resolved",
        codes: Some(&[]),
        credit: "",
        shown: Shown::Untagged,
        exclude: "",
        unknown_only: false,
        known_only: false,
        place: "",
    }
}

const OWNERSHIP: &[Row] = &[
    Row { credit: "by claim", shown: Shown::Measured, place: "c/sensor.c::limit", ..row("O-01", "pair", "LLR-M", "c/sensor.c::limit") },
    Row { named: true, unchecked: &[OA, OD], outcome: "notChecked", edge: "unresolved", shown: Shown::Withheld, ..row("O-02", "pair", "LLR-W", "a/sensor.c::limit") },
    Row {
        exit: Some(3),
        disagreements: &["code-ambiguous"],
        edge: "ambiguous",
        codes: Some(&["TR-K-02"]),
        credit: "by tag",
        shown: Shown::Measured,
        place: "a/sensor.c::limit,c/sensor.c::limit",
        ..row("O-03", "distinct", "LLR-M", "sensor.c::limit")
    },
    Row {
        exit: Some(3),
        disagreements: &["code-ambiguous"],
        outcome: "gap",
        edge: "ambiguous",
        codes: Some(&["TR-K-02"]),
        place: "a/sensor.c::limit,c/sensor.c::limit",
        ..row("O-03-only", "distinct", "LLR-U", "sensor.c::limit")
    },
    Row { unchecked: &[OA], edge: "unresolved", credit: "by tag", shown: Shown::Measured, ..row("O-04", "pair", "LLR-M", "sensor.c::limit") },
    Row { unchecked: &[OA], outcome: "notChecked", edge: "unresolved", ..row("O-04-only", "pair", "LLR-U", "sensor.c::limit") },
    Row { exit: Some(3), disagreements: &["claimed-not-tagged"], place: "c/sensor.c::limit", ..row("O-05", "pair", "LLR-U", "c/sensor.c::limit") },
    Row { credit: "by claim", shown: Shown::Measured, place: "sensor.c::limit", ..row("O-06", "root", "LLR-M", "sensor.c::limit") },
    Row {
        exit: Some(3),
        disagreements: &["code-not-found"],
        outcome: "gap",
        edge: "unresolved",
        codes: Some(&["TR-K-01"]),
        known_only: true,
        ..row("O-06-absent", "absent", "LLR-U", "sensor.c::limit")
    },
    // with the owners unknown, the exact root sensor.c, which has no
    // measured `limit`, may own a withheld one (freeze review of 7be943a)
    Row { unchecked: &[OA], outcome: "notChecked", edge: "unresolved", unknown_only: true, ..row("O-06-absent-u", "absent", "LLR-U", "sensor.c::limit") },
    Row {
        named: true,
        exit: Some(3),
        unchecked: &[OD],
        disagreements: &["code-not-found"],
        outcome: "gap",
        edge: "unresolved",
        codes: Some(&["TR-K-01"]),
        ..row("O-07", "pair", "LLR-U", "missing/sensor.c::limit")
    },
    Row { unchecked: &[OA], outcome: "notChecked", edge: "unresolved", unknown_only: true, ..row("O-08", "pair", "LLR-U", "other/sensor.c::limit") },
    Row {
        named: true,
        exit: Some(3),
        unchecked: &[OD],
        disagreements: &["code-not-found"],
        outcome: "gap",
        edge: "unresolved",
        codes: Some(&["TR-K-01"]),
        unknown_only: true,
        ..row("O-08b", "pair", "LLR-U", "dropped/sensor.c::limit")
    },
    Row {
        exit: Some(3),
        unchecked: &[OA],
        disagreements: &["tagged-not-claimed"],
        edge: "unresolved",
        credit: "by tag",
        shown: Shown::Measured,
        ..row("O-09", "pair", "LLR-X", "sensor.c::limit")
    },
    Row {
        exit: Some(3),
        unchecked: &[OA],
        disagreements: &["tagged-not-claimed"],
        edge: "unresolved",
        credit: "by tag",
        shown: Shown::Measured,
        ..row("O-09-mixed", "pair", "LLR-Y", "sensor.c::limit")
    },
    Row { shown: Shown::Partial, place: "part.c::part", ..row("O-10", "pair", "LLR-P", "part.c::part") },
    Row { unchecked: &[OA], outcome: "notChecked", edge: "", shown: Shown::Withheld, ..row("O-11-only", "pair", "LLR-W", "") },
    Row { unchecked: &[OA], outcome: "notChecked", edge: "unresolved", shown: Shown::Withheld, ..row("O-11", "pair", "LLR-W", "a/sensor.c::limit") },
    Row { exit: Some(3), disagreements: &["implemented-no-code"], outcome: "gap", edge: "", codes: None, ..row("O-11-none", "pair", "LLR-N", "") },
    Row {
        exit: None,
        outcome: "gap",
        edge: "outOfScope",
        codes: Some(&["TR-K-07"]),
        exclude: r#"["a/**", "b/**", "other/**"]"#,
        ..row("O-13", "pair", "LLR-U", "a/sensor.c::limit")
    },
    Row {
        exit: None,
        outcome: "gap",
        edge: "outOfScope",
        codes: Some(&["TR-K-07"]),
        exclude: r#"["a/**", "b/**", "other/**"]"#,
        ..row("O-13-M", "pair", "LLR-U", "a/sensor.c::left")
    },
    Row { exit: None, outcome: "gap", edge: "outOfScope", codes: Some(&["TR-K-07"]), exclude: r#"["sensor.c"]"#, ..row("O-13-root", "root", "LLR-U", "sensor.c::limit") },
    Row { exit: None, credit: "by claim", place: "c/sensor.c::limit", exclude: r#"["a/**", "b/**", "other/**"]"#, ..row("O-13-in", "pair", "LLR-U", "sensor.c::limit") },
];

/// `file::symbol`, a static's symbol in its short form: `sensor.c:limit`
/// in a/sensor.c is `a/sensor.c::limit`. Only the file's own base name is
/// taken off, so a static named for another file stays as it is.
fn place_key(file: &str, function: &str) -> String {
    let base = file.rsplit('/').next().unwrap_or(file);
    let short = function.strip_prefix(base).and_then(|r| r.strip_prefix(':')).filter(|s| !s.is_empty()).unwrap_or(function);
    format!("{file}::{short}")
}

/// Exactly the places `want` lists: none missing, none extra, none twice,
/// each file and symbol whole (freeze review of b1dd4e7).
fn same_places(mut got: Vec<String>, want: &str) -> bool {
    got.sort();
    let mut want: Vec<String> = want.split(',').map(str::to_string).collect();
    want.sort();
    got == want
}

/// R11: the finding states that the evidence does not record which sources
/// own the withheld function, and says to prepare and collect again
/// (freeze review of b1dd4e7: the opposite statement must not pass).
fn says_owners_unknown(said: &str, name: &str) -> bool {
    let lower = said.to_lowercase();
    said.contains(&format!("the evidence does not record which sources own {name}")) && lower.contains("prepare") && lower.contains("collect again")
}

/// The tightened predicates reject the substitutions the freeze review
/// found accepted, and accept the right answer.
#[test]
fn ownership_predicates_reject_substitutions() {
    let want = "a/sensor.c::limit,c/sensor.c::limit";
    let right = || vec![place_key("a/sensor.c", "sensor.c:limit"), place_key("c/sensor.c", "limit")];
    assert!(same_places(right(), want));
    assert!(same_places(vec!["c/sensor.c::limit".into(), "a/sensor.c::limit".into()], want), "order is not identity");
    for (bad, what) in [
        (vec![place_key("extra/sensor.c", "sensor.c:limit"), place_key("c/sensor.c", "limit")], "a file that contains the right one"),
        (vec![place_key("a/sensor.c", "left"), place_key("c/sensor.c", "limit")], "another symbol in the right file"),
        (vec![place_key("a/sensor.c", "sensor.c:limit")], "a candidate missing"),
        (vec![place_key("a/sensor.c", "sensor.c:limit"), place_key("a/sensor.c", "sensor.c:limit"), place_key("c/sensor.c", "limit")], "a candidate twice"),
        (vec![place_key("a/sensor.c", "sensor.c:limit"), place_key("b/sensor.c", "sensor.c:limit"), place_key("c/sensor.c", "limit")], "a candidate extra"),
        (vec![place_key("a/sensor.c", "other.c:limit"), place_key("c/sensor.c", "limit")], "a static of another file"),
    ] {
        assert!(!same_places(bad, want), "accepted {what}");
    }
    assert!(same_places(vec![place_key("sensor.c", "limit")], "sensor.c::limit"));
    assert!(!same_places(vec![place_key("c/sensor.c", "limit")], "sensor.c::limit"), "a suffix is not the exact file");
    let good = "missing/sensor.c: the evidence does not record which sources own sensor.c:limit, so whose it is is unknown. Prepare the builds again and collect again.";
    assert!(says_owners_unknown(good, "sensor.c:limit"));
    for bad in [
        "Owners are known. Prepare and collect again.",
        "the owners of sensor.c:limit are recorded. Prepare and collect again.",
        "the evidence does not record which sources own sensor.c:limit.",
        "the evidence does not record which sources own sensor.c:other. Prepare and collect again.",
    ] {
        assert!(!says_owners_unknown(bad, "sensor.c:limit"), "accepted: {bad}");
    }
}

/// The first JSON value butterfly printed.
fn first_json(out: &str) -> Value {
    serde_json::Deserializer::from_str(out).into_iter::<Value>().next().unwrap_or_else(|| panic!("{out}")).unwrap_or_else(|e| panic!("{e}: {out}"))
}

/// The fixture's sources: two file-local `limit` helpers sharing one
/// profile name and a measured global `limit` (`pair`); the global at the
/// project root (`root`); one helper only, so the two are two profiles
/// (`distinct`); `pair` with a root sensor.c that has no `limit` (`absent`).
fn ownership_files(variant: &str) -> Vec<(String, String)> {
    let global = if variant == "root" { "sensor.c" } else { "c/sensor.c" };
    let mut a = "static int limit(int x) { /* @satisfies LLR-W */\n return x + 1; /* @satisfies LLR-P */\n}\nint left(int x) { return limit(x); }\n".to_string();
    let mut b = "static int limit(int x) {\n return x + 1;\n}\nint right(int x) { return limit(x); }\n".to_string();
    if variant == "distinct" {
        b = b.replace("limit", "limit_b");
        a = a.replace("LLR-W", "LLR-M");
    }
    let mut sources: Vec<(String, String)> = vec![
        ("a/sensor.c".into(), a),
        ("b/sensor.c".into(), b),
        (global.into(), "/* @satisfies LLR-Y */\n/* @satisfies LLR-M */\nint limit(int x) { return x; }\n".into()),
        ("other/sensor.c".into(), "int extra(int x) { return x; }\n".into()),
        ("part.c".into(), "/* @satisfies LLR-P */\nint part(int x) { return x; }\n".into()),
        ("extra.c".into(), "/* @satisfies LLR-Y */\n/* @satisfies LLR-X */\nint unrelated(int x) { return x; }\n".into()),
        ("main.c".into(), "int right(int); int part(int); int limit(int); int unrelated(int);\nint main(void) { return unrelated(part(limit(right(3)))) != 4; }\n".into()),
    ];
    if variant == "absent" {
        sources.push(("sensor.c".into(), "int base(int x) { return x; }\n".into()));
    }
    let names: Vec<&str> = sources.iter().map(|(n, _)| n.as_str()).collect();
    let cmake =
        format!("cmake_minimum_required(VERSION 3.21)\nproject(owners C)\nenable_testing()\nadd_executable(owners {})\nadd_test(NAME right COMMAND owners)\n", names.join(" "));
    let mut files = sources;
    files.push(("CMakeLists.txt".into(), cmake));
    // on disk only, absent from the export, with no owner record (D-B)
    files.push(("dropped/sensor.c".into(), "static int limit(int x) { return x; }\n".into()));
    for r in OWNERSHIP.iter().filter(|r| r.fixture == variant) {
        let mut yaml = format!(
            "requirements:\n  - id: {}\n    type: low-level\n    status: implemented\n    derived: true\n    rationale: Controlled fixture\n    verification_method: [review]\n    verified_by: SVR-1 rev A\n    text: The controller shall check the reading.\n",
            r.req
        );
        if !r.claim.is_empty() {
            yaml.push_str(&format!("    traceability:\n      code: [\"{}\"]\n", r.claim));
            if r.named {
                yaml.push_str("      tests: [\"right\"]\n");
            }
        }
        // every other requirement ID in the document, claiming nothing
        for other in ["LLR-P", "LLR-W", "LLR-M", "LLR-X", "LLR-Y"].into_iter().filter(|o| *o != r.req) {
            yaml.push_str(&format!(
                "  - id: {other}\n    type: low-level\n    status: approved\n    derived: true\n    rationale: Control\n    verification_method: [review]\n    verified_by: SVR-1 rev A\n    text: Check the input.\n"
            ));
        }
        files.push((format!("{}.yaml", r.id), yaml));
        let exclude = if r.exclude.is_empty() { String::new() } else { format!("exclude = {}\n", r.exclude) };
        files.push((format!("{}.toml", r.id), format!("[trace]\nlevel = \"C\"\ncode_link = \"either\"\n{exclude}[trace.files]\nrecords = [\"{}.yaml\"]\n", r.id)));
    }
    files
}

/// One fixture: owners known (the reference build present), then, but for
/// `distinct`, unknown (the reference moved away before collect).
fn ownership(variant: &str) {
    let t = tempfile::tempdir().unwrap();
    let files = ownership_files(variant);
    let borrowed: Vec<(&str, String)> = files.iter().map(|(n, s)| (n.as_str(), s.clone())).collect();
    let Some(p) = small_project(t.path(), "project", &borrowed, &[]) else { return };
    let top = p.parent().unwrap().to_path_buf();
    let cov = prepare_only(&p);
    let mut failed: Vec<String> = Vec::new();
    for unknown in if variant == "distinct" { vec![false] } else { vec![false, true] } {
        if unknown {
            std::fs::rename(reference_of(&cov), top.join("reference-away")).unwrap();
        }
        let owners = if unknown { "unknown" } else { "known" };
        let run = top.join(owners);
        let (code, out) = bf(&p, &["collect", "--build", &cov.display().to_string(), "--out", &run.display().to_string()]);
        assert_eq!(code, 0, "{out}");
        let efile = top.join("evidence.json");
        let (code, summary) = bf(&p, &["ingest", "--run", &run.display().to_string(), "-o", &efile.display().to_string()]);
        assert_eq!(code, 0, "{summary}");
        let ev: Value = serde_json::from_str(&std::fs::read_to_string(&efile).unwrap()).unwrap();
        let names: Vec<&str> = ev["functions"].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap()).collect();
        let withheld = ev["provenance"]["unmeasuredFunctions"].as_array().cloned().unwrap_or_default();
        // the fixture is what the rows assume
        if variant == "distinct" {
            assert!(withheld.is_empty() && names.contains(&"sensor.c:limit") && names.contains(&"limit"), "{names:?} {withheld:?}");
        } else {
            assert!(names.contains(&"limit") && !names.contains(&"sensor.c:limit"), "{names:?}");
            assert!(withheld.len() == 1 && withheld[0]["name"] == "sensor.c:limit" && (withheld[0]["ownersKnown"] == true) != unknown, "{withheld:?}");
        }
        assert!(!ev["files"].as_array().unwrap().iter().any(|f| f["path"].as_str().unwrap().ends_with("/dropped/sensor.c")));
        for r in OWNERSHIP.iter().filter(|r| r.fixture == variant && (unknown || !r.unknown_only) && !(unknown && r.known_only)) {
            let key = format!("{}/{owners}", r.id);
            let mut problems: Vec<String> = Vec::new();
            let mut expect = |ok: bool, what: &str| {
                if !ok {
                    problems.push(what.to_string());
                }
            };
            let reqfile = top.join("requirements.json");
            let (code, out) = bf(&p, &["requirements", &format!("{}.yaml", r.id), "-o", &reqfile.display().to_string()]);
            assert_eq!(code, 0, "{key}: {out}");
            let (claims_exit, out) = bf(&p, &["claims", &efile.display().to_string(), "--requirements", &reqfile.display().to_string(), "--json"]);
            assert!(claims_exit == 0 || claims_exit == 3, "{key}: {out}");
            let c = first_json(&out);
            let mut nc: Vec<&str> = c["notChecked"].as_array().unwrap().iter().map(|x| x["kind"].as_str().unwrap()).collect();
            let dis: Vec<&str> = c["disagreements"].as_array().unwrap().iter().map(|x| x["kind"].as_str().unwrap()).collect();
            let agreed: Vec<&str> = c["agreed"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
            if let Some(exit) = r.exit {
                nc.sort_unstable();
                let mut want: Vec<&str> = r.unchecked.to_vec();
                want.sort_unstable();
                expect(claims_exit == exit && nc == want && dis == r.disagreements, "claims");
                let credited = !r.claim.is_empty() && r.unchecked.is_empty() && r.disagreements.is_empty();
                expect(agreed == if credited { vec![r.req] } else { vec![] }, "agreement");
                // R4: one disagreement for the claim, naming every candidate
                if let Some(d) = c["disagreements"].as_array().unwrap().iter().find(|d| d["kind"] == "code-ambiguous") {
                    let got: Vec<String> = d["candidates"]
                        .as_array()
                        .map(|a| a.iter().filter_map(|x| x.as_str()).map(|x| x.split_once("::").map_or(x.to_string(), |(f, n)| place_key(f, n))).collect())
                        .unwrap_or_default();
                    expect(d["requirement"] == r.req && d["claimed"] == r.claim && same_places(got, r.place), "code-ambiguous identity");
                }
                if r.id.starts_with("O-09") {
                    expect(dis.len() == 1 && c["disagreements"][0]["measured"].to_string().contains("unrelated"), "unrelated omission");
                }
                // R11: with the owners unknown, code-not-found says what the
                // evidence lacks and how to recover
                if unknown && dis.contains(&"code-not-found") {
                    let said = c["disagreements"].as_array().unwrap().iter().find(|d| d["kind"] == "code-not-found").unwrap()["measured"].as_str().unwrap_or("").to_string();
                    expect(says_owners_unknown(&said, "sensor.c:limit"), "code-not-found reason and advice");
                }
            }
            let html = top.join("report.html");
            let (code, out) = bf(&p, &["report", &efile.display().to_string(), "--requirements", &reqfile.display().to_string(), "-o", &html.display().to_string()]);
            assert_eq!(code, 0, "{key}: {out}");
            let html = std::fs::read_to_string(&html).unwrap();
            let tag = format!("<code>{}</code>", r.req);
            let report_row = html.split("<tr>").map(|s| s.split("</tr>").next().unwrap()).find(|s| s.contains(&tag)).unwrap_or("").to_string();
            let line = summary.lines().map(str::trim).find(|l| l.starts_with(&format!("{} ", r.req))).unwrap_or("").to_string();
            match r.shown {
                Shown::Partial => expect(
                    line.contains("PART NOT MEASURED") && report_row.contains("part not measured") && !report_row.contains("class=ok") && report_row.contains("1/1"),
                    "partial CLI/report",
                ),
                Shown::Withheld => expect(
                    line.contains("NOT MEASURED") && report_row.contains("not measured") && ["class=ok", "0/1", "1/1", "no code"].iter().all(|t| !report_row.contains(t)),
                    "withheld CLI/report",
                ),
                Shown::Measured => {
                    expect(!line.is_empty() && !report_row.is_empty() && !line.contains("NOT MEASURED") && !report_row.contains("not measured"), "measured CLI/report")
                }
                Shown::Untagged => expect(line.is_empty() && !report_row.contains("class=ok"), "untagged CLI/report"),
            }
            let mut trace = Vec::new();
            for profile in ["development", "release"] {
                let (code, out) = bf(&p, &["trace", "check", "--config", &format!("{}.toml", r.id), "--evidence", &efile.display().to_string(), "--profile", profile, "--json"]);
                assert!(code == 0 || code == 3, "{key} {profile}: {out}");
                let tr = first_json(&out);
                let ob = tr["obligations"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|o| o["item"] == r.req && o["obligation"] == "O-LLR-CODE")
                    .unwrap_or_else(|| panic!("{key} {profile}: no O-LLR-CODE: {}", tr["findings"]))
                    .clone();
                let codes: Vec<String> = tr["findings"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|f| f["id"] == r.req && f["code"].as_str().is_some_and(|c| c.starts_with("TR-K-")))
                    .map(|f| f["code"].as_str().unwrap().to_string())
                    .collect();
                let yaml_edges: Vec<&Value> = tr["edges"].as_array().unwrap().iter().filter(|e| e["requirement"] == r.req && e["source"]["kind"] == "yaml").collect();
                if !r.place.is_empty() && yaml_edges.len() == 1 {
                    let res = &yaml_edges[0]["resolution"];
                    let key = |pl: &Value| place_key(pl["file"].as_str().unwrap_or(""), pl["function"].as_str().unwrap_or(""));
                    let got: Vec<String> = if res["outcome"] == "ambiguous" {
                        res["candidates"].as_array().unwrap().iter().map(key).collect()
                    } else if res["outcome"] == "resolved" {
                        vec![key(&res["place"])]
                    } else {
                        vec![]
                    };
                    expect(same_places(got, r.place), &format!("{profile} candidate identity"));
                }
                let edges: Vec<String> = tr["edges"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|e| e["requirement"] == r.req && e["source"]["kind"] == "yaml")
                    .map(|e| e["resolution"]["outcome"].as_str().unwrap().to_string())
                    .collect();
                let reason = ob["reason"].as_str().unwrap_or("").to_string();
                expect(ob["outcome"] == r.outcome, &format!("{profile} obligation"));
                expect(edges == if r.edge.is_empty() { vec![] } else { vec![r.edge.to_string()] }, &format!("{profile} claim"));
                if let Some(want) = r.codes {
                    expect(codes == want, &format!("{profile} findings"));
                }
                if !r.credit.is_empty() {
                    expect(reason.contains(r.credit), &format!("{profile} source of credit"));
                }
                trace.push(format!("{profile}: {} / {} / {} ({reason})", ob["outcome"], edges.join(","), codes.join(",")));
            }
            eprintln!(
                "{key} {} exit {claims_exit} notChecked {nc:?} disagreements {dis:?} agreed {agreed:?} | {} | ingest: {line} | report: {} | failed {problems:?}",
                if problems.is_empty() { "PASS" } else { "FAIL" },
                trace.join(" | "),
                report_row.split('<').map(|s| s.split_once('>').map_or(s, |x| x.1)).collect::<Vec<_>>().join(" ").split_whitespace().collect::<Vec<_>>().join(" ")
            );
            if !problems.is_empty() {
                failed.push(format!("{key}: {problems:?}"));
            }
        }
    }
    assert!(failed.is_empty(), "{variant}: {} row(s) failed:\n{}", failed.len(), failed.join("\n"));
}

#[test]
fn ownership_contract_pair() {
    ownership("pair");
}

#[test]
fn ownership_contract_root() {
    ownership("root");
}

#[test]
fn ownership_contract_distinct() {
    ownership("distinct");
}

#[test]
fn ownership_contract_absent() {
    ownership("absent");
}

/// R9 and R10 at the source root (implementation review of e7825d3, the
/// review's paths.py ported): a claim's path is relative to the source root.
/// `..` above it, an absolute path, and the checkout's own folder name in
/// front of the right path are code that is not there, in claims as in
/// trace, whether the owners are known or not; `a/../c` and `./c` are `c`.
#[test]
fn ownership_claim_paths_are_read_from_the_source_root() {
    claim_paths(false);
}

/// The same 22, with the project in a folder of a larger Git repository
/// (implementation review of 96035c4): the source root is the project's,
/// never the repository's.
#[test]
fn ownership_claim_paths_are_read_from_the_projects_root_inside_a_repository() {
    claim_paths(true);
}

fn claim_paths(nested: bool) {
    const CASES: &[(&str, &str, &str)] = &[
        ("exact", "c/sensor.c::limit", "resolved"),
        ("normalised", "a/../c/sensor.c::limit", "resolved"),
        ("above", "../c/sensor.c::limit", "unresolved"),
        ("parents", "abc/../../c/sensor.c::limit", "unresolved"),
        ("absolute", "/c/sensor.c::limit", "unresolved"),
        ("longer", "project/c/sensor.c::limit", "unresolved"),
        ("missing", "my_project/c/sensor.c::limit", "unresolved"),
        ("suffix", "sensor.c::limit", "withheld"),
        ("second-prefix", "other/project/c/sensor.c::limit", "unresolved"),
        ("clean", "./c/sensor.c::limit", "resolved"),
        ("single", "part.c::part", "resolved"),
    ];
    let t = tempfile::tempdir().unwrap();
    let mut files = ownership_files("pair");
    for (id, claim, _) in CASES {
        let req = if *id == "single" { "LLR-P" } else { "LLR-M" };
        let mut yaml = format!(
            "requirements:\n  - id: {req}\n    type: low-level\n    status: implemented\n    derived: true\n    rationale: Controlled fixture\n    verification_method: [review]\n    verified_by: SVR-1 rev A\n    text: The controller shall check the reading.\n    traceability:\n      code: [\"{claim}\"]\n"
        );
        for other in ["LLR-P", "LLR-W", "LLR-M", "LLR-X", "LLR-Y"].into_iter().filter(|o| *o != req) {
            yaml.push_str(&format!(
                "  - id: {other}\n    type: low-level\n    status: approved\n    derived: true\n    rationale: Control\n    verification_method: [review]\n    verified_by: SVR-1 rev A\n    text: Check the input.\n"
            ));
        }
        files.push((format!("path-{id}.yaml"), yaml));
        files.push((format!("path-{id}.toml"), format!("[trace]\nlevel = \"C\"\ncode_link = \"either\"\n[trace.files]\nrecords = [\"path-{id}.yaml\"]\n")));
    }
    let borrowed: Vec<(&str, String)> = files.iter().map(|(n, s)| (n.as_str(), s.clone())).collect();
    // the checkout's folder is named `project`: the name the `longer` case
    // puts in front of the right path
    let Some(p) = small_project_under(t.path(), "project", nested, &borrowed, &[]) else { return };
    let top = t.path().canonicalize().unwrap();
    let cov = prepare_only(&p);
    let mut failed: Vec<String> = Vec::new();
    for unknown in [false, true] {
        if unknown {
            std::fs::rename(reference_of(&cov), top.join("reference-away")).unwrap();
        }
        let owners = if unknown { "unknown" } else { "known" };
        let run = top.join(owners);
        let (code, out) = bf(&p, &["collect", "--build", &cov.display().to_string(), "--out", &run.display().to_string()]);
        assert_eq!(code, 0, "{out}");
        let efile = top.join(format!("{owners}.json"));
        let (code, out) = bf(&p, &["ingest", "--run", &run.display().to_string(), "-o", &efile.display().to_string()]);
        assert_eq!(code, 0, "{out}");
        for (id, claim, want) in CASES {
            let req = if *id == "single" { "LLR-P" } else { "LLR-M" };
            let reqfile = top.join("req.json");
            let (code, out) = bf(&p, &["requirements", &format!("path-{id}.yaml"), "-o", &reqfile.display().to_string()]);
            assert_eq!(code, 0, "{out}");
            // the O-16 oracle: every finding's identity, the exact kinds, the
            // place resolved, the trace status and profile, and where the
            // obligation's credit comes from (freeze review of 2c437de, 5)
            let (exit, stdout, claims_err) = o16_bf(&p, &["claims", &efile.display().to_string(), "--requirements", &reqfile.display().to_string(), "--json"]);
            let mut traces = Vec::new();
            for profile in ["development", "release"] {
                let (code, stdout, stderr) =
                    o16_bf(&p, &["trace", "check", "--config", &format!("path-{id}.toml"), "--evidence", &efile.display().to_string(), "--profile", profile, "--json"]);
                traces.push((profile, code, serde_json::from_str(&stdout).unwrap_or(Value::Null), stderr));
            }
            let seen = O16Seen { claim: claim.to_string(), exit, claims: serde_json::from_str(&stdout).unwrap_or(Value::Null), claims_err, traces };
            let key = match *want {
                "resolved" => 'A',
                "withheld" => 'W',
                _ => 'M',
            };
            let place = if *id == "single" { "part.c::part" } else { "c/sensor.c::limit" };
            let f = o16_judge(key, req, &seen, place);
            let good = f.is_empty();
            eprintln!(
                "{} {owners} {id} {claim} exit {exit} agreed {} disagreements {} unchecked {} {}",
                if good { "PASS" } else { "FAIL" },
                seen.claims["agreed"],
                seen.claims["disagreements"],
                seen.claims["notChecked"],
                if good { String::new() } else { format!("| failed: {}", f.join("; ")) }
            );
            if !good {
                failed.push(format!("{owners} {id} {claim}"));
            }
        }
    }
    assert!(failed.is_empty(), "{} of 22 failed:\n{}", failed.len(), failed.join("\n"));
}

/// The project's own exact file, standalone and in a folder of a larger Git
/// repository (implementation review of 96035c4, simple.py): `sensor.c` at
/// the project root defines `base` only, and `limit` is in c/sensor.c. A
/// claim of `sensor.c::limit` names that root file and is code that is not
/// there; the repository's folder name in front is not a path of the project.
#[test]
fn a_projects_exact_file_is_its_own_in_a_standalone_and_a_nested_checkout() {
    let mut failed: Vec<String> = Vec::new();
    for nested in [false, true] {
        let t = tempfile::tempdir().unwrap();
        let mut files: Vec<(String, String)> = vec![
            ("CMakeLists.txt".into(), "cmake_minimum_required(VERSION 3.21)\nproject(example C)\nenable_testing()\nadd_executable(example main.c sensor.c c/sensor.c)\nadd_test(NAME right COMMAND example)\n".into()),
            ("sensor.c".into(), "int base(int x) { return x; }\n".into()),
            ("c/sensor.c".into(), "/* @satisfies LLR-M */\nint limit(int x) { return x; }\n".into()),
            ("main.c".into(), "int limit(int); int base(int);\nint main(void) { return limit(base(1)) != 1; }\n".into()),
        ];
        let cases = [("exact", "c/sensor.c"), ("checkout", "project/c/sensor.c"), ("absent", "sensor.c")];
        for (case, path) in cases {
            files.push((
                format!("{case}.yaml"),
                format!("requirements:\n  - id: LLR-M\n    type: low-level\n    status: implemented\n    derived: true\n    rationale: Test fixture\n    verification_method: [review]\n    verified_by: SVR-1 rev A\n    text: The controller shall check the reading.\n    traceability:\n      code: [\"{path}::limit\"]\n"),
            ));
            files.push((format!("{case}.toml"), format!("[trace]\nlevel = \"C\"\ncode_link = \"either\"\nsource_root = \".\"\n[trace.files]\nrecords = [\"{case}.yaml\"]\n")));
        }
        let borrowed: Vec<(&str, String)> = files.iter().map(|(n, s)| (n.as_str(), s.clone())).collect();
        let Some(p) = small_project_under(t.path(), "project", nested, &borrowed, &[]) else { return };
        let top = t.path().canonicalize().unwrap();
        let cov = prepare_only(&p);
        let run = top.join("campaign");
        let (code, out) = bf(&p, &["collect", "--build", &cov.display().to_string(), "--out", &run.display().to_string()]);
        assert_eq!(code, 0, "{out}");
        let efile = top.join("evidence.json");
        let (code, out) = bf(&p, &["ingest", "--run", &run.display().to_string(), "-o", &efile.display().to_string()]);
        assert_eq!(code, 0, "{out}");
        let ev: Value = serde_json::from_str(&std::fs::read_to_string(&efile).unwrap()).unwrap();
        assert!(ev["provenance"]["unmeasuredFunctions"].as_array().is_none_or(|a| a.is_empty()), "{}", ev["provenance"]);
        let layout = if nested { "nested" } else { "standalone" };
        for (case, path) in cases {
            let reqfile = top.join("req.json");
            let (code, out) = bf(&p, &["requirements", &format!("{case}.yaml"), "-o", &reqfile.display().to_string()]);
            assert_eq!(code, 0, "{out}");
            let (exit, out) = bf(&p, &["claims", &efile.display().to_string(), "--requirements", &reqfile.display().to_string(), "--json"]);
            let c = first_json(&out);
            let resolved = case == "exact";
            let agreed = c["agreed"] == serde_json::json!(["LLR-M"]);
            let not_found = c["disagreements"].as_array().unwrap().iter().any(|d| d["kind"] == "code-not-found");
            let mut good = if resolved { exit == 0 && agreed } else { exit == 3 && c["agreed"].as_array().unwrap().is_empty() && not_found };
            for profile in ["development", "release"] {
                let (_, out) = bf(&p, &["trace", "check", "--config", &format!("{case}.toml"), "--evidence", &efile.display().to_string(), "--profile", profile, "--json"]);
                let tr = first_json(&out);
                let edges: Vec<&Value> = tr["edges"].as_array().unwrap().iter().filter(|e| e["requirement"] == "LLR-M" && e["source"]["kind"] == "yaml").collect();
                let codes: Vec<&str> =
                    tr["findings"].as_array().unwrap().iter().filter(|f| f["id"] == "LLR-M").filter_map(|f| f["code"].as_str()).filter(|c| c.starts_with("TR-K-")).collect();
                good &= edges.len() == 1 && edges[0]["resolution"]["outcome"] == if resolved { "resolved" } else { "unresolved" };
                good &= codes == if resolved { vec![] } else { vec!["TR-K-01"] };
            }
            eprintln!("{} {layout} {path}::limit exit {exit} {}", if good { "PASS" } else { "FAIL" }, c);
            if !good {
                failed.push(format!("{layout} {path}::limit"));
            }
        }
    }
    assert!(failed.is_empty(), "{} of 6 failed:\n{}", failed.len(), failed.join("\n"));
}

// ---------------------------------------------------------------------------
// Ownership contract draft 4.1, O-16: project layouts and source ownership.
// The analysis source root (S) decides what a claim's path names; the Git
// working copy (G) only identifies the revision. Each case is scored against
// the outcome key of CONTRACT-draft4.1.md, row by row as O16-verification.csv
// numbers them; a group's test fails with the list of rows that failed.
// Corrections of the freeze review of 2c437de: every finding's identity, each
// stream on its own, whole publication folders before and after a refusal,
// the fixture's roots and owner states checked before any row is scored.
// ---------------------------------------------------------------------------

/// The Small project of draft 4.1: `sensor.c` defines `base` only, and the
/// tagged `limit` is in `c/sensor.c`. `sources` are the target's sources.
fn o16_small(sources: &str) -> Vec<(String, String)> {
    vec![
        (
            "CMakeLists.txt".into(),
            format!("cmake_minimum_required(VERSION 3.21)\nproject(example C)\nenable_testing()\nadd_executable(example {sources})\nadd_test(NAME right COMMAND example)\n"),
        ),
        ("sensor.c".into(), "int base(int x) { return x; }\n".into()),
        ("c/sensor.c".into(), "/* @satisfies LLR-M */\nint limit(int x) { return x; }\n".into()),
        ("main.c".into(), "int limit(int); int base(int);\nint main(void) { return limit(base(1)) != 1; }\n".into()),
    ]
}

const O16_SMALL: &str = "main.c sensor.c c/sensor.c";

/// Can the real-C cases run here?
fn o16_tools() -> Option<PathBuf> {
    let Some(l) = llvm() else {
        butterfly_testsupport::fixture_missing("an LLVM clang with llvm-profdata and llvm-cov (set LLVM_BIN)");
        return None;
    };
    if Command::new("cmake").arg("--version").output().map(|o| !o.status.success()).unwrap_or(true) {
        butterfly_testsupport::fixture_missing("cmake 3.21 or later");
        return None;
    }
    Some(l)
}

/// butterfly from `cwd`: exit status, standard output and standard error,
/// each on its own (a warning on one never hides a result on the other).
fn o16_bf(cwd: &Path, args: &[&str]) -> (i32, String, String) {
    let mut c = Command::new(BF);
    c.current_dir(cwd).args(args);
    if let Some(l) = llvm() {
        c.env("LLVM_BIN", l);
    }
    let out = c.output().expect("run butterfly");
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

fn o16_sha(p: &Path) -> String {
    format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(std::fs::read(p).unwrap()))
}

/// Write `files` under `s`, with a `.gitignore` keeping its build out.
fn o16_write(s: &Path, files: &[(String, String)]) {
    for (f, text) in files {
        write(&s.join(f), text);
    }
    write(&s.join(".gitignore"), "/build/\n");
}

/// A new repository at `g` holding everything under it, committed.
fn o16_commit(g: &Path) {
    git(g, &["init", "-q"]);
    git(g, &["add", "-A"]);
    git(g, &["commit", "-qm", "fixture"]);
}

/// Configure and build the analysis build `b` of the project at `s`.
fn o16_build(llvm: &Path, s: &Path, b: &Path, extra: &[String]) {
    let mut configure = vec![
        "-S".to_string(),
        s.display().to_string(),
        "-B".into(),
        b.display().to_string(),
        "-G".into(),
        "Unix Makefiles".into(),
        format!("-DCMAKE_C_COMPILER={}", llvm.join("clang").display()),
        format!("-DCMAKE_CXX_COMPILER={}", llvm.join("clang++").display()),
        "-DCMAKE_BUILD_TYPE=Debug".into(),
        "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON".into(),
    ];
    if cfg!(target_os = "macos") {
        let sdk = Command::new("xcrun").arg("--show-sdk-path").output().unwrap();
        configure.push(format!("-DCMAKE_OSX_SYSROOT={}", String::from_utf8_lossy(&sdk.stdout).trim()));
    }
    configure.extend(extra.iter().cloned());
    for a in [configure, vec!["--build".into(), b.display().to_string()]] {
        let out = Command::new("cmake").current_dir(s).args(&a).output().unwrap();
        assert!(out.status.success(), "cmake {a:?}: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    }
}

/// prepare the analysis build `b` from `s`, into `builds` when given: the
/// coverage build.
fn o16_prepare(s: &Path, b: &Path, builds: Option<&Path>) -> PathBuf {
    let mut args = vec!["prepare".to_string(), "--analysis-build".into(), b.display().to_string()];
    if let Some(d) = builds {
        args.extend(["--builds".into(), d.display().to_string()]);
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (code, out) = bf(s, &args);
    assert_eq!(code, 0, "{out}");
    PathBuf::from(out.lines().find_map(|l| l.strip_prefix("prepared   ")).and_then(|l| l.split(" from ").next()).unwrap_or_else(|| panic!("{out}")))
}

fn o16_collect(s: &Path, cov: &Path, run: &Path) {
    let (code, out) = bf(s, &["collect", "--build", &cov.display().to_string(), "--out", &run.display().to_string()]);
    assert_eq!(code, 0, "{out}");
}

/// ingest from `cwd` with `args`, into `ev`: the evidence.
fn o16_ingest(cwd: &Path, args: &[&str], ev: &Path) -> Value {
    let mut a = vec!["ingest"];
    a.extend_from_slice(args);
    let e = ev.display().to_string();
    a.extend(["-o", &e]);
    let (code, out) = bf(cwd, &a);
    assert_eq!(code, 0, "{out}");
    serde_json::from_slice(&std::fs::read(ev).unwrap()).unwrap()
}

/// The fixture's roots, checked before any row is scored: the evidence
/// records S, the folder the analysis read, and the revision is G's (none
/// without Git). Independent of the product's matching.
fn o16_roots(v: &Value, s: &Path, g: Option<&Path>) -> Vec<String> {
    let canon = |p: &str| Path::new(p).canonicalize().ok();
    let mut f = Vec::new();
    // S itself, resolved once: not a spelling of it (a link, a relative path)
    let recorded = v["provenance"]["sourceRoot"].as_str();
    if recorded.map(PathBuf::from) != s.canonicalize().ok() {
        f.push(format!("the evidence records {recorded:?} for S, not {}", s.display()));
    }
    let rev = v["provenance"]["sourceRevision"]["root"].as_str();
    let rev_ok = match g {
        Some(g) => rev.and_then(canon) == g.canonicalize().ok(),
        None => rev.is_none(),
    };
    if !rev_ok {
        f.push(format!("the revision's root is {rev:?}, not G {:?}", g.map(Path::display)));
    }
    f
}

/// [`o16_roots`] for a fixture the group depends on: its roots hold.
fn o16_roots_hold(v: &Value, s: &Path, g: Option<&Path>) {
    let f = o16_roots(v, s, g);
    assert!(f.is_empty(), "the fixture's roots: {f:?}");
}

/// [`o16_roots`] as a scored check of row `id`.
fn o16_roots_scored(id: &str, v: &Value, s: &Path, g: Option<&Path>, failed: &mut Vec<String>) {
    let f = o16_roots(v, s, g);
    eprintln!("{id}.01 roots {} {}", if f.is_empty() { "PASS" } else { "FAIL" }, f.join("; "));
    if !f.is_empty() {
        failed.push(format!("{id}.01 roots: {}", f.join("; ")));
    }
}

/// Where the requirement documents and the trace configuration go: the
/// configuration in `k`, with `source_root` when given, the records at
/// `records` from it.
struct O16Docs {
    k: PathBuf,
    source_root: Option<String>,
    records: String,
    exclude: String,
}

impl O16Docs {
    fn at(k: &Path) -> O16Docs {
        O16Docs { k: k.to_path_buf(), source_root: None, records: String::new(), exclude: String::new() }
    }

    /// The document claiming `claim` for `req`, named test `right` when
    /// `named`, and its trace configuration: their paths.
    fn write(&self, case: &str, req: &str, claim: &str, named: bool) -> (PathBuf, PathBuf) {
        let mut yaml = format!(
            "requirements:\n  - id: {req}\n    type: low-level\n    status: implemented\n    derived: true\n    rationale: Test fixture\n    verification_method: [review]\n    verified_by: SVR-1 rev A\n    text: The controller shall check the reading.\n    traceability:\n      code: ['{}']\n",
            claim.replace('\'', "''")
        );
        if named {
            yaml.push_str("      tests: [\"right\"]\n");
        }
        for other in ["LLR-M", "LLR-U", "LLR-W", "LLR-P", "LLR-X", "LLR-Y", "REQ-1"].into_iter().filter(|o| *o != req) {
            yaml.push_str(&format!(
                "  - id: {other}\n    type: low-level\n    status: approved\n    derived: true\n    rationale: Control\n    verification_method: [review]\n    verified_by: SVR-1 rev A\n    text: Check the input.\n"
            ));
        }
        let records = if self.records.is_empty() { format!("{case}.yaml") } else { format!("{}/{case}.yaml", self.records) };
        let yaml_path = self.k.join(&records);
        write(&yaml_path, &yaml);
        let toml_path = self.k.join(format!("{case}.toml"));
        write(&toml_path, &self.toml(&records));
        (yaml_path, toml_path)
    }

    fn toml(&self, records: &str) -> String {
        let mut toml = "[trace]\nlevel = \"C\"\ncode_link = \"either\"\n".to_string();
        if let Some(r) = &self.source_root {
            toml.push_str(&format!("source_root = {r:?}\n"));
        }
        if !self.exclude.is_empty() {
            toml.push_str(&format!("exclude = {}\n", self.exclude));
        }
        toml.push_str(&format!("[trace.files]\nrecords = [{records:?}]\n"));
        toml
    }
}

/// The outcome of one case: claims, and trace under both profiles.
struct O16Seen {
    claim: String,
    exit: i32,
    claims: Value,
    claims_err: String,
    /// profile, exit status, the JSON standard output, standard error
    traces: Vec<(&'static str, i32, Value, String)>,
}

/// Run requirements, claims (from `cwd`) and trace check on one case.
#[allow(clippy::too_many_arguments)]
fn o16_case(cwd: &Path, docs: &O16Docs, case: &str, req: &str, claim: &str, named: bool, ev: &Path) -> O16Seen {
    let (yaml, toml) = docs.write(case, req, claim, named);
    let reqfile = ev.with_file_name(format!("{case}-req.json"));
    let (code, out) = bf(cwd, &["requirements", &yaml.display().to_string(), "-o", &reqfile.display().to_string()]);
    assert_eq!(code, 0, "{out}");
    let (exit, stdout, claims_err) = o16_bf(cwd, &["claims", &ev.display().to_string(), "--requirements", &reqfile.display().to_string(), "--json"]);
    let claims = serde_json::from_str(&stdout).unwrap_or(Value::Null);
    let mut traces = Vec::new();
    for profile in ["development", "release"] {
        let (code, stdout, stderr) =
            o16_bf(cwd, &["trace", "check", "--config", &toml.display().to_string(), "--evidence", &ev.display().to_string(), "--profile", profile, "--json"]);
        traces.push((profile, code, serde_json::from_str(&stdout).unwrap_or(Value::Null), stderr));
    }
    O16Seen { claim: claim.to_string(), exit, claims, claims_err, traces }
}

/// The checks a case's outcome key names (draft 4.1, Outcome key; V is
/// CFG-40's combined result, decision 1 of the freeze review of 2c437de)
/// that it fails, empty when it passes. `place` is the file::symbol the
/// key's resolved or ambiguous result must name, comma separated.
fn o16_judge(key: char, req: &str, seen: &O16Seen, place: &str) -> Vec<String> {
    let mut f: Vec<String> = Vec::new();
    let c = &seen.claims;
    if !c.is_object() {
        return vec![format!("claims gave no JSON on its standard output (exit {}): {}", seen.exit, seen.claims_err.trim())];
    }
    let entries = |a: &Value| -> Vec<Value> { a.as_array().cloned().unwrap_or_default() };
    let dis = entries(&c["disagreements"]);
    let nc = entries(&c["notChecked"]);
    let kinds = |v: &[Value]| -> Vec<String> {
        let mut k: Vec<String> = v.iter().map(|x| x["kind"].as_str().unwrap_or("").to_string()).collect();
        k.sort();
        k
    };
    let (dk, nk) = (kinds(&dis), kinds(&nc));
    let agreed: Vec<String> = entries(&c["agreed"]).iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
    let mut want = |ok: bool, what: &str| {
        if !ok {
            f.push(what.to_string());
        }
    };
    // every entry is about this requirement; a claim's entry names the
    // claim as written, the test's names the test
    for e in dis.iter().chain(&nc) {
        want(e["requirement"] == req, &format!("{} is about {req}, not {}", e["kind"], e["requirement"]));
        let claimed = match e["kind"].as_str().unwrap_or("") {
            "code-not-found" | "code-ambiguous" | "claimed-not-tagged" | "measurement-ambiguous" | "root-unavailable" => Some(seen.claim.as_str()),
            "run-diagnostic" => Some("right"),
            _ => None,
        };
        if let Some(cl) = claimed {
            want(e["claimed"] == cl, &format!("{} names {cl:?}, not {}", e["kind"], e["claimed"]));
        }
        if e["kind"] == "tagged-not-claimed" {
            want(e["measured"].as_str().is_some_and(|m| m.contains("`limit`")), &format!("the omission is the tagged limit: {}", e["measured"]));
        }
    }
    let none = agreed.is_empty();
    match key {
        'A' | 'Y' => {
            want(seen.exit == 0, "claims exit 0");
            want(agreed == [req], "agreed exactly the requirement");
            want(dis.is_empty() && nc.is_empty(), "no disagreement, nothing unchecked");
        }
        'M' => {
            want(seen.exit == 3 && none, "claims exit 3, no agreement");
            want(dk == ["code-not-found", "tagged-not-claimed"] && nc.is_empty(), "code-not-found and tagged-not-claimed, once each, only");
        }
        'F' | 'U' => {
            want(seen.exit == 3 && none, "claims exit 3, no agreement");
            want(dk == ["code-not-found"] && nc.is_empty(), "code-not-found only");
            let said = dis.first().map(|d| d["measured"].as_str().unwrap_or("").to_string()).unwrap_or_default();
            if key == 'U' {
                want(says_owners_unknown(&said, "sensor.c:limit"), "says the owners are not recorded, prepare and collect again");
            } else {
                want(!said.contains("does not record which sources own"), "no unknown-owner advice where the owners are known");
            }
        }
        'B' => {
            want(seen.exit == 3 && none, "claims exit 3, no agreement");
            want(dk == ["code-ambiguous"] && nc.is_empty(), "one code-ambiguous only");
            let got: Vec<String> = dis
                .first()
                .and_then(|d| d["candidates"].as_array())
                .map(|v| v.iter().filter_map(|x| x.as_str()).map(|x| x.split_once("::").map_or(x.to_string(), |(f, n)| place_key(f, n))).collect())
                .unwrap_or_default();
            want(same_places(got, place), "every candidate, nothing else");
        }
        'W' | 'Z' => {
            want(seen.exit == 0 && none, "claims exit 0, no agreement");
            want(nk == ["measurement-ambiguous"] && dis.is_empty(), "measurement-ambiguous only");
        }
        'V' => {
            want(seen.exit == 3 && none, "claims exit 3, no agreement");
            want(nk == ["measurement-ambiguous"], "measurement-ambiguous for the claim");
            want(dk == ["tagged-not-claimed"], "tagged-not-claimed for the measured limit outside the tier, only");
        }
        'X' => {
            want(seen.exit == 3 && none, "claims exit 3, no agreement");
            want(dk == ["claimed-not-tagged"] && nc.is_empty(), "claimed-not-tagged only");
        }
        'D' => {
            want(seen.exit == 0 && none, "claims exit 0, no agreement");
            want(dis.is_empty() && nk == ["run-diagnostic"], "run-diagnostic for the named test only, no disagreement");
            want(nc.first().is_some_and(|e| e["reason"].as_str().is_some_and(|r| r.contains("diagnostic"))), "the run's diagnostic reason");
        }
        'L' => {
            want(seen.exit == 0 && none, "claims exit 0, no agreement");
            want(dis.is_empty() && nk == ["root-unavailable"], "root-unavailable only, no inferred omission");
            let said = nc.first().map(|d| d.to_string()).unwrap_or_default();
            want(said.contains("ingest") && said.contains("--source-root"), "says to ingest again with --source-root");
        }
        _ => unreachable!(),
    }
    for (profile, code, tr, stderr) in &seen.traces {
        let mut want = |ok: bool, what: &str| {
            if !ok {
                f.push(format!("{profile}: {what}"));
            }
        };
        if !tr.is_object() {
            want(false, &format!("trace check gave no JSON on its standard output (exit {code}): {}", stderr.trim()));
            continue;
        }
        // a gate result, the one the report states, for the profile asked
        want((*code == 0 || *code == 3) && tr["exit"] == *code, &format!("trace exit {code} is the report's gate result {}", tr["exit"]));
        want(tr["settings"]["profile"] == *profile, &format!("trace ran under {}", tr["settings"]["profile"]));
        let edges: Vec<&Value> = tr["edges"].as_array().map(|v| v.iter().filter(|e| e["requirement"] == req && e["source"]["kind"] == "yaml").collect()).unwrap_or_default();
        let codes: Vec<String> = tr["findings"]
            .as_array()
            .map(|v| v.iter().filter(|x| x["id"] == req).filter_map(|x| x["code"].as_str()).filter(|x| x.starts_with("TR-K-")).map(str::to_string).collect())
            .unwrap_or_default();
        let ob = tr["obligations"].as_array().and_then(|v| v.iter().find(|o| o["item"] == req && o["obligation"] == "O-LLR-CODE")).cloned().unwrap_or(Value::Null);
        let reason = ob["reason"].as_str().unwrap_or("");
        let res = edges.first().map(|e| e["resolution"].clone()).unwrap_or(Value::Null);
        let outcome = res["outcome"].as_str().unwrap_or("");
        let pkey = |pl: &Value| place_key(pl["file"].as_str().unwrap_or(""), pl["function"].as_str().unwrap_or(""));
        want(edges.len() == 1, &format!("one YAML edge, got {}", edges.len()));
        let (edge, tk, obligation, credit): (&str, &[&str], &str, &str) = match key {
            'A' | 'Y' | 'Z' | 'D' => ("resolved", &[], "satisfied", "by claim"),
            'M' => ("unresolved", &["TR-K-01"], "satisfied", "by tag"),
            'F' | 'U' => ("unresolved", &["TR-K-01"], "gap", ""),
            'B' => ("ambiguous", &["TR-K-02"], "satisfied", "by tag"),
            'W' | 'V' | 'L' => ("unresolved", &[], "satisfied", "by tag"),
            'X' => ("outOfScope", &["TR-K-07"], "gap", ""),
            _ => unreachable!(),
        };
        want(outcome == edge, &format!("edge {edge}, got {outcome}"));
        want(codes == tk, &format!("findings {tk:?}, got {codes:?}"));
        want(ob["outcome"] == obligation, &format!("O-LLR-CODE {obligation}, got {}", ob["outcome"]));
        if !credit.is_empty() {
            want(reason.contains(credit), &format!("O-LLR-CODE {credit}, got {reason:?}"));
        }
        if credit == "by tag" {
            want(!reason.contains("by claim"), "no credit through the claim");
        }
        if key == 'L' {
            want(res["reason"].as_str().is_some_and(|r| !r.is_empty()), "the unresolved edge says why");
        }
        if edge == "resolved" && !place.is_empty() {
            want(same_places(vec![pkey(&res["place"])], place), &format!("resolved to {place}, got {}", pkey(&res["place"])));
        }
        if edge == "ambiguous" {
            let got: Vec<String> = res["candidates"].as_array().map(|v| v.iter().map(pkey).collect()).unwrap_or_default();
            want(same_places(got, place), "trace candidates");
        }
    }
    f
}

/// Score one case and record it: "CFG-xx.yy PASS|FAIL …" on stderr.
fn o16_score(id: &str, key: char, req: &str, seen: &O16Seen, place: &str, failed: &mut Vec<String>) {
    let f = o16_judge(key, req, seen, place);
    let c = &seen.claims;
    eprintln!(
        "{id} {} key {key} exit {} trace {:?} agreed {} disagreements {} unchecked {} {}",
        if f.is_empty() { "PASS" } else { "FAIL" },
        seen.exit,
        seen.traces.iter().map(|t| t.1).collect::<Vec<_>>(),
        c["agreed"],
        c["disagreements"],
        c["notChecked"],
        if f.is_empty() { String::new() } else { format!("| failed: {}", f.join("; ")) }
    );
    if !f.is_empty() {
        failed.push(format!("{id}: {}", f.join("; ")));
    }
}

/// The three Small probes (T) of row `id`: case name, number, claim, key.
fn o16_triplet_cases(id: &str, prefix: &str) -> Vec<(String, &'static str, String, char)> {
    let tag = id.to_lowercase();
    [("01", "c/sensor.c::limit".to_string(), 'A'), ("02", "sensor.c::limit".into(), 'M'), ("03", format!("{prefix}/c/sensor.c::limit"), 'M')]
        .into_iter()
        .map(|(n, claim, key)| (format!("{tag}-{n}"), n, claim, key))
        .collect()
}

/// The three Small probes (T): exact, the exact file without the symbol,
/// and `prefix` in front of the right path.
fn o16_triplet(id: &str, cwd: &Path, docs: &O16Docs, prefix: &str, ev: &Path, failed: &mut Vec<String>) {
    for (case, n, claim, key) in o16_triplet_cases(id, prefix) {
        let seen = o16_case(cwd, docs, &case, "LLR-M", &claim, false, ev);
        o16_score(&format!("{id}.{n}"), key, "LLR-M", &seen, "c/sensor.c::limit", failed);
    }
}

fn o16_done(group: &str, n: usize, failed: &[String]) {
    assert!(failed.is_empty(), "{group}: {} of {n} failed:\n{}", failed.len(), failed.join("\n"));
}

/// A Small project at `t/<rel>` (S), its repository at `t/<git>` when
/// given, built in S/build, prepared and collected, ingested with `--run`
/// from S, its roots checked.
struct O16Run {
    t: PathBuf,
    s: PathBuf,
    run: PathBuf,
    ev: PathBuf,
    v: Value,
}

fn o16_small_run(t: &Path, rel: &str, git_at: Option<&str>, files: &[(String, String)]) -> Option<O16Run> {
    let llvm = o16_tools()?;
    let t = t.canonicalize().unwrap();
    let s = t.join(rel);
    o16_write(&s, files);
    if let Some(g) = git_at {
        o16_commit(&t.join(g));
    }
    o16_build(&llvm, &s, &s.join("build"), &[]);
    let cov = o16_prepare(&s, &s.join("build"), None);
    let out = t.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let run = out.join("run");
    o16_collect(&s, &cov, &run);
    let ev = out.join("evidence.json");
    let v = o16_ingest(&s, &["--run", &run.display().to_string()], &ev);
    o16_roots_hold(&v, &s, git_at.map(|g| t.join(g)).as_deref());
    Some(O16Run { t, s, run, ev, v })
}

/// CFG-01 and CFG-02: the same Small project at the repository's top and
/// one folder below it give the same code links (and CFG-03/04 are the
/// 22 path checks, ownership_claim_paths_*).
#[test]
fn o16_cfg01_02_the_git_boundary_does_not_move_the_source_root() {
    let mut failed = Vec::new();
    for (id, rel, git) in [("CFG-01", "project", "project"), ("CFG-02", "repo/project", "repo")] {
        let t = tempfile::tempdir().unwrap();
        let Some(r) = o16_small_run(t.path(), rel, Some(git), &o16_small(O16_SMALL)) else { return };
        o16_triplet(id, &r.s, &O16Docs::at(&r.s), "project", &r.ev, &mut failed);
    }
    o16_done("CFG-01/02", 6, &failed);
}

/// CFG-05: a package of a monorepo with a tagged `limit` in a sibling
/// package that is never in this target. CFG-07: an unbuilt
/// project/c/sensor.c beneath S, defining an untagged `limit`, in a target
/// of its own that is not built.
#[test]
fn o16_cfg05_07_a_monorepo_package_owns_only_its_own_sources() {
    let mut failed = Vec::new();
    let t = tempfile::tempdir().unwrap();
    let tp = t.path().canonicalize().unwrap();
    write(&tp.join("g/apps/backup/c/sensor.c"), "/* @satisfies LLR-M */\nint limit(int x) { return x + 2; }\n");
    let Some(r) = o16_small_run(&tp, "g/apps/avionics/controller", Some("g"), &o16_small(O16_SMALL)) else { return };
    o16_triplet("CFG-05", &r.s, &O16Docs::at(&r.s), "controller", &r.ev, &mut failed);
    let t = tempfile::tempdir().unwrap();
    let mut files = o16_small(O16_SMALL);
    files[0].1.push_str("add_library(decoy STATIC EXCLUDE_FROM_ALL project/c/sensor.c)\n");
    files.push(("project/c/sensor.c".into(), "int limit(int x) { return x + 3; }\n".into()));
    let Some(r) = o16_small_run(t.path(), "repo/project", Some("repo"), &files) else { return };
    assert!(!r.v["files"].as_array().unwrap().iter().any(|f| f["display"] == "project/c/sensor.c"), "the decoy target is not built");
    o16_triplet("CFG-07", &r.s, &O16Docs::at(&r.s), "project", &r.ev, &mut failed);
    o16_done("CFG-05/07", 6, &failed);
}

/// CFG-06: the package is a Git submodule of an outer repository, so G is
/// S; the revision recorded is the inner checkout's.
#[test]
fn o16_cfg06_a_submodule_package_records_its_own_revision() {
    let mut failed = Vec::new();
    let Some(llvm) = o16_tools() else { return };
    let t = tempfile::tempdir().unwrap();
    let tp = t.path().canonicalize().unwrap();
    let inner = tp.join("inner");
    o16_write(&inner, &o16_small(O16_SMALL));
    // the documents are part of the package, committed with it, so the
    // scoring leaves both checkouts clean
    for (case, _, claim, _) in o16_triplet_cases("CFG-06", "controller") {
        O16Docs::at(&inner).write(&case, "LLR-M", &claim, false);
    }
    o16_commit(&inner);
    let outer = tp.join("outer");
    write(&outer.join("README"), "outer\n");
    o16_commit(&outer);
    git(&outer, &["-c", "protocol.file.allow=always", "submodule", "add", "-q", &inner.display().to_string(), "apps/avionics/controller"]);
    git(&outer, &["commit", "-qm", "submodule"]);
    let s = outer.join("apps/avionics/controller");
    // both checkouts clean, by Git's own account
    let clean = |at: &Path| {
        let out = Command::new("git").current_dir(at).args(["status", "--porcelain", "--ignore-submodules=none"]).output().unwrap();
        assert!(out.status.success(), "git status in {}", at.display());
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    o16_build(&llvm, &s, &s.join("build"), &[]);
    let cov = o16_prepare(&s, &s.join("build"), Some(&tp.join("builds")));
    for at in [&outer, &s] {
        assert_eq!(clean(at), "", "{} is clean before collection", at.display());
    }
    let run = tp.join("out/run");
    std::fs::create_dir_all(run.parent().unwrap()).unwrap();
    o16_collect(&s, &cov, &run);
    let ev = tp.join("out/evidence.json");
    let v = o16_ingest(&s, &["--run", &run.display().to_string()], &ev);
    o16_roots_hold(&v, &s, Some(&s));
    let head = Command::new("git").current_dir(&s).args(["rev-parse", "HEAD"]).output().unwrap();
    assert!(head.status.success());
    let head = String::from_utf8(head.stdout).unwrap();
    let rev = &v["provenance"]["sourceRevision"];
    let id_ok = rev["id"]["revision"] == head.trim();
    eprintln!("CFG-06 revision {} id {}", if id_ok { "PASS" } else { "FAIL" }, head.trim());
    if !id_ok {
        failed.push(format!("CFG-06: the revision recorded is not the inner checkout's: {rev}"));
    }
    o16_triplet("CFG-06", &s, &O16Docs::at(&s), "controller", &ev, &mut failed);
    for at in [&outer, &s] {
        let said = clean(at);
        if !said.is_empty() {
            failed.push(format!("CFG-06: {} is not clean after scoring: {said}", at.display()));
        }
    }
    o16_done("CFG-06", 3, &failed);
}

/// CFG-08: the O-03 static and global under one S, both tagged LLR-M: one
/// code-ambiguous naming both places, in claims and trace.
#[test]
fn o16_cfg08_two_measured_places_under_one_root_are_ambiguous() {
    let mut failed = Vec::new();
    let t = tempfile::tempdir().unwrap();
    let files = vec![
        (
            "CMakeLists.txt".to_string(),
            "cmake_minimum_required(VERSION 3.21)\nproject(example C)\nenable_testing()\nadd_executable(example main.c a/sensor.c c/sensor.c)\nadd_test(NAME right COMMAND example)\n".to_string(),
        ),
        ("a/sensor.c".into(), "/* @satisfies LLR-M */\nstatic int limit(int x) { return x + 1; }\nint left(int x) { return limit(x); }\n".into()),
        ("c/sensor.c".into(), "/* @satisfies LLR-M */\nint limit(int x) { return x; }\n".into()),
        ("main.c".into(), "int limit(int); int left(int);\nint main(void) { return limit(left(0)) != 1; }\n".into()),
    ];
    let Some(r) = o16_small_run(t.path(), "repo/project", Some("repo"), &files) else { return };
    let seen = o16_case(&r.s, &O16Docs::at(&r.s), "cfg-08-01", "LLR-M", "sensor.c::limit", false, &r.ev);
    o16_score("CFG-08.01", 'B', "LLR-M", &seen, "a/sensor.c::limit,c/sensor.c::limit", &mut failed);
    o16_done("CFG-08", 1, &failed);
}

/// CFG-09: a linked worktree (a `.git` file) at a path with spaces.
#[test]
fn o16_cfg09_a_linked_worktree_with_spaces() {
    let mut failed = Vec::new();
    let Some(llvm) = o16_tools() else { return };
    let t = tempfile::tempdir().unwrap();
    let tp = t.path().canonicalize().unwrap();
    let main = tp.join("main");
    o16_write(&main.join("apps/controller"), &o16_small(O16_SMALL));
    o16_commit(&main);
    let wt = tp.join("work tree");
    git(&main, &["worktree", "add", "-q", "--detach", &wt.display().to_string()]);
    assert!(wt.join(".git").is_file(), "a linked worktree has a .git file");
    let s = wt.join("apps/controller");
    o16_build(&llvm, &s, &s.join("build"), &[]);
    let cov = o16_prepare(&s, &s.join("build"), None);
    let run = tp.join("out/run");
    std::fs::create_dir_all(run.parent().unwrap()).unwrap();
    o16_collect(&s, &cov, &run);
    let ev = tp.join("out/evidence.json");
    let v = o16_ingest(&s, &["--run", &run.display().to_string()], &ev);
    o16_roots_hold(&v, &s, Some(&wt));
    o16_triplet("CFG-09", &s, &O16Docs::at(&s), "controller", &ev, &mut failed);
    o16_done("CFG-09", 3, &failed);
}

/// CFG-10 to CFG-12: equivalent explicit roots. CFG-10: ingest from G with
/// `--source-root project`, the trace configuration at G with
/// `source_root = "project"`. CFG-11: an absolute root, the configuration
/// in S/config with `source_root = ".."`. CFG-12: the root through a link.
/// Each records S itself.
#[test]
fn o16_cfg10_12_an_equivalent_explicit_root_is_the_same_root() {
    let mut failed = Vec::new();
    let t = tempfile::tempdir().unwrap();
    let Some(r) = o16_small_run(t.path(), "repo/project", Some("repo"), &o16_small(O16_SMALL)) else { return };
    let g = r.s.parent().unwrap().to_path_buf();
    let run = r.run.display().to_string();
    let recorded_s = |v: &Value, id: &str, failed: &mut Vec<String>| o16_roots_scored(id, v, &r.s, Some(&g), failed);
    let ev10 = r.t.join("out/ev10.json");
    let v = o16_ingest(&g, &["--run", &run, "--source-root", "project"], &ev10);
    recorded_s(&v, "CFG-10", &mut failed);
    let docs = O16Docs { source_root: Some("project".into()), records: "project".into(), ..O16Docs::at(&g) };
    o16_triplet("CFG-10", &g, &docs, "project", &ev10, &mut failed);
    let ev11 = r.t.join("out/ev11.json");
    let v = o16_ingest(&r.t, &["--run", &run, "--source-root", &r.s.display().to_string()], &ev11);
    recorded_s(&v, "CFG-11", &mut failed);
    let docs = O16Docs { source_root: Some("..".into()), ..O16Docs::at(&r.s.join("config")) };
    o16_triplet("CFG-11", &r.t, &docs, "project", &ev11, &mut failed);
    let alias = r.t.join("alias");
    std::os::unix::fs::symlink(&r.s, &alias).unwrap();
    let ev12 = r.t.join("out/ev12.json");
    let v = o16_ingest(&r.t, &["--run", &run, "--source-root", &alias.display().to_string()], &ev12);
    recorded_s(&v, "CFG-12", &mut failed);
    o16_triplet("CFG-12", &r.s, &O16Docs::at(&r.s), "project", &ev12, &mut failed);
    o16_done("CFG-10/11/12", 9, &failed);
}

/// Every entry under `d`, links not followed: its path, kind, link target
/// and content digest. The whole publication folder, not only the file a
/// command was told to write.
fn o16_tree(d: &Path) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let mut stack = vec![d.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let m = std::fs::symlink_metadata(&p).unwrap();
            let name = p.strip_prefix(d).unwrap().display().to_string();
            if m.file_type().is_symlink() {
                out.push((name, "link".into(), std::fs::read_link(&p).unwrap().display().to_string()));
            } else if m.is_dir() {
                out.push((name, "dir".into(), String::new()));
                stack.push(p);
            } else {
                out.push((name, "file".into(), o16_sha(&p)));
            }
        }
    }
    out.sort();
    out
}

/// Does `text` name `p` as a whole path: followed by no further path
/// component (G is a prefix of S, so `contains` would accept S for G).
fn o16_names(text: &str, p: &Path) -> bool {
    let p = p.display().to_string();
    text.match_indices(&p).any(|(i, _)| {
        let mut rest = text[i + p.len()..].chars();
        match rest.next() {
            None => true,
            Some(c) if c == '/' || c.is_alphanumeric() || c == '_' || c == '-' => false,
            Some('.') => !rest.next().is_some_and(char::is_alphanumeric),
            _ => true,
        }
    })
}

/// One refusal (draft 4.1, keys I, J, Q, P).
struct O16Refusal {
    id: String,
    cwd: PathBuf,
    cmd: Vec<String>,
    exit: i32,
    /// paths the message must name, each as a whole path
    names: Vec<PathBuf>,
    /// words the message must hold (an option, a reason, a recovery):
    /// each inner list is alternatives, case ignored
    says: Vec<Vec<String>>,
    /// words it must not hold
    never: Vec<String>,
    /// the start of a line that would be a result
    result: String,
    /// folders that must be as they were
    watch: Vec<PathBuf>,
    /// the prior output: each file absent before the first leg, and holding
    /// exactly these bytes before the second
    sentinels: Vec<(PathBuf, Vec<u8>)>,
}

/// A marker standing for a prior output.
fn o16_marker(p: &Path) -> (PathBuf, Vec<u8>) {
    (p.to_path_buf(), b"prior output\n".to_vec())
}

/// Lists of alternative words, owned.
fn o16_words(lists: &[&[&str]]) -> Vec<Vec<String>> {
    lists.iter().map(|l| l.iter().map(|w| w.to_string()).collect()).collect()
}

/// Run a refusal twice: with no prior output (each sentinel absent), then
/// over prior output (each holding its bytes, digest checked). Each leg:
/// the exit, the message, no result on either stream, and every watched
/// folder as it was.
fn o16_refused(r: &O16Refusal, failed: &mut Vec<String>) {
    let mut f: Vec<String> = Vec::new();
    for leg in ["with no prior output", "over prior output"] {
        for (s, bytes) in &r.sentinels {
            let _ = std::fs::remove_file(s);
            if leg == "over prior output" {
                std::fs::create_dir_all(s.parent().unwrap()).unwrap();
                std::fs::write(s, bytes).unwrap();
                assert_eq!(o16_sha(s), format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(bytes)), "{} holds the prior output", s.display());
            } else {
                assert!(std::fs::symlink_metadata(s).is_err(), "{} is absent", s.display());
            }
        }
        let before: Vec<_> = r.watch.iter().map(|d| o16_tree(d)).collect();
        let args: Vec<&str> = r.cmd.iter().map(String::as_str).collect();
        let (code, stdout, stderr) = o16_bf(&r.cwd, &args);
        let after: Vec<_> = r.watch.iter().map(|d| o16_tree(d)).collect();
        let said = format!("{stdout}\n{stderr}");
        let lower = said.to_lowercase();
        if code != r.exit {
            f.push(format!("{leg}: exit {}, got {code}", r.exit));
        }
        for p in &r.names {
            if !o16_names(&said, p) {
                f.push(format!("{leg}: does not name {}", p.display()));
            }
        }
        for alternatives in &r.says {
            if !alternatives.iter().any(|w| lower.contains(&w.to_lowercase())) {
                f.push(format!("{leg}: says none of {alternatives:?}"));
            }
        }
        for w in &r.never {
            if lower.contains(&w.to_lowercase()) {
                f.push(format!("{leg}: says {w:?}"));
            }
        }
        // a result on either stream: a JSON report or graph, or a result line
        let json = |t: &str| {
            t.contains('{') && (serde_json::from_str::<Value>(t.trim()).is_ok() || t.lines().any(|l| l.trim_start().starts_with('{') || l.trim_start().starts_with("\"")))
        };
        if json(&stdout) || json(&stderr) || (!r.result.is_empty() && said.lines().any(|l| l.starts_with(&r.result))) {
            f.push(format!("{leg}: printed a result"));
        }
        for (d, (b, a)) in r.watch.iter().zip(before.iter().zip(&after)) {
            if b != a {
                let changed: Vec<_> = a.iter().filter(|e| !b.contains(e)).chain(b.iter().filter(|e| !a.contains(e))).collect();
                f.push(format!("{leg}: {} changed: {changed:?}", d.display()));
            }
        }
        if !f.is_empty() {
            f.push(format!("({leg} said: {})", said.trim().lines().last().unwrap_or("")));
        }
    }
    eprintln!("{} {} {}", r.id, if f.is_empty() { "PASS" } else { "FAIL" }, f.join("; "));
    if !f.is_empty() {
        failed.push(format!("{}: {}", r.id, f.join("; ")));
    }
}

/// CFG-13 and CFG-17 (Q): trace refuses a configuration whose source root
/// is not the evidence's (exit 2), and one whose source_root is invalid;
/// a prior sidecar and the evidence are left as they were.
#[test]
fn o16_cfg13_17_trace_refuses_a_root_that_is_not_the_evidences() {
    let mut failed = Vec::new();
    let t = tempfile::tempdir().unwrap();
    let Some(r) = o16_small_run(t.path(), "repo/project", Some("repo"), &o16_small(O16_SMALL)) else { return };
    let g = r.s.parent().unwrap().to_path_buf();
    let ev = r.ev.display().to_string();
    let out = r.ev.parent().unwrap().to_path_buf();
    // a sidecar built under the right configuration, before each refusal
    let (_, good) = O16Docs::at(&r.s).write("cfg-13-good", "LLR-M", "c/sensor.c::limit", false);
    let sidecar = out.join("trace.json");
    let (code, said) = bf(&r.s, &["trace", "build", "--config", &good.display().to_string(), "--evidence", &ev, "-o", &sidecar.display().to_string()]);
    assert_eq!(code, 0, "{said}");
    let prior = vec![(sidecar.clone(), std::fs::read(&sidecar).unwrap())];
    let docs = O16Docs { records: "project".into(), ..O16Docs::at(&g) };
    let (_, toml) = docs.write("cfg-13", "LLR-M", "c/sensor.c::limit", false);
    // the publication folder, and G: the configurations, S and its build
    let watch = vec![out.clone(), g.clone()];
    for profile in ["development", "release"] {
        o16_refused(
            &O16Refusal {
                id: format!("CFG-13.01 {profile}"),
                cwd: g.clone(),
                cmd: ["trace", "check", "--config", &toml.display().to_string(), "--evidence", &ev, "--profile", profile, "--json"].map(String::from).to_vec(),
                exit: 2,
                names: vec![g.clone(), r.s.clone()],
                says: o16_words(&[&["source_root"], &["evidence"]]),
                never: vec![],
                result: String::new(),
                watch: watch.clone(),
                sentinels: prior.clone(),
            },
            &mut failed,
        );
    }
    for (n, value, reason) in [("01", r.s.display().to_string(), "absolute"), ("02", String::new(), "empty"), ("03", "nowhere".into(), "nowhere")] {
        let docs = O16Docs { source_root: Some(value), ..O16Docs::at(&r.s) };
        let (_, toml) = docs.write(&format!("cfg-17-{n}"), "LLR-M", "c/sensor.c::limit", false);
        o16_refused(
            &O16Refusal {
                id: format!("CFG-17.{n}"),
                cwd: r.s.clone(),
                cmd: ["trace", "check", "--config", &toml.display().to_string(), "--evidence", &ev, "--json"].map(String::from).to_vec(),
                exit: 2,
                names: vec![toml.clone()],
                says: o16_words(&[&["source_root"], &[reason]]),
                never: vec![],
                result: String::new(),
                watch: watch.clone(),
                sentinels: prior.clone(),
            },
            &mut failed,
        );
    }
    o16_done("CFG-13/17", 5, &failed);
}

/// CFG-14 to CFG-16 (I) and CFG-37 (J): ingest of a collected run refuses
/// another root than the run's (an ancestor, a clone with the same bytes)
/// and a root that is no folder, before writing anything; a changed run
/// record is an integrity failure, decided before any root is compared.
#[test]
fn o16_cfg14_16_37_ingest_refuses_a_root_that_is_not_the_runs() {
    let mut failed = Vec::new();
    let t = tempfile::tempdir().unwrap();
    let Some(r) = o16_small_run(t.path(), "repo/project", Some("repo"), &o16_small(O16_SMALL)) else { return };
    let g = r.s.parent().unwrap().to_path_buf();
    let pubdir = r.t.join("publish");
    std::fs::create_dir_all(&pubdir).unwrap();
    let out = pubdir.join("refused.json");
    let sidecar = pubdir.join("refused.tags.json");
    let refusal = |id: &str, root: &Path, names: Vec<PathBuf>, says: Vec<Vec<String>>| O16Refusal {
        id: id.to_string(),
        cwd: r.t.clone(),
        cmd: vec!["ingest".into(), "--run".into(), r.run.display().to_string(), "--source-root".into(), root.display().to_string(), "-o".into(), out.display().to_string()],
        exit: 2,
        names,
        says,
        never: vec![],
        result: "wrote ".into(),
        watch: vec![pubdir.clone(), r.run.clone(), r.s.clone()],
        sentinels: vec![o16_marker(&out), o16_marker(&sidecar)],
    };
    let conflict = o16_words(&[&["--source-root"], &["leave", "omit", "drop", "without"]]);
    o16_refused(&refusal("CFG-14.01", &g, vec![g.clone(), r.s.clone()], conflict.clone()), &mut failed);
    let clone = r.t.join("clone");
    o16_write(&clone, &o16_small(O16_SMALL));
    o16_refused(&refusal("CFG-15.01", &clone, vec![clone.clone(), r.s.clone()], conflict.clone()), &mut failed);
    let file = r.t.join("a-file");
    std::fs::write(&file, "x").unwrap();
    let broken = r.t.join("broken");
    std::os::unix::fs::symlink(r.t.join("gone"), &broken).unwrap();
    let invalid = o16_words(&[&["--source-root"], &["not a folder", "not a directory", "does not exist", "no such"]]);
    for (n, root) in [("01", r.t.join("missing")), ("02", file), ("03", broken)] {
        o16_refused(&refusal(&format!("CFG-16.{n}"), &root, vec![root.clone()], invalid.clone()), &mut failed);
    }
    // the checker's own sensitivity: an ingest that writes over the prior
    // output is no refusal, and is caught as one that changed the folder
    let mut control = Vec::new();
    let mut wrote = refusal("control: a write scored as a refusal", &r.s, vec![g.clone()], conflict.clone());
    wrote.cmd = vec!["ingest".into(), "--run".into(), r.run.display().to_string(), "-o".into(), out.display().to_string()];
    o16_refused(&wrote, &mut control);
    let said = control.join(" ");
    assert!(said.contains("changed") && said.contains("printed a result") && said.contains("exit 2, got 0"), "the refusal checker misses a write: {said}");
    let _ = std::fs::remove_file(&out);
    // CFG-37: the record changed to say G, not resealed, and S requested.
    // Compared before the integrity check, the roots would conflict (a
    // configuration refusal); the integrity failure must be the one
    // reported. The run is watched as it stands after the edit.
    assert_ne!(g, r.s);
    let intact = r.t.join("run-intact");
    let cp = Command::new("cp").arg("-R").arg(&r.run).arg(&intact).status().unwrap();
    assert!(cp.success());
    let record = r.run.join("run-record.json");
    let mut rec: Value = serde_json::from_slice(&std::fs::read(&record).unwrap()).unwrap();
    rec["source"]["root"] = Value::String(g.display().to_string());
    std::fs::write(&record, serde_json::to_vec_pretty(&rec).unwrap()).unwrap();
    let mut j = refusal("CFG-37.01", &r.s, vec![r.run.clone()], o16_words(&[&["the record was changed"]]));
    j.exit = 3;
    j.never = vec!["--source-root".into()];
    o16_refused(&j, &mut failed);
    // the check's own sensitivity: a configuration refusal is not it
    let mut control = Vec::new();
    let mut config_first = refusal("control: a configuration refusal scored as J", &r.t.join("missing"), vec![intact.clone()], o16_words(&[&["the record was changed"]]));
    config_first.cmd[2] = intact.display().to_string();
    config_first.exit = 3;
    config_first.never = vec!["--source-root".into()];
    config_first.watch = vec![pubdir.clone(), intact.clone()];
    o16_refused(&config_first, &mut control);
    let said = control.join(" ");
    assert!(said.contains("exit 3, got") && said.contains("says none of [\"the record was changed\"]"), "the integrity check accepts a configuration refusal: {said}");
    o16_done("CFG-14/15/16/37", 6, &failed);
}

/// CFG-18 and CFG-19: a plain import of the run's merged export, with an
/// explicit root from outside G, and with none from S (the working
/// directory), the claims reviewed from outside G.
#[test]
fn o16_cfg18_19_a_plain_import_keeps_its_root() {
    let mut failed = Vec::new();
    let t = tempfile::tempdir().unwrap();
    let Some(r) = o16_small_run(t.path(), "repo/project", Some("repo"), &o16_small(O16_SMALL)) else { return };
    let export = r.run.join("coverage.json");
    assert!(export.is_file(), "the run's merged export");
    let exe = r.s.join("build/example");
    let outside = r.t.join("out");
    let ev18 = outside.join("ev18.json");
    let v = o16_ingest(&outside, &["--coverage", &export.display().to_string(), "--object", &exe.display().to_string(), "--source-root", &r.s.display().to_string()], &ev18);
    o16_roots_scored("CFG-18", &v, &r.s, Some(&r.t.join("repo")), &mut failed);
    o16_triplet("CFG-18", &outside, &O16Docs::at(&r.s), "project", &ev18, &mut failed);
    let ev19 = outside.join("ev19.json");
    let v = o16_ingest(&r.s, &["--coverage", &export.display().to_string(), "--object", &exe.display().to_string()], &ev19);
    o16_roots_scored("CFG-19", &v, &r.s, Some(&r.t.join("repo")), &mut failed);
    o16_triplet("CFG-19", &outside, &O16Docs::at(&r.s), "project", &ev19, &mut failed);
    o16_done("CFG-18/19", 6, &failed);
}

/// CFG-20: the analysis build in a peer of G with a space in its name, the
/// coverage build in the default area, run and evidence outside G.
/// CFG-21: an ignored analysis build under G outside S, --builds outside G
/// and B, and an unbuilt c/sensor.c decoy in B.
#[test]
fn o16_cfg20_21_an_external_analysis_build_keeps_the_source_root() {
    let mut failed = Vec::new();
    let Some(llvm) = o16_tools() else { return };
    for id in ["CFG-20", "CFG-21"] {
        let t = tempfile::tempdir().unwrap();
        let tp = t.path().canonicalize().unwrap();
        let g = tp.join("repo");
        let s = g.join("project");
        o16_write(&s, &o16_small(O16_SMALL));
        let (b, builds) = if id == "CFG-20" {
            (tp.join("analysis build"), None)
        } else {
            write(&g.join(".gitignore"), "/out-of-tree/\n");
            (g.join("out-of-tree"), Some(tp.join("builds")))
        };
        o16_commit(&g);
        o16_build(&llvm, &s, &b, &[]);
        if id == "CFG-21" {
            write(&b.join("c/sensor.c"), "/* @satisfies LLR-M */\nint limit(int x) { return x + 4; }\n");
        }
        let cov = o16_prepare(&s, &b, builds.as_deref());
        let run = tp.join("out/run");
        std::fs::create_dir_all(run.parent().unwrap()).unwrap();
        o16_collect(&s, &cov, &run);
        let ev = tp.join("out/evidence.json");
        let v = o16_ingest(&tp, &["--run", &run.display().to_string()], &ev);
        o16_roots_scored(id, &v, &s, Some(&g), &mut failed);
        o16_triplet(id, &tp, &O16Docs::at(&s), "project", &ev, &mut failed);
    }
    o16_done("CFG-20/21", 6, &failed);
}

/// CFG-22 (P): prepare refuses a --builds destination inside G, inside the
/// external analysis build, and through a link into G, and changes nothing:
/// not G, not B, not the destination, not a prior marker there.
#[test]
fn o16_cfg22_prepare_refuses_an_unsafe_destination() {
    let mut failed = Vec::new();
    let Some(llvm) = o16_tools() else { return };
    let t = tempfile::tempdir().unwrap();
    let tp = t.path().canonicalize().unwrap();
    let g = tp.join("repo");
    let s = g.join("project");
    o16_write(&s, &o16_small(O16_SMALL));
    write(&g.join(".gitignore"), "/inside/\n/builds/\n");
    o16_commit(&g);
    let b = tp.join("analysis");
    o16_build(&llvm, &s, &b, &[]);
    std::fs::create_dir_all(g.join("inside")).unwrap();
    let link = tp.join("link");
    std::os::unix::fs::symlink(g.join("inside"), &link).unwrap();
    for (n, dest, real) in [("01", g.join("builds"), g.join("builds")), ("02", b.join("builds"), b.join("builds")), ("03", link.join("builds"), g.join("inside/builds"))] {
        o16_refused(
            &O16Refusal {
                id: format!("CFG-22.{n}"),
                cwd: s.clone(),
                cmd: vec!["prepare".into(), "--analysis-build".into(), b.display().to_string(), "--builds".into(), dest.display().to_string()],
                exit: 2,
                names: vec![],
                says: vec![
                    vec!["--builds".into()],
                    vec![real.display().to_string(), dest.display().to_string()],
                    vec!["inside".into(), "checkout".into(), "analysis build".into()],
                    vec!["beside".into(), "outside".into()],
                ],
                never: vec![],
                result: "prepared   ".into(),
                watch: vec![g.clone(), b.clone(), tp.join("repo-builds")],
                sentinels: vec![o16_marker(&real.join("butterfly-coverage.json"))],
            },
            &mut failed,
        );
        let _ = std::fs::remove_dir_all(&real);
    }
    o16_done("CFG-22", 3, &failed);
}

/// CFG-23: c/sensor.c reads a configured header from the build folder; the
/// header is recorded, by path in the coverage build and by the bytes both
/// builds generated, and adds no candidate for limit.
#[test]
fn o16_cfg23_a_configured_header_adds_no_candidate() {
    let mut failed = Vec::new();
    let t = tempfile::tempdir().unwrap();
    let mut files = o16_small(O16_SMALL);
    files[0].1 = "cmake_minimum_required(VERSION 3.21)\nproject(example C)\nenable_testing()\nconfigure_file(limit.h.in limit_config.h)\nadd_executable(example main.c sensor.c c/sensor.c)\ntarget_include_directories(example PRIVATE ${CMAKE_CURRENT_BINARY_DIR})\nadd_test(NAME right COMMAND example)\n".into();
    files.push(("limit.h.in".into(), "#define LIMIT_OFFSET 0\n".into()));
    files[2].1 = "#include \"limit_config.h\"\n/* @satisfies LLR-M */\nint limit(int x) { return x + LIMIT_OFFSET; }\n".into();
    let Some(r) = o16_small_run(t.path(), "repo/project", Some("repo"), &files) else { return };
    let in_b = o16_sha(&r.s.join("build/limit_config.h"));
    let header: Vec<&Value> = r.v["provenance"]["inputs"].as_array().unwrap().iter().filter(|i| i["path"].as_str().is_some_and(|p| p.ends_with("/limit_config.h"))).collect();
    let ok = header.len() == 1
        && header[0]["role"] == "source"
        && header[0]["path"].as_str().is_some_and(|p| p.contains("/repo-builds/cov-") && Path::new(p).is_file() && o16_sha(Path::new(p)) == in_b)
        && header[0]["sha256"] == in_b;
    eprintln!("CFG-23 header recorded {}: {header:?}", if ok { "PASS" } else { "FAIL" });
    if !ok {
        failed.push(format!("CFG-23.01: the configured header is not recorded with the bytes both builds generated: {header:?}"));
    }
    let header_ids: Vec<usize> =
        r.v["files"].as_array().unwrap().iter().enumerate().filter(|(_, f)| f["display"].as_str().is_some_and(|d| d.ends_with("limit_config.h"))).map(|(i, _)| i).collect();
    if r.v["functions"].as_array().unwrap().iter().any(|g| g["name"] == "limit" && header_ids.iter().any(|&i| g["fileId"] == i)) {
        failed.push("CFG-23.01: the header holds a candidate for limit".into());
    }
    let seen = o16_case(&r.s, &O16Docs::at(&r.s), "cfg-23-01", "LLR-M", "c/sensor.c::limit", false, &r.ev);
    o16_score("CFG-23.01", 'A', "LLR-M", &seen, "c/sensor.c::limit", &mut failed);
    o16_done("CFG-23", 1, &failed);
}

/// Evidence `ev` changed by `edit`, written beside it as `name`, its
/// summary brought in line with the edited records as the evidence checker
/// derives them, and then validated: `check` loads it with no complaint.
fn o16_edited(ev: &Path, name: &str, edit: impl FnOnce(&mut Value)) -> PathBuf {
    let mut v: Value = serde_json::from_slice(&std::fs::read(ev).unwrap()).unwrap();
    edit(&mut v);
    let out = ev.with_file_name(name);
    std::fs::write(&out, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
    for _ in 0..40 {
        let (_, said) = bf(out.parent().unwrap(), &["check", "--no-resolutions", &out.display().to_string()]);
        let Some(rest) = said.split("summary.").nth(1) else { break };
        let Some((field, rest)) = rest.split_once(" is ") else { break };
        let Some(derived) = rest.split("the records derive ").nth(1).and_then(|r| r.split(':').next()).and_then(|n| n.trim().parse::<u64>().ok()) else { break };
        v["summary"][field] = Value::from(derived);
        std::fs::write(&out, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
    }
    let (code, said) = bf(out.parent().unwrap(), &["check", "--no-resolutions", &out.display().to_string()]);
    assert_eq!(code, 0, "the edited evidence {name} is valid: {said}");
    out
}

/// Write `text` at `path` on disk and make the evidence file `f` that file:
/// its path, label, lines and digest, all of the same bytes.
fn o16_rehome(f: &mut Value, path: &Path, shown: &str, text: &str) {
    write(path, text);
    f["path"] = Value::String(path.display().to_string());
    f["display"] = Value::String(shown.into());
    f["text"] = Value::Array(text.lines().map(|l| Value::String(l.into())).collect());
    f["sha256"] = Value::String(o16_sha(path));
}

/// A copy of the file of `display` and its functions, appended with new
/// ids: the copy's file id and function ids.
fn o16_copy_file(v: &mut Value, display: &str) -> (usize, Vec<usize>) {
    let files = v["files"].as_array_mut().unwrap();
    let i = files.iter().position(|f| f["display"] == display).unwrap();
    let id = files.len();
    let mut f = files[i].clone();
    f["id"] = Value::from(id);
    let funcs = v["functions"].as_array_mut().unwrap();
    let next = funcs.len();
    let copies: Vec<Value> = funcs.iter().filter(|g| g["fileId"] == i).cloned().collect();
    let mut ids = Vec::new();
    for (n, mut g) in copies.into_iter().enumerate() {
        g["id"] = Value::from(next + n);
        g["fileId"] = Value::from(id);
        if g.get("tests").is_some() {
            g["tests"] = Value::Array(vec![]);
        }
        ids.push(next + n);
        funcs.push(g);
    }
    f["functionIds"] = Value::Array(ids.iter().map(|&n| Value::from(n)).collect());
    v["files"].as_array_mut().unwrap().push(f);
    (id, ids)
}

/// CFG-24 and CFG-36, model fixtures from the real Small evidence: an
/// untagged file-local `limit` in G/project2/c/sensor.c, outside S, shown
/// with the same label c/sensor.c beside the in-root one, in both orders
/// (CFG-24: only the in-root file resolves), and as the only c/sensor.c
/// (CFG-36: nothing does). The outside file is on disk with the bytes the
/// evidence gives for it.
#[test]
fn o16_cfg24_36_a_file_outside_the_root_never_owns_a_claim() {
    let mut failed = Vec::new();
    let t = tempfile::tempdir().unwrap();
    let Some(r) = o16_small_run(t.path(), "repo/project", Some("repo"), &o16_small(O16_SMALL)) else { return };
    let outside = r.t.join("repo/project2/c/sensor.c");
    let untagged = "/* outside the project */\nstatic int limit(int x) { return x; }\n";
    for (order, after) in [("after", true), ("before", false)] {
        let ev24 = o16_edited(&r.ev, &format!("ev24-{order}.json"), |v| {
            let i = v["files"].as_array().unwrap().iter().position(|f| f["display"] == "c/sensor.c").unwrap();
            let (copy, ids) = o16_copy_file(v, "c/sensor.c");
            // `after`: the copy is the outside file; `before`: the original
            // entry is, and the copy is the in-root file
            let (out_file, out_fns): (usize, Vec<usize>) = if after {
                (copy, ids)
            } else {
                let originals: Vec<usize> = v["functions"].as_array().unwrap().iter().filter(|g| g["fileId"] == i).map(|g| g["id"].as_u64().unwrap() as usize).collect();
                (i, originals)
            };
            o16_rehome(&mut v["files"][out_file], &outside, "c/sensor.c", untagged);
            for n in out_fns {
                v["functions"][n]["requirements"] = Value::Array(vec![]);
                v["functions"][n]["mangled"] = Value::String("project2/c/sensor.c:limit".into());
                v["functions"][n]["name"] = Value::String("limit".into());
            }
        });
        let seen = o16_case(&r.s, &O16Docs::at(&r.s), &format!("cfg-24-01-{order}"), "LLR-M", "c/sensor.c::limit", false, &ev24);
        o16_score(&format!("CFG-24.01 ({order})"), 'A', "LLR-M", &seen, "c/sensor.c::limit", &mut failed);
    }
    let ev36 = o16_edited(&r.ev, "ev36.json", |v| {
        let i = v["files"].as_array().unwrap().iter().position(|f| f["display"] == "c/sensor.c").unwrap();
        o16_rehome(&mut v["files"][i], &outside, "../project2/c/sensor.c", untagged);
        for g in v["functions"].as_array_mut().unwrap().iter_mut().filter(|g| g["fileId"] == i) {
            g["requirements"] = Value::Array(vec![]);
            g["mangled"] = Value::String("project2/c/sensor.c:limit".into());
        }
    });
    let seen = o16_case(&r.s, &O16Docs::at(&r.s), "cfg-36-01", "LLR-M", "c/sensor.c::limit", false, &ev36);
    o16_score("CFG-36.01", 'F', "LLR-M", &seen, "", &mut failed);
    o16_done("CFG-24/36", 3, &failed);
}

/// The test `right` of the evidence, and its outcome in the run's results.
fn o16_right(v: &Value, run: &Path) -> (Value, String) {
    let test = v["tests"].as_array().and_then(|t| t.iter().find(|x| x["name"] == "right")).cloned().unwrap_or(Value::Null);
    let outcome = std::fs::read_to_string(run.join("results.jsonl"))
        .unwrap()
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(|l| l["test"] == "right")
        .map(|l| l["outcome"].as_str().unwrap_or("").to_string())
        .unwrap_or_default();
    (test, outcome)
}

/// A diagnostic run (D): its reason recorded for the run collected, the
/// test's passing verdict kept, the aggregate as measured, and no
/// execution credited to the test.
fn o16_diagnostic(id: &str, v: &Value, run: &Path, names: &str, failed: &mut Vec<String>) {
    let run_id = serde_json::from_slice::<Value>(&std::fs::read(run.join("run-record.json")).unwrap()).unwrap()["run_id"].clone();
    let diag = v["provenance"]["diagnosticRuns"].as_array().cloned().unwrap_or_default();
    let (test, outcome) = o16_right(v, run);
    let s = &v["summary"];
    let mut f = Vec::new();
    if !(diag.len() == 1 && diag[0]["run"] == run_id && diag[0]["reasons"].as_array().is_some_and(|r| !r.is_empty())) {
        f.push(format!("the run's diagnostic reason: {diag:?}"));
    }
    if !names.is_empty() && !diag.iter().any(|d| d["reasons"].to_string().contains(names)) {
        f.push(format!("the reason names {names}"));
    }
    if outcome != "pass" {
        f.push(format!("right's verdict kept as pass, got {outcome:?}"));
    }
    if !test["execution"].is_null() {
        f.push(format!("no execution credited to right: {}", test["execution"]));
    }
    if !(s["linesTotal"] == 3 && s["linesCovered"] == 3 && s["functionsExecuted"] == 3) {
        f.push(format!("the aggregate as measured: {s}"));
    }
    eprintln!("{id} diagnostic run {} {}", if f.is_empty() { "PASS" } else { "FAIL" }, f.join("; "));
    if !f.is_empty() {
        failed.push(format!("{id}: {}", f.join("; ")));
    }
}

/// CFG-25 and CFG-26: a source archive with no Git: the code links stand,
/// the run is diagnostic, and a named test is not checked. CFG-27: a dirty
/// tracked source, the reason naming it. CFG-28: a clean run credits the
/// named test, through execution e1 of that run, with measured reach of the
/// tagged line.
#[test]
fn o16_cfg25_28_revision_decides_test_credit_never_code_links() {
    let mut failed = Vec::new();
    // CFG-25, CFG-26
    let t = tempfile::tempdir().unwrap();
    let Some(r) = o16_small_run(t.path(), "archive/project", None, &o16_small(O16_SMALL)) else { return };
    o16_diagnostic("CFG-25", &r.v, &r.run, "", &mut failed);
    o16_triplet("CFG-25", &r.s, &O16Docs::at(&r.s), "project", &r.ev, &mut failed);
    let seen = o16_case(&r.s, &O16Docs::at(&r.s), "cfg-26-01", "LLR-M", "c/sensor.c::limit", true, &r.ev);
    o16_score("CFG-26.01", 'D', "LLR-M", &seen, "c/sensor.c::limit", &mut failed);
    // CFG-27
    let Some(llvm) = o16_tools() else { return };
    let t = tempfile::tempdir().unwrap();
    let tp = t.path().canonicalize().unwrap();
    let g = tp.join("repo");
    let s = g.join("project");
    o16_write(&s, &o16_small(O16_SMALL));
    o16_commit(&g);
    write(&s.join("sensor.c"), "int base(int x) { return x + 0; }\n");
    o16_build(&llvm, &s, &s.join("build"), &[]);
    let cov = o16_prepare(&s, &s.join("build"), None);
    let run = tp.join("out/run");
    std::fs::create_dir_all(run.parent().unwrap()).unwrap();
    o16_collect(&s, &cov, &run);
    let ev = tp.join("out/evidence.json");
    let v = o16_ingest(&s, &["--run", &run.display().to_string()], &ev);
    o16_roots_hold(&v, &s, Some(&g));
    o16_diagnostic("CFG-27", &v, &run, "project/sensor.c", &mut failed);
    let seen = o16_case(&s, &O16Docs::at(&s), "cfg-27-01", "LLR-M", "c/sensor.c::limit", true, &ev);
    o16_score("CFG-27.01", 'D', "LLR-M", &seen, "c/sensor.c::limit", &mut failed);
    // CFG-28
    let t = tempfile::tempdir().unwrap();
    let Some(r) = o16_small_run(t.path(), "repo/project", Some("repo"), &o16_small(O16_SMALL)) else { return };
    let seen = o16_case(&r.s, &O16Docs::at(&r.s), "cfg-28-01", "LLR-M", "c/sensor.c::limit", true, &r.ev);
    o16_score("CFG-28.01", 'Y', "LLR-M", &seen, "c/sensor.c::limit", &mut failed);
    let run_id = serde_json::from_slice::<Value>(&std::fs::read(r.run.join("run-record.json")).unwrap()).unwrap()["run_id"].clone();
    let (test, outcome) = o16_right(&r.v, &r.run);
    let x = &test["execution"];
    let fid = r.v["files"].as_array().unwrap().iter().position(|f| f["display"] == "c/sensor.c").unwrap();
    let limit_line = r.v["functions"].as_array().unwrap().iter().find(|g| g["fileId"] == fid && g["name"] == "limit").map(|g| g["lineStart"].as_u64().unwrap()).unwrap();
    let mut f = Vec::new();
    if !(x["adapter"] == "generic" && x["run"] == run_id && x["execution"] == "e1" && x["test"] == "right") {
        f.push(format!("right is bound to execution e1 of {run_id}: {x}"));
    }
    if x["resultsSha256"] != o16_sha(&r.run.join("results.jsonl")) || x["exportSha256"] != o16_sha(&r.run.join("executions/e1/coverage.json")) {
        f.push("the binding's digests are the run's results and e1's export".into());
    }
    if outcome != "pass" {
        f.push(format!("right passed, got {outcome:?}"));
    }
    let reach = test["lines"][fid.to_string()]
        .as_array()
        .is_some_and(|ranges| ranges.iter().any(|r| r[0].as_u64().unwrap_or(u64::MAX) <= limit_line && limit_line <= r[1].as_u64().unwrap_or(0)));
    if !reach {
        f.push(format!("right reached c/sensor.c line {limit_line}: {}", test["lines"]));
    }
    eprintln!("CFG-28 execution and reach {} {}", if f.is_empty() { "PASS" } else { "FAIL" }, f.join("; "));
    if !f.is_empty() {
        failed.push(format!("CFG-28.01: {}", f.join("; ")));
    }
    o16_done("CFG-25..28", 6, &failed);
}

/// CFG-29 and CFG-30 on a real project whose tagged `reached` is in
/// src/demo.c: claims and trace read the same bytes. CFG-29: the root is
/// recorded and the label shortened to `demo.c`; the root decides
/// `src/demo.c`. CFG-30: no root recorded, every label the file's whole
/// path from one root, as every Butterfly ingest writes it: that identity
/// decides, never the Git root above it.
#[test]
fn o16_cfg29_30_a_recorded_root_or_identity_decides() {
    let mut failed = Vec::new();
    let t = tempfile::tempdir().unwrap();
    let files = vec![
        (
            "CMakeLists.txt".to_string(),
            "cmake_minimum_required(VERSION 3.21)\nproject(example C)\nenable_testing()\nadd_executable(example main.c src/demo.c)\nadd_test(NAME right COMMAND example)\n"
                .to_string(),
        ),
        ("src/demo.c".into(), "/* @satisfies REQ-1 */\nint reached(int x) { return x; }\n".into()),
        ("main.c".into(), "int reached(int);\nint main(void) { return reached(1) != 1; }\n".into()),
    ];
    let Some(r) = o16_small_run(t.path(), "repo/project", Some("repo"), &files) else { return };
    let labels: Vec<&str> = r.v["files"].as_array().unwrap().iter().filter_map(|f| f["display"].as_str()).collect();
    assert!(labels.contains(&"src/demo.c") && labels.contains(&"main.c"), "{labels:?}");
    let ev29 = o16_edited(&r.ev, "ev29.json", |v| {
        for f in v["files"].as_array_mut().unwrap() {
            if f["display"] == "src/demo.c" {
                f["display"] = Value::String("demo.c".into());
            }
        }
    });
    let seen = o16_case(&r.s, &O16Docs::at(&r.s), "cfg-29-01", "REQ-1", "src/demo.c::reached", false, &ev29);
    o16_score("CFG-29.01", 'A', "REQ-1", &seen, "src/demo.c::reached", &mut failed);
    let ev30 = o16_edited(&r.ev, "ev30.json", |v| {
        v["provenance"].as_object_mut().unwrap().remove("sourceRoot");
    });
    let seen = o16_case(&r.s, &O16Docs::at(&r.s), "cfg-30-01", "REQ-1", "src/demo.c::reached", false, &ev30);
    o16_score("CFG-30.01", 'A', "REQ-1", &seen, "src/demo.c::reached", &mut failed);
    o16_done("CFG-29/30", 2, &failed);
}

/// CFG-31 (L): evidence written before the source root was recorded, of a
/// project one folder below its repository, its files shown by name only,
/// so the repository's top and the project's folder both fit it and give a
/// different owner: the link is not checked, in claims and trace. The
/// fixture is shown to be ambiguous first: with either root recorded, the
/// two claims get different answers. CFG-32: saved evidence reviewed from
/// another folder holding a decoy c/sensor.c.
#[test]
fn o16_cfg31_32_a_root_the_evidence_cannot_establish_is_not_guessed() {
    let mut failed = Vec::new();
    let t = tempfile::tempdir().unwrap();
    let Some(r) = o16_small_run(t.path(), "repo/project", Some("repo"), &o16_small(O16_SMALL)) else { return };
    let g = r.s.parent().unwrap().to_path_buf();
    let short = |v: &mut Value| {
        for f in v["files"].as_array_mut().unwrap() {
            let base = f["display"].as_str().unwrap().rsplit('/').next().unwrap().to_string();
            f["display"] = Value::String(base);
        }
    };
    let claims = ["sensor.c::limit", "project/c/sensor.c::limit"];
    let under = |root: &Path, name: &str| {
        let root = root.display().to_string();
        o16_edited(&r.ev, name, |v| {
            short(v);
            v["provenance"]["sourceRoot"] = Value::String(root);
        })
    };
    let (at_s, at_g) = (under(&r.s, "at-s.json"), under(&g, "at-g.json"));
    for (n, claim) in claims.iter().enumerate() {
        let a = o16_case(&r.s, &O16Docs::at(&r.s), &format!("cfg-31-s-{n}"), "LLR-M", claim, false, &at_s);
        let b = o16_case(&r.s, &O16Docs::at(&r.s), &format!("cfg-31-g-{n}"), "LLR-M", claim, false, &at_g);
        assert_ne!(a.claims["agreed"], b.claims["agreed"], "{claim}: the two roots that fit give different answers");
    }
    let legacy = o16_edited(&r.ev, "legacy.json", |v| {
        v["provenance"].as_object_mut().unwrap().remove("sourceRoot");
        short(v);
    });
    for (n, claim) in claims.iter().enumerate() {
        let seen = o16_case(&r.s, &O16Docs::at(&r.s), &format!("cfg-31-0{}", n + 1), "LLR-M", claim, false, &legacy);
        o16_score(&format!("CFG-31.0{}", n + 1), 'L', "LLR-M", &seen, "", &mut failed);
    }
    let elsewhere = r.t.join("elsewhere");
    write(&elsewhere.join("c/sensor.c"), "/* @satisfies LLR-M */\nint limit(int x) { return x + 5; }\n");
    let moved = elsewhere.join("evidence.json");
    std::fs::copy(&r.ev, &moved).unwrap();
    o16_triplet("CFG-32", &elsewhere, &O16Docs::at(&r.s), "project", &moved, &mut failed);
    o16_done("CFG-31/32", 5, &failed);
}

/// CFG-33 to CFG-35 and CFG-44: spellings, in G/project. Absolute, drive,
/// UNC and above-root paths name nothing; `.`, `//` and inner `..` are the
/// same path; components compare case-sensitively and whole; a link in the
/// checkout does not retarget a claim.
#[test]
fn o16_cfg33_35_44_claim_spellings() {
    let mut failed = Vec::new();
    let t = tempfile::tempdir().unwrap();
    let Some(llvm) = o16_tools() else { return };
    let tp = t.path().canonicalize().unwrap();
    let g = tp.join("repo");
    let s = g.join("project");
    o16_write(&s, &o16_small(O16_SMALL));
    std::os::unix::fs::symlink("c", s.join("alias")).unwrap();
    o16_commit(&g);
    o16_build(&llvm, &s, &s.join("build"), &[]);
    let cov = o16_prepare(&s, &s.join("build"), None);
    let run = tp.join("out/run");
    std::fs::create_dir_all(run.parent().unwrap()).unwrap();
    o16_collect(&s, &cov, &run);
    let ev = tp.join("out/evidence.json");
    let v = o16_ingest(&s, &["--run", &run.display().to_string()], &ev);
    o16_roots_hold(&v, &s, Some(&g));
    let docs = O16Docs::at(&s);
    let cases: &[(&str, &str, char)] = &[
        ("CFG-33.01", "C:/c/sensor.c::limit", 'M'),
        ("CFG-33.02", "C:\\c\\sensor.c::limit", 'M'),
        ("CFG-33.03", "//server/share/c/sensor.c::limit", 'M'),
        ("CFG-33.04", "../project/c/sensor.c::limit", 'M'),
        ("CFG-33.05", "../../project/c/sensor.c::limit", 'M'),
        ("CFG-34.01", "./c//sensor.c::limit", 'A'),
        ("CFG-34.02", "c/./sensor.c::limit", 'A'),
        ("CFG-34.03", "c/../c/sensor.c::limit", 'A'),
        ("CFG-35.01", "C/sensor.c::limit", 'M'),
        ("CFG-35.02", "c/Sensor.c::limit", 'M'),
        ("CFG-35.03", "ensor.c::limit", 'M'),
        ("CFG-35.04", "project2/c/sensor.c::limit", 'M'),
        ("CFG-44.01", "alias/sensor.c::limit", 'M'),
    ];
    for (id, claim, key) in cases {
        let seen = o16_case(&s, &docs, &id.to_lowercase().replace('.', "-"), "LLR-M", claim, false, &ev);
        o16_score(id, *key, "LLR-M", &seen, "c/sensor.c::limit", &mut failed);
    }
    o16_done("CFG-33/34/35/44", cases.len(), &failed);
}

/// CFG-38 and CFG-39: O-13-root and O-13-in in G/project, owners known and
/// unknown (checked before scoring): trace's exclusion never lets the exact
/// file fall through, and claims (which takes no trace exclusion) sees the
/// unfiltered tier.
#[test]
fn o16_cfg38_39_scope_in_a_nested_project() {
    let mut failed = Vec::new();
    for (id, variant, exclude, key, place) in [("CFG-38", "root", r#"["sensor.c"]"#, 'X', ""), ("CFG-39", "pair", r#"["a/**", "b/**", "other/**"]"#, 'Z', "c/sensor.c::limit")] {
        let t = tempfile::tempdir().unwrap();
        let files: Vec<(String, String)> = ownership_files(variant).into_iter().filter(|(n, _)| !n.ends_with(".yaml") && !n.ends_with(".toml")).collect();
        let Some(r) = o16_small_run(t.path(), "repo/project", Some("repo"), &files) else { return };
        let cov = std::fs::read_dir(r.t.join("repo-builds")).unwrap().flatten().map(|e| e.path()).find(|p| p.file_name().unwrap().to_string_lossy().starts_with("cov-")).unwrap();
        for (n, unknown) in [("01", false), ("02", true)] {
            let (ev, v) = if unknown {
                std::fs::rename(reference_of(&cov), r.t.join("reference-away")).unwrap();
                let run = r.t.join("out/run-unknown");
                o16_collect(&r.s, &cov, &run);
                let ev = r.t.join("out/unknown.json");
                let v = o16_ingest(&r.s, &["--run", &run.display().to_string()], &ev);
                (ev, v)
            } else {
                (r.ev.clone(), r.v.clone())
            };
            let w = v["provenance"]["unmeasuredFunctions"].as_array().cloned().unwrap_or_default();
            assert!(w.len() == 1 && w[0]["name"] == "sensor.c:limit" && w[0]["ownersKnown"].as_bool().unwrap_or(false) == !unknown, "{id}.{n}: owner state: {w:?}");
            let docs = O16Docs { exclude: exclude.into(), ..O16Docs::at(&r.s) };
            let seen = o16_case(&r.s, &docs, &format!("{}-{n}", id.to_lowercase()), "LLR-U", "sensor.c::limit", false, &ev);
            o16_score(&format!("{id}.{n}"), key, "LLR-U", &seen, place, &mut failed);
        }
    }
    o16_done("CFG-38/39", 4, &failed);
}

/// CFG-40: the exact sensor.c is not in the export but is a recorded owner
/// of a withheld sensor.c:limit: the claim is measurement-ambiguous, and
/// the measured c/sensor.c::limit, outside that tier, stays
/// tagged-not-claimed (key V; decision 1 of the freeze review of 2c437de).
/// CFG-41 (U): no owners recorded, and a claim of missing/sensor.c, which
/// no analysed file is.
#[test]
fn o16_cfg40_41_the_owner_inventory_under_a_known_root() {
    let mut failed = Vec::new();
    let t = tempfile::tempdir().unwrap();
    let mut files = o16_small("main.c c/sensor.c");
    files[3].1 = "int limit(int);\nint main(void) { return limit(1) != 1; }\n".into();
    let Some(r) = o16_small_run(t.path(), "repo/project", Some("repo"), &files) else { return };
    assert!(r.s.join("sensor.c").is_file() && !r.v["files"].as_array().unwrap().iter().any(|f| f["display"] == "sensor.c"), "sensor.c is on disk, not in the export");
    let owner = r.s.join("sensor.c").display().to_string();
    let withheld = |known: bool| serde_json::json!([{ "name": "sensor.c:limit", "files": if known { vec![owner.clone()] } else { vec![] }, "ownersKnown": known, "requirements": [], "reason": "two functions share the profile name sensor.c:limit" }]);
    let ev40 = o16_edited(&r.ev, "ev40.json", |v| v["provenance"]["unmeasuredFunctions"] = withheld(true));
    let seen = o16_case(&r.s, &O16Docs::at(&r.s), "cfg-40-01", "LLR-M", "sensor.c::limit", false, &ev40);
    o16_score("CFG-40.01", 'V', "LLR-M", &seen, "", &mut failed);
    let ev41 = o16_edited(&r.ev, "ev41.json", |v| v["provenance"]["unmeasuredFunctions"] = withheld(false));
    let seen = o16_case(&r.s, &O16Docs::at(&r.s), "cfg-41-01", "LLR-U", "missing/sensor.c::limit", false, &ev41);
    o16_score("CFG-41.01", 'U', "LLR-U", &seen, "", &mut failed);
    o16_done("CFG-40/41", 2, &failed);
}

/// CFG-42: Small in C++ on Linux (extern "C" functions), G/project.
#[cfg(target_os = "linux")]
#[test]
fn o16_cfg42_the_linux_cpp_control() {
    let mut failed = Vec::new();
    let t = tempfile::tempdir().unwrap();
    let files: Vec<(String, String)> = vec![
        ("CMakeLists.txt".into(), "cmake_minimum_required(VERSION 3.21)\nproject(example CXX)\nenable_testing()\nadd_executable(example main.cpp sensor.cpp c/sensor.cpp)\nadd_test(NAME right COMMAND example)\n".into()),
        ("sensor.cpp".into(), "extern \"C\" int base(int x) { return x; }\n".into()),
        ("c/sensor.cpp".into(), "/* @satisfies LLR-M */\nextern \"C\" int limit(int x) { return x; }\n".into()),
        ("main.cpp".into(), "extern \"C\" int limit(int); extern \"C\" int base(int);\nint main() { return limit(base(1)) != 1; }\n".into()),
    ];
    let Some(r) = o16_small_run(t.path(), "repo/project", Some("repo"), &files) else { return };
    let docs = O16Docs::at(&r.s);
    for (n, claim, key) in [("01", "c/sensor.cpp::limit", 'A'), ("02", "sensor.cpp::limit", 'M'), ("03", "project/c/sensor.cpp::limit", 'M')] {
        let seen = o16_case(&r.s, &docs, &format!("cfg-42-{n}"), "LLR-M", claim, false, &r.ev);
        o16_score(&format!("CFG-42.{n}"), key, "LLR-M", &seen, "c/sensor.cpp::limit", &mut failed);
    }
    o16_done("CFG-42", 3, &failed);
}

/// CFG-43: the positive suffix control. With the file holding `base`
/// renamed base.c, the only sensor.c is c/sensor.c, and `sensor.c::limit`
/// resolves there: a resolver that refuses every suffix fails it.
#[test]
fn o16_cfg43_a_shorter_claim_resolves_by_its_suffix() {
    let mut failed = Vec::new();
    let t = tempfile::tempdir().unwrap();
    let mut files = o16_small("main.c base.c c/sensor.c");
    files[1].0 = "base.c".into();
    let Some(r) = o16_small_run(t.path(), "repo/project", Some("repo"), &files) else { return };
    let seen = o16_case(&r.s, &O16Docs::at(&r.s), "cfg-43-01", "LLR-M", "sensor.c::limit", false, &r.ev);
    o16_score("CFG-43.01", 'A', "LLR-M", &seen, "c/sensor.c::limit", &mut failed);
    o16_done("CFG-43", 1, &failed);
}

/// The O-16 oracle rejects the substitutions of the freeze review of
/// 2c437de, and accepts the right answer: an omission of another
/// requirement or function, a diagnostic of another requirement or test, a
/// legacy link credited through its claim, an unexpected trace status
/// behind a parseable report, another profile.
#[test]
fn o16_oracle_rejects_substitutions() {
    let trace = |profile: &str, code: i32, outcome: &str, findings: &[&str], ob: &str, reason: &str| {
        let resolution = if outcome == "resolved" {
            serde_json::json!({ "outcome": outcome, "place": { "file": "c/sensor.c", "function": "limit" } })
        } else {
            serde_json::json!({ "outcome": outcome, "reason": "the claim names no analysed function" })
        };
        let tr = serde_json::json!({
            "exit": code,
            "settings": { "profile": profile },
            "edges": [{ "requirement": "LLR-M", "source": { "kind": "yaml" }, "resolution": resolution }],
            "findings": findings.iter().map(|c| serde_json::json!({ "id": "LLR-M", "code": c })).collect::<Vec<_>>(),
            "obligations": [{ "item": "LLR-M", "obligation": "O-LLR-CODE", "outcome": ob, "reason": reason }],
        });
        (if profile == "development" { "development" } else { "release" }, code, tr, String::new())
    };
    let both =
        |outcome: &str, findings: &[&str], ob: &str, reason: &str| vec![trace("development", 3, outcome, findings, ob, reason), trace("release", 3, outcome, findings, ob, reason)];
    let seen = |claim: &str, exit: i32, claims: Value, traces| O16Seen { claim: claim.into(), exit, claims, claims_err: String::new(), traces };
    let entry = |kind: &str, req: &str, claimed: &str, said: &str| serde_json::json!({ "kind": kind, "requirement": req, "claimed": claimed, "measured": said, "reason": said });
    let missing = "no function of that name in that file was analysed";
    let tag = "`limit` is tagged with it in the source";
    // M
    let m = |omission: Value, traces| {
        seen(
            "sensor.c::limit",
            3,
            serde_json::json!({ "agreed": [], "notChecked": [], "disagreements": [entry("code-not-found", "LLR-M", "sensor.c::limit", missing), omission] }),
            traces,
        )
    };
    let m_traces = || both("unresolved", &["TR-K-01"], "satisfied", "satisfied by tag");
    assert_eq!(o16_judge('M', "LLR-M", &m(entry("tagged-not-claimed", "LLR-M", "not in the document's traceability", tag), m_traces()), "c/sensor.c::limit"), Vec::<String>::new());
    for (what, s) in [
        ("an omission of another requirement", m(entry("tagged-not-claimed", "LLR-W", "not in the document's traceability", tag), m_traces())),
        ("an omission of another function", m(entry("tagged-not-claimed", "LLR-M", "not in the document's traceability", "`other` is tagged with it in the source"), m_traces())),
        (
            "a trace status that is no gate result",
            m(entry("tagged-not-claimed", "LLR-M", "x", tag), vec![trace("development", 1, "unresolved", &["TR-K-01"], "satisfied", "by tag"), m_traces().remove(1)]),
        ),
        (
            "a report of another profile",
            m(
                entry("tagged-not-claimed", "LLR-M", "x", tag),
                vec![("development", 3, trace("release", 3, "unresolved", &["TR-K-01"], "satisfied", "by tag").2, String::new()), m_traces().remove(1)],
            ),
        ),
        ("credit through the missing claim", m(entry("tagged-not-claimed", "LLR-M", "x", tag), both("unresolved", &["TR-K-01"], "satisfied", "satisfied by claim"))),
    ] {
        assert!(!o16_judge('M', "LLR-M", &s, "c/sensor.c::limit").is_empty(), "M accepts {what}");
    }
    let mut dup = m(entry("tagged-not-claimed", "LLR-M", "x", tag), m_traces());
    dup.claims["disagreements"].as_array_mut().unwrap().push(entry("tagged-not-claimed", "LLR-M", "x", tag));
    assert!(!o16_judge('M', "LLR-M", &dup, "c/sensor.c::limit").is_empty(), "M accepts an omission twice");
    // D
    let d = |req: &str, test: &str| {
        seen(
            "c/sensor.c::limit",
            0,
            serde_json::json!({ "agreed": [], "disagreements": [], "notChecked": [entry("run-diagnostic", req, test, "run collect-1 is diagnostic, so no test claim is checked from it")] }),
            both("resolved", &[], "satisfied", "satisfied by claim"),
        )
    };
    assert_eq!(o16_judge('D', "LLR-M", &d("LLR-M", "right"), "c/sensor.c::limit"), Vec::<String>::new());
    assert!(!o16_judge('D', "LLR-M", &d("LLR-X", "right"), "c/sensor.c::limit").is_empty(), "D accepts another requirement");
    assert!(!o16_judge('D', "LLR-M", &d("LLR-M", "different-test"), "c/sensor.c::limit").is_empty(), "D accepts another test");
    // L
    let l = |traces| {
        seen(
            "sensor.c::limit",
            0,
            serde_json::json!({ "agreed": [], "disagreements": [], "notChecked": [entry("root-unavailable", "LLR-M", "sensor.c::limit", "the evidence does not record its source root; ingest again with --source-root")] }),
            traces,
        )
    };
    assert_eq!(o16_judge('L', "LLR-M", &l(both("unresolved", &[], "satisfied", "satisfied by tag")), ""), Vec::<String>::new());
    assert!(!o16_judge('L', "LLR-M", &l(both("unresolved", &[], "satisfied", "satisfied by claim")), "").is_empty(), "L accepts credit through the uncertain claim");
    assert!(!o16_judge('L', "LLR-M", &l(both("unresolved", &["TR-K-01"], "satisfied", "satisfied by tag")), "").is_empty(), "L accepts a definite miss");
    // A
    let a = |agreed: &str| {
        seen("c/sensor.c::limit", 0, serde_json::json!({ "agreed": [agreed], "disagreements": [], "notChecked": [] }), both("resolved", &[], "satisfied", "satisfied by claim"))
    };
    assert_eq!(o16_judge('A', "LLR-M", &a("LLR-M"), "c/sensor.c::limit"), Vec::<String>::new());
    assert!(!o16_judge('A', "LLR-M", &a("LLR-W"), "c/sensor.c::limit").is_empty(), "A accepts another requirement");
    assert!(!o16_judge('A', "LLR-M", &a("LLR-M"), "a/sensor.c::limit").is_empty(), "A accepts another place");
    // a message naming only S never names G, its prefix
    assert!(!o16_names("is not the root /t/repo/project the run recorded", Path::new("/t/repo")));
    assert!(o16_names("--source-root /t/repo: not the root /t/repo/project", Path::new("/t/repo")));
    assert!(o16_names("given /t/repo.", Path::new("/t/repo")) && !o16_names("given /t/repo.c", Path::new("/t/repo")));
}

// Regressions of the review of 51e3c49 (written by the reviewer): one
// source-root identity for claims and trace, kept as saved.
// Reuse the existing O-16 Small project and its approved trace policy.
/// V1 snapshot rule: a project changed since ingest makes its evidence
/// stale, refused with exit 3 and no result -- no credit, as a refusal or a
/// withheld link gives none.
fn review_stale(exit: i32, out: &Value, err: &str) -> bool {
    exit == 3 && out.is_null() && err.contains("project changes detected")
}

fn review_no_rebase(legacy: bool) {
    let t = tempfile::tempdir().unwrap();
    let r = o16_small_run(t.path(), "repo/project", Some("repo"), &o16_small(O16_SMALL)).expect("real C fixture required");
    let g = r.s.parent().unwrap();
    let claim = "project/c/sensor.c::limit";
    let ev = if legacy {
        o16_edited(&r.ev, "legacy.json", |v| {
            v["provenance"].as_object_mut().unwrap().remove("sourceRoot");
        })
    } else {
        r.ev.clone()
    };
    let control = o16_case(&r.t, &O16Docs::at(&r.s), "right-root", "LLR-U", claim, false, &ev);
    assert_eq!(control.exit, 3);
    assert_eq!(control.claims["disagreements"][0]["kind"], "code-not-found");
    for (_, _, tr, _) in &control.traces {
        assert!(tr["obligations"].as_array().unwrap().iter().any(|o| o["item"] == "LLR-U" && o["obligation"] == "O-LLR-CODE" && o["outcome"] == "gap"));
    }
    if !legacy {
        std::fs::rename(&r.s, g.join("saved_project")).unwrap();
        std::os::unix::fs::symlink(".", &r.s).unwrap();
    }
    let seen = o16_case(&r.t, &O16Docs::at(g), "parent-root", "LLR-U", claim, false, &ev);
    if !legacy {
        std::fs::remove_file(&r.s).unwrap();
    }
    assert_eq!(seen.exit, 3);
    assert!(review_stale(seen.exit, &seen.claims, &seen.claims_err) || seen.claims["disagreements"][0]["kind"] == "code-not-found");
    let mut failures = Vec::new();
    for (profile, status, tr, err) in seen.traces {
        let refused = status == 2 && tr.is_null() && err.contains("source_root") || review_stale(status, &tr, &err);
        let withheld = legacy
            && (status == 0 || status == 3)
            && tr["edges"]
                .as_array()
                .is_some_and(|es| es.iter().any(|e| e["requirement"] == "LLR-U" && e["source"]["kind"] == "yaml" && e["resolution"]["outcome"] == "unresolved"))
            && tr["obligations"].as_array().is_some_and(|os| os.iter().any(|o| o["item"] == "LLR-U" && o["obligation"] == "O-LLR-CODE" && o["outcome"] == "notChecked"));
        if !refused && !withheld {
            let ob = tr["obligations"].as_array().and_then(|os| os.iter().find(|o| o["item"] == "LLR-U" && o["obligation"] == "O-LLR-CODE"));
            failures.push(format!("{profile} exit {status}: {ob:?} {err}"));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn review_legacy_identity_cannot_be_rebased_by_config() {
    review_no_rebase(true);
}

#[test]
fn review_saved_root_cannot_be_rebased_by_a_later_alias() {
    review_no_rebase(false);
}

// O-16 root decision controls. Append to a disposable copy of coverage_build.rs.
fn review_identity_decision(r: &O16Run, ev: &Path, k: &Path, label: &str, claim: &str) -> bool {
    let seen = o16_case(&r.t, &O16Docs::at(k), label, "LLR-U", claim, false, ev);
    eprintln!("OBS {label} {claim} claims={} agreed={} disagreements={} unchecked={}", seen.exit, seen.claims["agreed"], seen.claims["disagreements"], seen.claims["notChecked"]);
    if !review_stale(seen.exit, &seen.claims, &seen.claims_err) {
        assert!(seen.claims["agreed"].as_array().unwrap().is_empty());
        assert!(seen.claims["disagreements"][0]["kind"] == "code-not-found" || seen.claims["notChecked"][0]["kind"] == "root-unavailable");
    }
    assert_eq!(seen.traces.len(), 2);
    let mut ok = true;
    for (profile, code, tr, err) in seen.traces {
        let edge = tr["edges"].as_array().and_then(|v| v.iter().find(|e| e["requirement"] == "LLR-U" && e["source"]["kind"] == "yaml"));
        let ob = tr["obligations"].as_array().and_then(|v| v.iter().find(|o| o["item"] == "LLR-U" && o["obligation"] == "O-LLR-CODE"));
        eprintln!(
            "EDGE {label} {profile} exit={code} target={} decision={} reason={} err={}",
            edge.map(|e| e["resolution"].to_string()).unwrap_or_default(),
            ob.map(|o| o["outcome"].to_string()).unwrap_or_default(),
            ob.map(|o| o["reason"].to_string()).unwrap_or_default(),
            err.trim()
        );
        ok &= (code == 2 && tr.is_null() && err.contains("source_root"))
            || review_stale(code, &tr, &err)
            || ((code == 0 || code == 3)
                && edge.is_some_and(|e| e["resolution"]["outcome"] == "unresolved")
                && ob.is_some_and(|o| o["outcome"] == "gap" || o["outcome"] == "notChecked"));
    }
    ok
}

#[test]
fn review_flat_legacy_parent_config() {
    let t = tempfile::tempdir().unwrap();
    let mut files = o16_small("main.c sensor.c");
    files.remove(1);
    files[1].0 = "sensor.c".to_string();
    files[2].1 = "int limit(int);\nint main(void) {return limit(1)!=1;}\n".to_string();
    let r = o16_small_run(t.path(), "repo/project", Some("repo"), &files).unwrap();
    let g = r.s.parent().unwrap();
    let legacy = o16_edited(&r.ev, "legacy.json", |v| {
        v["provenance"].as_object_mut().unwrap().remove("sourceRoot");
    });
    let claim = "project/sensor.c::limit";
    assert!(review_identity_decision(&r, &r.ev, g, "flat-current", claim));
    assert!(review_identity_decision(&r, &legacy, &r.s, "flat-intended", claim));
    assert!(review_identity_decision(&r, &legacy, g, "flat-legacy-parent", claim));
}

#[test]
fn review_replaced_ancestor() {
    let t = tempfile::tempdir().unwrap();
    let r = o16_small_run(t.path(), "repo/apps/repo", Some("repo"), &o16_small(O16_SMALL)).unwrap();
    let g = r.t.join("repo");
    let claim = "apps/repo/c/sensor.c::limit";
    assert!(review_identity_decision(&r, &r.ev, &r.s, "ancestor-intended", claim));
    assert!(review_identity_decision(&r, &r.ev, &g, "ancestor-before", claim));
    let apps = g.join("apps");
    std::fs::rename(&apps, g.join("saved-apps")).unwrap();
    std::os::unix::fs::symlink(&r.t, &apps).unwrap();
    let result = review_identity_decision(&r, &r.ev, &g, "ancestor-after", claim);
    std::fs::remove_file(&apps).unwrap();
    assert!(result);
}

#[test]
fn review_external_stays_external() {
    let t = tempfile::tempdir().unwrap();
    let r = o16_small_run(t.path(), "repo/project", Some("repo"), &o16_small(O16_SMALL)).unwrap();
    let outside = r.t.join("repo/project2/c/sensor.c");
    let untagged = "/* outside the project */\nstatic int limit(int x) { return x; }\n";
    let ev = o16_edited(&r.ev, "ev36.json", |v| {
        let i = v["files"].as_array().unwrap().iter().position(|f| f["display"] == "c/sensor.c").unwrap();
        o16_rehome(&mut v["files"][i], &outside, "../project2/c/sensor.c", untagged);
        for g in v["functions"].as_array_mut().unwrap().iter_mut().filter(|g| g["fileId"] == i) {
            g["requirements"] = Value::Array(vec![]);
            g["mangled"] = Value::String("project2/c/sensor.c:limit".into());
        }
    });
    assert!(review_identity_decision(&r, &ev, &r.s, "outside-before", "c/sensor.c::limit"));
    std::fs::rename(&outside, outside.with_extension("old")).unwrap();
    std::os::unix::fs::symlink(r.s.join("c/sensor.c"), &outside).unwrap();
    assert!(review_identity_decision(&r, &ev, &r.s, "outside-after", "c/sensor.c::limit"));
}

/// Found in our own scope review after a96be5b: a project built through a
/// link (as /tmp is /private/tmp on macOS, or a linked checkout) has its
/// files recorded as the compiler named them, through the link. The root
/// recorded with them must name them the same way, or every file falls
/// outside it: the exact claim must still agree, in claims and trace, from
/// a configuration in the folder as the build named it.
#[test]
fn o16_a_project_built_through_a_link_keeps_its_files_under_its_root() {
    let Some(llvm) = o16_tools() else { return };
    let mut failed = Vec::new();
    let t = tempfile::tempdir().unwrap();
    let tp = t.path().canonicalize().unwrap();
    let real = tp.join("real");
    o16_write(&real.join("project"), &o16_small(O16_SMALL));
    o16_commit(&real);
    let alias = tp.join("alias");
    std::os::unix::fs::symlink(&real, &alias).unwrap();
    let s = alias.join("project");
    o16_build(&llvm, &s, &s.join("build"), &[]);
    let cov = o16_prepare(&s, &s.join("build"), Some(&tp.join("builds")));
    let run = tp.join("out/run");
    std::fs::create_dir_all(run.parent().unwrap()).unwrap();
    o16_collect(&s, &cov, &run);
    let ev = tp.join("out/evidence.json");
    let v = o16_ingest(&s, &["--run", &run.display().to_string()], &ev);
    let root = v["provenance"]["sourceRoot"].as_str().unwrap_or("").to_string();
    let paths: Vec<&str> = v["files"].as_array().unwrap().iter().filter_map(|f| f["path"].as_str()).collect();
    if !paths.iter().all(|p| Path::new(p).starts_with(&root)) {
        failed.push(format!("the recorded root {root} does not name the files as recorded: {paths:?}"));
    }
    o16_triplet("LINK", &s, &O16Docs::at(&s), "project", &ev, &mut failed);
    o16_done("project built through a link", 3, &failed);
}

/// V1 support rule (agreed after the review of a96be5b): every ingest is a
/// snapshot of the project. A source edited, deleted, moved with its
/// project folder, or replaced by a link to other bytes after ingest makes
/// the evidence stale: claims and trace under both profiles refuse with
/// exit 3, print no result and ask for fresh evidence, and the evidence is
/// left as it is. With the project restored, the same claim agrees again.
#[test]
fn o16_a_changed_project_makes_its_evidence_stale() {
    let mut failed = Vec::new();
    let t = tempfile::tempdir().unwrap();
    let Some(r) = o16_small_run(t.path(), "repo/project", Some("repo"), &o16_small(O16_SMALL)) else { return };
    let docs = O16Docs::at(&r.s);
    let before = std::fs::read(&r.ev).unwrap();
    let sensor = r.s.join("c/sensor.c");
    let kept = std::fs::read(&sensor).unwrap();
    let elsewhere = r.t.join("elsewhere.c");
    std::fs::write(&elsewhere, "int limit(int x) { return x; }\n").unwrap();
    let moved = r.s.with_file_name("project-moved");
    type Step<'a> = Box<dyn Fn() + 'a>;
    let changes: Vec<(&str, Step, Step)> = vec![
        ("edited", Box::new(|| std::fs::write(&sensor, [kept.as_slice(), b"/* edited */\n"].concat()).unwrap()), Box::new(|| std::fs::write(&sensor, &kept).unwrap())),
        ("deleted", Box::new(|| std::fs::remove_file(&sensor).unwrap()), Box::new(|| std::fs::write(&sensor, &kept).unwrap())),
        ("moved", Box::new(|| std::fs::rename(&r.s, &moved).unwrap()), Box::new(|| std::fs::rename(&moved, &r.s).unwrap())),
        (
            "a link to other bytes",
            Box::new(|| {
                std::fs::remove_file(&sensor).unwrap();
                std::os::unix::fs::symlink(&elsewhere, &sensor).unwrap();
            }),
            Box::new(|| {
                std::fs::remove_file(&sensor).unwrap();
                std::fs::write(&sensor, &kept).unwrap();
            }),
        ),
    ];
    for (what, change, restore) in &changes {
        change();
        // the configuration and documents live outside the project, so a
        // moved project leaves them in place
        let outside = O16Docs { records: String::new(), ..O16Docs::at(&r.t) };
        let (yaml, _) = outside.write(&format!("stale-{}", what.replace(' ', "-")), "LLR-M", "c/sensor.c::limit", false);
        let toml = r.t.join(format!("stale-{}.toml", what.replace(' ', "-")));
        std::fs::write(
            &toml,
            format!(
                "[trace]\nlevel = \"C\"\ncode_link = \"either\"\nsource_root = \"repo/project\"\n[trace.files]\nrecords = [{:?}]\n",
                yaml.file_name().unwrap().to_string_lossy()
            ),
        )
        .unwrap();
        let reqfile = r.t.join("stale-req.json");
        let (code, out) = bf(&r.t, &["requirements", &yaml.display().to_string(), "-o", &reqfile.display().to_string()]);
        assert_eq!(code, 0, "{out}");
        let mut calls = vec![("claims", vec!["claims".to_string(), r.ev.display().to_string(), "--requirements".into(), reqfile.display().to_string(), "--json".into()])];
        for profile in ["development", "release"] {
            calls.push((
                profile,
                ["trace", "check", "--config", &toml.display().to_string(), "--evidence", &r.ev.display().to_string(), "--profile", profile, "--json"].map(String::from).to_vec(),
            ));
        }
        for (who, args) in calls {
            let a: Vec<&str> = args.iter().map(String::as_str).collect();
            let (code, stdout, stderr) = o16_bf(&r.t, &a);
            // and says how the file changed
            let how = match *what {
                "edited" => "c/sensor.c: edited: line",
                "deleted" => "c/sensor.c: deleted:",
                "moved" => "the project folder is not there",
                _ => "c/sensor.c: c/sensor.c is a link to",
            };
            let ok = code == 3 && !stdout.contains('{') && stderr.contains("project changes detected") && stderr.contains("Rebuild and rerun your tests") && stderr.contains(how);
            eprintln!("STALE {what} {who} {} exit {code}", if ok { "PASS" } else { "FAIL" });
            if !ok {
                failed.push(format!("{what}, {who}: exit {code}: {}", stderr.trim()));
            }
        }
        restore();
        if std::fs::read(&r.ev).unwrap() != before {
            failed.push(format!("{what}: the evidence changed"));
        }
    }
    // the project as it was measured: the exact claim agrees again
    o16_triplet("STALE-RESTORED", &r.s, &docs, "project", &r.ev, &mut failed);
    o16_done("stale evidence", 4 * 3 + 3, &failed);
}

/// The viewer under the same V1 rule: with the project edited after ingest,
/// `/api/trace` and the claims in `/api/gates` give no current result. They
/// say which file changed and how (the lines edited, where a moved file's
/// bytes went), and keep the previous results only as historical.
#[test]
fn o16_the_viewer_marks_a_changed_project_historical_and_says_how() {
    let t = tempfile::tempdir().unwrap();
    let Some(r) = o16_small_run(t.path(), "repo/project", Some("repo"), &o16_small(O16_SMALL)) else { return };
    let outside = O16Docs { records: String::new(), ..O16Docs::at(&r.t) };
    let (yaml, _) = outside.write("viewer", "LLR-M", "c/sensor.c::limit", false);
    std::fs::write(
        r.t.join("butterfly.toml"),
        format!("[trace]\nlevel = \"C\"\ncode_link = \"either\"\nsource_root = \"repo/project\"\n[trace.files]\nrecords = [{:?}]\n", yaml.file_name().unwrap().to_string_lossy()),
    )
    .unwrap();
    let stem = r.ev.file_stem().unwrap().to_string_lossy().into_owned();
    let reqs = r.ev.with_file_name(format!("{stem}.requirements.json"));
    let (code, out) = bf(&r.t, &["requirements", &yaml.display().to_string(), "-o", &reqs.display().to_string()]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = bf(&r.t, &["trace", "build", "--evidence", &r.ev.display().to_string()]);
    assert_eq!(code, 0, "{out}");
    let mut srv = common::serve(std::process::Command::new(env!("CARGO_BIN_EXE_butterfly")).current_dir(&r.t).arg("serve").args([
        r.ev.to_str().unwrap(),
        "--trace",
        "trace.json",
        "--source-root",
        r.t.to_str().unwrap(),
    ]));
    let get = |srv: &mut common::Server, path: &str| -> Value {
        let (code, body) = common::get(srv, path);
        assert_eq!(code, 200, "{path}: {body}");
        serde_json::from_str(&body).unwrap()
    };
    // as measured: current, and the claim agrees
    let tr = get(&mut srv, "/api/trace");
    assert_eq!(tr["state"], "current", "{tr}");
    let g = get(&mut srv, "/api/gates");
    assert_eq!(g["claims"]["agreed"], serde_json::json!(["LLR-M"]), "{g}");
    assert_eq!(g["projectChanges"], serde_json::json!([]), "{g}");

    // edited: line 2 of c/sensor.c
    let sensor = r.s.join("c/sensor.c");
    let kept = std::fs::read_to_string(&sensor).unwrap();
    let mut lines: Vec<&str> = kept.lines().collect();
    let edited_line = format!("{} /* edited */", lines[1]);
    lines[1] = &edited_line;
    std::fs::write(&sensor, lines.join("\n") + "\n").unwrap();
    // a trace answer is kept as long as a freshness answer (5 s)
    std::thread::sleep(std::time::Duration::from_millis(5600));
    let tr = get(&mut srv, "/api/trace");
    assert_eq!(tr["state"], "project-changed", "{tr}");
    let how = tr["projectChanges"][0]["how"].as_str().unwrap_or_default().to_string();
    assert_eq!(tr["projectChanges"][0]["file"], "c/sensor.c", "{tr}");
    assert!(how.starts_with("edited: line 2 differ"), "says which line: {how}");
    assert_eq!(tr["historical"]["state"], "current", "the previous results are kept: {tr}");
    assert!(tr.get("report").is_none() && tr.get("view").is_none(), "no current result: {tr}");
    let g = get(&mut srv, "/api/gates");
    assert!(g["claims"].is_null(), "no current claims: {g}");
    assert_eq!(g["historicalClaims"]["agreed"], serde_json::json!(["LLR-M"]), "{g}");
    assert_eq!(g["projectChanges"][0]["how"], how.as_str(), "{g}");

    // renamed: the bytes measured are now at c/renamed.c
    std::fs::write(&sensor, &kept).unwrap();
    std::fs::rename(&sensor, r.s.join("c/renamed.c")).unwrap();
    let g = get(&mut srv, "/api/gates");
    assert_eq!(g["projectChanges"][0]["how"], "moved or renamed: its bytes are now at c/renamed.c", "{g}");
    std::fs::rename(r.s.join("c/renamed.c"), &sensor).unwrap();
    let g = get(&mut srv, "/api/gates");
    assert_eq!(g["claims"]["agreed"], serde_json::json!(["LLR-M"]), "restored: {g}");
}

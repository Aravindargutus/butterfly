// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The project's source revision, read at ingest and verified against the
//! bytes ingest read (#300).
//!
//! Every case builds a real git repository in a temporary directory. The
//! state is judged by comparing the files the build used with HEAD's tree,
//! by content -- so the controls here also show plain `git status` being
//! fooled (assume-unchanged) or running a program (core.fsmonitor), where
//! butterfly is not.

use butterfly_ingest::helper::Bounds;
use butterfly_ingest::revision::{inspect, BuildFile, Recorded, Request};
use butterfly_model::revision::{Change, SourceRevision, SourceState, Vcs, LIST_CAP};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

// ---- scaffolding --------------------------------------------------------

fn scratch(tag: &str) -> PathBuf {
    let d = butterfly_testsupport::scratch_dir(&format!("rev-{tag}"));
    d.canonicalize().unwrap()
}

fn git_exe() -> PathBuf {
    butterfly_ingest::provenance::resolve_on_path("git").expect("git is needed to build the test repositories")
}

/// Run git for the test's own setup, isolated from the operator's global
/// and system configuration so a `commit.gpgsign` there cannot break it.
fn g(dir: &Path, args: &[&str]) -> String {
    let out = Command::new(git_exe())
        .current_dir(dir)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .args(["-c", "init.defaultBranch=main", "-c", "advice.addEmbeddedRepo=false", "-c", "protocol.file.allow=always"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?} in {}: {}", dir.display(), String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim_end().to_string()
}

fn write(dir: &Path, rel: &str, text: impl AsRef<[u8]>) {
    let p = dir.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

/// A repository holding `files`, committed.
fn repo_with(tag: &str, files: &[(&str, &str)]) -> PathBuf {
    let d = scratch(tag);
    g(&d, &["init", "-q"]);
    for (p, t) in files {
        write(&d, p, t);
    }
    g(&d, &["add", "-A"]);
    g(&d, &["commit", "-q", "-m", "one"]);
    d
}

fn standard() -> PathBuf {
    repo_with("std", &[("src/a.c", "int a(void) {\n  return 1;\n}\n"), ("src/inc.h", "#define X 1\n"), ("README.md", "readme\n")])
}

/// Inspect as ingest does: `read` files are passed with the bytes ingest
/// read (the coverage file list); `dwarf` files are named only, and the
/// layer reads them itself (headers the DWARF line tables name).
fn inspect_with(start: &Path, read: &[PathBuf], dwarf: &[PathBuf], git: Option<PathBuf>, bounds: Bounds) -> SourceRevision {
    let bytes: Vec<Vec<u8>> = read.iter().map(|p| fs::read(p).unwrap()).collect();
    let mut files: Vec<BuildFile> =
        read.iter().zip(&bytes).map(|(p, b)| BuildFile { path: p.clone(), bytes: Some(b.as_slice()), recorded: Recorded::Nothing, spelled: None }).collect();
    files.extend(dwarf.iter().map(|p| BuildFile { path: p.clone(), bytes: None, recorded: Recorded::Nothing, spelled: None }));
    let mut req = Request::new(start.to_path_buf(), files);
    req.git = git;
    req.bounds = bounds;
    let r = inspect(&req);
    // every record the layer produces must pass the model's own check
    r.check().unwrap_or_else(|e| panic!("{e}: {r:#?}"));
    r
}

fn run(start: &Path, read: &[PathBuf], dwarf: &[PathBuf]) -> SourceRevision {
    inspect_with(start, read, dwarf, Some(git_exe()), Bounds::standard())
}

/// [`run`], with what the line tables record of each name they give.
fn run_recorded(start: &Path, read: &[PathBuf], dwarf: &[(PathBuf, Recorded)]) -> SourceRevision {
    run_recorded_with(start, read, dwarf, |_| {})
}

/// [`run_recorded`], with the request changed by `tweak` first.
fn run_recorded_with(start: &Path, read: &[PathBuf], dwarf: &[(PathBuf, Recorded)], tweak: impl FnOnce(&mut Request)) -> SourceRevision {
    let bytes: Vec<Vec<u8>> = read.iter().map(|p| fs::read(p).unwrap()).collect();
    let mut files: Vec<BuildFile> =
        read.iter().zip(&bytes).map(|(p, b)| BuildFile { path: p.clone(), bytes: Some(b.as_slice()), recorded: Recorded::Nothing, spelled: None }).collect();
    files.extend(dwarf.iter().map(|(p, r)| BuildFile { path: p.clone(), bytes: None, recorded: *r, spelled: None }));
    let mut req = Request::new(start.to_path_buf(), files);
    req.git = Some(git_exe());
    tweak(&mut req);
    let r = inspect(&req);
    r.check().unwrap_or_else(|e| panic!("{e}: {r:#?}"));
    r
}

/// The MD5 a DWARF 5 line table records of a file holding `text`.
fn md5_of(text: &str) -> Recorded {
    use md5::Digest;
    Recorded::Md5(md5::Md5::digest(text.as_bytes()).into())
}

fn changes(r: &SourceRevision) -> Vec<(String, Change)> {
    r.modified.iter().map(|c| (c.path.clone(), c.change)).collect()
}

fn head(d: &Path) -> String {
    g(d, &["rev-parse", "HEAD"])
}

fn unknown_reason(r: &SourceRevision) -> String {
    match &r.state {
        SourceState::Unknown(why) => why.clone(),
        other => panic!("expected unknown, got {other:?}: {r:#?}"),
    }
}

// ---- normal ---------------------------------------------------------------

#[test]
fn a_clean_checkout_is_clean_and_names_its_commit() {
    let d = standard();
    let r = run(&d, &[d.join("src/a.c")], &[d.join("src/inc.h")]);
    assert_eq!(r.vcs, Vcs::Git);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    assert_eq!(r.id.as_ref().unwrap().revision, head(&d));
    assert_eq!(r.verified_count, 2);
    assert_eq!(r.modified_count, 0);
    assert_eq!(r.outside_build, Some(0));
    assert_eq!(r.root.as_deref(), Some(d.to_str().unwrap()));
    let tool = r.tool.as_ref().expect("the git that ran is recorded");
    assert!(tool.version.contains("git version"), "{tool:?}");
}

#[test]
fn one_edited_source_makes_it_modified() {
    let d = standard();
    write(&d, "src/a.c", "int a(void) {\n  return 2;\n}\n");
    let r = run(&d, &[d.join("src/a.c")], &[d.join("src/inc.h")]);
    assert_eq!(r.state, SourceState::Modified);
    assert_eq!(changes(&r), vec![("src/a.c".to_string(), Change::Content)]);
    assert_eq!(r.modified_count, 1);
    assert_eq!(r.id.as_ref().unwrap().revision, head(&d), "the revision is still named: it is the label");
}

// ---- equivalence classes ----------------------------------------------------

#[test]
fn a_change_staged_but_not_committed_is_modified() {
    let d = standard();
    write(&d, "src/a.c", "int a(void) {\n  return 3;\n}\n");
    g(&d, &["add", "src/a.c"]);
    let r = run(&d, &[d.join("src/a.c")], &[]);
    assert_eq!(changes(&r), vec![("src/a.c".to_string(), Change::Content)]);
}

#[test]
fn a_deleted_header_the_build_used_is_missing_and_a_deleted_unused_file_is_counted_outside() {
    let d = standard();
    fs::remove_file(d.join("src/inc.h")).unwrap();
    fs::remove_file(d.join("README.md")).unwrap();
    let r = run(&d, &[d.join("src/a.c")], &[d.join("src/inc.h")]);
    assert_eq!(r.state, SourceState::Modified);
    assert_eq!(changes(&r), vec![("src/inc.h".to_string(), Change::Missing)]);
    assert_eq!(r.outside_build, Some(1), "README.md, which the build does not use");
}

#[test]
fn a_renamed_file_the_build_uses_is_not_in_the_revision() {
    let d = standard();
    g(&d, &["mv", "src/inc.h", "src/renamed.h"]);
    let r = run(&d, &[d.join("src/a.c")], &[d.join("src/renamed.h")]);
    assert_eq!(changes(&r), vec![("src/renamed.h".to_string(), Change::NotInRevision)]);
    assert_eq!(r.outside_build, Some(1), "the old name is gone, and the build does not use it");
}

#[test]
fn an_untracked_file_counts_only_if_the_build_used_it() {
    let d = standard();
    // generated and even ignored: compiled in, so it counts
    write(&d, ".gitignore", "gen/\n");
    g(&d, &["add", ".gitignore"]);
    g(&d, &["commit", "-q", "-m", "ignore"]);
    write(&d, "gen/config.h", "#define GENERATED 1\n");
    write(&d, "notes.txt", "scratch\n");
    let r = run(&d, &[d.join("src/a.c")], &[d.join("gen/config.h")]);
    assert_eq!(r.state, SourceState::Modified);
    assert_eq!(changes(&r), vec![("gen/config.h".to_string(), Change::NotInRevision)]);
    assert_eq!(r.outside_build, Some(1), "notes.txt is untracked but unused");

    let r = run(&d, &[d.join("src/a.c")], &[]);
    assert_eq!(r.state, SourceState::Clean, "an untracked file the build did not use leaves it clean");
    assert_eq!(r.outside_build, Some(1), "notes.txt; the ignored generated header is a build product, not a change");
}

#[test]
fn a_change_only_outside_the_build_is_clean_and_counted_separately() {
    let d = standard();
    write(&d, "README.md", "edited\n");
    let r = run(&d, &[d.join("src/a.c")], &[d.join("src/inc.h")]);
    assert_eq!(r.state, SourceState::Clean);
    assert_eq!(r.outside_build, Some(1));
    assert!(r.modified.is_empty());
}

#[test]
fn assume_unchanged_does_not_hide_an_edit() {
    let d = standard();
    g(&d, &["update-index", "--assume-unchanged", "src/a.c"]);
    write(&d, "src/a.c", "int a(void) {\n  return 4;\n}\n");
    // the control: git itself now reports the tree clean
    assert_eq!(g(&d, &["status", "--porcelain"]), "", "git status is fooled");
    let r = run(&d, &[d.join("src/a.c")], &[]);
    assert_eq!(changes(&r), vec![("src/a.c".to_string(), Change::Content)], "butterfly compares content: {r:#?}");
}

#[test]
fn a_submodule_at_another_commit_is_modified_and_its_files_are_judged_against_its_own_head() {
    let d = standard();
    let sub = d.join("lib");
    fs::create_dir_all(&sub).unwrap();
    g(&sub, &["init", "-q"]);
    write(&sub, "lib.c", "int lib(void) { return 1; }\n");
    g(&sub, &["add", "-A"]);
    g(&sub, &["commit", "-q", "-m", "lib one"]);
    let recorded = head(&sub);
    g(&d, &["add", "lib"]);
    g(&d, &["commit", "-q", "-m", "add lib"]);

    // at the recorded commit: clean, and the submodule's commit is recorded
    let r = run(&d, &[d.join("src/a.c"), sub.join("lib.c")], &[]);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    assert_eq!(r.submodules.len(), 1);
    assert_eq!(r.submodules[0].path, "lib");
    assert_eq!(r.submodules[0].commit.as_deref(), Some(recorded.as_str()));
    assert_eq!(r.submodules[0].recorded, recorded);
    assert_eq!(r.verified_count, 2);

    // move the submodule on: its file is clean against *its* HEAD, but the
    // submodule is not at the commit the parent records
    write(&sub, "lib.c", "int lib(void) { return 2; }\n");
    g(&sub, &["commit", "-q", "-am", "lib two"]);
    let moved = head(&sub);
    let r = run(&d, &[d.join("src/a.c"), sub.join("lib.c")], &[]);
    assert_eq!(r.state, SourceState::Modified);
    assert_eq!(changes(&r), vec![("lib".to_string(), Change::SubmoduleCommit)]);
    assert_eq!(r.submodules[0].commit.as_deref(), Some(moved.as_str()));
    assert_eq!(r.submodules[0].recorded, recorded);

    // and an edit inside the submodule is judged against the submodule's HEAD
    write(&sub, "lib.c", "int lib(void) { return 3; }\n");
    let r = run(&d, &[d.join("src/a.c"), sub.join("lib.c")], &[]);
    assert!(changes(&r).contains(&("lib/lib.c".to_string(), Change::Content)), "{r:#?}");
}

// ---- boundary -------------------------------------------------------------

#[test]
fn a_repository_with_no_commits_is_unknown_with_no_id() {
    let d = scratch("empty");
    g(&d, &["init", "-q"]);
    write(&d, "a.c", "int a;\n");
    let r = run(&d, &[d.join("a.c")], &[]);
    assert!(r.id.is_none(), "{r:#?}");
    assert!(unknown_reason(&r).contains("no commits"), "{r:#?}");
}

#[test]
fn a_shallow_clone_is_judged_like_any_other() {
    let origin = standard();
    write(&origin, "src/a.c", "int a(void) {\n  return 9;\n}\n");
    g(&origin, &["commit", "-q", "-am", "two"]);
    let parent = scratch("shallow");
    g(&parent, &["clone", "-q", "--depth", "1", &format!("file://{}", origin.display()), "clone"]);
    let d = parent.join("clone");
    assert_eq!(g(&d, &["rev-parse", "--is-shallow-repository"]), "true");
    let r = run(&d, &[d.join("src/a.c")], &[d.join("src/inc.h")]);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    assert_eq!(r.id.as_ref().unwrap().revision, head(&origin));
    assert!(r.notes.iter().any(|n| n.contains("shallow")), "{:?}", r.notes);
}

#[test]
fn a_detached_head_names_the_commit_checked_out() {
    let d = standard();
    let first = head(&d);
    write(&d, "src/a.c", "int a(void) {\n  return 5;\n}\n");
    g(&d, &["commit", "-q", "-am", "two"]);
    g(&d, &["checkout", "-q", "--detach", &first]);
    let r = run(&d, &[d.join("src/a.c")], &[]);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    assert_eq!(r.id.as_ref().unwrap().revision, first);
}

#[test]
fn a_sha256_repository_is_verified_with_sha256_blob_ids() {
    let d = scratch("sha256");
    g(&d, &["init", "-q", "--object-format=sha256"]);
    write(&d, "a.c", "int a;\n");
    write(&d, "b.c", "int b;\n");
    g(&d, &["add", "-A"]);
    g(&d, &["commit", "-q", "-m", "one"]);
    let r = run(&d, &[d.join("a.c"), d.join("b.c")], &[]);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    assert_eq!(r.id.as_ref().unwrap().revision.len(), 64);
    write(&d, "b.c", "int b = 2;\n");
    let r = run(&d, &[d.join("a.c"), d.join("b.c")], &[]);
    assert_eq!(changes(&r), vec![("b.c".to_string(), Change::Content)]);
}

/// The build reads bytes, not permission bits: a file whose mode alone
/// changed compiled to the same thing.
#[test]
fn a_mode_only_change_is_not_a_change_to_what_the_build_used() {
    use std::os::unix::fs::PermissionsExt;
    let d = standard();
    fs::set_permissions(d.join("src/a.c"), fs::Permissions::from_mode(0o755)).unwrap();
    assert_ne!(g(&d, &["status", "--porcelain"]), "", "git sees the mode change");
    let r = run(&d, &[d.join("src/a.c")], &[]);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
}

#[test]
fn line_endings_that_differ_are_a_change_and_say_so() {
    let d = standard();
    write(&d, "src/a.c", "int a(void) {\r\n  return 1;\r\n}\r\n");
    let r = run(&d, &[d.join("src/a.c")], &[]);
    assert_eq!(r.state, SourceState::Modified);
    assert_eq!(changes(&r), vec![("src/a.c".to_string(), Change::LineEndings)]);
}

#[test]
fn paths_with_spaces_newlines_and_non_ascii_are_matched_exactly() {
    let names = ["has space.c", "new\nline.c", "ünïcødé.c", "tab\there.c"];
    let files: Vec<(&str, &str)> = names.iter().map(|n| (*n, "int x;\n")).collect();
    let d = repo_with("paths", &files);
    let paths: Vec<PathBuf> = names.iter().map(|n| d.join(n)).collect();
    let r = run(&d, &paths, &[]);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    assert_eq!(r.verified_count, names.len() as u64);
    write(&d, "new\nline.c", "int y;\n");
    let r = run(&d, &paths, &[]);
    assert_eq!(changes(&r), vec![("new\nline.c".to_string(), Change::Content)]);
}

#[test]
fn thousands_of_modified_files_are_capped_in_the_list_and_counted_exactly() {
    let d = scratch("many");
    g(&d, &["init", "-q"]);
    let n = 3000;
    for i in 0..n {
        write(&d, &format!("src/f{i:04}.c"), format!("int f{i};\n"));
    }
    g(&d, &["add", "-A"]);
    g(&d, &["commit", "-q", "-m", "many"]);
    for i in 0..n {
        write(&d, &format!("src/f{i:04}.c"), format!("int f{i} = 1;\n"));
    }
    let paths: Vec<PathBuf> = (0..n).map(|i| d.join(format!("src/f{i:04}.c"))).collect();
    let r = run(&d, &paths, &[]);
    assert_eq!(r.state, SourceState::Modified);
    assert_eq!(r.modified_count, n as u64, "exact");
    assert_eq!(r.modified.len(), LIST_CAP, "capped");
    assert_eq!(r.modified[0].path, "src/f0000.c", "sorted");
}

#[test]
fn a_source_root_in_a_subdirectory_finds_the_repository_above_it() {
    let d = repo_with("subdir", &[("fw/src/a.c", "int a;\n"), ("docs/x.md", "x\n")]);
    let r = run(&d.join("fw"), &[d.join("fw/src/a.c")], &[]);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    assert_eq!(r.root.as_deref(), Some(d.to_str().unwrap()));
    write(&d, "fw/src/a.c", "int a = 1;\n");
    let r = run(&d.join("fw"), &[d.join("fw/src/a.c")], &[]);
    assert_eq!(changes(&r), vec![("fw/src/a.c".to_string(), Change::Content)], "paths are relative to the repository's top");
}

#[test]
fn sources_outside_the_repository_are_listed_as_unversioned_not_modified() {
    let d = standard();
    let sdk = scratch("sdk");
    write(&sdk, "include/sdk.h", "#define SDK 1\n");
    let r = run(&d, &[d.join("src/a.c")], &[sdk.join("include/sdk.h"), PathBuf::from("/usr/include/definitely-not-here.h")]);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    assert_eq!(r.unversioned_count, 2);
    assert!(r.unversioned.contains(&sdk.join("include/sdk.h").display().to_string()), "{:?}", r.unversioned);
    assert!(r.modified.is_empty());
}

// ---- names without a directory --------------------------------------------

/// A name the line tables give relative to a directory they do not record
/// is taken against the source root. Where that lands on nothing at all --
/// no file, no entry in the revision -- the build's file is somewhere else,
/// and which one is not known: the record is unknown and says why, not
/// modified by a file the revision lacks. The object-code MC/DC demo's entry
/// stub, an assembly unit with no comp_dir, named `start.rs` so.
#[test]
fn a_relative_name_that_lands_on_nothing_is_a_doubt_not_a_file_the_revision_lacks() {
    let d = standard();
    let r = run(&d, &[d.join("src/a.c")], &[PathBuf::from("start.rs")]);
    assert!(changes(&r).is_empty(), "{r:#?}");
    let why = unknown_reason(&r);
    assert!(why.contains("start.rs: the line tables name it only relative") && why.contains("not known"), "{why}");
    assert_eq!(r.verified_count, 1, "only src/a.c was compared: {r:#?}");
    let c = butterfly_ingest::revision::caveat(&r).unwrap_or_default();
    assert!(c.starts_with("The source revision is unknown: start.rs:"), "{c}");

    // a real modification is still one, and the doubt stays on record
    write(&d, "src/a.c", "int a(void) {\n  return 2;\n}\n");
    let r = run(&d, &[d.join("src/a.c")], &[PathBuf::from("start.rs")]);
    assert_eq!(r.state, SourceState::Modified, "{r:#?}");
    assert_eq!(changes(&r), vec![("src/a.c".to_string(), Change::Content)]);
    assert!(r.notes.iter().any(|n| n.starts_with("start.rs: ")), "{:?}", r.notes);
}

/// However many relative names land on nothing, they are one doubt: the
/// first five named and the rest counted, as the caveat for modified files
/// does. One doubt each made a reason and a caveat of 48 KB for 200 names.
#[test]
fn relative_names_that_land_on_nothing_are_one_doubt_however_many() {
    let d = standard();
    let names: Vec<PathBuf> = (0..200).map(|i| PathBuf::from(format!("gone{i:03}.c"))).collect();
    let r = run(&d, &[d.join("src/a.c")], &names);
    assert!(changes(&r).is_empty(), "{r:#?}");
    assert_eq!(r.verified_count, 1, "src/a.c alone");
    let why = unknown_reason(&r);
    assert!(why.starts_with("200 files the line tables name only relative to a directory they do not record"), "{why}");
    assert!(why.ends_with(": gone000.c, gone001.c, gone002.c, gone003.c, gone004.c, and 195 more"), "{why}");
    assert!(why.len() < 600, "{} characters", why.len());
    assert_eq!(r.notes.iter().filter(|n| n.contains("only relative to a directory")).count(), 1, "{:?}", r.notes);
    let c = butterfly_ingest::revision::caveat(&r).unwrap_or_default();
    assert!(c.len() < 800, "{} characters: {c}", c.len());
}

/// A relative name is placed only where a file has the MD5 the line tables
/// record for it (DWARF 5), and that file is then judged as any is. With no
/// MD5, another one, or two, nothing says which file the build read: the
/// record is unknown with the reason, wherever the name lands. It was judged
/// where it landed, so a build that read a modified file read clean wherever
/// an unmodified one of that name was (review of 69bc5ca).
#[test]
fn a_relative_name_is_placed_only_by_the_md5_the_line_tables_record() {
    let d = standard();
    let a = [d.join("src/a.c")];
    // no MD5: it lands on src/inc.h, but nothing says that is the file
    let r = run_recorded(&d, &a, &[(PathBuf::from("src/inc.h"), Recorded::Nothing)]);
    let why = unknown_reason(&r);
    assert!(why.starts_with("src/inc.h: the line tables name it only relative") && why.contains("record no checksum of it (a DWARF 5 MD5)"), "{why}");
    assert_eq!((r.verified_count, changes(&r)), (1, vec![]), "{r:#?}");

    // its MD5: placed, and judged there
    let r = run_recorded(&d, &a, &[(PathBuf::from("./src/../src/inc.h"), md5_of("#define X 1\n"))]);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    assert_eq!(r.verified_count, 2);
    assert!(r.notes.iter().any(|n| n.starts_with("1 file(s) the line tables name only relative") && n.contains("crafted to share one")), "{:?}", r.notes);

    // another MD5, or two: not that file, or not one file
    let r = run_recorded(&d, &a, &[(PathBuf::from("src/inc.h"), md5_of("#define X 2\n"))]);
    assert!(unknown_reason(&r).contains("has the MD5 they record for it: the build read another file"), "{r:#?}");
    let r = run_recorded(&d, &a, &[(PathBuf::from("src/inc.h"), Recorded::Conflicting)]);
    assert!(unknown_reason(&r).contains("do not record the same MD5 for it in every unit that names it"), "{r:#?}");

    // nothing at the name from the source root: the end of a file ingest
    // read places it, with that file's MD5 -- also from above the directory
    // the tables do not record (`..`) -- and with another MD5 it is not that
    // file; with an MD5 and nothing it can name, it lands on nothing
    let src_a = "int a(void) {\n  return 1;\n}\n";
    for name in ["a.c", "../src/a.c"] {
        let r = run_recorded(&d, &a, &[(PathBuf::from(name), md5_of(src_a))]);
        assert_eq!((r.state.clone(), r.verified_count), (SourceState::Clean, 1), "{name}: {r:#?}");
        assert!(r.notes.iter().any(|n| n.starts_with("1 file(s) the line tables name only relative")), "{name}: {:?}", r.notes);
    }
    let r = run_recorded(&d, &a, &[(PathBuf::from("a.c"), md5_of("int a(void) {\n  return 9;\n}\n"))]);
    let why = unknown_reason(&r);
    assert!(why.starts_with("a.c: the line tables name it only relative") && why.contains("the build read another file"), "{why}");
    let r = run_recorded(&d, &a, &[(PathBuf::from("gone.c"), md5_of("int g;\n"))]);
    let why = unknown_reason(&r);
    assert!(
        why.starts_with("gone.c: the line tables name it only relative") && why.contains("no file is at that path from the source root, nor does a file ingest read end with it"),
        "{why}"
    );

    // placed by its MD5, the file is judged as any file is
    write(&d, "gen/config.h", "#define GENERATED 1\n");
    let r = run_recorded(&d, &a, &[(PathBuf::from("gen/config.h"), md5_of("#define GENERATED 1\n"))]);
    assert_eq!(changes(&r), vec![("gen/config.h".to_string(), Change::NotInRevision)]);
    write(&d, "src/inc.h", "#define X 3\n");
    let r = run_recorded(&d, &a, &[(PathBuf::from("src/inc.h"), md5_of("#define X 3\n"))]);
    assert_eq!(changes(&r), vec![("src/inc.h".to_string(), Change::Content)]);

    // named both ways, the absolute name is judged, and the relative one is
    // not taken for it on the guess
    let r = run_recorded(&d, &a, &[(PathBuf::from("gone.h"), Recorded::Nothing), (d.join("gone.h"), Recorded::Nothing)]);
    assert_eq!(changes(&r), vec![("gone.h".to_string(), Change::NotInRevision)], "{r:#?}");
    assert!(r.notes.iter().any(|n| n.starts_with("gone.h: the line tables name it only relative")), "{:?}", r.notes);
}

/// The review's case (69bc5ca): the build compiled `drivers/util.c`,
/// modified, in its own directory with `-fdebug-prefix-map`, so the line
/// tables name it `util.c`, and the repository holds an unrelated `util.c`
/// at the top. Taken against the source root, the name landed there, and
/// the build read clean. The MD5 the tables record is the modified file's,
/// which the top one does not have.
#[test]
fn a_relative_name_that_lands_on_another_file_of_its_name_is_not_that_file() {
    let d = repo_with(
        "collision",
        &[("src/app.c", "int app(void) { return 0; }\n"), ("drivers/util.c", "int util(void) { return 1; }\n"), ("util.c", "int top(void) { return 2; }\n")],
    );
    let modified = "int util(void) { return 42; }\n";
    write(&d, "drivers/util.c", modified);
    let r = run_recorded(&d, &[d.join("src/app.c")], &[(PathBuf::from("util.c"), md5_of(modified))]);
    let why = unknown_reason(&r);
    assert!(why.starts_with("util.c: the line tables name it only relative") && why.contains("the build read another file"), "{why}");
    assert_eq!(r.verified_count, 1, "src/app.c alone: {r:#?}");
}

/// An MD5 identifies content, not a path (review of 23e46aa): another file
/// that ends with the name and has the MD5 could be the one the build read.
/// Where one of the two is as the revision holds it and the other is not --
/// a copy not in the revision, or changed from it -- the name is not placed
/// and the record is unknown, naming both: it read clean for a build that
/// compiled an untracked copy of a tracked file. Where both are as the
/// revision holds them, or neither is, the state is the same whichever the
/// build read, and the name is placed.
#[test]
fn a_copy_with_the_md5_in_another_standing_leaves_the_name_unplaced() {
    let util = "int util(void) { return 1; }\n";
    let d = repo_with("copies", &[("src/app.c", "int app(void) { return 0; }\n"), ("util.c", util), ("drivers/util.c", "int util(void) { return 7; }\n")]);
    let app = [d.join("src/app.c")];
    let named = [(PathBuf::from("util.c"), md5_of(util))];
    let ambiguous = |r: &SourceRevision, list: &str| {
        let why = unknown_reason(r);
        assert!(
            why.starts_with(&format!("util.c ({list}): the line tables name it only relative"))
                && why.contains("more than one file that ends with it could be the one the build read"),
            "{why}"
        );
        assert!(changes(r).is_empty(), "{r:#?}");
        assert_eq!(r.verified_count, 1, "src/app.c alone: util.c is not judged where the MD5 alone placed it: {r:#?}");
    };
    // the control: the one file with the MD5
    let r = run_recorded(&d, &app, &named);
    assert_eq!((r.state.clone(), r.verified_count), (SourceState::Clean, 2), "{r:#?}");

    // an untracked copy: either file
    write(&d, "vendor/util.c", util);
    ambiguous(&run_recorded(&d, &app, &named), "util.c, vendor/util.c");
    // ignored, it is not looked at (the note says so)
    write(&d, ".gitignore", "vendor/\n");
    let r = run_recorded(&d, &app, &named);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    assert!(r.notes.iter().any(|n| n.contains("Files git ignores, and files inside a submodule, were not looked at")), "{:?}", r.notes);
    fs::remove_file(d.join(".gitignore")).unwrap();
    fs::remove_dir_all(d.join("vendor")).unwrap();

    // a tracked file changed to the same content: either file
    write(&d, "drivers/util.c", util);
    ambiguous(&run_recorded(&d, &app, &named), "util.c, drivers/util.c");
    // both as the revision holds them: placed, and clean whichever it was
    g(&d, &["commit", "-q", "-a", "-m", "same"]);
    let r = run_recorded(&d, &app, &named);
    assert_eq!((r.state.clone(), r.verified_count), (SourceState::Clean, 2), "{r:#?}");

    // neither as the revision holds it: modified whichever it was, and both
    // are named, not only the one placed, which the build may not have read
    // (review of 30e4bed)
    let edited = "int util(void) { return 2; }\n";
    write(&d, "util.c", edited);
    write(&d, "drivers/util.c", edited);
    g(&d, &["commit", "-q", "-a", "-m", "edited"]);
    write(&d, "util.c", util);
    write(&d, "drivers/util.c", util);
    let r = run_recorded(&d, &app, &named);
    assert_eq!(changes(&r), vec![("drivers/util.c".to_string(), Change::Content), ("util.c".to_string(), Change::Content)], "{r:#?}");
    assert_eq!(r.verified_count, 3, "src/app.c, and util.c and drivers/util.c both: {r:#?}");
    assert!(r.notes.iter().any(|n| n.starts_with("1 file(s) the line tables name only relative")), "{:?}", r.notes);
    assert!(
        r.notes.iter().any(|n| n.starts_with("util.c (util.c, drivers/util.c): the line tables name it only relative") && n.contains("none as the revision holds it")),
        "{:?}",
        r.notes
    );
    // and an untracked copy beside them: modified whichever, so all three
    write(&d, "vendor/util.c", util);
    let r = run_recorded(&d, &app, &named);
    let all = vec![("drivers/util.c".to_string(), Change::Content), ("util.c".to_string(), Change::Content), ("vendor/util.c".to_string(), Change::NotInRevision)];
    assert_eq!(changes(&r), all, "{r:#?}");
    fs::remove_dir_all(d.join("vendor")).unwrap();
    // the placed file changed, and a committed copy as the revision holds
    // it: either file
    write(&d, "drivers/util.c", edited);
    write(&d, "lib/util.c", util);
    g(&d, &["add", "lib/util.c"]);
    g(&d, &["commit", "-q", "-m", "lib"]);
    ambiguous(&run_recorded(&d, &app, &named), "util.c, lib/util.c");

    // a file too large to read, or too much to read in all; drivers/util.c,
    // as the revision holds it too, is no doubt
    g(&d, &["checkout", "-q", "--", "util.c"]);
    let big = format!("{util}/*{}*/\n", "x".repeat(200));
    write(&d, "big/util.c", &big);
    let r = run_recorded_with(&d, &app, &[(PathBuf::from("util.c"), md5_of(edited))], |q| q.max_file_bytes = 100);
    ambiguous(&r, "util.c, big/util.c (unread)");
    let r = run_recorded_with(&d, &app, &[(PathBuf::from("util.c"), md5_of(edited))], |q| q.max_outside_bytes = 10);
    let why = unknown_reason(&r);
    assert!(why.contains("could not be established (the files that end with their names hold more than"), "{why}");

    // placed by a file ingest read outside the working copy, which is not
    // judged here: another file inside with the MD5 could be the one read
    let outside = scratch("copies-outside");
    write(&outside, "x/util.c", util);
    write(&d, "lib/x/util.c", util);
    let r = run_recorded(&d.join("src"), &[d.join("src/app.c"), outside.join("x/util.c")], &[(PathBuf::from("x/util.c"), md5_of(util))]);
    let why = unknown_reason(&r);
    assert!(
        why.starts_with(&format!("x/util.c ({} (outside the working copy), lib/x/util.c): the line tables name it only relative", outside.join("x/util.c").display())),
        "{why}"
    );
    assert_eq!((r.verified_count, r.unversioned.clone()), (1, vec![outside.join("x/util.c").display().to_string()]), "{r:#?}");
}

/// However many names share a reason not to be placed, they are one doubt:
/// the first five named and the rest counted (review of 23e46aa), for
/// every reason, as for names that land on nothing.
#[test]
fn names_not_placed_are_one_doubt_per_reason_however_many() {
    let d = standard();
    let a = [d.join("src/a.c")];
    let text = |i: usize| format!("#define N{i} {i}\n");
    for i in 0..7 {
        write(&d, &format!("n/h{i}.h"), text(i));
    }
    let names = |rec: &dyn Fn(usize) -> Recorded| -> Vec<(PathBuf, Recorded)> { (0..7).map(|i| (PathBuf::from(format!("n/h{i}.h")), rec(i))).collect() };
    let one = |r: &SourceRevision, starts: &str, rest: &str| {
        let why = unknown_reason(r);
        assert!(why.starts_with(&format!("7 files the line tables name only relative to a directory they do not record (no absolute DW_AT_comp_dir) {starts}")), "{why}");
        assert!(why.ends_with(rest), "{why}");
        assert!(!why.contains("; "), "one doubt: {why}");
        assert!(why.len() < 900, "{} characters: {why}", why.len());
        assert_eq!((r.verified_count, changes(r)), (1, vec![]), "{r:#?}");
    };
    let five = "n/h0.h, n/h1.h, n/h2.h, n/h3.h, n/h4.h, and 2 more";
    one(&run_recorded(&d, &a, &names(&|_| Recorded::Nothing)), "carry no checksum", &format!(": {five}"));
    one(&run_recorded(&d, &a, &names(&|i| md5_of(&format!("other {i}")))), "name no file", &format!(": {five}"));
    one(&run_recorded(&d, &a, &names(&|_| Recorded::Conflicting)), "do not have the same MD5", &format!(": {five}"));
    let r = run_recorded_with(&d, &a, &names(&|i| md5_of(&text(i))), |q| q.max_file_bytes = 8);
    one(&r, "land on files that could not be read", ", and 2 more");
    assert!(unknown_reason(&r).contains(": n/h0.h (larger than the "), "{r:#?}");
    for i in 0..7 {
        write(&d, &format!("copy/n/h{i}.h"), text(i));
    }
    g(&d, &["add", "n"]);
    g(&d, &["commit", "-q", "-m", "n"]);
    let r = run_recorded(&d, &a, &names(&|i| md5_of(&text(i))));
    one(&r, "each end more than one file that could be the one the build read", ", and 2 more");
    assert!(unknown_reason(&r).contains(": n/h0.h (n/h0.h, copy/n/h0.h), n/h1.h (n/h1.h, copy/n/h1.h)"), "{r:#?}");

    // the files inside one name are capped too: forty copies of one name are
    // five named and the rest counted (review of 30e4bed)
    for i in 0..40 {
        write(&d, &format!("many/{i:02}/n/h0.h"), text(0));
    }
    let r = run_recorded(&d, &a, &[(PathBuf::from("n/h0.h"), md5_of(&text(0)))]);
    let why = unknown_reason(&r);
    assert!(why.starts_with("n/h0.h (n/h0.h, copy/n/h0.h, many/00/n/h0.h, many/01/n/h0.h, many/02/n/h0.h, and 37 more): "), "{why}");
    assert!(why.len() < 600, "{} characters: {why}", why.len());
}

/// An absolute name the line tables give that is a directory names no file:
/// a doubt, never a file the revision lacks. Read without the relocations of
/// an unlinked ELF object, the tables named the producer's directory so
/// (review of 23e46aa).
#[test]
fn an_absolute_name_that_is_a_directory_is_a_doubt_not_a_file() {
    let d = standard();
    let r = run(&d, &[d.join("src/a.c")], &[d.join("src")]);
    assert!(changes(&r).is_empty(), "{r:#?}");
    let why = unknown_reason(&r);
    assert!(why.ends_with("src: the line tables name a directory, not a file, so it is not judged"), "{why}");
    assert_eq!(r.verified_count, 1, "{r:#?}");
}

/// Where what the working copy's other files say of an MD5 placement could
/// not be established -- the budget for reading them, or more untracked
/// files than are looked through -- no name an MD5 placed is judged, and no
/// note says it was placed (review of 30e4bed). The placement was judged
/// unchecked: a clean build of the tracked drivers/util.c, with an
/// untracked byte copy at the top, read `modified`.
#[test]
fn a_placement_whose_other_files_could_not_be_checked_is_not_judged() {
    let util = "int util(void) { return 1; }\n";
    let d = repo_with("unchecked", &[("src/app.c", "int app(void) { return 0; }\n"), ("drivers/util.c", util)]);
    write(&d, "util.c", util);
    let app = [d.join("src/app.c")];
    let named = [(PathBuf::from("util.c"), md5_of(util))];
    // the control: both are found, and the name is not placed
    let why = unknown_reason(&run_recorded(&d, &app, &named));
    assert!(why.starts_with("util.c (util.c, drivers/util.c): the line tables name it only relative"), "{why}");
    type Limit = fn(&mut Request);
    let limits: [(Limit, &str); 2] =
        [(|q| q.max_outside_bytes = 10, "the files that end with their names hold more than "), (|q| q.max_walk_entries = 0, "the untracked files number more than 0")];
    for (limit, because) in limits {
        let r = run_recorded_with(&d, &app, &named, limit);
        assert!(changes(&r).is_empty(), "util.c is not judged where the MD5 alone placed it: {r:#?}");
        assert_eq!(r.verified_count, 1, "src/app.c alone: {r:#?}");
        let why = unknown_reason(&r);
        assert!(
            why.starts_with(&format!(
                "util.c: the line tables name it only relative to a directory they do not record (no absolute DW_AT_comp_dir), and whether another file that ends with it has the MD5 they record for it could not be established ({because}"
            )),
            "{why}"
        );
        assert!(!r.notes.iter().any(|n| n.contains("were placed where a file has the MD5")), "no note claims a placement: {:?}", r.notes);
    }
}

/// The file an absolute name gives is judged only by bytes with the MD5 the
/// line tables record for it (review of 30e4bed): a header edited for the
/// build and put back before ingest read `clean`, and one edited after the
/// build would read `modified` by an edit the build never read. Not judged,
/// it is a doubt, one per reason however many. A file outside the working
/// copy is not judged at all, so a system header updated since the build is
/// no doubt.
#[test]
fn an_absolute_name_is_judged_only_by_the_md5_the_line_tables_record() {
    let d = standard();
    let a = [d.join("src/a.c")];
    let inc = d.join("src/inc.h");
    let (head, edited) = ("#define X 1\n", "#define X 2\n");
    // the control: the MD5 of the file there, as the revision holds it
    let r = run_recorded(&d, &a, &[(inc.clone(), md5_of(head))]);
    assert_eq!((r.state.clone(), r.verified_count), (SourceState::Clean, 2), "{r:#?}");
    // edited for the build, put back before ingest: another version
    let r = run_recorded(&d, &a, &[(inc.clone(), md5_of(edited))]);
    assert_eq!((changes(&r), r.verified_count), (vec![], 1), "src/inc.h is not judged: {r:#?}");
    let why = unknown_reason(&r);
    assert!(why.starts_with("src/inc.h: the line tables record an MD5 for it that the file there has not, so the build read another version of it"), "{why}");
    // edited after the build: not modified by an edit the build did not read
    write(&d, "src/inc.h", edited);
    let r = run_recorded(&d, &a, &[(inc.clone(), md5_of(head))]);
    assert!(changes(&r).is_empty() && unknown_reason(&r).starts_with("src/inc.h: the line tables record an MD5"), "{r:#?}");
    // edited for the build, and still: modified
    assert_eq!(changes(&run_recorded(&d, &a, &[(inc.clone(), md5_of(edited))])), vec![("src/inc.h".to_string(), Change::Content)]);
    // recorded by one unit, named without an MD5 by another: judged by the one
    let partly = |text: &str| match md5_of(text) {
        Recorded::Md5(m) => Recorded::Partly(m),
        r => r,
    };
    let r = run_recorded(&d, &a, &[(inc.clone(), partly(head))]);
    assert!(changes(&r).is_empty() && unknown_reason(&r).starts_with("src/inc.h: the line tables record an MD5"), "{r:#?}");
    assert_eq!(changes(&run_recorded(&d, &a, &[(inc.clone(), partly(edited))])), vec![("src/inc.h".to_string(), Change::Content)]);
    // two units record different MD5s: more than one version
    let r = run_recorded(&d, &a, &[(inc.clone(), Recorded::Conflicting)]);
    assert!(changes(&r).is_empty(), "{r:#?}");
    assert!(unknown_reason(&r).starts_with("src/inc.h: the line tables record more than one MD5 for it, so the build read more than one version of it"), "{r:#?}");
    g(&d, &["checkout", "-q", "--", "src/inc.h"]);
    // the coverage export's own file, read by ingest, is checked by the
    // bytes ingest read
    let r = run_recorded(&d, &a, &[(a[0].clone(), md5_of("int a(void) {\n  return 2;\n}\n"))]);
    assert_eq!((changes(&r), r.verified_count), (vec![], 0), "{r:#?}");
    assert!(unknown_reason(&r).starts_with("src/a.c: the line tables record an MD5"), "{r:#?}");
    // outside the working copy: listed, not judged, so no doubt
    let outside = scratch("abs-outside");
    write(&outside, "sys.h", "#define S 1\n");
    let r = run_recorded(&d, &a, &[(outside.join("sys.h"), md5_of("#define S 0\n"))]);
    assert_eq!((r.state.clone(), r.unversioned.clone()), (SourceState::Clean, vec![outside.join("sys.h").display().to_string()]), "{r:#?}");
    // however many: one doubt per reason, five named
    let names: Vec<(PathBuf, Recorded)> = (0..7)
        .map(|i| {
            write(&d, &format!("n/h{i}.h"), "#define N 1\n");
            (d.join(format!("n/h{i}.h")), md5_of("#define N 2\n"))
        })
        .collect();
    g(&d, &["add", "n"]);
    g(&d, &["commit", "-q", "-m", "n"]);
    let why = unknown_reason(&run_recorded(&d, &a, &names));
    assert_eq!(
        why,
        "7 files the line tables name have not the MD5 the tables record for each, so the build read other versions of them, and they are not judged: n/h0.h, n/h1.h, n/h2.h, n/h3.h, n/h4.h, and 2 more"
    );
}

/// Files the build used that could not be read are one doubt, however
/// many: the first five named with why, and the rest counted (review of
/// 30e4bed). Forty headers made forty doubts.
#[test]
fn files_that_could_not_be_read_are_one_doubt_however_many() {
    let d = standard();
    let a = [d.join("src/a.c")];
    let names: Vec<PathBuf> = (0..7)
        .map(|i| {
            write(&d, &format!("n/h{i}.h"), "#define N 1\n");
            d.join(format!("n/h{i}.h"))
        })
        .collect();
    g(&d, &["add", "n"]);
    g(&d, &["commit", "-q", "-m", "n"]);
    let one = run_recorded_with(&d, &a, &[(names[0].clone(), Recorded::Nothing)], |q| q.max_file_bytes = 4);
    assert!(unknown_reason(&one).starts_with("n/h0.h could not be read to compare with the revision: larger than the "), "{one:#?}");
    let dwarf: Vec<(PathBuf, Recorded)> = names.iter().map(|p| (p.clone(), Recorded::Nothing)).collect();
    let r = run_recorded_with(&d, &a, &dwarf, |q| q.max_file_bytes = 4);
    let why = unknown_reason(&r);
    assert!(why.starts_with("7 files the build used could not be read to compare with the revision: n/h0.h (larger than the "), "{why}");
    assert!(why.ends_with(", and 2 more") && !why.contains("; "), "one doubt: {why}");
    assert_eq!(r.verified_count, 1, "{r:#?}");
}

/// On a file system that finds a name in any case, a name the build spelled
/// in another case than the working copy's file is matched without regard
/// to case -- the other files an MD5 placement could name as much as the
/// placement (review of 30e4bed): an untracked byte copy compiled as UTIL.c
/// read `clean`. Where case tells names apart, UTIL.c is no file.
#[test]
fn a_name_in_another_case_is_matched_where_the_file_system_ignores_case() {
    let util = "int util(void) { return 1; }\n";
    let d = repo_with("case", &[("src/app.c", "int app(void) { return 0; }\n"), ("util.c", util)]);
    let app = [d.join("src/app.c")];
    let named = [(PathBuf::from("UTIL.c"), md5_of(util))];
    if !d.join("UTIL.C").exists() {
        let why = unknown_reason(&run_recorded(&d, &app, &named));
        assert!(why.starts_with("UTIL.c: the line tables name it only relative") && why.contains("no file is at that path"), "{why}");
        return;
    }
    // the control: placed on util.c, the one file with the MD5
    let r = run_recorded(&d, &app, &named);
    assert_eq!((r.state.clone(), r.verified_count), (SourceState::Clean, 2), "{r:#?}");
    // an untracked byte copy, which a build in drivers/ compiled as UTIL.c
    write(&d, "drivers/util.c", util);
    let why = unknown_reason(&run_recorded(&d, &app, &named));
    assert!(why.starts_with("UTIL.c (util.c, drivers/util.c): the line tables name it only relative"), "{why}");
}

#[test]
fn sources_not_in_any_working_copy_are_unknown_with_no_vcs() {
    let d = scratch("novcs");
    write(&d, "a.c", "int a;\n");
    let r = run(&d, &[d.join("a.c")], &[]);
    assert_eq!(r.vcs, Vcs::None);
    assert!(unknown_reason(&r).contains("not in a git or SVN working copy"), "{r:#?}");
}

#[test]
fn credentials_are_stripped_from_the_recorded_remote() {
    let d = standard();
    g(&d, &["remote", "add", "origin", "https://someone:s3cret-token@example.invalid/team/fw.git"]);
    let r = run(&d, &[d.join("src/a.c")], &[]);
    assert_eq!(r.repository.as_deref(), Some("https://example.invalid/team/fw.git"));
    let json = serde_json::to_string(&r).unwrap();
    assert!(!json.contains("s3cret") && !json.contains("someone"), "{json}");
}

// ---- robustness -----------------------------------------------------------

#[test]
fn no_git_is_unknown() {
    let d = standard();
    let r = inspect_with(&d, &[d.join("src/a.c")], &[], None, Bounds::standard());
    assert_eq!(r.vcs, Vcs::Git);
    assert!(unknown_reason(&r).contains("git was not found"), "{r:#?}");
    let r = inspect_with(&d, &[d.join("src/a.c")], &[], Some(d.join("no-such-git")), Bounds::standard());
    assert!(!r.state.is_clean());
    unknown_reason(&r);
}

fn stub(dir: &Path, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let p = dir.join("git-stub");
    fs::write(&p, format!("#!/bin/sh\ncase \"$*\" in *--version*) echo 'git version 9.9.9'; exit 0;; esac\n{body}\n")).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    p
}

/// Git refuses a repository owned by someone else unless it is listed in
/// `safe.directory`. Not reproducible without a second user, so a stub
/// answers as git does.
#[test]
fn a_dubious_ownership_refusal_is_unknown_and_says_why() {
    let d = standard();
    let tools = scratch("dubious");
    let git = stub(&tools, &format!("echo \"fatal: detected dubious ownership in repository at '{}'\" >&2\necho \"To add an exception for this directory, call: git config --global --add safe.directory {}\" >&2\nexit 128", d.display(), d.display()));
    let r = inspect_with(&d, &[d.join("src/a.c")], &[], Some(git), Bounds::standard());
    let why = unknown_reason(&r);
    assert!(why.contains("dubious ownership") && why.contains("safe.directory"), "{why}");
}

#[test]
fn a_hanging_git_is_stopped_and_unknown() {
    let d = standard();
    let tools = scratch("hang");
    let git = stub(&tools, "sleep 30");
    let t = Instant::now();
    let r = inspect_with(&d, &[d.join("src/a.c")], &[], Some(git), Bounds::standard().with_deadline(Duration::from_millis(500)));
    assert!(t.elapsed() < Duration::from_secs(10), "bounded: {:?}", t.elapsed());
    assert!(unknown_reason(&r).contains("did not finish"), "{r:#?}");
}

/// An `index.lock` is a note, not a doubt. Files are compared by their
/// bytes with the tree of the commit recorded, by its id, and neither the
/// index nor a lock can change that tree. So a leftover lock from an
/// interrupted git does not turn a proven result into unknown. A checkout
/// caught mid-way still shows: its files would not all match the recorded
/// commit.
#[test]
fn an_index_lock_is_noted_but_does_not_unsettle_a_proven_result() {
    let d = standard();
    fs::write(d.join(".git/index.lock"), "").unwrap();
    let r = run(&d, &[d.join("src/a.c")], &[]);
    assert!(r.state.is_clean(), "every file matched the recorded commit: {r:#?}");
    assert_eq!(r.id.as_ref().map(|i| i.revision.clone()), Some(head(&d)));
    assert!(r.notes.iter().any(|n| n.contains("index.lock")), "the lock is still reported: {:?}", r.notes);
    write(&d, "src/a.c", "int a(void) {\n  return 7;\n}\n");
    let r = run(&d, &[d.join("src/a.c")], &[]);
    assert_eq!(r.state, SourceState::Modified);
    assert!(r.notes.iter().any(|n| n.contains("index.lock")), "{:?}", r.notes);
}

#[test]
fn a_corrupt_repository_is_unknown() {
    let d = standard();
    // remove HEAD's tree object: the commit is still named, but its files
    // cannot be read
    let tree = g(&d, &["rev-parse", "HEAD^{tree}"]);
    fs::remove_file(d.join(".git/objects").join(&tree[..2]).join(&tree[2..])).unwrap();
    let r = run(&d, &[d.join("src/a.c")], &[]);
    assert_eq!(r.vcs, Vcs::Git);
    assert_eq!(r.id.as_ref().map(|i| i.revision.clone()), Some(head(&d)), "the commit is still named");
    assert!(unknown_reason(&r).contains("tree"), "{r:#?}");
}

/// A repository's own config can name a program for git to run. Plain git
/// runs it; butterfly's git must not.
#[test]
fn a_core_fsmonitor_command_in_the_repository_config_does_not_run() {
    let d = standard();
    let marker = d.parent().unwrap().join(format!("{}-fsmonitor-ran", d.file_name().unwrap().to_string_lossy()));
    let _ = fs::remove_file(&marker);
    g(&d, &["config", "core.fsmonitor", &format!("touch {}; false", marker.display())]);
    write(&d, "src/a.c", "int a(void) {\n  return 8;\n}\n");
    write(&d, "untracked.txt", "u\n");

    // the control: plain git runs it
    let _ = Command::new(git_exe()).current_dir(&d).env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_CONFIG_GLOBAL", "/dev/null").args(["status", "--porcelain"]).output().unwrap();
    assert!(marker.exists(), "the control: plain `git status` runs core.fsmonitor");
    fs::remove_file(&marker).unwrap();

    let r = run(&d, &[d.join("src/a.c")], &[]);
    assert_eq!(r.state, SourceState::Modified, "{r:#?}");
    assert!(!marker.exists(), "butterfly ran the repository's core.fsmonitor command");
    let _ = fs::remove_file(&marker);
}

// ---- through ingest --------------------------------------------------------

fn export(files: &[&str]) -> String {
    let f: Vec<String> = files.iter().map(|p| format!(r#"{{"filename":{p:?},"segments":[[1,1,1,true,true,false]],"branches":[],"summary":{{}}}}"#)).collect();
    let fnames: Vec<String> = files.iter().map(|p| format!("{p:?}")).collect();
    format!(
        r#"{{"version":"3.1.0","type":"llvm.coverage.json.export","data":[{{"files":[{}],
           "functions":[{{"name":"f","count":1,"regions":[[1,1,3,2,1,0,0,0]],"branches":[],"filenames":[{}]}}]}}]}}"#,
        f.join(","),
        fnames.join(",")
    )
}

#[test]
fn ingest_records_the_source_revision_and_a_caveat_when_it_is_not_clean() {
    let d = standard();
    let out = scratch("ingest-out");
    let a = d.join("src/a.c");
    fs::write(out.join("coverage.json"), export(&[a.to_str().unwrap()])).unwrap();
    let opts = butterfly_ingest::IngestOptions { coverage_json: out.join("coverage.json"), source_root: Some(d.clone()), ..Default::default() };

    let ev = butterfly_ingest::ingest(&opts).unwrap();
    let r = ev.provenance.source_revision.as_ref().expect("recorded");
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    assert_eq!(r.id.as_ref().unwrap().revision, head(&d));
    assert!(!ev.provenance.caveats.iter().any(|c| c.contains("source revision")), "{:?}", ev.provenance.caveats);
    assert!(ev.validate().is_ok());
    assert!(ev.provenance.external_tools.iter().any(|t| t.name == "git"), "git ran, so it is identified: {:?}", ev.provenance.external_tools);

    write(&d, "src/a.c", "int a(void) {\n  return 6;\n}\n");
    let ev = butterfly_ingest::ingest(&opts).unwrap();
    let r = ev.provenance.source_revision.as_ref().unwrap();
    assert_eq!(r.state, SourceState::Modified);
    assert!(ev.provenance.caveats.iter().any(|c| c.contains("source revision") && c.contains("modified") && c.contains("src/a.c")), "{:?}", ev.provenance.caveats);
    // not a failure: ingest succeeded and the evidence loads
    assert!(ev.validate().is_ok());
}

/// `clang` on `PATH`, if there is one.
fn clang() -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join("clang")).find(|c| c.is_file()))
}

/// Through ingest, with clang's own line tables: for the host's own object
/// format, and for x86_64 and AArch64 ELF, whose unlinked objects keep the
/// offsets of their DWARF strings in RELA relocations, which are read as a
/// linker would apply them (review of 23e46aa). `-fdebug-prefix-map
/// <dir>=.`, the reproducible-build flag, records the compiler's working
/// directory as `.`, so every name in the tables is relative to a directory
/// they do not record. DWARF 5 records each file's MD5 beside its name,
/// which places it; DWARF 4 does not, and nothing does.
#[test]
fn ingest_places_a_relative_line_table_name_by_its_md5() {
    let Some(clang) = clang() else {
        butterfly_testsupport::fixture_missing("clang on PATH, to compile the objects whose line tables this reads");
        return;
    };
    for target in [None, Some("x86_64-linux-gnu"), Some("aarch64-linux-gnu")] {
        let tag = target.unwrap_or("host");
        let d = repo_with(
            &format!("relative-{tag}"),
            &[("src/a.c", "int a(void) {\n  return 1;\n}\n"), ("drivers/util.c", "int util(void) { return 1; }\n"), ("util.c", "int top(void) { return 2; }\n")],
        );
        let out = scratch(&format!("relative-out-{tag}"));
        let a = d.join("src/a.c");
        fs::write(out.join("coverage.json"), export(&[a.to_str().unwrap()])).unwrap();
        let compile = |cwd: &Path, name: &str, dwarf: &str, obj: &str| -> PathBuf {
            let o = out.join(obj);
            let mut c = Command::new(&clang);
            c.current_dir(cwd).env("PWD", cwd).args(["-c", "-O0", dwarf]);
            if let Some(t) = target {
                c.arg(format!("--target={t}"));
            }
            let run = c.arg(format!("-fdebug-prefix-map={}=.", cwd.display())).args([name, "-o"]).arg(&o).output().unwrap();
            assert!(run.status.success(), "clang {tag} {dwarf} {name}: {}", String::from_utf8_lossy(&run.stderr));
            o
        };
        let ingest = |objects: Vec<PathBuf>| {
            let opts = butterfly_ingest::IngestOptions { coverage_json: out.join("coverage.json"), objects, source_root: Some(d.clone()), ..Default::default() };
            let ev = butterfly_ingest::ingest(&opts).unwrap();
            assert!(ev.validate().is_ok());
            (ev.provenance.source_revision.clone().unwrap(), ev.provenance.caveats)
        };
        let revision = |obj: PathBuf| ingest(vec![obj]);
        let by_md5 = |r: &SourceRevision| r.notes.iter().any(|n| n.starts_with("1 file(s) the line tables name only relative"));

        // compiled from the source root, `src/a.c` is placed where it is
        let (r, _) = revision(compile(&d, "src/a.c", "-gdwarf-5", "root.o"));
        assert_eq!(r.state, SourceState::Clean, "{tag}: {r:#?}");
        assert!(by_md5(&r), "{tag}: {:?}", r.notes);

        // compiled from src/, `a.c` is nothing at the source root, but the end
        // of the file ingest read, with its MD5
        let (r, _) = revision(compile(&d.join("src"), "a.c", "-gdwarf-5", "src.o"));
        assert_eq!(r.state, SourceState::Clean, "{tag}: {r:#?}");
        assert!(by_md5(&r), "{tag}: {:?}", r.notes);

        // a copy of the top-level util.c, not in the revision, compiled in
        // its own directory: `util.c` has the MD5 of both, one as the revision
        // holds it and one not, so which the build read is not known
        write(&d, "vendor/util.c", "int top(void) { return 2; }\n");
        let (r, _) = revision(compile(&d.join("vendor"), "util.c", "-gdwarf-5", "vendor.o"));
        assert!(changes(&r).is_empty(), "{tag}: {r:#?}");
        let why = unknown_reason(&r);
        assert!(
            why.starts_with("util.c (util.c, vendor/util.c): the line tables name it only relative") && why.contains("more than one file that ends with it could be"),
            "{tag}: {why}"
        );
        fs::remove_dir_all(d.join("vendor")).unwrap();

        // the review's case: drivers/util.c, modified and compiled in
        // drivers/, is `util.c`, which the unrelated top-level util.c is not
        write(&d, "drivers/util.c", "int util(void) { return 42; }\n");
        let (r, caveats) = revision(compile(&d.join("drivers"), "util.c", "-gdwarf-5", "util.o"));
        assert!(changes(&r).is_empty(), "{tag}: {r:#?}");
        let why = unknown_reason(&r);
        assert!(why.starts_with("util.c: the line tables name it only relative") && why.contains("the build read another file"), "{tag}: {why}");
        assert!(caveats.iter().any(|c| c.starts_with("The source revision is unknown: util.c:")), "{tag}: {caveats:?}");

        // DWARF 4 records no MD5: nothing places `a.c`
        let (r, _) = revision(compile(&d.join("src"), "a.c", "-gdwarf-4", "src4.o"));
        let why = unknown_reason(&r);
        assert!(why.starts_with("a.c: the line tables name it only relative") && why.contains("record no checksum"), "{tag}: {why}");

        // one name from two images: `util.c`, compiled in drivers/ and at the
        // top, has two MD5s, or one and none (DWARF 4), so it may be either
        // file, and is not judged
        for top in [compile(&d, "util.c", "-gdwarf-5", "top.o"), compile(&d, "util.c", "-gdwarf-4", "top4.o")] {
            let (r, _) = ingest(vec![out.join("util.o"), top]);
            assert!(changes(&r).is_empty(), "{tag}: {r:#?}");
            let why = unknown_reason(&r);
            assert!(why.starts_with("util.c: the line tables name it only relative") && why.contains("do not record the same MD5 for it in every unit"), "{tag}: {why}");
        }
    }
}

/// The tree judged is the tree of the commit recorded. A commit that lands
/// between reading HEAD and reading its tree must not let the record name
/// the old commit while matching the files against the new one's tree --
/// which here would call an edit that the old commit does not contain
/// clean (#306 review). The stub is real git that commits the pending edit
/// right after answering `rev-parse HEAD`.
#[test]
fn the_tree_judged_is_the_tree_of_the_commit_recorded() {
    let d = standard();
    let before = head(&d);
    write(&d, "src/a.c", "int a(void) {\n  return 2;\n}\n");
    let tools = scratch("race");
    let real = git_exe();
    let git = stub(
        &tools,
        &format!(
            "{real:?} \"$@\"; rc=$?\ncase \"$*\" in *\"rev-parse --verify --quiet HEAD\"*) {real:?} -C {d:?} -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false commit -q -a -m race >/dev/null 2>&1;; esac\nexit $rc",
        ),
    );
    let r = inspect_with(&d, &[d.join("src/a.c")], &[], Some(git), Bounds::standard());
    assert_ne!(head(&d), before, "the stub must have committed in between, or this test proves nothing");
    assert_eq!(r.id.as_ref().map(|i| i.revision.as_str()), Some(before.as_str()), "the record names the commit read first: {r:#?}");
    assert!(matches!(r.state, SourceState::Modified), "the edit is not in the recorded commit, so the record must not read clean: {r:#?}");
    assert_eq!(changes(&r), vec![("src/a.c".to_string(), Change::Content)]);
}

// ---- what a clean record covers (#314) ----------------------------------

/// A header the build uses only for its types or macros is named by neither
/// the coverage export nor the line tables. Changed, it changes what was
/// compiled, so a record that reads clean must say that other files differ
/// rather than keep the count to itself (#314).
#[test]
fn a_clean_record_says_that_files_the_evidence_does_not_name_differ() {
    let d = repo_with("unnamed-header", &[("main.c", "#include \"config.h\"\nint main(void) { return LIMIT; }\n"), ("config.h", "#define LIMIT 10\n")]);
    // the control: nothing changed, nothing to say
    let r = run(&d, &[d.join("main.c")], &[]);
    assert_eq!((r.state.clone(), r.outside_build), (SourceState::Clean, Some(0)), "{r:#?}");
    assert_eq!(butterfly_ingest::revision::caveat(&r), None);

    write(&d, "config.h", "#define LIMIT 99\n");
    let r = run(&d, &[d.join("main.c")], &[]);
    assert_eq!(r.outside_build, Some(1), "{r:#?}");
    let c = butterfly_ingest::revision::caveat(&r).unwrap_or_default();
    assert!(c.contains("1 other file"), "a clean record over a changed file the evidence does not name must carry a caveat that says so: {c:?} {r:#?}");
}

/// HEAD holds `a.c` as a symlink whose target text is exactly the bytes of
/// the regular file `a.c` on disk: one blob id, but not the same file --
/// `git status` reports a type change (#314).
#[test]
fn a_symlink_in_the_revision_is_not_the_regular_file_with_its_bytes() {
    let d = scratch("typechange");
    g(&d, &["init", "-q"]);
    std::os::unix::fs::symlink("int limit = 99;", d.join("a.c")).unwrap();
    g(&d, &["add", "-A"]);
    g(&d, &["commit", "-q", "-m", "link"]);
    fs::remove_file(d.join("a.c")).unwrap();
    write(&d, "a.c", "int limit = 99;");
    assert!(g(&d, &["status", "--porcelain"]).contains("T a.c"), "the control: git sees a type change");
    let r = run(&d, &[d.join("a.c")], &[]);
    assert_eq!(r.state, SourceState::Modified, "{r:#?}");
    assert_eq!(changes(&r), vec![("a.c".to_string(), Change::Content)]);
}

// ---- links and `..` on the path the build named (review of 5b3d964) ------

/// A tracked symlink retargeted since the commit: `link.c` leads to `b.c`,
/// tracked and as HEAD holds it, where HEAD's leads to `a2.c`. The build
/// compiled `link.c` and so read `b.c`, which the revision's build does not:
/// the link is modified, whether the line tables give its absolute name or a
/// relative one that its MD5 places.
#[test]
fn a_tracked_symlink_retargeted_since_the_commit_is_modified() {
    let b = "int b(int x) {\n  return x * 5;\n}\n";
    let d = repo_with("relink", &[("src/a.c", "int a(void) {\n  return 1;\n}\n"), ("a2.c", "int a2(int x) {\n  return x * 7;\n}\n"), ("b.c", b)]);
    std::os::unix::fs::symlink("a2.c", d.join("link.c")).unwrap();
    g(&d, &["add", "-A"]);
    g(&d, &["commit", "-q", "-m", "link"]);
    let app = [d.join("src/a.c")];
    // the control: the link as HEAD holds it is judged with src/a.c and the
    // file it leads to
    let r = run(&d, &app, &[d.join("link.c")]);
    assert_eq!((r.state.clone(), r.verified_count), (SourceState::Clean, 3), "{r:#?}");
    fs::remove_file(d.join("link.c")).unwrap();
    std::os::unix::fs::symlink("b.c", d.join("link.c")).unwrap();
    let modified = vec![("link.c".to_string(), Change::Content)];
    let r = run(&d, &app, &[d.join("link.c")]);
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, modified.clone()), "{r:#?}");
    let r = run_recorded(&d, &app, &[(PathBuf::from("link.c"), md5_of(b))]);
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, modified), "{r:#?}");
    // where HEAD holds a directory, a link that stands in for it is not
    // the revision's either
    let e = repo_with("dir-link", &[("src/a.c", "int a(void) {\n  return 1;\n}\n"), ("inc/util.h", "#define U 1\n"), ("vendor/util.h", "#define U 1\n")]);
    fs::remove_dir_all(e.join("inc")).unwrap();
    std::os::unix::fs::symlink("vendor", e.join("inc")).unwrap();
    let r = run(&e, &[e.join("src/a.c")], &[e.join("inc/util.h")]);
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("inc".to_string(), Change::Content)]), "{r:#?}");
    // a link the revision does not hold is followed: the file it leads to is
    // judged, as HEAD holds it
    let f = repo_with("untracked-link", &[("src/a.c", "int a(void) {\n  return 1;\n}\n"), ("vendor/util.h", "#define U 1\n")]);
    std::os::unix::fs::symlink("vendor", f.join("inc")).unwrap();
    let r = run(&f, &[f.join("src/a.c")], &[f.join("inc/util.h")]);
    assert_eq!((r.state.clone(), r.verified_count), (SourceState::Clean, 2), "{r:#?}");
}

/// `..` after a symlinked directory, as the kernel resolves it: with
/// `link -> a/b`, `<repo>/link/../util.c` is `a/util.c`, the file the build
/// read, not the top-level `util.c` its text folds to. An absolute name with
/// no MD5 -- DWARF 4 -- named an edit to `a/util.c` clean.
#[test]
fn dotdot_after_a_symlinked_directory_names_the_file_the_kernel_reaches() {
    let d = repo_with(
        "dotdot-link",
        &[
            ("src/a.c", "int a(void) {\n  return 1;\n}\n"),
            ("util.c", "int util(int x) {\n  return x * 2;\n}\n"),
            ("a/util.c", "int util(int x) {\n  return x * 4;\n}\n"),
            ("a/b/keep", "keep\n"),
        ],
    );
    std::os::unix::fs::symlink("a/b", d.join("link")).unwrap();
    g(&d, &["add", "-A"]);
    g(&d, &["commit", "-q", "-m", "link"]);
    let app = [d.join("src/a.c")];
    let name = d.join("link/../util.c");
    let top = d.canonicalize().unwrap();
    // the control: as the revision holds it, clean, with a/util.c and the
    // link judged
    let r = run(&d, &app, std::slice::from_ref(&name));
    assert_eq!((r.state.clone(), r.verified_count), (SourceState::Clean, 3), "{r:#?}");
    // a `..` after a name no directory is at, and the revision holds none
    // there either: where it led is not known (review of 96981a4)
    let nowhere = d.join("nowhere/../util.c");
    let why = unknown_reason(&run(&d, &app, std::slice::from_ref(&nowhere)));
    let doubt =
        format!("{} (no directory is at {} now): the line tables give it with a `..` after a name that no directory is at now", nowhere.display(), top.join("nowhere").display());
    assert!(why.starts_with(&doubt), "{why}");
    write(&d, "a/util.c", "int util(int x) {\n  return x * 5; /* edit */\n}\n");
    let r = run(&d, &app, std::slice::from_ref(&name));
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("a/util.c".to_string(), Change::Content)]), "{r:#?}");
    // only the tracked link removed since: the same name is not taken by
    // its text to the top-level util.c, which read clean; the link is
    // missing, and where the `..` led is a doubt (review of 96981a4)
    fs::remove_file(d.join("link")).unwrap();
    let r = run(&d, &app, std::slice::from_ref(&name));
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("link".to_string(), Change::Missing)]), "{r:#?}");
    let lost = format!("(no directory is at {} now)", top.join("link").display());
    assert!(r.notes.iter().any(|n| n.contains(&lost)), "{r:#?}");
    // a directory in its place: the `..` leaves it for the top-level
    // util.c, which the revision's tree, with its link, does not
    fs::create_dir(d.join("link")).unwrap();
    let r = run(&d, &app, std::slice::from_ref(&name));
    assert_eq!((r.state.clone(), changes(&r), r.verified_count), (SourceState::Modified, vec![("link".to_string(), Change::Content)], 3), "{r:#?}");
    // a file in its place, which a `..` cannot follow: the link is not the
    // revision's, and where the `..` led is a doubt
    fs::remove_dir(d.join("link")).unwrap();
    fs::write(d.join("link"), "a/b\n").unwrap();
    let r = run(&d, &app, std::slice::from_ref(&name));
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("link".to_string(), Change::Content)]), "{r:#?}");
    assert!(r.notes.iter().any(|n| n.contains(&lost)), "{r:#?}");
    fs::remove_file(d.join("link")).unwrap();
    g(&d, &["checkout", "-q", "link"]);
    // gone since the build: missing where the kernel would look for it
    fs::remove_file(d.join("a/util.c")).unwrap();
    let r = run(&d, &app, &[name]);
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("a/util.c".to_string(), Change::Missing)]), "{r:#?}");
}

/// An image whose line tables were not read names none of the files its
/// code was compiled from: the record is unknown and names it, one doubt
/// however many, unless a file is modified.
#[test]
fn images_whose_line_tables_were_not_read_leave_the_record_unknown() {
    let d = standard();
    let app = [d.join("src/a.c")];
    fn compressed(q: &mut Request) {
        q.unread_lines = vec![("/out/img".into(), "they are compressed, and butterfly does not read compressed debug sections".into())];
    }
    assert_eq!(run(&d, &app, &[]).state, SourceState::Clean, "the control");
    let why = unknown_reason(&run_recorded_with(&d, &app, &[], compressed));
    assert!(why.starts_with("the DWARF line tables of /out/img were not read (they are compressed"), "{why}");
    let r = run_recorded_with(&d, &app, &[], |q| q.unread_lines = (1..=7).map(|i| (format!("/out/{i}.o"), "there are none".to_string())).collect());
    let why = unknown_reason(&r);
    assert!(why.starts_with("the DWARF line tables of 7 images were not read"), "{why}");
    assert!(
        why.ends_with("/out/1.o (there are none), /out/2.o (there are none), /out/3.o (there are none), /out/4.o (there are none), /out/5.o (there are none), and 2 more"),
        "{why}"
    );
    write(&d, "src/a.c", "int a(void) {\n  return 2;\n}\n");
    let r = run_recorded_with(&d, &app, &[], compressed);
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("src/a.c".to_string(), Change::Content)]), "{r:#?}");
}

/// Through ingest, with clang's own line tables, which name every file by
/// its absolute path here (no `-fdebug-prefix-map`):
/// - `clang -c link/../util.c`, with `link -> a/b`, compiles `a/util.c`, and
///   its DWARF 4 tables, which record no MD5, name `<repo>/link/../util.c`:
///   the same object, with only the link removed since, reads the link
///   missing, not the top-level `util.c` clean (review of 96981a4);
/// - the same through a link outside the working copy, `alias -> <repo>/a/b`:
///   with only that link removed, the object reads unknown, and the name is
///   not listed as outside (review of 3e06950);
/// - an object built without -g has no line tables, and one built with
///   compressed debug sections (`-gz`) has tables that are not read: either
///   names none of the files it was compiled from -- here a header with an
///   edit that the same object, uncompressed, shows.
#[test]
fn ingest_judges_the_file_the_build_read_and_names_images_whose_tables_it_did_not_read() {
    let Some(clang) = clang() else {
        butterfly_testsupport::fixture_missing("clang on PATH, to compile the objects whose line tables this reads");
        return;
    };
    let d = repo_with(
        "ingest-link",
        &[
            ("src/a.c", "int a(void) {\n  return 1;\n}\n"),
            ("src/b.c", "#include \"util.h\"\nint b(int x) {\n  return util(x);\n}\n"),
            ("src/util.h", "static inline int util(int x) { return x * 2; }\n"),
            ("util.c", "int util(int x) {\n  return x * 2;\n}\n"),
            ("a/util.c", "int util(int x) {\n  return x * 4;\n}\n"),
            ("a/b/keep", "keep\n"),
        ],
    );
    std::os::unix::fs::symlink("a/b", d.join("link")).unwrap();
    g(&d, &["add", "-A"]);
    g(&d, &["commit", "-q", "-m", "link"]);
    let out = scratch("ingest-link-out");
    let a = d.join("src/a.c");
    fs::write(out.join("coverage.json"), export(&[a.to_str().unwrap()])).unwrap();
    let compile = |name: &str, flags: &[&str], obj: &str| -> PathBuf {
        let o = out.join(obj);
        let run = Command::new(&clang).current_dir(&d).env("PWD", &d).args(["-c", "-O0"]).args(flags).args([name, "-o"]).arg(&o).output().unwrap();
        assert!(run.status.success(), "clang {flags:?} {name}: {}", String::from_utf8_lossy(&run.stderr));
        o
    };
    let ingest = |object: &Path| {
        let opts =
            butterfly_ingest::IngestOptions { coverage_json: out.join("coverage.json"), objects: vec![object.to_path_buf()], source_root: Some(d.clone()), ..Default::default() };
        let ev = butterfly_ingest::ingest(&opts).unwrap();
        assert!(ev.validate().is_ok());
        (ev.provenance.source_revision.clone().unwrap(), ev.provenance.caveats)
    };

    let (r, _) = ingest(&compile("link/../util.c", &["-gdwarf-4"], "u.o"));
    assert_eq!(r.state, SourceState::Clean, "the control: {r:#?}");
    write(&d, "a/util.c", "int util(int x) {\n  return x * 5; /* edit */\n}\n");
    let edited = compile("link/../util.c", &["-gdwarf-4"], "u.o");
    let (r, _) = ingest(&edited);
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("a/util.c".to_string(), Change::Content)]), "{r:#?}");
    fs::remove_file(d.join("link")).unwrap();
    let (r, _) = ingest(&edited);
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("link".to_string(), Change::Missing)]), "{r:#?}");
    g(&d, &["checkout", "-q", "link"]);

    // through a link OUTSIDE the working copy, into it (review of 3e06950):
    // `{work}/alias -> {wc}/a/b`, so `{work}/alias/../util.c` is a/util.c. The
    // same object, with only that link removed since, reads unknown: its
    // text leads to `{work}/util.c`, outside, but the build read a/util.c, so
    // the name is not listed as outside either
    let work = scratch("ingest-link-work");
    std::os::unix::fs::symlink(d.join("a/b"), work.join("alias")).unwrap();
    let outside = out.join("alias.o");
    let cc = Command::new(&clang).current_dir(&work).env("PWD", &work).args(["-c", "-O0", "-gdwarf-4", "alias/../util.c", "-o"]).arg(&outside).output().unwrap();
    assert!(cc.status.success(), "clang: {}", String::from_utf8_lossy(&cc.stderr));
    let (r, _) = ingest(&outside);
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("a/util.c".to_string(), Change::Content)]), "the control, the link intact: {r:#?}");
    fs::remove_file(work.join("alias")).unwrap();
    let (r, _) = ingest(&outside);
    assert!(changes(&r).is_empty(), "{r:#?}");
    let why = unknown_reason(&r);
    let name = work.join("alias/../util.c");
    assert!(why.starts_with(&format!("{} (no directory is at {} now): the line tables give it with a `..`", name.display(), work.join("alias").display())), "{why}");
    assert!(!r.unversioned.iter().any(|u| u.ends_with("util.c")), "listed as outside the working copy: {r:#?}");
    g(&d, &["checkout", "-q", "a/util.c"]);

    let bare = compile("src/a.c", &["-g0"], "bare.o");
    let (r, caveats) = ingest(&bare);
    let why = unknown_reason(&r);
    assert!(why.starts_with(&format!("the DWARF line tables of {} were not read (there are none", bare.display())), "{why}");
    assert!(
        caveats.iter().any(|c| c.starts_with(&format!("{}: no DWARF line table found", bare.display())) && c.contains("the source revision is not clean over them")),
        "{caveats:?}"
    );

    // compressed: an x86_64 ELF object, whose relocations are applied
    write(&d, "src/util.h", "static inline int util(int x) { return x * 3; }\n");
    let elf = ["--target=x86_64-linux-gnu", "-gdwarf-5"];
    let (r, _) = ingest(&compile("src/b.c", &elf, "b.o"));
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("src/util.h".to_string(), Change::Content)]), "the control: {r:#?}");
    let gz = compile("src/b.c", &[elf[0], elf[1], "-gz=zlib"], "b-gz.o");
    let compressed = {
        use object::{Object, ObjectSection};
        let bytes = fs::read(&gz).unwrap();
        let f = object::File::parse(&*bytes).unwrap();
        f.sections().any(|s| {
            s.name().is_ok_and(|n| n.starts_with(".debug")) && matches!(s.flags(), object::SectionFlags::Elf { sh_flags } if sh_flags & u64::from(object::elf::SHF_COMPRESSED) != 0)
        })
    };
    if !compressed {
        butterfly_testsupport::fixture_missing("a clang that compresses debug sections (-gz=zlib): this one was built without zlib");
        return;
    }
    let (r, caveats) = ingest(&gz);
    assert!(changes(&r).is_empty(), "{r:#?}");
    let why = unknown_reason(&r);
    assert!(why.starts_with(&format!("the DWARF line tables of {} were not read (they are compressed", gz.display())), "{why}");
    assert!(
        caveats.iter().any(|c| c.starts_with(&format!("{}: its debug sections are compressed", gz.display())) && c.contains("llvm-objcopy --decompress-debug-sections")),
        "{caveats:?}"
    );
}

/// Whether the record is the ambiguity doubt for `util.c`.
fn util_ambiguous(r: &SourceRevision) -> bool {
    matches!(&r.state, SourceState::Unknown(why) if why.starts_with("util.c (util.c, ") && why.contains("more than one file that ends with it could be the one the build read"))
}

/// Another name a placed file could have been read by is judged as the
/// build would have read it (review of 4d39dca): a file added to the index
/// and not committed, a tracked link whose target was edited, and a tracked
/// link retargeted at the placed file each give another record than the
/// placed file, so the placement is ambiguous, not clean.
#[test]
fn another_name_a_placed_file_could_be_read_by_is_judged_by_what_it_leads_to() {
    let util = "int util(void) { return 1; }\n";
    let app = "int app(void) { return 0; }\n";
    let named = [(PathBuf::from("util.c"), md5_of(util))];
    // added to the index, not committed
    let d = repo_with("other-name-staged", &[("src/app.c", app), ("util.c", util)]);
    write(&d, "vendor/util.c", util);
    g(&d, &["add", "vendor/util.c"]);
    let r = run_recorded(&d, &[d.join("src/app.c")], &named);
    assert!(util_ambiguous(&r), "{r:#?}");
    // and counted outside the build where the build did not use it
    assert_eq!(run(&d, &[d.join("src/app.c"), d.join("util.c")], &[]).outside_build, Some(1));
    // a tracked link to another file
    let d = repo_with("other-name-link", &[("src/app.c", app), ("util.c", util), ("other.c", "int other;\n")]);
    fs::create_dir_all(d.join("lib")).unwrap();
    std::os::unix::fs::symlink("../other.c", d.join("lib/util.c")).unwrap();
    g(&d, &["add", "-A"]);
    g(&d, &["commit", "-q", "-m", "link"]);
    let r = run_recorded(&d, &[d.join("src/app.c")], &named);
    assert_eq!(r.state, SourceState::Clean, "the link leads to another content: {r:#?}");
    // its target edited to the placed file's content
    write(&d, "other.c", util);
    let r = run_recorded(&d, &[d.join("src/app.c")], &named);
    assert!(util_ambiguous(&r), "{r:#?}");
    // retargeted at the placed file
    write(&d, "other.c", "int other;\n");
    fs::remove_file(d.join("lib/util.c")).unwrap();
    std::os::unix::fs::symlink("../util.c", d.join("lib/util.c")).unwrap();
    let r = run_recorded(&d, &[d.join("src/app.c")], &named);
    assert!(util_ambiguous(&r), "{r:#?}");
}

/// A link the build named in another case than the working copy lists it
/// is judged as the link it is, where the file system ignores case (review
/// of 4d39dca).
#[test]
fn a_link_named_in_another_case_is_judged_where_the_file_system_ignores_case() {
    let b = "int b(int x) {\n  return x * 5;\n}\n";
    let d = repo_with("link-case", &[("src/a.c", "int a(void) {\n  return 1;\n}\n"), ("a2.c", "int a2;\n"), ("b.c", b)]);
    if !d.join("SRC").exists() {
        return;
    }
    std::os::unix::fs::symlink("a2.c", d.join("link.c")).unwrap();
    g(&d, &["add", "-A"]);
    g(&d, &["commit", "-q", "-m", "link"]);
    fs::remove_file(d.join("link.c")).unwrap();
    std::os::unix::fs::symlink("b.c", d.join("link.c")).unwrap();
    let app = [d.join("src/a.c")];
    let want = (SourceState::Modified, vec![("link.c".to_string(), Change::Content)]);
    for name in ["link.c", "LINK.c"] {
        let r = run(&d, &app, &[d.join(name)]);
        assert_eq!((r.state.clone(), changes(&r)), want, "{name}: {r:#?}");
        let r = run_recorded(&d, &app, &[(PathBuf::from(name), md5_of(b))]);
        assert_eq!((r.state.clone(), changes(&r)), want, "relative {name}: {r:#?}");
        // the link it was placed by is not another file it could name
        assert!(!r.notes.iter().any(|n| n.contains("more than one file")), "relative {name}: {:?}", r.notes);
    }
}

/// A relative name placed by a tracked link that now leads out of the
/// working copy is not ambiguous with its own link: the link is judged.
#[test]
fn a_name_placed_by_a_link_out_of_the_working_copy_judges_the_link() {
    let out = scratch("link-out-target").join("b.c");
    let b = "int b(int x) {\n  return x * 5;\n}\n";
    fs::write(&out, b).unwrap();
    let d = repo_with("link-out", &[("src/a.c", "int a(void) {\n  return 1;\n}\n"), ("a2.c", "int a2;\n")]);
    std::os::unix::fs::symlink("a2.c", d.join("link.c")).unwrap();
    g(&d, &["add", "-A"]);
    g(&d, &["commit", "-q", "-m", "link"]);
    fs::remove_file(d.join("link.c")).unwrap();
    std::os::unix::fs::symlink(&out, d.join("link.c")).unwrap();
    let r = run_recorded(&d, &[d.join("src/a.c")], &[(PathBuf::from("link.c"), md5_of(b))]);
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("link.c".to_string(), Change::Content)]), "{r:#?}");
}

/// Each placement stands on the links of its own path, even where two
/// place their names at one file; a copy whose standing is not known --
/// reached by a link out of the working copy -- leaves the name ambiguous,
/// not modified; and where both copies differ from the revision, the links
/// on the way to the other are judged with it (review of the fix for
/// 4d39dca).
#[test]
fn each_placement_and_each_copy_stands_on_its_own_links() {
    let u = "#define U 1\n";
    let d = repo_with("own-links", &[("src/a.c", "int a;\n"), ("vendor/util.h", u), ("old/util.h", "#define U 0\n"), ("a/inc/util.h", u)]);
    std::os::unix::fs::symlink("old", d.join("inc")).unwrap();
    g(&d, &["add", "-A"]);
    g(&d, &["commit", "-q", "-m", "link"]);
    fs::remove_file(d.join("inc")).unwrap();
    std::os::unix::fs::symlink("vendor", d.join("inc")).unwrap();
    write(&d, "b/vendor/util.h", u);
    let read = [d.join("src/a.c"), d.join("vendor/util.h")];
    let r = run_recorded(&d, &read, &[(PathBuf::from("inc/util.h"), md5_of(u)), (PathBuf::from("vendor/util.h"), md5_of(u))]);
    assert!(matches!(r.state, SourceState::Unknown(_)) && changes(&r).is_empty(), "{r:#?}");

    // a copy reached by an untracked link out of the working copy
    let x = "int util(void) { return 2; }\n";
    let out = scratch("own-links-out").join("util.c");
    fs::write(&out, x).unwrap();
    let d = repo_with("own-links-elsewhere", &[("src/app.c", "int app;\n"), ("util.c", "int util(void) { return 1; }\n")]);
    write(&d, "util.c", x);
    fs::create_dir_all(d.join("lib")).unwrap();
    std::os::unix::fs::symlink(&out, d.join("lib/util.c")).unwrap();
    let r = run_recorded(&d, &[d.join("src/app.c")], &[(PathBuf::from("util.c"), md5_of(x))]);
    assert!(util_ambiguous(&r), "{r:#?}");

    // both changed: the other by its retargeted link to a clean file
    let d = repo_with("own-links-both", &[("src/app.c", "int app;\n"), ("util.c", "int util(void) { return 1; }\n"), ("clean.c", x), ("other.c", "int other;\n")]);
    fs::create_dir_all(d.join("lib")).unwrap();
    std::os::unix::fs::symlink("../other.c", d.join("lib/util.c")).unwrap();
    g(&d, &["add", "-A"]);
    g(&d, &["commit", "-q", "-m", "link"]);
    write(&d, "util.c", x);
    fs::remove_file(d.join("lib/util.c")).unwrap();
    std::os::unix::fs::symlink("../clean.c", d.join("lib/util.c")).unwrap();
    let r = run_recorded(&d, &[d.join("src/app.c")], &[(PathBuf::from("util.c"), md5_of(x))]);
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("lib/util.c".to_string(), Change::Content), ("util.c".to_string(), Change::Content)]), "{r:#?}");
}

/// A path the index holds at more than one stage -- an unmerged one, which
/// HEAD does not hold -- is one change outside the build.
#[test]
fn an_unmerged_path_is_counted_outside_once() {
    let d = repo_with("unmerged", &[("src/a.c", "int a;\n"), ("new.c", "int x = 0;\n")]);
    let base = g(&d, &["rev-parse", "--abbrev-ref", "HEAD"]).trim().to_string();
    g(&d, &["checkout", "-q", "-b", "other"]);
    write(&d, "new.c", "int x = 1;\n");
    g(&d, &["commit", "-q", "-am", "edit"]);
    g(&d, &["checkout", "-q", &base]);
    g(&d, &["rm", "-q", "new.c"]);
    g(&d, &["commit", "-q", "-m", "delete"]);
    // fails, with the conflict: run as `g` runs git, without its check
    let _ = Command::new(git_exe())
        .current_dir(&d)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", &d)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .args(["merge", "-q", "other"])
        .output();
    assert!(g(&d, &["ls-files", "-u"]).lines().count() >= 2, "a modify/delete conflict");
    assert!(g(&d, &["ls-tree", "HEAD", "new.c"]).is_empty(), "HEAD does not hold it");
    let r = run(&d, &[d.join("src/a.c")], &[]);
    assert_eq!(r.outside_build, Some(1), "{r:#?}");
}

/// The links on the path an MD5 placement was made by are judged only where
/// it stands: where it is not checked, they are not, even with the file
/// judged by another name (review of 4d39dca). Where it stands, and another
/// copy is untracked, both are judged.
#[test]
fn a_placements_links_are_judged_only_where_it_stands() {
    let u = "#define U 1\n";
    let d = repo_with("placement-links", &[("src/a.c", "int a;\n"), ("vendor/util.h", u), ("old/util.h", "#define U 0\n")]);
    std::os::unix::fs::symlink("old", d.join("inc")).unwrap();
    g(&d, &["add", "-A"]);
    g(&d, &["commit", "-q", "-m", "link"]);
    fs::remove_file(d.join("inc")).unwrap();
    std::os::unix::fs::symlink("vendor", d.join("inc")).unwrap();
    write(&d, "x/inc/util.h", u);
    let read = [d.join("src/a.c"), d.join("vendor/util.h")];
    let named = [(PathBuf::from("inc/util.h"), md5_of(u))];
    let r = run_recorded_with(&d, &read, &named, |q| q.max_walk_entries = 0);
    assert!(matches!(r.state, SourceState::Unknown(_)) && changes(&r).is_empty(), "{r:#?}");
    let r = run_recorded(&d, &read, &named);
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("inc".to_string(), Change::Content), ("x/inc/util.h".to_string(), Change::NotInRevision)]), "{r:#?}");
    assert_eq!(run_recorded(&d, &read, &[]).state, SourceState::Clean);
}

/// The file a name was placed at through a link has a name of its own,
/// which is another the build could have read: with the link retargeted
/// and the file clean, the name is ambiguous, not taken as the link's
/// (review of the fix for 4d39dca).
#[test]
fn the_file_a_link_placed_a_name_at_is_another_name_for_it() {
    let util = "int util(void) { return 1; }\n";
    let d = repo_with("placed-through", &[("src/app.c", "int app;\n"), ("lib/util.c", util), ("other.c", "int other;\n")]);
    std::os::unix::fs::symlink("other.c", d.join("util.c")).unwrap();
    g(&d, &["add", "-A"]);
    g(&d, &["commit", "-q", "-m", "link"]);
    fs::remove_file(d.join("util.c")).unwrap();
    std::os::unix::fs::symlink("lib/util.c", d.join("util.c")).unwrap();
    let r = run_recorded(&d, &[d.join("src/app.c")], &[(PathBuf::from("util.c"), md5_of(util))]);
    assert!(matches!(&r.state, SourceState::Unknown(why) if why.starts_with("util.c (util.c (through a link, at lib/util.c), lib/util.c)")), "{r:#?}");
}

/// A name placed through a link at a file out of the working copy stands on
/// that link: with the link retargeted, and another copy changed, both are
/// changed, not a doubt (review of the fix for 4d39dca).
#[test]
fn a_placement_out_of_the_working_copy_stands_on_its_links() {
    let b = "int b(int x) {\n  return x * 5;\n}\n";
    let out = scratch("out-links-target").join("link.c");
    fs::write(&out, b).unwrap();
    let d = repo_with("out-links", &[("src/a.c", "int a;\n"), ("a2.c", "int a2;\n")]);
    std::os::unix::fs::symlink("a2.c", d.join("link.c")).unwrap();
    g(&d, &["add", "-A"]);
    g(&d, &["commit", "-q", "-m", "link"]);
    fs::remove_file(d.join("link.c")).unwrap();
    std::os::unix::fs::symlink(&out, d.join("link.c")).unwrap();
    write(&d, "vendor/link.c", b);
    let r = run_recorded(&d, &[d.join("src/a.c")], &[(PathBuf::from("link.c"), md5_of(b))]);
    assert_eq!(r.state, SourceState::Modified, "{r:#?}");
    assert!(changes(&r).iter().any(|(p, _)| p == "link.c"), "{r:#?}");
}

/// A link that cannot be followed for want of permission may lead to the
/// placed file's content: it is judged unread, not passed over (review of
/// the fix for 4d39dca).
#[test]
fn a_link_that_cannot_be_followed_leaves_the_name_ambiguous() {
    use std::os::unix::fs::PermissionsExt;
    let util = "int util(void) { return 1; }\n";
    let out = scratch("link-eacces-target");
    fs::create_dir_all(out.join("locked")).unwrap();
    fs::write(out.join("locked/util.c"), util).unwrap();
    let d = repo_with("link-eacces", &[("src/app.c", "int app;\n"), ("util.c", util)]);
    fs::create_dir_all(d.join("lib")).unwrap();
    std::os::unix::fs::symlink(out.join("locked/util.c"), d.join("lib/util.c")).unwrap();
    fs::set_permissions(out.join("locked"), fs::Permissions::from_mode(0o000)).unwrap();
    // run as root, permission does not stop it
    let stopped = fs::metadata(d.join("lib/util.c")).is_err();
    let r = run_recorded(&d, &[d.join("src/app.c")], &[(PathBuf::from("util.c"), md5_of(util))]);
    fs::set_permissions(out.join("locked"), fs::Permissions::from_mode(0o755)).unwrap();
    if stopped {
        assert!(util_ambiguous(&r) && matches!(&r.state, SourceState::Unknown(why) if why.contains("lib/util.c (unread)")), "{r:#?}");
    }
}

/// A `..` in a name leaves a directory on the way, which is no link: the
/// file it lands on is the placement's own, not another file that ends
/// with the name (review of the fix for 4d39dca).
#[test]
fn a_dotdot_in_a_placed_name_is_no_link_to_another_name() {
    let d = repo_with("placed-dotdot", &[("src/app.c", "int app;\n"), ("util.h", "#define U 0\n")]);
    let u = "#define U 1\n";
    write(&d, "util.h", u);
    let r = run_recorded(&d, &[d.join("src/app.c")], &[(PathBuf::from("src/../util.h"), md5_of(u))]);
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("util.h".to_string(), Change::Content)]), "{r:#?}");
    assert!(!r.notes.iter().any(|n| n.contains("more than one file") || n.contains("through a link")), "{:?}", r.notes);
}

/// A `..` in the name a link placed a file by is taken before the link is
/// compared: the link the name ends with is the placement's own, not
/// another file that ends with it (review of the fix for 4d39dca).
#[test]
fn a_dotdot_before_the_link_a_name_was_placed_by_is_resolved() {
    let u = "int util(void) { return 1; }\n";
    let out = scratch("dotdot-link-target").join("util.c");
    fs::write(&out, u).unwrap();
    let d = repo_with("dotdot-link", &[("src/app.c", "int app;\n")]);
    std::os::unix::fs::symlink(&out, d.join("util.c")).unwrap();
    g(&d, &["add", "-A"]);
    g(&d, &["commit", "-q", "-m", "link"]);
    let r = run_recorded(&d, &[d.join("src/app.c")], &[(PathBuf::from("src/../util.c"), md5_of(u))]);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    assert!(!r.notes.iter().any(|n| n.contains("more than one file")), "{:?}", r.notes);
}

/// Where the file system ignores case, the file a `..` placed a name at is
/// the placement's own in whichever case it is spelled on disk (review of
/// the fix for 4d39dca).
#[test]
fn a_placed_file_in_another_case_is_its_own_where_case_is_ignored() {
    let u = "#define U 1\n";
    let d = repo_with("dotdot-case", &[("src/app.c", "int app;\n"), ("util.h", u)]);
    fs::rename(d.join("util.h"), d.join("Util.h")).unwrap();
    if !d.join("util.h").exists() {
        // case is told apart here
        return;
    }
    let r = run_recorded(&d, &[d.join("src/app.c")], &[(PathBuf::from("src/../util.h"), md5_of(u))]);
    assert!(!matches!(&r.state, SourceState::Unknown(why) if why.contains("more than one file")), "{r:#?}");
    assert!(!r.notes.iter().any(|n| n.contains("more than one file")), "{:?}", r.notes);
}

/// A `..` after a link in the name a placement was made by leads the build
/// past the link: the file it lands on, by its own name, is another the
/// build could have read, and with the link retargeted and the file clean
/// the name is ambiguous (review of the fix for 4d39dca).
#[test]
fn a_dotdot_after_a_link_leaves_the_file_it_lands_on_another_name() {
    let u = "int util(void) { return 1; }\n";
    let d = repo_with("dotdot-after-link", &[("src/app.c", "int app;\n"), ("lib/util.c", u), ("lib/sub/keep", "k\n"), ("old/sub/keep", "k\n")]);
    std::os::unix::fs::symlink("old/sub", d.join("inc")).unwrap();
    g(&d, &["add", "-A"]);
    g(&d, &["commit", "-q", "-m", "link"]);
    fs::remove_file(d.join("inc")).unwrap();
    std::os::unix::fs::symlink("lib/sub", d.join("inc")).unwrap();
    let r = run_recorded(&d, &[d.join("src/app.c")], &[(PathBuf::from("inc/../util.c"), md5_of(u))]);
    assert!(matches!(&r.state, SourceState::Unknown(why) if why.starts_with("inc/../util.c (inc/../util.c (through a link, at lib/util.c), lib/util.c)")), "{r:#?}");
}

/// A name placed through a link out of the working copy is shown by the
/// link's full path, not by the file it leads to twice (review of the fix
/// for 4d39dca).
#[test]
fn a_placement_through_a_link_out_of_the_working_copy_is_shown_by_it() {
    let u = "int util(void) { return 1; }\n";
    let outer = scratch("shown-out");
    let d = outer.join("repo");
    fs::create_dir_all(&d).unwrap();
    for (rel, text) in [("src/app.c", "int app;\n"), ("lib/util.c", u), ("old/util.c", "int old;\n")] {
        write(&d, rel, text);
    }
    g(&d, &["init", "-q"]);
    std::os::unix::fs::symlink("old", d.join("inc")).unwrap();
    g(&d, &["add", "-A"]);
    g(&d, &["commit", "-q", "-m", "init"]);
    fs::remove_file(d.join("inc")).unwrap();
    std::os::unix::fs::symlink("lib", d.join("inc")).unwrap();
    std::os::unix::fs::symlink(d.join("inc/util.c"), outer.join("util.c")).unwrap();
    let r = run_recorded(&d, &[d.join("src/app.c")], &[(PathBuf::from("../util.c"), md5_of(u))]);
    let by = format!("{} (through a link, at lib/util.c)", outer.join("util.c").display());
    assert!(matches!(&r.state, SourceState::Unknown(why) if why.contains(&by)), "{r:#?}");
}

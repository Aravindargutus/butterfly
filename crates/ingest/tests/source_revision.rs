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

/// A file outside the working copy is listed as unversioned, not judged.
/// A name outside it that no file is at here is a doubt: a source of the
/// working copy, its name remapped (`-fdebug-prefix-map`,
/// `--remap-path-prefix`), is named so, and an edit to it read clean
/// (review of 4fd7b20).
#[test]
fn sources_outside_the_repository_are_listed_as_unversioned_not_modified() {
    let d = standard();
    let sdk = scratch("sdk");
    write(&sdk, "include/sdk.h", "#define SDK 1\n");
    let r = run(&d, &[d.join("src/a.c")], &[sdk.join("include/sdk.h")]);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    assert_eq!(r.unversioned_count, 1);
    assert!(r.unversioned.contains(&sdk.join("include/sdk.h").display().to_string()), "{:?}", r.unversioned);
    assert!(r.modified.is_empty());
    let gone = PathBuf::from("/usr/include/definitely-not-here.h");
    let why = unknown_reason(&run(&d, &[d.join("src/a.c")], &[sdk.join("include/sdk.h"), gone.clone()]));
    assert!(why.starts_with(&format!("{}: the line tables name it outside the working copy, and no file is at that name on this machine", gone.display())), "{why}");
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
    // External files still have to agree with any recorded digest.
    let outside = scratch("abs-outside");
    write(&outside, "sys.h", "#define S 1\n");
    let r = run_recorded(&d, &a, &[(outside.join("sys.h"), md5_of("#define S 0\n"))]);
    assert!(unknown_reason(&r).contains("MD5"));
    let r = run_recorded(&d, &a, &[(outside.join("sys.h"), md5_of("#define S 1\n"))]);
    assert_eq!(r.state, SourceState::Clean);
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

/// A Rust toolchain at `dir` built from `commit`: precompiled libraries,
/// `core` naming `/rustc/<commit>/`, each holding the units `units`
/// (`(crate, unit name)`).
fn toolchain(dir: &Path, commit: &str, units: &[(&str, &str)]) -> PathBuf {
    let lib = dir.join("lib/rustlib/x86_64-unknown-linux-gnu/lib");
    fs::create_dir_all(&lib).unwrap();
    fs::write(lib.join("libcore-0123456789abcdef.rlib"), format!("!<arch>\n... /rustc/{commit}/library/core/src/lib.rs ...")).unwrap();
    for (krate, unit) in units {
        let f = lib.join(format!("lib{krate}-0123456789abcdef.rlib"));
        let mut b = fs::read(&f).unwrap_or_else(|_| b"!<arch>\n".to_vec());
        b.extend_from_slice(format!(" {unit} ").as_bytes());
        fs::write(f, b).unwrap();
    }
    dir.to_path_buf()
}

/// As `run`, with these Rust toolchains on the machine, and each line-table
/// name given by these units (`DW_AT_name`, `DW_AT_comp_dir`).
fn run_with_toolchains(start: &Path, read: &[PathBuf], dwarf: &[(PathBuf, Vec<(String, String)>)], sysroots: Vec<PathBuf>) -> SourceRevision {
    let bytes: Vec<Vec<u8>> = read.iter().map(|p| fs::read(p).unwrap()).collect();
    let mut files: Vec<BuildFile> =
        read.iter().zip(&bytes).map(|(p, b)| BuildFile { path: p.clone(), bytes: Some(b.as_slice()), recorded: Recorded::Nothing, spelled: None }).collect();
    files.extend(dwarf.iter().map(|(p, _)| BuildFile { path: p.clone(), bytes: None, recorded: Recorded::Nothing, spelled: None }));
    let mut req = Request::new(start.to_path_buf(), files);
    req.git = Some(git_exe());
    req.rust_sysroots = sysroots;
    req.line_units = dwarf
        .iter()
        .map(|(p, u)| {
            (
                p.clone(),
                u.iter()
                    .map(|(name, dir)| butterfly_ingest::objectcode::SourceUnit {
                        name: name.clone(),
                        dir: dir.clone(),
                        rust: Some(butterfly_ingest::objectcode::RustCompiler { producer: "rustc".into(), target: "ELF/X86_64/true/true".into() }),
                        ..Default::default()
                    })
                    .collect(),
            )
        })
        .collect();
    let r = inspect(&req);
    r.check().unwrap_or_else(|e| panic!("{e}: {r:#?}"));
    r
}

/// The Rust toolchain's own sources: the precompiled standard library names
/// them under `/rustc/<rustc's commit>/`, and `core` pulls in `portable-simd`
/// and `stdarch` by `#[path]`, so every std-linked Rust binary's line tables
/// hold names like `/rustc/<commit>/library/core/src/../../stdarch/...`, with
/// a `..` after the missing `/rustc`. Such a name is outside the working
/// copy, not a doubt, only where every unit whose line tables give it is
/// one of the toolchain's own precompiled units: built in `/rustc/<commit>`,
/// and held, by its full name, in a precompiled library of a toolchain here
/// built from that commit. Neither the text nor a file of that name in
/// rust-src is enough: a project can remap its own sources onto the same
/// spelling, and an edit to one read clean (reviews of 494df9f and 9a3d872).
#[test]
fn the_rust_toolchains_own_names_are_outside_the_working_copy_only_where_its_own_units_give_them() {
    if Path::new("/rustc").symlink_metadata().is_ok() {
        butterfly_testsupport::fixture_missing("a machine without /rustc, where the toolchain's names are at no directory");
        return;
    }
    let d = standard();
    let app = [d.join("src/a.c")];
    let commit = "8bab26f4f68e0e26f0bb7960be334d5b520ea452";
    let root = format!("/rustc/{commit}");
    let core = format!("{root}/library/core/src/lib.rs/@/core.318a34b566a36fe-cgu.0");
    let std = format!("{root}/library/std/src/lib.rs/@/std.7648081134ee26d8-cgu.0");
    let unit = |name: &str, dir: &str| (name.to_string(), dir.to_string());
    let simd = PathBuf::from(format!("{root}/library/core/src/../../portable-simd/crates/core_simd/src/masks.rs"));
    let ours = toolchain(&scratch("tc-ours"), commit, &[("core", &core), ("std", &std)]);
    let by_core = vec![unit(&core, &root)];
    // Literal names in a fake archive are not compilation units.
    let r = run_with_toolchains(&d, &app, &[(simd.clone(), vec![unit(&core, &root), unit(&std, &root)])], vec![ours.clone()]);
    assert!(unknown_reason(&r).contains("which no Rust toolchain here holds"));
    let refused = |r: &SourceRevision, name: &Path, by: &str| {
        let why = unknown_reason(r);
        assert!(why.contains(&name.display().to_string()) && why.contains(by) && why.contains("only the Rust toolchain's own precompiled units give"), "{name:?}: {why}");
    };
    // The same rule applies to a dependency path.
    let dep = PathBuf::from("/rust/deps/addr2line-0.25.1/src/frame.rs");
    let r = run_with_toolchains(&d, &app, &[(dep.clone(), vec![unit(&std, &root)])], vec![ours.clone()]);
    assert!(unknown_reason(&r).contains("Rust source ownership"));
    // the same name, given by a project's unit: whose file it is is not known
    let why = unknown_reason(&run_with_toolchains(&d, &app, &[(dep.clone(), vec![unit("src/f.c", "/build/proj")])], vec![ours.clone()]));
    assert!(why.contains("Rust source ownership") && why.contains("src/f.c"), "{why}");
    // a /rustc/<commit>/ name without a `..`, a project's whole tree mapped
    // there (-fdebug-prefix-map <wc>=/rustc/<commit>): the unit says whose
    let flat = PathBuf::from(format!("{root}/src/f.c"));
    refused(&run_with_toolchains(&d, &app, &[(flat.clone(), vec![unit("src/f.c", &root)])], vec![ours.clone()]), &flat, "src/f.c");
    // the review's case: the project's own unit, its source remapped onto a
    // name rust-src holds, built in the project's directory
    let mapped = PathBuf::from(format!("{root}/sensors/../library/core/src/lib.rs"));
    let sensors = format!("{root}/sensors/../library/core/src/lib.rs/@/sensors.c757469362a7baa9-cgu.0");
    refused(&run_with_toolchains(&d, &app, &[(mapped.clone(), vec![unit(&sensors, "/work/live-rs")])], vec![ours.clone()]), &mapped, "/work/live-rs");
    // ... or saying it was built in /rustc/<commit>: no toolchain holds it
    refused(&run_with_toolchains(&d, &app, &[(mapped.clone(), vec![unit(&sensors, &root)])], vec![ours.clone()]), &mapped, "sensors.c757469362a7baa9-cgu.0");
    // the toolchain's unit and a project's both give it: a project's own unit
    // naming the standard library where rustc has no rust-src to name
    refused(
        &run_with_toolchains(&d, &app, &[(simd.clone(), vec![unit(&core, &root), unit("h.rs/@/h.707ded882eacd1c0-cgu.0", "/work/h")])], vec![ours.clone()]),
        &simd,
        "which no Rust toolchain here holds",
    );
    // a toolchain unit's name, built elsewhere
    refused(&run_with_toolchains(&d, &app, &[(simd.clone(), vec![unit(&core, "/work")])], vec![ours.clone()]), &simd, "built in /work");
    // no unit recorded; no toolchain here; one built from another commit;
    // one that does not hold that unit
    refused(&run_with_toolchains(&d, &app, &[(simd.clone(), vec![])], vec![ours.clone()]), &simd, "no unit that gives it is recorded");
    refused(&run_with_toolchains(&d, &app, &[(simd.clone(), by_core.clone())], vec![]), &simd, "which no Rust toolchain here holds");
    let other = toolchain(&scratch("tc-other"), "969b803cbe1d4499f841ae0a49c637d8c70a0458", &[("std", &std)]);
    refused(&run_with_toolchains(&d, &app, &[(simd.clone(), by_core.clone())], vec![other]), &simd, "which no Rust toolchain here holds");
    let bare = toolchain(&scratch("tc-bare"), commit, &[]);
    refused(&run_with_toolchains(&d, &app, &[(simd.clone(), by_core.clone())], vec![bare]), &simd, "which no Rust toolchain here holds");
    // no such name: each stays the doubt any `..` after a missing name is
    for name in [
        format!("{root}/library/../../../etc/x.rs"),
        format!("/rustc/{}/library/core/src/../x.rs", &commit[..39]),
        format!("/rustc/{}/library/core/src/../x.rs", commit.to_uppercase()),
        format!("/rustcx/{commit}/library/core/src/../x.rs"),
    ] {
        let why = unknown_reason(&run_with_toolchains(&d, &app, &[(PathBuf::from(&name), by_core.clone())], vec![ours.clone()]));
        assert!(why.contains(&name) && why.contains("after a name that no directory is at now"), "{name}: {why}");
    }
}

/// Through ingest, with clang's own line tables, for C and C++ (review of
/// 4fd7b20): a source of the working copy whose name the build remapped out
/// of it (`-fdebug-prefix-map`) onto a name no file is at here -- an
/// ordinary prefix, or a Rust toolchain's /rustc/<commit> -- is never read
/// clean: before an edit or after one, which file the build read is not
/// known.
#[test]
fn ingest_does_not_read_a_c_or_cpp_source_remapped_out_of_the_working_copy_as_clean() {
    let Some(clang) = clang() else {
        butterfly_testsupport::fixture_missing("clang on PATH, to compile the objects whose line tables this reads");
        return;
    };
    let commit = "8bab26f4f68e0e26f0bb7960be334d5b520ea452";
    for (src, driver) in [("src/f.c", clang.clone()), ("src/g.cpp", clang.with_file_name("clang++"))] {
        if !driver.is_file() {
            butterfly_testsupport::fixture_missing("clang++ beside clang");
            continue;
        }
        for to in ["/build/proj".to_string(), format!("/rustc/{commit}")] {
            let d = repo_with("remap-cc", &[("src/a.c", "int a(void) {\n  return 1;\n}\n"), (src, "int is_fault(int n) {\n  return n < 0;\n}\n")]);
            let top = d.canonicalize().unwrap();
            let out = scratch("remap-cc-out");
            let object = out.join("f.o");
            let cc = Command::new(&driver)
                .current_dir(&top)
                .args(["-c", "-O0", "-g"])
                .arg(format!("-fdebug-prefix-map={}={to}", top.display()))
                .arg(src)
                .arg("-o")
                .arg(&object)
                .output()
                .unwrap();
            assert!(cc.status.success(), "{}", String::from_utf8_lossy(&cc.stderr));
            fs::write(out.join("coverage.json"), export(&[top.join("src/a.c").to_str().unwrap()])).unwrap();
            let ingest = || {
                let opts = butterfly_ingest::IngestOptions {
                    coverage_json: out.join("coverage.json"),
                    objects: vec![object.clone()],
                    source_root: Some(top.clone()),
                    ..Default::default()
                };
                butterfly_ingest::ingest(&opts).unwrap().provenance.source_revision.unwrap()
            };
            let why = unknown_reason(&ingest());
            assert!(why.contains(&format!("{to}/{src}")), "{src} -> {to}: {why}");
            write(&top, src, "int is_fault(int n) {\n  return n > 0;\n}\n");
            assert!(!matches!(ingest().state, SourceState::Clean), "{src} -> {to}: an edit reads clean");
        }
    }
}

/// Through ingest, with rustc's own line tables (review of 9a3d872): a
/// project's crate whose source is remapped onto a name the standard library
/// has (`--remap-path-prefix <src>=/rustc/<commit>/sensors/../library/core/src`)
/// is not taken for the toolchain's, whatever rust-src holds: the unit that
/// gives it is the project's.
#[test]
fn ingest_does_not_take_a_remapped_project_unit_for_the_rust_toolchains() {
    if Path::new("/rustc").symlink_metadata().is_ok() {
        butterfly_testsupport::fixture_missing("a machine without /rustc");
        return;
    }
    let Some(rustc) = std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join("rustc")).find(|c| c.is_file())) else {
        butterfly_testsupport::fixture_missing("rustc on PATH, to compile the unit whose line tables this reads");
        return;
    };
    let vv = Command::new(&rustc).arg("-vV").output().unwrap();
    let commit = String::from_utf8_lossy(&vv.stdout).lines().find_map(|l| l.strip_prefix("commit-hash: ").map(str::to_string)).unwrap();
    let d = repo_with(
        "rust-remap",
        &[
            ("src/a.c", "int a(void) {\n  return 1;\n}\n"),
            ("src/lib.rs", "#![no_std]\n#[unsafe(no_mangle)]\npub extern \"C\" fn is_fault(n: i32) -> i32 {\n    (n < 0) as i32\n}\n"),
        ],
    );
    let top = d.canonicalize().unwrap();
    let out = scratch("rust-remap-out");
    let object = out.join("mapped.o");
    let run = Command::new(&rustc)
        .current_dir(&top)
        .args(["-g", "--edition", "2021", "--crate-name", "sensors", "--crate-type", "lib", "--emit=obj"])
        .arg(format!("--remap-path-prefix={}=/rustc/{commit}/sensors/../library/core/src", top.join("src").display()))
        .arg(top.join("src/lib.rs"))
        .arg("-o")
        .arg(&object)
        .output()
        .unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    // the coverage export names a C file of the project, as a mixed build's
    // would; the Rust unit is named only by its line tables
    fs::write(out.join("coverage.json"), export(&[top.join("src/a.c").to_str().unwrap()])).unwrap();
    let ingest = || {
        let opts =
            butterfly_ingest::IngestOptions { coverage_json: out.join("coverage.json"), objects: vec![object.clone()], source_root: Some(top.clone()), ..Default::default() };
        butterfly_ingest::ingest(&opts).unwrap().provenance.source_revision.unwrap()
    };
    let why = unknown_reason(&ingest());
    assert!(why.contains("sensors.") && why.contains("only the Rust toolchain's own precompiled units give"), "{why}");
    // edited since: still not clean
    write(&top, "src/lib.rs", "#![no_std]\n#[unsafe(no_mangle)]\npub extern \"C\" fn is_fault(n: i32) -> i32 {\n    (n > 0) as i32\n}\n");
    assert!(!matches!(ingest().state, SourceState::Clean), "an edit to the remapped source reads clean");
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

#[test]
fn original_sources_are_bound_to_the_objects_and_bytes_before_revision_credit() {
    use serde_json::json;
    use sha2::{Digest, Sha256};
    let Some(cc) = clang() else {
        butterfly_testsupport::fixture_missing("clang");
        return;
    };
    let code = "int sensor(int n){return n<0;}\n";
    let d = repo_with("origins", &[("a.c", "int a(void){\nreturn 1;\n}\n"), ("original.c", code), ("copy.c", code)]);
    let out = scratch("origin-build");
    let original = d.join("original.c");
    let copy = d.join("copy.c");
    let obj = out.join("s.o");
    let compile = Command::new(cc)
        .current_dir(&d)
        .arg("-gdwarf-5")
        .arg(format!("-fdebug-prefix-map={}={}", original.display(), copy.display()))
        .arg("-c")
        .arg(&original)
        .arg("-o")
        .arg(&obj)
        .output()
        .unwrap();
    assert!(compile.status.success(), "{}", String::from_utf8_lossy(&compile.stderr));
    let coverage = out.join("cov.json");
    fs::write(&coverage, export(&[d.join("a.c").to_str().unwrap()])).unwrap();
    let mut options = butterfly_ingest::IngestOptions { coverage_json: coverage, objects: vec![obj.clone()], source_root: Some(d.clone()), ..Default::default() };
    let digest = |file: &Path| format!("{:x}", Sha256::digest(fs::read(file).unwrap()));
    let manifest = json!({"schema":"butterfly-source-origins/1","artifacts":[digest(&obj)],"files":[{"recorded":copy,"source":original,"sha256":digest(&original)}]});
    let path = out.join("origins.json");
    let save = |m: &serde_json::Value| fs::write(&path, m.to_string()).unwrap();
    let run = |o: &butterfly_ingest::IngestOptions| butterfly_ingest::ingest(o).map(|e| e.provenance);
    save(&manifest);
    options.source_origins = Some(path.clone());
    let proof = run(&options).unwrap();
    assert_eq!(proof.source_revision.unwrap().state, SourceState::Clean);
    assert!(proof.inputs.iter().any(|i| i.role == "source-origins" && i.sha256 == digest(&path)));
    for pointer in ["/artifacts/0", "/files/0/recorded", "/files/0/sha256", "/schema"] {
        let mut bad = manifest.clone();
        *bad.pointer_mut(pointer).unwrap() = json!("wrong");
        save(&bad);
        assert!(run(&options).is_err(), "{pointer}");
    }
    let mut bad = manifest.clone();
    bad["files"] = json!([]);
    save(&bad);
    assert!(run(&options).is_err());
    // An alias can be used only with its build-time physical destination.
    // The bytes at the second destination are identical, even after the
    // original changes. The path check must be independent of that edit.
    let alias = out.join("active.c");
    std::os::unix::fs::symlink(&original, &alias).unwrap();
    let mut via_link = manifest.clone();
    via_link["files"][0]["source"] = json!(alias);
    save(&via_link);
    assert!(run(&options).unwrap_err().to_string().contains("physical path"));
    via_link["files"][0]["resolved"] = json!(original);
    save(&via_link);
    assert_eq!(run(&options).unwrap().source_revision.unwrap().state, SourceState::Clean);
    fs::remove_file(&alias).unwrap();
    std::os::unix::fs::symlink(&copy, &alias).unwrap();
    assert!(run(&options).unwrap_err().to_string().contains("physical path"));

    // An entry for an identical second unit must not collapse into the
    // first. In particular the two units can have the very same identity.
    let second = out.join("twin.o");
    fs::copy(&obj, &second).unwrap();
    let mut twice = manifest.clone();
    twice["artifacts"] = json!([digest(&obj), digest(&second)]);
    save(&twice);
    options.objects.push(second);
    assert!(run(&options).unwrap_err().to_string().contains("2 contributing"), "identical file entries were merged");
    options.objects.pop();
    save(&manifest);
    write(&d, "README.md", "unrelated");
    g(&d, &["add", "README.md"]);
    g(&d, &["commit", "-qm", "add readme"]);
    write(&d, "README.md", "changed");
    // A map alone cannot prove a changed path was unrelated. A compiler
    // can consume sources of any suffix, including inputs without rows.
    assert!(unknown_reason(&run(&options).unwrap().source_revision.unwrap()).contains("README.md"));
    write(&d, "README.md", "unrelated");
    write(&d, "original.c", code.replace("n<0", "n>0"));
    assert!(run(&options).is_err());
    options.source_origins = None;
    assert!(unknown_reason(&run(&options).unwrap().source_revision.unwrap()).contains("original.c"));
}

#[test]
fn outside_sources_require_regular_files_and_matching_checksums() {
    use std::os::unix::fs::symlink;
    let d = standard();
    let read = [d.join("src/a.c")];
    let external = scratch("special");
    let real = external.join("file.c");
    fs::write(&real, "real").unwrap();
    let fifo = external.join("fifo");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let link = external.join("loop");
    symlink(&link, &link).unwrap();
    for path in [fifo, link, real.join("child")] {
        assert!(matches!(run(&d, &read, &[path]).state, SourceState::Unknown(_)));
    }
    assert_eq!(run(&d, &read, std::slice::from_ref(&real)).state, SourceState::Clean);
    assert!(matches!(run_recorded(&d, &read, &[(real, Recorded::Md5([1; 16]))]).state, SourceState::Unknown(_)));
}

#[test]
fn a_map_of_all_visible_rows_does_not_clear_an_invisible_linked_source() {
    use serde_json::json;
    use sha2::{Digest, Sha256};
    let Some(cc) = clang() else {
        butterfly_testsupport::fixture_missing("clang");
        return;
    };
    let hidden = "int is_fault(int n){return n<0;}\n";
    let d = repo_with("partial-lines", &[("controller.c", "extern int is_fault(int);\nint control(int n){\nreturn is_fault(n);\n}\n"), ("fault.c", hidden)]);
    let out = scratch("partial-link");
    let image = out.join("sensor");
    let visible = d.join("controller.c");
    for (src, flag, object) in [("controller.c", "-gdwarf-4", "controller.o"), ("fault.c", "-g0", "fault.o")] {
        assert!(Command::new(&cc).args(["-fPIC", flag, "-c"]).arg(d.join(src)).arg("-o").arg(out.join(object)).status().unwrap().success());
    }
    let mode = if cfg!(target_os = "macos") { "-dynamiclib" } else { "-shared" };
    assert!(Command::new(&cc).current_dir(&out).args([mode, "controller.o", "fault.o", "-o", "sensor"]).status().unwrap().success());
    let digest = |file: &Path| format!("{:x}", Sha256::digest(fs::read(file).unwrap()));
    let mut artifacts = vec![digest(&image)];
    if cfg!(target_os = "macos") {
        assert!(Command::new("xcrun").arg("dsymutil").arg(&image).status().unwrap().success());
        artifacts.push(digest(&out.join("sensor.dSYM/Contents/Resources/DWARF/sensor")));
    }
    let coverage = out.join("cov.json");
    fs::write(&coverage, export(&[visible.to_str().unwrap()])).unwrap();
    let map = out.join("map.json");
    fs::write(
        &map,
        json!({"schema":"butterfly-source-origins/1","artifacts":artifacts,
        "files":[{"recorded":visible,"source":visible,"sha256":digest(&visible)}]})
        .to_string(),
    )
    .unwrap();
    let opts = butterfly_ingest::IngestOptions { coverage_json: coverage, objects: vec![image], source_root: Some(d.clone()), source_origins: Some(map), ..Default::default() };
    let run = || butterfly_ingest::ingest(&opts).unwrap().provenance.source_revision.unwrap();
    assert_eq!(run().state, SourceState::Clean);
    write(&d, "fault.c", hidden.replace("n<0", "n>0"));
    assert!(unknown_reason(&run()).contains("fault.c"));
    write(&d, "fault.c", hidden);
    assert_eq!(run().state, SourceState::Clean);
}

#[test]
fn an_unnamed_gitlink_and_inputs_without_standard_extensions_are_audited() {
    let d = standard();
    let sub = d.join("lib");
    write(&d, "lib/fault.ipp", "original");
    g(&sub, &["init", "-q"]);
    g(&sub, &["add", "-A"]);
    g(&sub, &["commit", "-qm", "submodule"]);
    g(&d, &["add", "lib"]);
    g(&d, &["commit", "-qm", "record submodule"]);
    let inspect = || {
        run_recorded_with(&d, &[], &[(d.join("src/a.c"), Recorded::Nothing)], |q| {
            q.line_units.entry(d.join("src/a.c")).or_default();
        })
    };
    assert_eq!(inspect().state, SourceState::Clean);
    write(&sub, "fault.ipp", "changed");
    assert!(unknown_reason(&inspect()).contains("fault.ipp"));
    write(&sub, "fault.ipp", "original");
    assert_eq!(inspect().state, SourceState::Clean);
    write(&d, "fault.def", "int is_fault(int n) { return n > 0; }");
    assert!(unknown_reason(&inspect()).contains("fault.def"));
    g(&d, &["add", "fault.def"]);
    assert!(unknown_reason(&inspect()).contains("fault.def"));
}

#[test]
fn an_ingest_without_line_tables_still_checks_unlisted_inputs() {
    let d = standard();
    let inspect = || run_recorded_with(&d, &[d.join("src/a.c")], &[], |q| q.audit_checkout = true);
    assert_eq!(inspect().state, SourceState::Clean);
    write(&d, "src/inc.h", "#define X 2");
    assert!(unknown_reason(&inspect()).contains("inc.h"));
    g(&d, &["restore", "src/inc.h"]);
    assert_eq!(inspect().state, SourceState::Clean);
    // A calibration input can have exactly the header of a coverage export.
    write(&d, "calibration.json", format!(r#"{{"data":[{{"files":[]}}],"value":"{}"}}"#, "1".repeat(64)));
    assert!(unknown_reason(&inspect()).contains("calibration.json"));
}

#[test]
fn replacement_refs_do_not_change_what_the_named_commit_holds() {
    let d = standard();
    let original = head(&d);
    write(&d, "src/a.c", "int a(void) { return 2; }");
    g(&d, &["add", "src/a.c"]);
    let tree = g(&d, &["write-tree"]);
    let replacement = g(&d, &["commit-tree", tree.trim(), "-m", "different source"]);
    g(&d, &["replace", "HEAD", replacement.trim()]);
    assert_eq!(g(&d, &["status", "--porcelain"]).trim(), "");
    let r = run(&d, &[d.join("src/a.c")], &[]);
    assert_eq!(r.id.as_ref().unwrap().revision, original);
    assert_eq!(r.state, SourceState::Modified, "{r:#?}");
}

#[test]
fn loose_selector_needs_the_build_time_destination() {
    let d = repo_with("selector", &[("a.c", "a"), ("b.c", "b")]);
    let selected = d.join("active.c");
    let audit = || run_recorded_with(&d, &[], &[(selected.clone(), Recorded::Nothing)], |q| q.audit_checkout = true);
    for target in ["a.c", "b.c"] {
        std::os::unix::fs::symlink(target, &selected).unwrap();
        assert!(unknown_reason(&audit()).contains("active.c"));
        g(&d, &["add", "active.c"]);
        assert!(unknown_reason(&audit()).contains("active.c"));
        fs::remove_file(&selected).unwrap();
    }
    std::os::unix::fs::symlink("b.c", &selected).unwrap();
    g(&d, &["commit", "-qm", "record selector"]);
    assert_eq!(audit().state, SourceState::Clean);
}

#[test]
fn zero_exit_with_an_inventory_warning_is_not_a_complete_git_listing() {
    let d = standard();
    let tool = scratch("git-listing");
    for answer in ["echo 'omitted generated/' >&2", "printf 'partial'"] {
        let exe = stub(&tool, &format!("case \"$*\" in *ls-files*--others*) {answer}; exit 0;; esac\nexec '{}' \"$@\"", git_exe().display()));
        let r = run_recorded_with(&d, &[], &[(d.join("src/a.c"), Recorded::Nothing)], |q| {
            q.audit_checkout = true;
            q.git = Some(exe);
        });
        assert!(unknown_reason(&r).contains("ls-files"), "{r:?}");
    }
}

#[test]
fn source_inventory_includes_the_checksum_of_a_header_without_line_rows() {
    use serde_json::json;
    use sha2::{Digest, Sha256};
    let Some(cc) = clang() else {
        butterfly_testsupport::fixture_missing("clang");
        return;
    };
    for ext in ["c", "cpp"] {
        let d = repo_with("rowless", &[("a.c", "int a(void){\nreturn 1;\n}\n"), ("threshold.h", "typedef int level_t;\n#define CUT 0\n")]);
        let name = format!("fault.{ext}");
        write(&d, &name, "#include \"threshold.h\"\nint fault(level_t n){return n<CUT;}\n");
        g(&d, &["add", &name]);
        g(&d, &["commit", "-qm", "add sensor"]);
        let src = d.join(&name);
        let hdr = d.join("threshold.h");
        let out = scratch("header-build");
        let obj = out.join("fault.o");
        assert!(Command::new(&cc).current_dir(&d).args(["-gdwarf-5", "-c"]).arg(&src).arg("-o").arg(&obj).status().unwrap().success());
        let coverage = out.join("cov.json");
        fs::write(&coverage, export(&[d.join("a.c").to_str().unwrap()])).unwrap();
        let mut opts = butterfly_ingest::IngestOptions { coverage_json: coverage, objects: vec![obj.clone()], source_root: Some(d.clone()), ..Default::default() };
        let run = |o: &butterfly_ingest::IngestOptions| butterfly_ingest::ingest(o).map(|e| e.provenance.source_revision.unwrap());
        let digest = |p: &Path| format!("{:x}", Sha256::digest(fs::read(p).unwrap()));
        let entry = |p: &Path| json!({"recorded":p,"source":p,"sha256":digest(p)});
        let path = out.join("origins.json");
        let save = |files: serde_json::Value| fs::write(&path, json!({"schema":"butterfly-source-origins/1","artifacts":[digest(&obj)],"files":files}).to_string()).unwrap();
        assert_eq!(run(&opts).unwrap().state, SourceState::Clean);
        opts.source_origins = Some(path.clone());
        save(json!([entry(&src)]));
        assert!(run(&opts).unwrap_err().to_string().contains("threshold.h"));
        save(json!([entry(&src), entry(&hdr)]));
        assert_eq!(run(&opts).unwrap().state, SourceState::Clean);
        write(&d, "threshold.h", "typedef int level_t;\n#define CUT -9\n");
        g(&d, &["commit", "-qam", "change threshold without rebuilding"]);
        save(json!([entry(&src), entry(&hdr)]));
        assert!(run(&opts).unwrap_err().to_string().contains("DWARF checksum"));
        opts.source_origins = None;
        assert!(unknown_reason(&run(&opts).unwrap()).contains("threshold.h"));
    }
}

#[test]
fn an_unresolved_merge_counts_once_even_when_the_file_matches_head() {
    let d = standard();
    g(&d, &["checkout", "-qb", "other"]);
    write(&d, "README.md", "other\n");
    g(&d, &["commit", "-qam", "other"]);
    g(&d, &["checkout", "-q", "main"]);
    write(&d, "README.md", "ours\n");
    g(&d, &["commit", "-qam", "ours"]);
    let merge = Command::new(git_exe())
        .current_dir(&d)
        .env_clear()
        .env("HOME", &d)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "merge", "--no-edit", "other"])
        .output()
        .unwrap();
    assert!(!merge.status.success());
    assert_eq!(g(&d, &["ls-files", "-u"]).lines().count(), 3);
    for text in ["ours\n", "different\n"] {
        write(&d, "README.md", text);
        let r = run_recorded_with(&d, &[], &[(d.join("src/a.c"), Recorded::Nothing)], |q| q.audit_checkout = true);
        assert!(unknown_reason(&r).contains("README.md"));
        assert_eq!(r.outside_build, Some(1));
    }
}

#[test]
fn rust_dwarf5_codegen_label_is_not_a_missing_project_file() {
    let d = repo_with("rust-index-zero", &[("a.c", "int a(void){\nreturn 1;\n}\n"), ("sensor.rs", "#![no_std]\npub fn fault(x:i32)->bool{x<0}\n")]);
    let out = scratch("index-zero-build");
    let src = d.join("sensor.rs");
    let coverage = out.join("cov.json");
    fs::write(&coverage, export(&[d.join("a.c").to_str().unwrap()])).unwrap();
    let mut objects = Vec::new();
    for v in ["4", "5"] {
        let o = out.join(format!("sensor{v}.o"));
        assert!(Command::new("rustc")
            .current_dir(&d)
            .args(["-g", "--crate-type=lib", "--emit=obj"])
            .arg(format!("-Cdwarf-version={v}"))
            .arg(&src)
            .arg("-o")
            .arg(&o)
            .status()
            .unwrap()
            .success());
        objects.push(o);
    }
    let run = |order: Vec<PathBuf>| {
        let opts = butterfly_ingest::IngestOptions { coverage_json: coverage.clone(), objects: order, source_root: Some(d.clone()), ..Default::default() };
        butterfly_ingest::ingest(&opts).unwrap().provenance.source_revision.unwrap()
    };
    assert_eq!(run(objects.clone()).state, SourceState::Clean);
    objects.reverse();
    assert_eq!(run(objects.clone()).state, SourceState::Clean);
    write(&d, "sensor.rs", "#![no_std]\npub fn fault(x:i32)->bool{x>0}\n");
    assert_ne!(run(objects).state, SourceState::Clean);
}

// The fixture fixes the compiler spelling and coverage spelling independently.
// In all cases the two tracked alternatives have opposite behaviour.
fn coverage_binding(case: &str) {
    use serde_json::json;
    use sha2::{Digest, Sha256};
    use std::os::unix::fs::symlink;

    let Some(cc) = clang() else {
        butterfly_testsupport::fixture_missing("clang");
        return;
    };
    let original = "int f(int n){\nreturn n<0;\n}\n";
    let other = "int f(int n){\nreturn n>0;\n}\n";
    let d = repo_with("coverage-binding", &[("a/f.c", original), ("b/f.c", other), ("host.c", "int host(void){\nreturn 1;\n}\n")]);
    let out = scratch("coverage-origin");
    let selected = d.join("sel");
    let src = d.join("a/f.c");
    let twin = d.join("b/f.c");
    let alias = case == "alias";
    let built = if alias {
        for dir in ["a", "b"] {
            symlink("../host.c", d.join(dir).join("host.c")).unwrap();
        }
        g(&d, &["add", "a/host.c", "b/host.c"]);
        g(&d, &["commit", "-qm", "shared host"]);
        symlink("a", &selected).unwrap();
        selected.join("host.c")
    } else {
        src.clone()
    };
    let recorded = if case == "joint" { &twin } else { &built };
    let obj = out.join("f.o");
    let mut compiler = Command::new(cc);
    if case == "joint" {
        compiler.arg(format!("-ffile-prefix-map={}={}", src.display(), twin.display()));
    }
    let compiled = compiler.current_dir(&d).args(["-gdwarf-4", "-c"]).arg(&built).arg("-o").arg(&obj).output().unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let digest = |p: &Path| format!("{:x}", Sha256::digest(fs::read(p).unwrap()));
    let map = out.join("map.json");
    fs::write(
        &map,
        json!({"schema":"butterfly-source-origins/1","artifacts":[digest(&obj)],
        "files":[{"recorded":recorded,"source":built,"resolved":built.canonicalize().unwrap(),"sha256":digest(&built)}]})
        .to_string(),
    )
    .unwrap();
    let coverage = out.join("cov.json");
    let info = out.join("build-info.txt");
    let mut options = butterfly_ingest::IngestOptions {
        coverage_json: coverage.clone(),
        objects: vec![obj],
        source_root: Some(d.clone()),
        source_origins: Some(map.clone()),
        ..Default::default()
    };
    let write_cov = |path: &Path| fs::write(&coverage, export(&[path.to_str().unwrap()])).unwrap();
    let ingest = |o: &butterfly_ingest::IngestOptions| butterfly_ingest::ingest(o).map(|e| e.provenance.source_revision.unwrap());
    write_cov(&built);
    assert_eq!(ingest(&options).unwrap().state, SourceState::Clean);
    if alias {
        let loose = selected.join("f.c");
        for dir in ["a", "b", "a"] {
            fs::remove_file(&selected).unwrap();
            symlink(dir, &selected).unwrap();
            for pair in [[&built, &loose], [&loose, &built]] {
                fs::write(&coverage, export(&pair.map(|p| p.to_str().unwrap()))).unwrap();
                assert!(unknown_reason(&ingest(&options).unwrap()).contains("unversioned link"));
            }
        }
        write_cov(&built);
        assert_eq!(ingest(&options).unwrap().state, SourceState::Clean);
        return;
    }

    write_cov(&twin);
    options.build_info = Some(info.clone());
    if case == "joint" {
        fs::write(&info, format!("flags=-fdebug-prefix-map={}={}\n", src.display(), twin.display())).unwrap();
        options.source_origins = None;
        assert!(unknown_reason(&ingest(&options).unwrap()).contains("remapping"));
        options.source_origins = Some(map.clone());
        assert!(ingest(&options).unwrap_err().to_string().contains("coverage source"));
        // Even byte-identical twins are different physical originals.
        fs::write(&twin, original).unwrap();
        assert!(ingest(&options).unwrap_err().to_string().contains("physical path"));
        fs::write(&twin, other).unwrap();
        write_cov(&src);
        assert_eq!(ingest(&options).unwrap().state, SourceState::Clean);
    } else {
        // F11: the file that supplied the counts might have no debug
        // information. A second unit legitimately maps this exact name.
        // Check a matching origin as well as the conflicting twin.
        for file in [&twin, &built] {
            write_cov(file);
            for flags in [
                "-ffile-prefix-map=a=b",
                "--remap-path-prefix=a=b",
                "--remap-path-prefix a=b",
                "-ffile-compilation-dir=b",
                "-fcoverage-prefix-map=a=b",
                "-fcoverage-compilation-dir=b",
                "-ffile-prefix-map=a=b -fdebug-prefix-map=a=c",
                "-fdebug-prefix-map=a=c -ffile-prefix-map=a=b",
            ] {
                fs::write(&info, format!("flags={flags}\n")).unwrap();
                for proof in [None, Some(map.clone())] {
                    options.source_origins = proof;
                    assert!(ingest(&options).unwrap_err().to_string().contains("coverage remap"), "{flags}");
                }
            }
        }
        fs::write(&info, "flags=-gdwarf-4\n").unwrap();
        assert_eq!(ingest(&options).unwrap().state, SourceState::Clean);
    }
}

#[test]
fn a_verified_sibling_does_not_prove_a_shared_selector() {
    coverage_binding("alias");
}
#[test]
fn coverage_must_use_the_original_named_by_the_mapping() {
    coverage_binding("joint");
}
#[test]
fn independent_coverage_remapping_needs_its_own_proof() {
    coverage_binding("coverage");
}

#[test]
fn walking_past_a_nested_repository_does_not_verify_its_contents() {
    let d = repo_with("nested-directory", &[("caller.c", "int f(void){return 1;}")]);
    let sub = d.join("generated");
    fs::create_dir(&sub).unwrap();
    let inspect = |name: &str| run_recorded_with(&d, &[], &[(d.join(name), Recorded::Nothing)], |q| q.audit_checkout = true);
    let through = "generated/../caller.c";
    assert_eq!(inspect(through).state, SourceState::Clean);
    write(&sub, "fault.c", "int f(int n){return n>0;}");
    assert!(unknown_reason(&inspect(through)).contains("generated/fault.c"));
    g(&sub, &["init", "-q"]);
    g(&sub, &["add", "."]);
    g(&sub, &["commit", "-qm", "nested"]);
    assert_eq!(g(&d, &["ls-files", "--others", "--exclude-standard"]), "generated/");
    for name in [through, "caller.c"] {
        let r = inspect(name);
        assert!(unknown_reason(&r).contains("generated"), "{r:?}");
        assert_eq!(r.outside_build, Some(1));
    }
    fs::rename(&sub, scratch("nested-moved").join("repository")).unwrap();
    fs::create_dir(&sub).unwrap();
    assert_eq!(inspect(through).state, SourceState::Clean);
}

// ---- the whole checkout, through ingest (decision on v6) -------------------

/// Ingest at a source root, the coverage export and any build-info in
/// `out`: the source revision, or why ingest refused.
fn ingest_in(top: &Path, out: &Path, build_info: Option<&str>) -> Result<SourceRevision, String> {
    let info = build_info.map(|text| {
        let p = out.join("build-info.txt");
        fs::write(&p, text).unwrap();
        p
    });
    let opts = butterfly_ingest::IngestOptions { coverage_json: out.join("coverage.json"), source_root: Some(top.to_path_buf()), build_info: info, ..Default::default() };
    butterfly_ingest::ingest(&opts).map(|ev| ev.provenance.source_revision.unwrap()).map_err(|e| format!("{e:#}"))
}

const SRC: &str = "int a(void) {\n  return 1;\n}\n";

/// The checkout is judged whole on every ingest: an edited versioned file
/// the build did not use and an untracked file nobody ignores each withhold
/// credit, and say what to do. Nothing is excused for being Butterfly's own
/// output, or for its name: generated files belong in an ignored directory,
/// and in one, first and repeated ingests are clean (decision on v6).
#[test]
fn ingest_judges_the_whole_checkout_and_says_what_to_do_about_a_stray_file() {
    let d = repo_with("checkout", &[("src/a.c", SRC), ("README.md", "# demo\n"), (".gitignore", "/build/\n")]);
    let top = d.canonicalize().unwrap();
    let out = top.join("build");
    fs::create_dir_all(&out).unwrap();
    fs::write(out.join("coverage.json"), export(&[top.join("src/a.c").to_str().unwrap()])).unwrap();
    let clean = || {
        let r = ingest_in(&top, &out, None).unwrap();
        assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    };
    // a dedicated, ignored output directory: first and repeated ingests
    clean();
    fs::write(out.join("evidence.json"), "{}").unwrap();
    fs::write(out.join("controller.o"), [0u8, 1, 2]).unwrap();
    clean();

    // an edited README the build never read
    write(&top, "README.md", "# demo, edited\n");
    let why = unknown_reason(&ingest_in(&top, &out, None).unwrap());
    assert!(
        why.starts_with(&format!(
            "{}: a versioned file the build's recorded files do not include differs from the revision. Commit or restore it.",
            top.join("README.md").display()
        )),
        "{why}"
    );
    assert!(why.ends_with("so test-result credit is withheld"), "{why}");
    g(&top, &["checkout", "README.md"]);
    clean();

    // a generated file in a directory nobody ignores
    write(&top, "gen/controller.o", [0u8, 1, 2]);
    let why = unknown_reason(&ingest_in(&top, &out, None).unwrap());
    assert!(
        why.starts_with(&format!(
            "{}: untracked and not ignored. If its directory holds only generated files, add that directory to .gitignore (svn:ignore in SVN) or build outside the working copy.",
            top.join("gen/controller.o").display()
        )),
        "{why}"
    );
    fs::remove_dir_all(top.join("gen")).unwrap();
    clean();
    assert!(!top.join(".gitignore").exists() || fs::read_to_string(top.join(".gitignore")).unwrap() == "/build/\n", "ingest never edits .gitignore");

    // a real source in the ignored directory, which the build compiled: the
    // directory being ignored excuses nothing the build used
    write(&top, "build/gen.c", SRC);
    fs::write(out.join("coverage.json"), export(&[top.join("src/a.c").to_str().unwrap(), top.join("build/gen.c").to_str().unwrap()])).unwrap();
    let r = ingest_in(&top, &out, None).unwrap();
    assert!(!matches!(r.state, SourceState::Clean), "{r:#?}");
}

/// A coverage-changing remap declared in build-info is refused before any
/// evidence; the flag counts only as an argument of its own, never as text
/// inside a path, and a debug-only remap is not refused (decision on v6).
#[test]
fn ingest_refuses_a_declared_coverage_remap_only_for_the_flag_itself() {
    let d = repo_with("declared", &[("src/a.c", SRC), (".gitignore", "/build/\n")]);
    let top = d.canonicalize().unwrap();
    let out = scratch("declared-out");
    fs::write(out.join("coverage.json"), export(&[top.join("src/a.c").to_str().unwrap()])).unwrap();
    for info in [
        "compiler_path=/opt/--remap-path-prefix/bin/clang\nflags_instr=-g -fprofile-instr-generate -fcoverage-mapping\n",
        "flags_instr=-g -I/work/-ffile-prefix-map/include -fprofile-instr-generate\n",
    ] {
        let r = ingest_in(&top, &out, Some(info)).unwrap_or_else(|e| panic!("{info:?} refused: {e}"));
        assert_eq!(r.state, SourceState::Clean, "{info:?}: {r:#?}");
    }
    for flag in ["--remap-path-prefix=/a=/b", "--remap-path-prefix /a=/b", "-ffile-prefix-map=/a=/b", "-fcoverage-prefix-map=/a=/b"] {
        let e = ingest_in(&top, &out, Some(&format!("flags_instr=-g {flag}\n"))).unwrap_err();
        assert!(e.contains("coverage source identity cannot be verified with the declared coverage remap"), "{flag}: {e}");
    }
    let r = ingest_in(&top, &out, Some("flags_instr=-g -fdebug-prefix-map=/a=/b\n")).unwrap();
    assert_eq!(unknown_reason(&r), "declared source path remapping needs --source-origins");
}

fn u1_flag_fixture(name: &str) -> (PathBuf, PathBuf) {
    let top = repo_with(name, &[("src/a.c", SRC)]).canonicalize().unwrap();
    let out = scratch(&format!("{name}-out"));
    fs::write(out.join("coverage.json"), export(&[top.join("src/a.c").to_str().unwrap()])).unwrap();
    (top, out)
}

#[test]
fn u1_quoted_remaps_are_still_arguments() {
    let (top, out) = u1_flag_fixture("flag-quotes");
    for flag in [r#"'--remap-path-prefix' /a=/b"#, r#"'-ffile-prefix-map'=/a=/b"#, r#"'-ffile-'"prefix"-map="/a b=/c""#, r#"\-fcoverage-prefix-map=/a=/b"#] {
        let e = ingest_in(&top, &out, Some(&format!("flags_instr=-g {flag}\n"))).unwrap_err();
        assert!(e.contains("coverage source identity cannot be verified"), "{flag}: {e}");
    }
}

#[test]
fn u1_forwarded_remap_is_classified_by_the_inner_argument() {
    let (top, out) = u1_flag_fixture("flag-forwarded");
    for flag in ["-Xclang=-fcoverage-prefix-map=/a=/b", "-Xclang '-fcoverage-prefix-map=/a=/b'", "-Xclang=-fcoverage-compilation-dir=/other"] {
        let e = ingest_in(&top, &out, Some(&format!("flags_instr=-g {flag} -fdebug-prefix-map=/x=/y\n"))).unwrap_err();
        assert!(e.contains("coverage source identity cannot be verified"), "{flag}: {e}");
    }
    let r = ingest_in(&top, &out, Some("flags_target=-Xclang=-fdebug-prefix-map=/a=/b\n")).unwrap();
    assert_eq!(unknown_reason(&r), "declared source path remapping needs --source-origins");
}

#[test]
fn u1_path_words_never_become_flags() {
    let (top, out) = u1_flag_fixture("flag-paths");
    for arg in [
        r#"-I"/tmp/a --remap-path-prefix more""#,
        r#"-I/tmp/a\ --remap-path-prefix\ more"#,
        r#"-I'/tmp/a -Xclang=-fcoverage-prefix-map=/a=/b more'"#,
        r#"-DNAME='a -ffile-prefix-map text'"#,
    ] {
        let r = ingest_in(&top, &out, Some(&format!("compiler_path=/opt/a --remap-path-prefix compiler\nflags_target=-g {arg}\n"))).unwrap();
        assert_eq!(r.state, SourceState::Clean, "{arg}: {r:#?}");
    }
    for arg in ["'unfinished", "trailing\\"] {
        let e = ingest_in(&top, &out, Some(&format!("flags_instr={arg}\n"))).unwrap_err();
        assert!(e.contains("compiler arguments") || e.contains("cannot establish source remapping"), "{e}");
    }
}

#[cfg(unix)]
#[test]
fn u1_git_read_error_is_not_an_edit() {
    use std::os::unix::fs::PermissionsExt;
    let top = repo_with("read-err", &[("src/a.c", SRC), ("A_README", "unchanged"), ("Z_README", "unchanged")]).canonicalize().unwrap();
    let out = scratch("read-err-out");
    fs::write(out.join("coverage.json"), export(&[top.join("src/a.c").to_str().unwrap()])).unwrap();
    let path = top.join("A_README");
    let saved = fs::metadata(&path).unwrap().permissions();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    let locked = fs::read(&path).is_err().then(|| ingest_in(&top, &out, None));
    fs::set_permissions(&path, saved).unwrap();
    if let Some(result) = locked {
        let why = unknown_reason(&result.unwrap());
        assert!(why.contains("A_README") && why.contains("read permissions") && !why.contains("Commit or restore"), "{why}");
    }
    assert_eq!(ingest_in(&top, &out, None).unwrap().state, SourceState::Clean);
    fs::write(path, "changed").unwrap();
    let later = top.join("Z_README");
    let saved = fs::metadata(&later).unwrap().permissions();
    fs::set_permissions(&later, fs::Permissions::from_mode(0o000)).unwrap();
    let mixed = fs::read(&later).is_err().then(|| ingest_in(&top, &out, None));
    fs::set_permissions(&later, saved).unwrap();
    if let Some(result) = mixed {
        let r = result.unwrap();
        let why = unknown_reason(&r);
        assert!(why.contains("A_README") && why.contains("Commit or restore"), "{why}");
        assert_eq!(r.outside_build, None);
    }
    assert!(unknown_reason(&ingest_in(&top, &out, None).unwrap()).contains("Commit or restore"));
}

#[test]
fn u1_bom_on_the_first_record_cannot_hide_a_remap() {
    let (top, out) = u1_flag_fixture("first-bom");
    for flag in ["-ffile-prefix-map=/a=/b", "--remap-path-prefix=/a=/b", "-fcoverage-prefix-map=/a=/b"] {
        for signature in ["", "\u{feff}"] {
            let e = ingest_in(&top, &out, Some(&format!("{signature}flags_instr={flag}\r\n"))).unwrap_err();
            assert!(e.contains("coverage source identity cannot be verified"), "{e}");
        }
    }
    let e = ingest_in(&top, &out, Some("\u{feff}\u{feff}flags_instr=-ffile-prefix-map=/a=/b")).unwrap_err();
    assert!(e.contains("byte-order mark"), "{e}");
    assert_eq!(ingest_in(&top, &out, Some("\u{feff}flags_instr=-g -O0\r\n")).unwrap().state, SourceState::Clean);
    use sha2::{Digest, Sha256};
    let path = out.join("build-info.txt");
    let hash = format!("{:x}", Sha256::digest(fs::read(&path).unwrap()));
    let opts = butterfly_ingest::IngestOptions { source_root: Some(top), build_info: Some(path), coverage_json: out.join("coverage.json"), ..Default::default() };
    let proof = butterfly_ingest::ingest(&opts).unwrap().provenance;
    assert_eq!(proof.build_info["flags_instr"], "-g -O0");
    assert!(proof.inputs.iter().any(|i| i.role == "build-info" && i.sha256 == hash));
}

#[test]
fn u1_dispatches_forwarded_clang_arguments_without_searching_values() {
    let (top, out) = u1_flag_fixture("driver-forward");
    for flag in [
        "-Wp,-fcoverage-prefix-map=/a=/b",
        "-Wp,-DMODE=1,-fcoverage-prefix-map=/a=/b,-UOLD",
        "--driver-mode=cl /clang:-fcoverage-prefix-map=/a=/b",
        "-clang:-ffile-prefix-map=/a=/b",
        "/clang:-Xclang=-fcoverage-compilation-dir=/b",
        "'/clang:-Wp,-DNAME=alpha,-fcoverage-prefix-map=/a b=/c'",
    ] {
        let e = ingest_in(&top, &out, Some(&format!("flags_instr={flag}\n"))).unwrap_err();
        assert!(e.contains("coverage source identity cannot be verified"), "{flag}: {e}");
    }
    for flag in ["-Wp,-fdebug-prefix-map=/a=/b", "/clang:-fdebug-prefix-map=/a=/b"] {
        let r = ingest_in(&top, &out, Some(&format!("flags_instr={flag}\n"))).unwrap();
        assert!(unknown_reason(&r).contains("needs --source-origins"));
    }
    for flag in ["-I/opt/clang:-ffile-prefix-map=/a=/b", "-I/tmp/-Wp,-fcoverage-prefix-map=/a=/b", "-DNAME=/clang:-ffile-prefix-map=/a=/b", "-Wp,-DNAME=-ffile-prefix-map=/a=/b"] {
        assert_eq!(ingest_in(&top, &out, Some(&format!("flags_instr={flag}\n"))).unwrap().state, SourceState::Clean, "{flag}");
    }
}

#[cfg(unix)]
#[test]
fn u1_collapsed_link_is_ambiguous_even_without_a_debug_row() {
    use std::os::unix::fs::symlink;
    let top = repo_with("collapse", &[("a/sub/file", ""), ("a/f.c", SRC), ("b/f.c", "int a(void){\nreturn 0;\n}\n"), ("b/only.c", SRC)]).canonicalize().unwrap();
    let out = scratch("collapse-out");
    symlink("../a/sub", top.join("b/link")).unwrap();
    g(&top, &["add", "b/link"]);
    g(&top, &["commit", "-qm", "link"]);
    assert_eq!(top.join("b/link/../f.c").canonicalize().unwrap(), top.join("a/f.c"));
    let probe = |path: &str| {
        fs::write(out.join("coverage.json"), export(&[top.join(path).to_str().unwrap()])).unwrap();
        ingest_in(&top, &out, None)
    };
    for path in ["a/f.c", "b/link/../f.c", "b/only.c"] {
        assert_eq!(probe(path).unwrap().state, SourceState::Clean, "{path}");
    }
    assert!(probe("b/f.c").unwrap_err().contains("ambiguous coverage source"));
    write(&top, "b/f.c", SRC);
    g(&top, &["commit", "-qam", "identical distinct file"]);
    assert!(probe("b/f.c").unwrap_err().contains("ambiguous coverage source"));
    // Two successive cancellations need no file at the middle destination.
    write(&top, "c/deep/file", "");
    write(&top, "c/t.c", SRC);
    write(&top, "b/t.c", SRC);
    symlink("../c/deep", top.join("a/bridge")).unwrap();
    g(&top, &["add", "."]);
    g(&top, &["commit", "-qm", "second link"]);
    assert!(!top.join("a/t.c").exists());
    assert_eq!(top.join("b/link/../bridge/../t.c").canonicalize().unwrap(), top.join("c/t.c"));
    assert!(probe("b/t.c").unwrap_err().contains("ambiguous coverage source"));
    // An inward link must not expand its own newly introduced prefix.
    symlink("a/sub", top.join("inward")).unwrap();
    g(&top, &["add", "inward"]);
    g(&top, &["commit", "-qm", "inward link"]);
    assert_eq!(probe("b/only.c").unwrap().state, SourceState::Clean);
}

#[test]
fn u1_source_selection_requires_supported_compiler_arguments() {
    let (top, out) = u1_flag_fixture("source-options");
    for arg in [
        "-ivfsoverlay inputs.yaml",
        "-ivfsoverlay/overlay.yml",
        "-vfsoverlay=overlay.yml",
        "-Xclang -remap-file -Xclang 'b.c;a.c'",
        "-Xclang=-remap-file=b.c;a.c",
        "-Wp,-DNAME=1,-ivfsoverlay,virtual.yaml",
        "/clang:-vfsoverlay /clang:inputs.yaml",
        "-Zremap-cwd-prefix=/alternate",
        "-Z remap-cwd-prefix=/alternate",
        "-gZremap_cwd_prefix=/alternate --remap-path-scope=coverage",
        "-Zfuture-selector=1",
        "-Zcoverage-options=condition -Z remap-cwd-prefix=/alternate",
        "@flags.txt",
        "--config=flags.cfg",
    ] {
        let err = ingest_in(&top, &out, Some(&format!("flags_instr={arg}\nflags_target=-g -fdebug-prefix-map=/x=/y\n"))).unwrap_err();
        assert!(err.contains("coverage source identity cannot be verified"), "{arg}: {err}");
    }
    for arg in [
        "-Zcoverage-options=condition",
        "-Z coverage-options=condition",
        "-gZcoverage-options=condition",
        "-I/dir/-vfsoverlay -DNAME=-ivfsoverlay",
        "-DOPT=-Zremap-cwd-prefix=/x",
        "-Wp,-DMODE=-remap-file",
    ] {
        assert_eq!(ingest_in(&top, &out, Some(&format!("flags_instr={arg}\n"))).unwrap().state, SourceState::Clean, "{arg}");
    }
}

#[cfg(unix)]
#[test]
fn u1_check_each_physical_directory_before_following_the_rest_of_the_path() {
    use std::os::unix::fs::symlink;
    let top = repo_with("alias-chain", &[("a/sub/keep", ""), ("a/f.c", SRC), ("a/src/f.c", SRC), ("c/f.c", "int a(void){\nreturn 0;\n}\n"), ("c/only.c", SRC), ("long/keep", "")])
        .canonicalize()
        .unwrap();
    let out = scratch("alias-chain-out");
    for (target, path) in [("long", "b"), ("../a/sub", "long/link"), ("../c/f.c", "long/f.c"), ("../c", "long/src")] {
        symlink(target, top.join(path)).unwrap();
    }
    g(&top, &["add", "."]);
    g(&top, &["commit", "-qm", "directory and leaf aliases"]);
    let probe = |path: &str| {
        fs::write(out.join("coverage.json"), export(&[top.join(path).to_str().unwrap()])).unwrap();
        ingest_in(&top, &out, None)
    };
    for tail in ["f.c", "src/f.c"] {
        let raw = format!("b/link/../{tail}");
        assert_eq!(top.join(&raw).canonicalize().unwrap(), top.join("a").join(tail));
        assert_eq!(probe(&raw).unwrap().state, SourceState::Clean);
        for prefix in ["b", "long", "B", "LONG"] {
            let abbreviated = format!("{prefix}/{tail}");
            if top.join(&abbreviated).is_file() {
                let reason = probe(&abbreviated).unwrap_err();
                assert!(reason.contains("ambiguous coverage source"), "{abbreviated}: {reason}");
            }
        }
    }
    assert_eq!(probe("b/src/only.c").unwrap().state, SourceState::Clean);
}

/// A directory that the compiler cancels may be above --source-root,
/// or disappear along with the name of the checkout itself.
#[cfg(unix)]
#[test]
fn u1_v4_cancelled_links_cross_source_and_checkout_boundaries() {
    use std::os::unix::fs::symlink;
    for (kind, target, link) in [("nested", "a/sub/deep", "pick"), ("return", "../a/sub/deep/more", "b/pick"), ("scope", "b/n/sub", "pick")] {
        let top = repo_with(kind, &[("a/sub/deep/more/keep", ""), ("b/n/sub/keep", ""), ("b/only.c", SRC), ("b/f.c", SRC)]).canonicalize().unwrap();
        let name = top.file_name().unwrap().to_str().unwrap();
        let (input, actual) = match kind {
            "nested" => {
                symlink("..", top.join("b/up")).unwrap();
                (top.join("b/up/pick/../../f.c"), top.join("a/f.c"))
            }
            "return" => (top.join("b/pick/../../..").join(name).join("b/f.c"), top.join("a").join(name).join("b/f.c")),
            _ => (top.join("pick/../b/f.c"), top.join("b/n/b/f.c")),
        };
        symlink(target, top.join(link)).unwrap();
        fs::create_dir_all(actual.parent().unwrap()).unwrap();
        fs::write(&actual, SRC.replace("return 1", "return 0")).unwrap();
        g(&top, &["add", "."]);
        g(&top, &["commit", "-qm", "keep both physical files"]);
        assert_eq!(input.canonicalize().unwrap(), actual);
        let out = scratch("v4-crossing");
        for root in [&top, &top.join("b")] {
            let probe = |p: &str| {
                fs::write(out.join("coverage.json"), export(&[top.join(p).to_str().unwrap()])).unwrap();
                ingest_in(root, &out, None)
            };
            if kind == "nested" {
                // Even a unique basename can re-enter through an unseen
                // selector after b/up/.. leaves the inventory (F34).
                assert!(probe("b/only.c").unwrap_err().contains("can leave the checkout"));
            } else {
                assert_eq!(probe("b/only.c").unwrap().state, SourceState::Clean);
            }
            assert!(probe("b/f.c").unwrap_err().contains("ambiguous coverage source"), "{kind} {}", root.display());
        }
    }
}

/// Rust can retain both paths, even when their lexical abbreviations
/// are identical. Swapping file order must never swap function owners.
#[cfg(unix)]
#[test]
fn u1_v4_exact_function_owners_survive_colliding_short_names() {
    use serde_json::json;
    use std::os::unix::fs::symlink;
    let top = repo_with(
        "retained-pair",
        &[("a/sub/keep", ""), ("b/keep", ""), ("c/sub/keep", ""), ("a/f.rs", "fn hit() {\n  let a = 1;\n}\n"), ("c/f.rs", "fn miss() {\n  let a = 2;\n}\n")],
    )
    .canonicalize()
    .unwrap();
    symlink("../a/sub", top.join("b/first")).unwrap();
    symlink("../c/sub", top.join("b/second")).unwrap();
    g(&top, &["add", "."]);
    g(&top, &["commit", "-qm", "two rust sources"]);
    let out = scratch("v4-pair");
    let opts = butterfly_ingest::IngestOptions { coverage_json: out.join("coverage.json"), source_root: Some(top.clone()), ..Default::default() };
    let hit = top.join("b/first/../f.rs");
    let miss = top.join("b/second/../f.rs");
    let file = |name: &Path, n: u64| json!({"filename":name,"segments":[[1,1,n,true,true,false]],"branches":[],"summary":{}});
    let function = |name: &str, path: &Path, n: u64| json!({"name":name,"count":n,"regions":[[1,1,3,2,n,0,0,0]],"branches":[],"filenames":[path]});
    let ingest = |files: Vec<serde_json::Value>, recorded: &Path| {
        let export = json!({"version":"3.1.0","type":"llvm.coverage.json.export","data":[{"files":files,
            "functions":[function("hit",recorded,2),function("miss",&miss,0)]}]});
        fs::write(&opts.coverage_json, export.to_string()).unwrap();
        butterfly_ingest::ingest(&opts)
    };
    for pair in [vec![file(&hit, 2), file(&miss, 0)], vec![file(&miss, 0), file(&hit, 2)]] {
        let ev = ingest(pair, &hit).unwrap();
        assert_eq!(ev.provenance.source_revision.as_ref().unwrap().state, SourceState::Clean);
        assert_eq!(ev.functions.len(), 2);
        for (expected, owner, count) in [("hit", &hit, 2), ("miss", &miss, 0)] {
            let f = ev.functions.iter().find(|f| f.name == expected).unwrap();
            let src = &ev.files[f.file_id];
            assert_eq!(src.path, owner.to_str().unwrap());
            assert_eq!(src.function_ids, [f.id]);
            assert_eq!(src.lines[0].count, Some(count));
            assert_eq!(f.count, count);
            assert_eq!(f.lines_covered > 0, count > 0);
        }
    }
    for name in ["b/f.rs", "b/third/../f.rs"] {
        let err = ingest(vec![file(&hit, 2), file(&miss, 0)], &top.join(name)).unwrap_err();
        assert!(err.to_string().contains("ambiguous coverage"), "{err:#}");
    }
    assert!(ingest(vec![file(&hit, 2), file(&hit, 0)], &hit).unwrap_err().to_string().contains("duplicate coverage"));
}

/// When a compiler drops a loose selector and a parent traversal, the
/// exported file can be the clean, unrelated sibling. Neither the absence
/// of a line row nor an otherwise valid debug-only map makes B the owner.
#[cfg(unix)]
#[test]
fn u1_v5_ignored_selector_cannot_hide_the_origin_of_coverage() {
    use serde_json::json;
    use sha2::{Digest, Sha256};
    use std::os::unix::fs::symlink;

    let d = repo_with("loose-selector", &[("a/sub/keep", ""), ("a/f.c", SRC), ("b/f.c", "int a(void) {\n  return 0;\n}\n"), ("b/only.c", SRC), (".gitignore", "/b/pick\n")]);
    let out = scratch("loose-selector-out");
    symlink("../a/sub", d.join("b/pick")).unwrap();
    assert!(g(&d, &["status", "--porcelain"]).is_empty());
    let input = d.join("b/pick/../f.c");
    let physical = d.join("a/f.c");
    let other = d.join("b/f.c");
    assert_eq!(input.canonicalize().unwrap(), physical);
    let mut opts = butterfly_ingest::IngestOptions { coverage_json: out.join("coverage.json"), source_root: Some(d.clone()), ..Default::default() };
    let probe = |opts: &butterfly_ingest::IngestOptions, path: &Path| {
        fs::write(&opts.coverage_json, export(&[path.to_str().unwrap()])).unwrap();
        butterfly_ingest::ingest(opts).map(|ev| ev.provenance.source_revision.unwrap()).map_err(|e| format!("{e:#}"))
    };
    assert!(probe(&opts, &other).unwrap_err().contains("ambiguous coverage source"));
    assert_eq!(probe(&opts, &d.join("b/only.c")).unwrap().state, SourceState::Clean);
    let Some(cc) = clang() else {
        butterfly_testsupport::fixture_missing("clang");
        return;
    };
    let digest = |p: &Path| format!("{:x}", Sha256::digest(fs::read(p).unwrap()));
    let flag = format!("-fdebug-prefix-map={}=/build/original", d.display());
    let mut records = vec![];
    // Clang opens the first spelling. A second unit legitimately supplies
    // debug information for the file named by the shortened export.
    for (name, src, recorded) in [("a.o", &input, "/build/original/b/pick/../f.c"), ("b.o", &other, other.to_str().unwrap())] {
        let obj = out.join(name);
        let mut cmd = Command::new(&cc);
        if src == &input {
            cmd.arg(&flag);
        }
        let result = cmd.args(["-g", "-gdwarf-4", "-c"]).arg(src).arg("-o").arg(&obj).output().unwrap();
        assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
        opts.objects.push(obj);
        records.push(json!({"recorded":recorded,"source":src,"resolved":src.canonicalize().unwrap(),"sha256":digest(src)}));
    }
    let info = out.join("build-info.txt");
    fs::write(&info, format!("flags_instr=-gdwarf-4 '{flag}'\n")).unwrap();
    opts.build_info = Some(info);
    let map = out.join("origins.json");
    let hashes: Vec<_> = opts.objects.iter().map(|p| digest(p)).collect();
    fs::write(&map, json!({"schema":"butterfly-source-origins/1","artifacts":hashes,"files":records}).to_string()).unwrap();
    opts.source_origins = Some(map);
    // A retained traversal or an unambiguous physical name is safe.
    for control in [&input, &physical] {
        assert_eq!(probe(&opts, control).unwrap().state, SourceState::Clean);
    }
    let err = probe(&opts, &other).unwrap_err();
    assert!(err.contains("ambiguous coverage source"), "{err}");
}

/// A real inline body lives in a/common.h. The only counted header,
/// b/common.h, has positive counts on the same line numbers.
#[test]
fn u1_v5_inlined_instructions_without_their_own_counters_are_unknown() {
    use serde_json::json;
    let Some(cc) = clang() else {
        butterfly_testsupport::fixture_missing("clang");
        return;
    };
    let header = "__attribute__((always_inline)) static inline int inner(int n) {\n volatile int v=n;\n return v==0;\n}\n";
    let other = "__attribute__((noinline)) int other(int n) {\n volatile int v=n;\n return v<0;\n}\n";
    let body = "#include \"a/common.h\"\n#include \"b/common.h\"\n\n\nint f(int n) {\n if (n==0) return inner(n);\n return other(n);\n}\n";
    let d = repo_with("inline-owner", &[("a/common.h", header), ("b/common.h", other), ("fault.c", body)]);
    let out = scratch("inline-owner");
    let src = d.join("fault.c");
    let obj = out.join("fault.o");
    let result = Command::new(cc).args(["-O1", "-gdwarf-4", "-c"]).arg(&src).arg("-o").arg(&obj).output().unwrap();
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let counted = d.join("b/common.h");
    let file = |p: &Path, start| json!({"filename":p,"segments":[[start,1,2,true,true,false]],"branches":[],"summary":{}});
    let function = |p: &Path, name: &str, start, end| json!({"name":name,"count":2,"filenames":[p],"regions":[[start,1,end,2,2,0,0,0]],"branches":[]});
    let export = json!({"version":"3.1.0","type":"llvm.coverage.json.export","data":[{"files":[file(&src,5),file(&counted,1)],"functions":[function(&src,"f",5,8),function(&counted,"other",1,4)]}]});
    let coverage_json = out.join("coverage.json");
    fs::write(&coverage_json, export.to_string()).unwrap();
    let opts = butterfly_ingest::IngestOptions { coverage_json, objects: vec![obj], source_root: Some(d), ..Default::default() };
    let ev = butterfly_ingest::ingest(&opts).unwrap();
    let code = |name: &str| ev.functions.iter().find(|f| f.name == name).unwrap().object.as_ref().unwrap().blocks.iter().flat_map(|b| &b.instrs);
    let inline: Vec<_> = code("f").filter(|i| matches!(i.line, Some(2 | 3))).collect();
    assert!(!inline.is_empty(), "fixture must emit instructions for the inline header");
    assert!(inline.iter().all(|i| i.file_id.is_none() && i.projected == butterfly_model::Status::Unknown));
    assert!(code("other").any(|i| i.file_id == Some(1) && i.projected == butterfly_model::Status::Covered));
}

#[cfg(unix)]
#[test]
fn u1_v6_erased_external_hop_cannot_borrow_another_units_origin() {
    use std::os::unix::fs::symlink;
    let d = repo_with("exit-back", &[("a/d/sub/keep", ""), ("a/f.c", SRC), ("b/f.c", "int a(void){\nreturn 0;\n}\n")]);
    let out = scratch("exit-back-out");
    let ext = scratch("exit-back-selector");
    symlink(&ext, d.join("b/via")).unwrap();
    symlink(d.join("a/d/sub"), ext.join("pick")).unwrap();
    g(&d, &["add", "b/via"]);
    g(&d, &["commit", "-qm", "outbound link"]);
    assert_eq!(d.join("b/via/pick/../../f.c").canonicalize().unwrap(), d.join("a/f.c").canonicalize().unwrap());
    fs::write(out.join("coverage.json"), export(&[d.join("b/f.c").to_str().unwrap()])).unwrap();
    for top in [&d, &d.join("b")] {
        let error = ingest_in(top, &out, None).unwrap_err();
        assert!(error.contains("external directory link"), "{error}");
    }
}

#[cfg(unix)]
#[test]
fn u1_v7_external_selector_is_refused_even_with_a_debug_map() {
    use serde_json::json;
    use sha2::{Digest, Sha256};
    use std::os::unix::fs::symlink;
    let Some(cc) = clang() else {
        butterfly_testsupport::fixture_missing("clang");
        return;
    };
    let d = repo_with("selector", &[("a/f.c", SRC), ("a/g.c", SRC), ("b/f.c", SRC), ("b/g.c", SRC)]);
    let ext = scratch("selector-outside");
    let out = scratch("selector-build");
    symlink(&ext, d.join("via")).unwrap();
    g(&d, &["add", "via"]);
    g(&d, &["commit", "-qm", "tracked selector"]);
    let select = |dir: &str| {
        symlink(d.join(dir), ext.join("new")).unwrap();
        fs::rename(ext.join("new"), ext.join("pick")).unwrap();
    };
    select("a");
    let src = d.join("via/pick/f.c");
    let sibling = d.join("via/pick/g.c");
    let obj = out.join("f.o");
    assert!(Command::new(cc).args(["-gdwarf-4", "-c"]).arg(&src).arg("-o").arg(&obj).status().unwrap().success());
    let map = out.join("origins.json");
    let digest = |p: &Path| format!("{:x}", Sha256::digest(fs::read(p).unwrap()));
    fs::write(
        &map,
        json!({"schema":"butterfly-source-origins/1","artifacts":[digest(&obj)],"files":[
            {"recorded":src,"source":src,"resolved":src.canonicalize().unwrap(),"sha256":digest(&src)}
        ]})
        .to_string(),
    )
    .unwrap();
    let probe = |names: &[&Path], bound: bool| {
        let cov = out.join("coverage.json");
        fs::write(&cov, export(&names.iter().map(|p| p.to_str().unwrap()).collect::<Vec<_>>())).unwrap();
        let opts = butterfly_ingest::IngestOptions {
            coverage_json: cov,
            objects: vec![obj.clone()],
            source_root: Some(d.clone()),
            source_origins: bound.then(|| map.clone()),
            ..Default::default()
        };
        butterfly_ingest::ingest(&opts).map(|e| e.provenance.source_revision.unwrap().state).map_err(|e| format!("{e:#}"))
    };
    for dir in ["a", "b", "a"] {
        select(dir);
        assert!(probe(&[&src], false).unwrap_err().contains("external selector"));
        if dir == "a" {
            assert!(probe(&[&src], true).unwrap_err().contains("external selector"));
            for files in [[src.as_path(), sibling.as_path()], [sibling.as_path(), src.as_path()]] {
                assert!(probe(&files, true).unwrap_err().contains("external selector"));
            }
        } else {
            assert!(probe(&[&src], true).unwrap_err().contains("build-time physical path"));
        }
    }
}

#[cfg(unix)]
#[test]
fn u1_v6_git_ignores_only_its_actual_administrative_directory() {
    use std::os::unix::fs::symlink;
    for dir in [".svn", ".git", "cache"] {
        let d = repo_with("admin-name", &[("a/d/sub/keep", ""), ("a/f.c", SRC), ("b/f.c", SRC), ("b/other.c", SRC), (".gitignore", "/b/cache/\n/b/.svn/\n/b/.git/\n")]);
        let out = scratch("admin-name-out");
        let hidden = d.join("b").join(dir);
        fs::create_dir(&hidden).unwrap();
        symlink("../../a/d/sub", hidden.join("pick")).unwrap();
        assert_eq!(hidden.join("pick/../../f.c").canonicalize().unwrap(), d.join("a/f.c").canonicalize().unwrap());
        assert!(g(&d, &["status", "--porcelain"]).is_empty());
        fs::write(out.join("coverage.json"), export(&[d.join("b/f.c").to_str().unwrap()])).unwrap();
        assert!(ingest_in(&d, &out, None).unwrap_err().contains("ambiguous coverage source"));
        fs::write(out.join("coverage.json"), export(&[d.join("b/other.c").to_str().unwrap()])).unwrap();
        assert_eq!(ingest_in(&d, &out, None).unwrap().state, SourceState::Clean);
    }
}

#[cfg(unix)]
#[test]
fn u1_v6_returning_external_selector_in_debug_only_code_withholds_credit() {
    use std::os::unix::fs::symlink;
    let Some(cc) = clang() else {
        butterfly_testsupport::fixture_missing("clang");
        return;
    };
    let top = repo_with("debug-return", &[("a/f.c", SRC), ("b/f.c", SRC), ("caller.c", SRC)]);
    let out = scratch("debug-return-out");
    symlink(top.join("a"), out.join("pick")).unwrap();
    let obj = out.join("f.o");
    assert!(Command::new(cc).args(["-gdwarf-4", "-c"]).arg(out.join("pick/f.c")).arg("-o").arg(&obj).status().unwrap().success());
    let cov = out.join("coverage.json");
    fs::write(&cov, export(&[top.join("caller.c").to_str().unwrap()])).unwrap();
    let opts = butterfly_ingest::IngestOptions { coverage_json: cov, objects: vec![obj], source_root: Some(top.clone()), ..Default::default() };
    for target in ["a", "b", "a"] {
        symlink(top.join(target), out.join("new")).unwrap();
        fs::rename(out.join("new"), out.join("pick")).unwrap();
        let state = butterfly_ingest::ingest(&opts).unwrap().provenance.source_revision.unwrap().state;
        assert!(matches!(&state, SourceState::Unknown(reason) if reason.contains("external link")), "{state:?}");
    }
}

#[cfg(unix)]
#[test]
fn u1_v7_cancelled_link_can_leave_the_checkout_and_reenter_from_a_sibling() {
    use std::os::unix::fs::symlink;
    let outer = scratch("u1-f34");
    let top = outer.join("project");
    fs::create_dir_all(top.join("a/sub")).unwrap();
    fs::create_dir_all(top.join("b")).unwrap();
    g(&top, &["init", "-q"]);
    g(&top, &["config", "user.name", "Fixture"]);
    g(&top, &["config", "user.email", "fixture@example.org"]);
    fs::write(top.join("a/f.c"), SRC).unwrap();
    fs::write(top.join("b/f.c"), SRC.replace("return 1", "return 0")).unwrap();
    fs::write(top.join("a/sub/keep"), "").unwrap();
    symlink("..", top.join("b/up")).unwrap();
    symlink(top.join("a/sub"), outer.join("include")).unwrap();
    g(&top, &["add", "."]);
    g(&top, &["commit", "-qm", "both predicates"]);
    assert_eq!(top.join("b/up/../include/../f.c").canonicalize().unwrap(), top.join("a/f.c").canonicalize().unwrap());
    let out = scratch("f34-export");
    fs::write(out.join("coverage.json"), export(&[top.join("b/f.c").to_str().unwrap()])).unwrap();
    assert!(ingest_in(&top, &out, None).unwrap_err().contains("can leave the checkout"));
    fs::write(out.join("coverage.json"), export(&[top.join("a/f.c").to_str().unwrap()])).unwrap();
    assert_eq!(ingest_in(&top, &out, None).unwrap().state, SourceState::Clean);
}

#[cfg(unix)]
#[test]
fn u1_v7_selector_of_an_ancestor_is_not_a_host_prefix() {
    use std::os::unix::fs::symlink;
    let outer = scratch("u1-f35");
    let top = outer.join("project");
    fs::create_dir_all(top.join("b")).unwrap();
    g(&top, &["init", "-q"]);
    g(&top, &["config", "user.name", "Fixture"]);
    g(&top, &["config", "user.email", "fixture@example.org"]);
    fs::write(top.join("b/f.c"), SRC).unwrap();
    symlink("../selector/project/b", top.join("via")).unwrap();
    symlink(&outer, outer.join("selector")).unwrap();
    g(&top, &["add", "."]);
    g(&top, &["commit", "-qm", "tracked alias"]);
    let out = scratch("f35-export");
    fs::write(out.join("coverage.json"), export(&[top.join("via/f.c").to_str().unwrap()])).unwrap();
    assert!(ingest_in(&top, &out, None).unwrap_err().contains("external selector"));
}

/// F42. The disk and HEAD agree. Only the index contains a different blob.
#[test]
fn staged_only_bytes_are_checked_inside_and_outside_the_build() {
    let d = standard();
    let audit = || run_recorded_with(&d, &[d.join("src/a.c")], &[], |r| r.audit_checkout = true);
    for (name, outside) in [("README.md", 1), ("src/a.c", 0)] {
        let file = d.join(name);
        let bytes = fs::read(&file).unwrap();
        fs::write(&file, "index only\n").unwrap();
        g(&d, &["add", "--", name]);
        fs::write(&file, bytes).unwrap();
        for flag in ["--assume-unchanged", "--skip-worktree"] {
            g(&d, &["update-index", flag, name]);
            let rev = audit();
            assert!(unknown_reason(&rev).contains(name), "{rev:?}");
            assert_eq!(rev.outside_build, Some(outside));
            g(&d, &["update-index", &flag.replacen("--", "--no-", 1), name]);
        }
        g(&d, &["restore", "--staged", "--", name]);
        assert_eq!(audit().state, SourceState::Clean);
    }
}

#[test]
fn staged_deletion_is_counted_once_and_execute_bit_is_not_content() {
    let d = standard();
    let audit = || run_recorded_with(&d, &[d.join("src/a.c")], &[], |r| r.audit_checkout = true);
    g(&d, &["update-index", "--chmod=+x", "README.md"]);
    assert_eq!(audit().state, SourceState::Clean);
    g(&d, &["rm", "--cached", "-f", "README.md"]);
    let r = audit();
    assert!(unknown_reason(&r).contains("README.md"));
    assert_eq!(r.outside_build, Some(1));
}

/// F40. Read permission alone cannot establish who built an external input.
/// Reject the overlay before the product receipt is consulted.
#[test]
fn generated_predicate_cannot_borrow_the_checkout_revision() {
    let d = standard();
    let out = scratch("external-predicate");
    let pred = out.join("predicate.c");
    let cov = out.join("coverage.json");
    fs::write(&cov, export(&[pred.to_str().unwrap()])).unwrap();
    let opts = butterfly_ingest::IngestOptions {
        coverage_json: cov,
        source_root: Some(d),
        allow_external_source: true,
        build_record: Some(out.join("unread-receipt.json")),
        ..Default::default()
    };
    for op in ["<", ">", "<"] {
        fs::write(&pred, format!("int f(int n) {{\n  return n {op} 0;\n}}\n")).unwrap();
        let err = butterfly_ingest::ingest(&opts).unwrap_err();
        assert!(err.to_string().contains("source ownership") && err.to_string().contains("predicate.c"), "{err:#}");
    }
}

#[test]
fn an_incomplete_or_malformed_staged_inventory_never_proves_clean() {
    let d = standard();
    let id = "a".repeat(40);
    for answer in [
        format!("printf '100644 {id} 0\\tREADME.md'"),
        format!("printf '100644 {id}\\tREADME.md\\0'"),
        format!("printf '100644 {id} 0\\tREADME.md\\0'; printf '100644 {id} 0\\tREADME.md\\0'"),
        "printf '100644 abc 0\\tREADME.md\\0'".into(),
        format!("printf '100640 {id} 0\\tREADME.md\\0'"),
        "true".into(),
        "echo 'incomplete inventory' >&2".into(),
    ] {
        let exe = stub(&scratch("bad-stage"), &format!("case \"$*\" in *ls-files*--stage*) {answer}; exit 0;; esac\nexec '{}' \"$@\"", git_exe().display()));
        let r = run_recorded_with(&d, &[d.join("src/a.c")], &[], |q| {
            q.audit_checkout = true;
            q.git = Some(exe);
        });
        assert!(matches!(r.state, SourceState::Unknown(_)), "{answer}: {r:?}");
    }
}

// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The project's source revision for an SVN working copy, read at ingest
//! (#301).
//!
//! Every case builds a real repository with `svnadmin create` and checks it
//! out over `file://` into a temporary directory, so no server is needed.
//! Where Subversion is not installed the suite is a named skip -- a failure
//! wherever the fixtures are required (#227), since CI installs it.
//!
//! Check normalised line endings by hash and expanded keywords against
//! the local BASE. Both comparisons must detect same-size, same-time
//! edits that plain `svn status` misses.

use butterfly_ingest::helper::Bounds;
use butterfly_ingest::revision::{inspect, BuildFile, Recorded, Request};
use butterfly_model::revision::{Change, SourceRevision, SourceState, Vcs, LIST_CAP};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

// ---- scaffolding --------------------------------------------------------

const NEEDS: &str = "Subversion (svn, svnadmin, svnversion) is not installed: apt-get install subversion, or brew install subversion";

fn scratch(tag: &str) -> PathBuf {
    let d = butterfly_testsupport::scratch_dir(&format!("svnrev-{tag}"));
    d.canonicalize().unwrap()
}

fn tool(name: &str) -> Option<PathBuf> {
    butterfly_ingest::provenance::resolve_on_path(name)
}

/// Subversion is here, or the suite says so and -- where fixtures are
/// required -- fails.
fn have_svn() -> bool {
    if ["svn", "svnadmin", "svnversion"].iter().all(|t| tool(t).is_some()) {
        return true;
    }
    butterfly_testsupport::fixture_missing(NEEDS);
    false
}

/// A repository and a working copy of its trunk.
struct Fx {
    /// The repository's root URL.
    url: String,
    /// The working copy.
    wc: PathBuf,
    /// Where the fixture's own svn keeps its configuration.
    home: PathBuf,
}

/// Run a Subversion program for the test's own setup, isolated from the
/// operator's configuration.
fn prog(name: &str, home: &Path, dir: &Path, args: &[&str]) -> String {
    let mut c = Command::new(tool(name).unwrap());
    c.current_dir(dir).env_clear().env("PATH", std::env::var_os("PATH").unwrap_or_default()).env("HOME", home);
    for k in ["LANG", "LC_ALL", "LC_CTYPE"] {
        if let Some(v) = std::env::var_os(k) {
            c.env(k, v);
        }
    }
    if name == "svn" {
        c.args(["--non-interactive", "--config-dir"]).arg(home.join(".subversion"));
    }
    let out = c.args(args).output().unwrap();
    assert!(out.status.success(), "{name} {args:?} in {}: {}", dir.display(), String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim_end().to_string()
}

impl Fx {
    fn svn(&self, args: &[&str]) -> String {
        prog("svn", &self.home, &self.wc, args)
    }

    /// `svnversion` of the working copy, as the control.
    fn svnversion(&self) -> String {
        prog("svnversion", &self.home, &self.wc, &["."])
    }

    fn uuid(&self) -> String {
        self.svn(&["info", "--show-item", "repos-uuid", "."])
    }
}

fn write(dir: &Path, rel: &str, text: impl AsRef<[u8]>) {
    let p = dir.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

/// A repository with `trunk`, `branches` and `lib`, `files` committed to
/// trunk, and a working copy of trunk at its latest revision. `None` when
/// Subversion is not installed.
fn repo_in(base: &Path, files: &[(&str, &str)]) -> Option<Fx> {
    if !have_svn() {
        return None;
    }
    let home = base.join("home");
    fs::create_dir_all(&home).unwrap();
    prog("svnadmin", &home, base, &["create", "repo"]);
    let url = format!("file://{}", base.join("repo").display());
    prog("svn", &home, base, &["mkdir", "-q", "-m", "layout", &format!("{url}/trunk"), &format!("{url}/branches"), &format!("{url}/lib")]);
    let wc = base.join("wc");
    prog("svn", &home, base, &["checkout", "-q", &format!("{url}/trunk"), wc.to_str().unwrap()]);
    let fx = Fx { url, wc: wc.canonicalize().unwrap(), home };
    for (p, t) in files {
        write(&fx.wc, p, t);
    }
    if !files.is_empty() {
        fx.svn(&["add", "-q", "--force", "."]);
        fx.svn(&["commit", "-q", "-m", "one"]);
        fx.svn(&["update", "-q"]);
    }
    Some(fx)
}

fn repo_with(tag: &str, files: &[(&str, &str)]) -> Option<Fx> {
    repo_in(&scratch(tag), files)
}

fn standard() -> Option<Fx> {
    repo_with("std", &[("src/a.c", "int a(void) {\n  return 1;\n}\n"), ("src/inc.h", "#define X 1\n"), ("README", "readme\n")])
}

/// Inspect as ingest does: `read` files carry the bytes ingest read (the
/// coverage file list); `dwarf` files are named only, and the layer reads
/// them itself.
fn inspect_req(start: &Path, read: &[PathBuf], dwarf: &[PathBuf], tweak: impl FnOnce(&mut Request)) -> SourceRevision {
    let bytes: Vec<Vec<u8>> = read.iter().map(|p| fs::read(p).unwrap()).collect();
    let mut files: Vec<BuildFile> =
        read.iter().zip(&bytes).map(|(p, b)| BuildFile { path: p.clone(), bytes: Some(b.as_slice()), recorded: Recorded::Nothing, spelled: None }).collect();
    files.extend(dwarf.iter().map(|p| BuildFile { path: p.clone(), bytes: None, recorded: Recorded::Nothing, spelled: None }));
    let mut req = Request::new(start.to_path_buf(), files);
    tweak(&mut req);
    let r = inspect(&req);
    // every record the layer produces must pass the model's own check
    r.check().unwrap_or_else(|e| panic!("{e}: {r:#?}"));
    r
}

fn run(start: &Path, read: &[PathBuf], dwarf: &[PathBuf]) -> SourceRevision {
    inspect_req(start, read, dwarf, |_| {})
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

fn unknown_reason(r: &SourceRevision) -> String {
    match &r.state {
        SourceState::Unknown(why) => why.clone(),
        other => panic!("expected unknown, got {other:?}: {r:#?}"),
    }
}

/// svnversion's revision without its flags: `5`, `3:5`.
fn range_of(v: &str) -> String {
    v.trim_end_matches(|c: char| c.is_ascii_alphabetic()).to_string()
}

fn caveat(r: &SourceRevision) -> String {
    butterfly_ingest::revision::caveat(r).unwrap_or_default()
}

// ---- normal ---------------------------------------------------------------

#[test]
fn a_clean_checkout_is_clean_and_names_its_revision_repository_and_path() {
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    let r = run(d, &[d.join("src/a.c")], &[d.join("src/inc.h")]);
    assert_eq!(r.vcs, Vcs::Svn);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    let id = r.id.as_ref().expect("a revision");
    assert_eq!(id.revision, fx.svnversion(), "svnversion's revision");
    assert_eq!(id.repository_uuid.as_deref(), Some(fx.uuid().as_str()));
    assert_eq!(id.path.as_deref(), Some("^/trunk"));
    assert_eq!(r.repository.as_deref(), Some(fx.url.as_str()));
    assert_eq!(r.root.as_deref(), Some(d.to_str().unwrap()));
    assert_eq!(r.verified_count, 2);
    assert_eq!(r.modified_count, 0);
    assert_eq!(r.outside_build, Some(0));
    let svn = r.svn.as_ref().expect("the SVN detail");
    assert_eq!(svn.hash_verified, 2, "neither file has a property that stops the hash comparison");
    assert_eq!(svn.status_only, 0);
    assert!(!svn.locally_modified && svn.switched.is_empty() && svn.sparse.is_empty() && svn.externals.is_empty(), "{svn:#?}");
    let tool = r.tool.as_ref().expect("the svn that ran is recorded");
    assert!(tool.name == "svn" && tool.version.contains("version"), "{tool:?}");
    assert!(svn.svnversion_tool.as_ref().is_some_and(|t| t.name == "svnversion"), "{svn:?}");
    // a clean single-revision working copy has nothing to say but what its
    // checksums are (#315)
    assert!(caveat(&r).contains("working-copy metadata") && !caveat(&r).contains("mixed"), "{}", caveat(&r));
}

#[test]
fn one_edited_source_makes_it_modified() {
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    write(d, "src/a.c", "int a(void) {\n  return 2;\n}\n");
    let r = run(d, &[d.join("src/a.c")], &[d.join("src/inc.h")]);
    assert_eq!(r.state, SourceState::Modified);
    assert_eq!(changes(&r), vec![("src/a.c".to_string(), Change::Content)]);
    assert_eq!(r.id.as_ref().unwrap().revision, range_of(&fx.svnversion()), "the revision is still named: it is the label");
    assert!(r.svn.as_ref().unwrap().locally_modified, "svnversion's M");
    assert!(caveat(&r).contains("src/a.c"), "{}", caveat(&r));
}

// ---- equivalence classes ----------------------------------------------------

#[test]
fn a_file_added_but_not_committed_is_not_in_the_revision() {
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    write(d, "src/new.c", "int n;\n");
    fx.svn(&["add", "-q", "src/new.c"]);
    let r = run(d, &[d.join("src/a.c"), d.join("src/new.c")], &[]);
    assert_eq!(r.state, SourceState::Modified);
    assert_eq!(changes(&r), vec![("src/new.c".to_string(), Change::NotInRevision)]);
}

#[test]
fn a_deleted_header_the_build_used_is_missing_and_a_deleted_unused_file_is_counted_outside() {
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    fx.svn(&["rm", "-q", "src/inc.h"]);
    fs::remove_file(d.join("README")).unwrap();
    let r = run(d, &[d.join("src/a.c")], &[d.join("src/inc.h")]);
    assert_eq!(r.state, SourceState::Modified);
    assert_eq!(changes(&r), vec![("src/inc.h".to_string(), Change::Missing)]);
    assert_eq!(r.outside_build, Some(1), "README, missing, which the build does not use");
}

#[test]
fn an_unversioned_file_counts_only_if_the_build_used_it() {
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    // generated and even ignored: compiled in, so it counts
    fx.svn(&["propset", "-q", "svn:ignore", "gen", "."]);
    fx.svn(&["commit", "-q", "-m", "ignore gen"]);
    fx.svn(&["update", "-q"]);
    write(d, "gen/config.h", "#define GENERATED 1\n");
    write(d, "notes.txt", "scratch\n");
    let r = run(d, &[d.join("src/a.c")], &[d.join("gen/config.h")]);
    assert_eq!(r.state, SourceState::Modified, "{r:#?}");
    assert_eq!(changes(&r), vec![("gen/config.h".to_string(), Change::NotInRevision)]);
    assert_eq!(r.outside_build, Some(1), "notes.txt is unversioned but unused");

    let r = run(d, &[d.join("src/a.c")], &[]);
    assert_eq!(r.state, SourceState::Clean, "an unversioned file the build did not use leaves it clean");
    assert_eq!(r.outside_build, Some(1), "notes.txt; the ignored generated header is a build product, not a change");
}

/// A name relative to a directory the line tables do not record is placed
/// only where a file has the MD5 they record for it, as for git. Landing on
/// nothing, on a file without that MD5 -- the review's case, a modified
/// `drivers/util.c` named `util.c` beside an unrelated top-level one, which
/// read clean -- or with no MD5 to go by, it is a doubt, never a file judged
/// on a guess.
#[test]
fn a_relative_name_is_placed_only_by_the_md5_the_line_tables_record() {
    let Some(fx) = repo_with(
        "relative",
        &[
            ("src/a.c", "int a(void) {\n  return 1;\n}\n"),
            ("src/inc.h", "#define X 1\n"),
            ("drivers/util.c", "int util(void) { return 1; }\n"),
            ("util.c", "int top(void) { return 2; }\n"),
        ],
    ) else {
        return;
    };
    let d = &fx.wc;
    let a = [d.join("src/a.c")];
    let r = run_recorded(d, &a, &[(PathBuf::from("src/inc.h"), md5_of("#define X 1\n"))]);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    assert_eq!(r.verified_count, 2);
    assert!(r.notes.iter().any(|n| n.starts_with("1 file(s) the line tables name only relative")), "{:?}", r.notes);

    let r = run_recorded(d, &a, &[(PathBuf::from("src/inc.h"), Recorded::Nothing)]);
    assert!(unknown_reason(&r).contains("record no checksum of it (a DWARF 5 MD5)"), "{r:#?}");
    assert_eq!(r.verified_count, 1, "{r:#?}");

    let r = run(d, &a, &[PathBuf::from("start.rs")]);
    assert!(changes(&r).is_empty(), "{r:#?}");
    let why = unknown_reason(&r);
    assert!(why.contains("start.rs: the line tables name it only relative") && why.contains("not known"), "{why}");
    assert_eq!(r.verified_count, 1, "{r:#?}");

    let modified = "int util(void) { return 42; }\n";
    write(d, "drivers/util.c", modified);
    let r = run_recorded(d, &a, &[(PathBuf::from("util.c"), md5_of(modified))]);
    assert!(unknown_reason(&r).starts_with("util.c: the line tables name it only relative") && unknown_reason(&r).contains("the build read another file"), "{r:#?}");
    assert_eq!(r.verified_count, 1, "{r:#?}");

    write(d, "gen.h", "#define G 1\n");
    let r = run_recorded(d, &a, &[(PathBuf::from("gen.h"), md5_of("#define G 1\n"))]);
    assert_eq!(changes(&r), vec![("gen.h".to_string(), Change::NotInRevision)]);

    // nothing at the name from the source root: the end of a file ingest
    // read places it, with that file's MD5, and with another MD5 it is not
    // that file; with an MD5 and nothing it can name, it lands on nothing
    let src_a = "int a(void) {\n  return 1;\n}\n";
    for name in ["a.c", "../src/a.c"] {
        let r = run_recorded(d, &a, &[(PathBuf::from(name), md5_of(src_a))]);
        assert_eq!((r.state.clone(), r.verified_count), (SourceState::Clean, 1), "{name}: {r:#?}");
        assert!(r.notes.iter().any(|n| n.starts_with("1 file(s) the line tables name only relative")), "{name}: {:?}", r.notes);
    }
    let r = run_recorded(d, &a, &[(PathBuf::from("a.c"), md5_of("int a(void) {\n  return 9;\n}\n"))]);
    let why = unknown_reason(&r);
    assert!(why.starts_with("a.c: the line tables name it only relative") && why.contains("the build read another file"), "{why}");
    let r = run_recorded(d, &a, &[(PathBuf::from("gone.c"), md5_of("int g;\n"))]);
    let why = unknown_reason(&r);
    assert!(
        why.starts_with("gone.c: the line tables name it only relative") && why.contains("no file is at that path from the source root, nor does a file ingest read end with it"),
        "{why}"
    );
    // two MD5s for one name: not one file
    let r = run_recorded(d, &a, &[(PathBuf::from("src/inc.h"), Recorded::Conflicting)]);
    assert!(unknown_reason(&r).contains("do not record the same MD5 for it in every unit that names it"), "{r:#?}");
    // placed by its MD5, a changed file is judged as any file is
    write(d, "src/inc.h", "#define X 3\n");
    let r = run_recorded(d, &a, &[(PathBuf::from("src/inc.h"), md5_of("#define X 3\n"))]);
    assert_eq!(changes(&r), vec![("src/inc.h".to_string(), Change::Content)]);
    // named both ways, the absolute name is judged, and the relative one is
    // not taken for it on the guess
    let r = run_recorded(d, &a, &[(PathBuf::from("gone.h"), Recorded::Nothing), (d.join("gone.h"), Recorded::Nothing)]);
    assert_eq!(changes(&r), vec![("gone.h".to_string(), Change::NotInRevision)], "{r:#?}");
    assert!(r.notes.iter().any(|n| n.starts_with("gone.h: the line tables name it only relative")), "{:?}", r.notes);

    // many: one doubt, the first five named
    let names: Vec<PathBuf> = (0..7).map(|i| PathBuf::from(format!("gone{i}.c"))).collect();
    let r = run(d, &a, &names);
    let why = unknown_reason(&r);
    assert!(why.starts_with("7 files the line tables name only relative") && why.ends_with(": gone0.c, gone1.c, gone2.c, gone3.c, gone4.c, and 2 more"), "{why}");
    assert_eq!(r.verified_count, 1, "{r:#?}");
}

/// An MD5 identifies content, not a path, as for git (review of 23e46aa):
/// where another file that ends with the name has the MD5 and one of the two
/// is as the revision holds it and the other is not -- unversioned, even
/// in a directory svn status reports only as a whole, or changed -- the
/// name is not placed, and the record is unknown naming both.
#[test]
fn a_copy_with_the_md5_in_another_standing_leaves_the_name_unplaced() {
    let util = "int util(void) { return 1; }\n";
    let Some(fx) = repo_with("copies", &[("src/app.c", "int app(void) { return 0; }\n"), ("util.c", util), ("drivers/util.c", "int util(void) { return 7; }\n")]) else {
        return;
    };
    let d = &fx.wc;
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
        assert_eq!(r.verified_count, 1, "src/app.c alone: {r:#?}");
    };
    let r = run_recorded(d, &app, &named);
    assert_eq!((r.state.clone(), r.verified_count), (SourceState::Clean, 2), "{r:#?}");

    // unversioned, two directories down in one svn status reports as a whole
    write(d, "vendor/x/util.c", util);
    ambiguous(&run_recorded(d, &app, &named), "util.c, vendor/x/util.c");
    // ignored, it is not looked at
    fx.svn(&["propset", "-q", "svn:ignore", "vendor", "."]);
    let r = run_recorded(d, &app, &named);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    fx.svn(&["revert", "-q", "."]);
    fs::remove_dir_all(d.join("vendor")).unwrap();

    // a versioned file changed to the same content: either file
    write(d, "drivers/util.c", util);
    ambiguous(&run_recorded(d, &app, &named), "util.c, drivers/util.c");
    // both as the revision holds them: placed, and clean
    fx.svn(&["commit", "-q", "-m", "same"]);
    fx.svn(&["update", "-q"]);
    let r = run_recorded(d, &app, &named);
    assert_eq!((r.state.clone(), r.verified_count), (SourceState::Clean, 2), "{r:#?}");
    // the placed file changed, and a copy as the revision holds it: either
    // file
    write(d, "util.c", "int util(void) { return 2; }\n");
    fx.svn(&["commit", "-q", "-m", "edited"]);
    fx.svn(&["update", "-q"]);
    write(d, "util.c", util);
    ambiguous(&run_recorded(d, &app, &named), "util.c, drivers/util.c");
    // neither as the revision holds it: modified whichever it was, and both
    // are named, not only the one placed (review of 30e4bed)
    write(d, "drivers/util.c", "int util(void) { return 2; }\n");
    fx.svn(&["commit", "-q", "-m", "edited too", "drivers/util.c"]);
    fx.svn(&["update", "-q"]);
    write(d, "drivers/util.c", util);
    let r = run_recorded(d, &app, &named);
    assert_eq!(changes(&r), vec![("drivers/util.c".to_string(), Change::Content), ("util.c".to_string(), Change::Content)], "{r:#?}");
    assert!(
        r.notes.iter().any(|n| n.starts_with("util.c (util.c, drivers/util.c): the line tables name it only relative") && n.contains("none as the revision holds it")),
        "{:?}",
        r.notes
    );
    assert!(r.notes.iter().any(|n| n.contains("Files svn ignores, and files inside an external, were not looked at")), "{:?}", r.notes);

    // placed by a file ingest read outside the working copy, which is not
    // judged here: another file inside with the MD5 could be the one read
    let outside = scratch("copies-outside");
    write(&outside, "x/util.c", util);
    write(d, "lib/x/util.c", util);
    let r = run_recorded(&d.join("src"), &[d.join("src/app.c"), outside.join("x/util.c")], &[(PathBuf::from("x/util.c"), md5_of(util))]);
    let why = unknown_reason(&r);
    assert!(
        why.starts_with(&format!("x/util.c ({} (outside the working copy), lib/x/util.c): the line tables name it only relative", outside.join("x/util.c").display())),
        "{why}"
    );
    assert_eq!((r.verified_count, r.unversioned.clone()), (1, vec![outside.join("x/util.c").display().to_string()]), "{r:#?}");
}

/// An unversioned link to a copy of the file, and a versioned copy edited
/// with its size and time kept, are files the build could have read, as git
/// finds them (review of 30e4bed): the walk passed over the link, and svn
/// status, trusted for a versioned copy, does not see the edit. Each read
/// `clean`.
#[test]
fn a_link_and_an_edit_svn_status_cannot_see_are_other_files_an_md5_could_name() {
    let util = "int util(int x) {\n  return x * 2;\n}\n";
    let base = "int util(int x) {\n  return x * 3;\n}\n";
    let Some(fx) = repo_with("unseen", &[("src/app.c", "int app(void) { return 0; }\n"), ("util.c", util), ("drivers/util.c", base)]) else {
        return;
    };
    let d = &fx.wc;
    let app = [d.join("src/app.c")];
    let named = [(PathBuf::from("util.c"), md5_of(util))];
    let r = run_recorded(d, &app, &named);
    assert_eq!((r.state.clone(), r.verified_count), (SourceState::Clean, 2), "the control: {r:#?}");
    // drivers/util.c edited to util.c's bytes, the same length, its time put
    // back: the build in drivers/ read a modified file
    let p = d.join("drivers/util.c");
    let when = fs::metadata(&p).unwrap().modified().unwrap();
    write(d, "drivers/util.c", util);
    fs::File::options().write(true).open(&p).unwrap().set_modified(when).unwrap();
    assert_eq!(fx.svn(&["status", "drivers/util.c"]), "", "the control: svn status is fooled");
    let why = unknown_reason(&run_recorded(d, &app, &named));
    assert!(why.starts_with("util.c (util.c, drivers/util.c): the line tables name it only relative"), "{why}");
    write(d, "drivers/util.c", base);
    assert_eq!(fx.svn(&["status", "drivers/util.c"]), "", "as the revision holds it again");
    // an unversioned link to a byte copy outside the working copy
    let outside = scratch("unseen-outside");
    write(&outside, "util.c", util);
    fs::create_dir_all(d.join("vendor")).unwrap();
    std::os::unix::fs::symlink(outside.join("util.c"), d.join("vendor/util.c")).unwrap();
    let why = unknown_reason(&run_recorded(d, &app, &named));
    assert!(why.starts_with("util.c (util.c, vendor/util.c): the line tables name it only relative"), "{why}");
}

/// As for git (review of 30e4bed): where what the other files say of an MD5
/// placement could not be established -- more unversioned entries than are
/// looked through, or an unversioned directory that could not be read -- no
/// name an MD5 placed is judged, and no note says it was placed.
#[test]
fn a_placement_whose_other_files_could_not_be_checked_is_not_judged() {
    let util = "int util(void) { return 1; }\n";
    let Some(fx) = repo_with("unchecked", &[("src/app.c", "int app(void) { return 0; }\n"), ("drivers/util.c", util)]) else {
        return;
    };
    let d = &fx.wc;
    write(d, "util.c", util);
    write(d, "scratch/a.txt", "a\n");
    let app = [d.join("src/app.c")];
    let named = [(PathBuf::from("util.c"), md5_of(util))];
    let why = unknown_reason(&run_recorded(d, &app, &named));
    assert!(why.starts_with("util.c (util.c, drivers/util.c): the line tables name it only relative"), "the control: {why}");
    let not_judged = |r: &SourceRevision, because: &str| {
        assert!(changes(r).is_empty(), "util.c is not judged where the MD5 alone placed it: {r:#?}");
        assert_eq!(r.verified_count, 1, "src/app.c alone: {r:#?}");
        let why = unknown_reason(r);
        assert!(why.starts_with("util.c: the line tables name it only relative") && why.contains(&format!("could not be established ({because}")), "{why}");
        assert!(!r.notes.iter().any(|n| n.contains("were placed where a file has the MD5")), "no note claims a placement: {:?}", r.notes);
    };
    not_judged(&run_recorded_with(d, &app, &named, |q| q.max_walk_entries = 0), "the unversioned directories hold more than 0 entries");
    use std::os::unix::fs::PermissionsExt;
    let locked = d.join("scratch");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    // a privileged user reads it all the same: nothing to see then
    if fs::read_dir(&locked).is_err() {
        not_judged(&run_recorded(d, &app, &named), &locked.display().to_string());
    }
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
}

/// As for git (review of 30e4bed): the file an absolute name gives is judged
/// only by bytes with the MD5 the line tables record for it, and svn's word
/// that it is modified is not taken for an edit the build did not read.
#[test]
fn an_absolute_name_is_judged_only_by_the_md5_the_line_tables_record() {
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    let a = [d.join("src/a.c")];
    let inc = d.join("src/inc.h");
    let (head, edited) = ("#define X 1\n", "#define X 2\n");
    let r = run_recorded(d, &a, &[(inc.clone(), md5_of(head))]);
    assert_eq!((r.state.clone(), r.verified_count), (SourceState::Clean, 2), "the control: {r:#?}");
    // edited for the build, reverted before ingest: another version
    let r = run_recorded(d, &a, &[(inc.clone(), md5_of(edited))]);
    assert_eq!((changes(&r), r.verified_count), (vec![], 1), "src/inc.h is not judged: {r:#?}");
    assert!(unknown_reason(&r).starts_with("src/inc.h: the line tables record an MD5 for it that the file there has not, so the build read another version of it"), "{r:#?}");
    // edited after the build: svn status says modified, by an edit the
    // build did not read
    write(d, "src/inc.h", edited);
    let r = run_recorded(d, &a, &[(inc.clone(), md5_of(head))]);
    assert!(changes(&r).is_empty() && unknown_reason(&r).starts_with("src/inc.h: the line tables record an MD5"), "{r:#?}");
    assert_eq!(changes(&run_recorded(d, &a, &[(inc.clone(), md5_of(edited))])), vec![("src/inc.h".to_string(), Change::Content)]);
    let r = run_recorded(d, &a, &[(inc.clone(), Recorded::Conflicting)]);
    assert!(changes(&r).is_empty() && unknown_reason(&r).starts_with("src/inc.h: the line tables record more than one MD5 for it"), "{r:#?}");
}

/// As for git (review of 30e4bed): where the file system finds a name in
/// any case, a name the build spelled in another case is matched without
/// regard to case; where case tells names apart, it is no file.
#[test]
fn a_name_in_another_case_is_matched_where_the_file_system_ignores_case() {
    let util = "int util(void) { return 1; }\n";
    let Some(fx) = repo_with("case", &[("src/app.c", "int app(void) { return 0; }\n"), ("util.c", util)]) else {
        return;
    };
    let d = &fx.wc;
    let app = [d.join("src/app.c")];
    let named = [(PathBuf::from("UTIL.c"), md5_of(util))];
    if !d.join("UTIL.C").exists() {
        let why = unknown_reason(&run_recorded(d, &app, &named));
        assert!(why.starts_with("UTIL.c: the line tables name it only relative") && why.contains("no file is at that path"), "{why}");
        return;
    }
    let r = run_recorded(d, &app, &named);
    assert_eq!((r.state.clone(), r.verified_count), (SourceState::Clean, 2), "the control: {r:#?}");
    write(d, "drivers/util.c", util);
    let why = unknown_reason(&run_recorded(d, &app, &named));
    assert!(why.starts_with("UTIL.c (util.c, drivers/util.c): the line tables name it only relative"), "{why}");
}

#[test]
fn a_mixed_revision_working_copy_is_recorded_as_its_range_with_a_caveat() {
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    write(d, "src/c.c", "int c;\n");
    fx.svn(&["add", "-q", "src/c.c"]);
    fx.svn(&["commit", "-q", "-m", "c"]);
    // no update: src/c.c is at the new revision, the rest at the old one
    let v = fx.svnversion();
    assert!(v.contains(':'), "the control: svnversion reports a range, {v}");
    let r = run(d, &[d.join("src/a.c"), d.join("src/c.c")], &[]);
    assert_eq!(r.state, SourceState::Clean, "each file is its own revision's: {r:#?}");
    assert_eq!(r.id.as_ref().unwrap().revision, range_of(&v), "recorded as the range");
    let svn = r.svn.as_ref().unwrap();
    assert!(svn.low < svn.high, "{svn:?}");
    let c = caveat(&r);
    assert!(c.contains("mixed") && c.contains(&v), "a mixed revision is a caveat even when clean: {c}");
}

#[test]
fn a_switched_directory_is_recorded_and_named() {
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    fx.svn(&["copy", "-q", "-m", "branch", &format!("{}/trunk", fx.url), &format!("{}/branches/b1", fx.url)]);
    fx.svn(&["switch", "-q", "--ignore-ancestry", &format!("{}/branches/b1/src", fx.url), "src"]);
    let v = fx.svnversion();
    assert!(v.contains('S'), "the control: svnversion flags it, {v}");
    let r = run(d, &[d.join("src/a.c")], &[]);
    assert_eq!(r.state, SourceState::Clean, "its files are its branch's: {r:#?}");
    let svn = r.svn.as_ref().unwrap();
    assert_eq!(svn.switched, vec!["src".to_string()]);
    assert_eq!(svn.switched_count, 1);
    assert_eq!(svn.svnversion, v);
    let c = caveat(&r);
    assert!(c.contains("switched") && c.contains("src"), "{c}");
}

#[test]
fn a_sparse_checkout_is_recorded_and_named() {
    let Some(fx) = repo_with("sparse", &[("src/a.c", "int a;\n"), ("docs/deep/x.md", "x\n")]) else { return };
    let d = &fx.wc;
    fx.svn(&["update", "-q", "--set-depth", "empty", "docs"]);
    let v = fx.svnversion();
    assert!(v.contains('P'), "the control: svnversion flags it, {v}");
    let r = run(d, &[d.join("src/a.c")], &[]);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    let svn = r.svn.as_ref().unwrap();
    assert_eq!(svn.sparse, vec!["docs (empty)".to_string()]);
    assert!(caveat(&r).contains("sparse") && caveat(&r).contains("docs"), "{}", caveat(&r));
}

#[test]
fn an_external_is_judged_as_its_own_working_copy() {
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    // the external's own content, in the same repository's ^/lib
    let lib = d.parent().unwrap().join("libwc");
    prog("svn", &fx.home, d, &["checkout", "-q", &format!("{}/lib", fx.url), lib.to_str().unwrap()]);
    write(&lib, "lib.c", "int lib(void) { return 1; }\n");
    prog("svn", &fx.home, &lib, &["add", "-q", "lib.c"]);
    prog("svn", &fx.home, &lib, &["commit", "-q", "-m", "lib"]);
    fx.svn(&["propset", "-q", "svn:externals", "^/lib ext", "."]);
    fx.svn(&["commit", "-q", "-m", "external"]);
    fx.svn(&["update", "-q"]);
    assert!(d.join("ext/.svn").exists(), "the control: the external is its own working copy");

    let r = run(d, &[d.join("src/a.c"), d.join("ext/lib.c")], &[]);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    assert_eq!(r.verified_count, 2);
    let svn = r.svn.as_ref().unwrap();
    assert_eq!(svn.externals.len(), 1, "{svn:#?}");
    let ext = &svn.externals[0];
    assert_eq!(ext.path, "ext");
    let id = ext.id.as_ref().expect("the external's own revision");
    assert_eq!(id.path.as_deref(), Some("^/lib"));
    assert_eq!(id.repository_uuid.as_deref(), Some(fx.uuid().as_str()));
    assert_eq!(ext.svnversion.as_deref(), Some(prog("svnversion", &fx.home, &d.join("ext"), &["."]).as_str()));

    // an edit inside the external is judged against the external's base
    write(d, "ext/lib.c", "int lib(void) { return 2; }\n");
    let r = run(d, &[d.join("src/a.c"), d.join("ext/lib.c")], &[]);
    assert_eq!(r.state, SourceState::Modified);
    assert_eq!(changes(&r), vec![("ext/lib.c".to_string(), Change::Content)]);
    assert!(!r.svn.as_ref().unwrap().locally_modified, "the parent's svnversion does not look into externals");
}

#[test]
fn a_change_only_outside_the_build_is_clean_and_counted_separately() {
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    write(d, "README", "edited\n");
    let r = run(d, &[d.join("src/a.c")], &[d.join("src/inc.h")]);
    assert_eq!(r.state, SourceState::Clean);
    assert_eq!(r.outside_build, Some(1));
    assert!(r.modified.is_empty());
    assert!(r.svn.as_ref().unwrap().locally_modified, "svnversion's M is the whole working copy's, not the build's");
}

/// `svn status` trusts a file whose size and timestamp match what it
/// recorded, and does not read it. An edit of the same length with the
/// timestamp put back is invisible to it; the hash comparison is not fooled.
#[test]
fn an_edit_svn_status_cannot_see_is_found_by_the_hash() {
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    let p = d.join("src/a.c");
    let when = fs::metadata(&p).unwrap().modified().unwrap();
    write(d, "src/a.c", "int a(void) {\n  return 7;\n}\n");
    fs::File::options().write(true).open(&p).unwrap().set_modified(when).unwrap();
    assert_eq!(fx.svn(&["status", "src/a.c"]), "", "the control: svn status is fooled");
    let r = run(d, std::slice::from_ref(&p), &[]);
    assert_eq!(changes(&r), vec![("src/a.c".to_string(), Change::Content)], "butterfly compares content: {r:#?}");
}

// ---- boundary -------------------------------------------------------------

#[test]
fn revision_zero_is_unknown_but_named() {
    let base = scratch("r0");
    let Some(fx) = repo_in(&base, &[]) else { return };
    // a checkout of the repository before anything was committed
    let wc0 = base.join("wc0");
    prog("svn", &fx.home, &base, &["checkout", "-q", &format!("{}@0", fx.url), wc0.to_str().unwrap()]);
    let wc0 = wc0.canonicalize().unwrap();
    assert_eq!(prog("svnversion", &fx.home, &wc0, &["."]), "0", "the control");
    write(&wc0, "a.c", "int a;\n");
    prog("svn", &fx.home, &wc0, &["add", "-q", "a.c"]);
    let r = run(&wc0, &[wc0.join("a.c")], &[]);
    assert!(unknown_reason(&r).contains("r0"), "{r:#?}");
    let id = r.id.as_ref().expect("r0 is still named");
    assert_eq!(id.revision, "0");
    assert!(id.repository_uuid.is_some());
}

#[test]
fn keyword_and_eol_style_properties_on_an_unmodified_file_leave_it_clean() {
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    write(d, "src/k.c", "/* $Id$ */\nint k;\n");
    write(d, "src/e.c", "int e;\nint f;\n");
    fx.svn(&["add", "-q", "src/k.c", "src/e.c"]);
    fx.svn(&["propset", "-q", "svn:keywords", "Id", "src/k.c"]);
    fx.svn(&["propset", "-q", "svn:eol-style", "CRLF", "src/e.c"]);
    fx.svn(&["commit", "-q", "-m", "props"]);
    fx.svn(&["update", "-q"]);
    // the control: the working files differ from their base copies' form
    assert!(fs::read_to_string(d.join("src/k.c")).unwrap().contains("$Id: k.c "), "the keyword is expanded");
    assert!(fs::read(d.join("src/e.c")).unwrap().windows(2).any(|w| w == b"\r\n"), "the line endings are CRLF");

    let files = [d.join("src/a.c"), d.join("src/k.c"), d.join("src/e.c")];
    let r = run(d, &files, &[]);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    let svn = r.svn.as_ref().unwrap();
    // e.c uses the normal form. k.c uses the locally expanded BASE.
    assert_eq!((svn.hash_verified, svn.status_only), (2, 0), "{svn:?}");
    assert!(r.notes.iter().any(|n| n.contains("svn cat -r BASE")), "{:?}", r.notes);
    let p = d.join("src/k.c");
    let when = fs::metadata(&p).unwrap().modified().unwrap();
    let body = fs::read_to_string(&p).unwrap();
    write(d, "src/k.c", body.replace("int k;", "int z;"));
    fs::File::options().write(true).open(&p).unwrap().set_modified(when).unwrap();
    assert_eq!(fx.svn(&["status", "src/k.c"]), "");
    assert_eq!(changes(&run(d, &files, &[])), vec![("src/k.c".to_string(), Change::Content)]);

    // A visible edit is still detected.
    write(d, "src/k.c", "/* $Id$ */\nint k = 2;\n");
    let r = run(d, &files, &[]);
    assert_eq!(changes(&r), vec![("src/k.c".to_string(), Change::Content)]);
}

#[test]
fn awkward_paths_are_matched_exactly() {
    // svn refuses control characters in names, so no newline here; the rest
    // are the ones that trip a parser: spaces, non-ASCII, XML's specials, a
    // peg-revision @, a leading dash -- and a working copy whose own path
    // has a space and an @
    let names = ["has space.c", "ünïcødé.c", "a&b<c>'\".c", "at@sign.c", "-dash.c", "dir with space/x.c"];
    let base = scratch("paths").join("w c@1");
    fs::create_dir_all(&base).unwrap();
    let Some(fx) = repo_in(&base, &[]) else { return };
    let d = &fx.wc;
    for n in names {
        write(d, n, "int x;\n");
    }
    fx.svn(&["add", "-q", "--force", "."]);
    fx.svn(&["commit", "-q", "-m", "paths"]);
    fx.svn(&["update", "-q"]);
    let paths: Vec<PathBuf> = names.iter().map(|n| d.join(n)).collect();
    let r = run(d, &paths, &[]);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    assert_eq!(r.verified_count, names.len() as u64);
    assert_eq!(r.svn.as_ref().unwrap().hash_verified, names.len() as u64);
    for n in ["a&b<c>'\".c", "ünïcødé.c", "at@sign.c"] {
        write(d, n, "int y;\n");
    }
    let r = run(d, &paths, &[]);
    // sorted by path, byte-wise
    let want: Vec<(String, Change)> = ["a&b<c>'\".c", "at@sign.c", "ünïcødé.c"].iter().map(|n| (n.to_string(), Change::Content)).collect();
    assert_eq!(changes(&r), want);
}

#[test]
fn thousands_of_modified_files_are_capped_in_the_list_and_counted_exactly() {
    let n = 3000;
    let files: Vec<(String, String)> = (0..n).map(|i| (format!("src/f{i:04}.c"), format!("int f{i};\n"))).collect();
    let refs: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    let Some(fx) = repo_with("many", &refs) else { return };
    let d = &fx.wc;
    for i in 0..n {
        write(d, &format!("src/f{i:04}.c"), format!("int f{i} = 1;\n"));
    }
    let paths: Vec<PathBuf> = (0..n).map(|i| d.join(format!("src/f{i:04}.c"))).collect();
    let r = run(d, &paths, &[]);
    assert_eq!(r.state, SourceState::Modified);
    assert_eq!(r.modified_count, n as u64, "exact");
    assert_eq!(r.modified.len(), LIST_CAP, "capped");
    assert_eq!(r.modified[0].path, "src/f0000.c", "sorted");
}

#[test]
fn a_source_root_in_a_subdirectory_finds_the_working_copy_above_it() {
    let Some(fx) = repo_with("subdir", &[("fw/src/a.c", "int a;\n"), ("docs/x.md", "x\n")]) else { return };
    let d = &fx.wc;
    let r = run(&d.join("fw"), &[d.join("fw/src/a.c")], &[]);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    assert_eq!(r.root.as_deref(), Some(d.to_str().unwrap()));
    write(d, "fw/src/a.c", "int a = 1;\n");
    let r = run(&d.join("fw"), &[d.join("fw/src/a.c")], &[]);
    assert_eq!(changes(&r), vec![("fw/src/a.c".to_string(), Change::Content)], "paths are relative to the working copy's top");
}

// ---- robustness -----------------------------------------------------------

#[test]
fn no_svn_on_path_is_unknown() {
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    let empty = scratch("nopath");
    let r = inspect_req(d, &[d.join("src/a.c")], &[], |req| req.resolve_tools_in(empty.as_os_str()));
    assert_eq!(r.vcs, Vcs::Svn);
    assert!(unknown_reason(&r).contains("svn was not found"), "{r:#?}");
}

/// The working copy an interrupted svn operation leaves behind: a real
/// `svn commit` is killed while it waits for its log message, and its
/// working-copy lock stays until `svn cleanup`.
#[test]
fn a_locked_working_copy_is_unknown_and_says_to_run_cleanup() {
    use std::os::unix::fs::PermissionsExt;
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    // something to commit that is not a file the build used
    fx.svn(&["propset", "-q", "note", "x", "README"]);
    let tools = scratch("lock-tools");
    let marker = tools.join("editing");
    let editor = tools.join("editor");
    fs::write(&editor, format!("#!/bin/sh\necho $$ > '{}'\nexec sleep 60\n", marker.display())).unwrap();
    fs::set_permissions(&editor, fs::Permissions::from_mode(0o755)).unwrap();
    let mut child = Command::new(tool("svn").unwrap())
        .current_dir(d)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", &fx.home)
        .env("SVN_EDITOR", &editor)
        .args(["commit", "--force-interactive", "--config-dir"])
        .arg(fx.home.join(".subversion"))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let t = Instant::now();
    while !marker.exists() || fs::read_to_string(&marker).unwrap().trim().is_empty() {
        assert!(t.elapsed() < Duration::from_secs(30), "the commit never asked for its log message");
        std::thread::sleep(Duration::from_millis(50));
    }
    child.kill().unwrap();
    let _ = child.wait();
    let _ = Command::new("kill").arg("-9").arg(fs::read_to_string(&marker).unwrap().trim()).status();
    assert!(fx.svn(&["status"]).lines().any(|l| l.as_bytes().get(2) == Some(&b'L')), "the control: svn status shows the lock");

    let r = run(d, &[d.join("src/a.c")], &[]);
    let why = unknown_reason(&r);
    assert!(why.contains("locked") && why.contains("svn cleanup"), "{why}");
    assert!(r.id.is_some(), "the revision is still named");
    // and a real change still reads modified, with the lock noted
    write(d, "src/a.c", "int a(void) {\n  return 3;\n}\n");
    let r = run(d, &[d.join("src/a.c")], &[]);
    assert_eq!(r.state, SourceState::Modified);
    assert!(r.notes.iter().any(|n| n.contains("svn cleanup")), "{:?}", r.notes);
}

/// A working copy written by a newer client. Simulated: the working-copy
/// format is SQLite's `user_version` in `.svn/wc.db` -- four big-endian
/// bytes at offset 60 of the database header -- and it is set past any
/// format this client knows, so the real client gives its real refusal.
#[test]
fn a_working_copy_from_a_newer_client_is_unknown() {
    use std::io::{Seek, SeekFrom, Write};
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    let mut db = fs::File::options().write(true).open(d.join(".svn/wc.db")).unwrap();
    db.seek(SeekFrom::Start(60)).unwrap();
    db.write_all(&999u32.to_be_bytes()).unwrap();
    drop(db);
    let out = Command::new(tool("svn").unwrap()).args(["info", "--non-interactive"]).arg(d).env("HOME", &fx.home).output().unwrap();
    assert!(String::from_utf8_lossy(&out.stderr).contains("E155021"), "the control: svn refuses it, {}", String::from_utf8_lossy(&out.stderr));

    let r = run(d, &[d.join("src/a.c")], &[]);
    assert!(unknown_reason(&r).contains("newer"), "{r:#?}");
}

#[test]
fn an_unversioned_source_root_is_unknown() {
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    write(d, "unadded/a.c", "int a;\n");
    let r = run(&d.join("unadded"), &[d.join("unadded/a.c")], &[]);
    assert_eq!(r.vcs, Vcs::Svn);
    assert!(unknown_reason(&r).contains("not under version control"), "{r:#?}");

    // and a .svn that is not a working copy at all
    let fake = scratch("fake");
    fs::create_dir_all(fake.join(".svn")).unwrap();
    write(&fake, "a.c", "int a;\n");
    let r = run(&fake, &[fake.join("a.c")], &[]);
    assert!(unknown_reason(&r).contains("not a working copy"), "{r:#?}");
}

fn stub(dir: &Path, name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let p = dir.join(name);
    fs::write(&p, format!("#!/bin/sh\ncase \"$*\" in *--version*) echo '{name}, version 9.9.9'; exit 0;; esac\n{body}\n")).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    p
}

#[test]
fn a_hanging_svn_is_stopped_and_unknown() {
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    let tools = scratch("hang");
    let (svn, svnversion) = (stub(&tools, "svn", "sleep 30"), stub(&tools, "svnversion", "sleep 30"));
    let t = Instant::now();
    let r = inspect_req(d, &[d.join("src/a.c")], &[], |req| {
        req.svn = Some(svn);
        req.svnversion = Some(svnversion);
        req.bounds = Bounds::standard().with_deadline(Duration::from_millis(500));
    });
    assert!(t.elapsed() < Duration::from_secs(10), "bounded: {:?}", t.elapsed());
    assert!(unknown_reason(&r).contains("did not finish"), "{r:#?}");
}

/// Every svn call is local and non-interactive, with the environment
/// cleared: a stub in front of the real programs logs what it was given.
#[test]
fn svn_runs_non_interactive_offline_and_with_a_cleared_environment() {
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    let tools = scratch("log");
    let log = tools.join("log");
    let wrap = |name: &str| {
        use std::os::unix::fs::PermissionsExt;
        let p = tools.join(name);
        fs::write(&p, format!("#!/bin/sh\n{{ printf '%s' '{name}'; for a in \"$@\"; do printf ' [%s]' \"$a\"; done; echo; env | sed 's/=.*//' | sort | tr '\\n' ' ' | sed 's/^/  env: /'; echo; }} >> '{}'\nexec '{}' \"$@\"\n", log.display(), tool(name).unwrap().display())).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        p
    };
    let (svn, svnversion) = (wrap("svn"), wrap("svnversion"));
    let r = inspect_req(d, &[d.join("src/a.c")], &[], |req| {
        req.svn = Some(svn);
        req.svnversion = Some(svnversion);
    });
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    let text = fs::read_to_string(&log).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let calls: Vec<&str> = lines.iter().copied().filter(|l| l.starts_with("svn")).collect();
    assert!(calls.iter().any(|l| l.starts_with("svn [status]") || l.contains("[status]")), "{text}");
    for c in calls.iter().filter(|l| l.starts_with("svn ") && !l.contains("[--version]")) {
        assert!(c.contains("[--non-interactive]"), "{c}");
        assert!(!c.contains("[-u]") && !c.contains("[--show-updates]"), "never the network: {c}");
    }
    let allowed = [
        "PATH",
        "HOME",
        "TMPDIR",
        "LANG",
        "LC_ALL",
        "LC_CTYPE",
        "LC_MESSAGES",
        "TZ",
        "USER",
        "RUSTUP_HOME",
        "RUSTUP_TOOLCHAIN",
        "CARGO_HOME",
        "SDKROOT",
        "DEVELOPER_DIR",
        "PWD",
        "SHLVL",
        "_",
        "OLDPWD",
    ];
    for l in lines.iter().filter(|l| l.starts_with("  env:")) {
        for k in l.trim_start_matches("  env:").split_whitespace() {
            assert!(allowed.contains(&k), "{k} reached svn: {l}");
        }
    }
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
fn ingest_records_an_svn_revision_and_a_caveat_when_it_is_not_clean() {
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    let out = scratch("ingest-out");
    let a = d.join("src/a.c");
    fs::write(out.join("coverage.json"), export(&[a.to_str().unwrap()])).unwrap();
    let opts = butterfly_ingest::IngestOptions { coverage_json: out.join("coverage.json"), source_root: Some(d.clone()), ..Default::default() };

    let ev = butterfly_ingest::ingest(&opts).unwrap();
    let r = ev.provenance.source_revision.as_ref().expect("recorded");
    assert_eq!(r.vcs, Vcs::Svn);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    assert!(!ev.provenance.caveats.iter().any(|c| c.contains("source revision")), "{:?}", ev.provenance.caveats);
    assert!(ev.validate().is_ok());
    for t in ["svn", "svnversion"] {
        assert!(ev.provenance.external_tools.iter().any(|x| x.name == t), "{t} ran, so it is identified: {:?}", ev.provenance.external_tools);
    }

    write(d, "src/a.c", "int a(void) {\n  return 6;\n}\n");
    let ev = butterfly_ingest::ingest(&opts).unwrap();
    let r = ev.provenance.source_revision.as_ref().unwrap();
    assert_eq!(r.state, SourceState::Modified);
    assert!(ev.provenance.caveats.iter().any(|c| c.contains("source revision") && c.contains("modified") && c.contains("src/a.c")), "{:?}", ev.provenance.caveats);
    // not a failure: ingest succeeded and the evidence loads
    assert!(ev.validate().is_ok());
}

// ---- what a clean SVN record rests on (#315) -----------------------------

/// `svn:eol-style` is on every file in many repositories (auto-props). Judged
/// by `svn status` alone, which trusts size and timestamp, a same-size edit
/// with its timestamp put back read clean. Its normal form is known -- LF
/// line endings -- so it is compared by hash like any other file (#315).
#[test]
fn an_eol_style_file_is_compared_by_its_normal_form_not_by_svn_status() {
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    write(d, "src/e.c", "int limit = 10;\n");
    fx.svn(&["add", "-q", "src/e.c"]);
    fx.svn(&["propset", "-q", "svn:eol-style", "native", "src/e.c"]);
    fx.svn(&["commit", "-q", "-m", "eol"]);
    fx.svn(&["update", "-q"]);
    let r = run(d, &[d.join("src/e.c")], &[]);
    assert_eq!(r.state, SourceState::Clean, "unmodified, it verifies: {r:#?}");
    assert_eq!(r.svn.as_ref().map(|s| (s.hash_verified, s.status_only)), Some((1, 0)));

    let when = fs::metadata(d.join("src/e.c")).unwrap().modified().unwrap();
    write(d, "src/e.c", "int limit = 99;\n");
    fs::File::options().write(true).open(d.join("src/e.c")).unwrap().set_modified(when).unwrap();
    assert!(!fx.svnversion().ends_with('M'), "the control: svn does not see a same-size edit with its timestamp put back");
    let r = run(d, &[d.join("src/e.c")], &[]);
    assert_eq!(changes(&r), vec![("src/e.c".to_string(), Change::Content)], "{r:#?}");
}

/// The base checksums are the working copy's own record (`.svn/wc.db`):
/// whoever can edit a file can edit that too, and nothing checks it against
/// the repository. A clean SVN record says so, and says when some files were
/// judged by `svn status` alone (#315).
#[test]
fn a_clean_svn_record_says_what_its_checksums_and_status_rest_on() {
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    let r = run(d, &[d.join("src/a.c")], &[]);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    let c = caveat(&r);
    assert!(c.contains("working-copy metadata"), "{c:?}");
    assert!(!c.contains("svn status alone"), "every file here was compared by hash: {c:?}");

    write(d, "src/k.c", "/* $Id$ */\nint k;\n");
    fx.svn(&["add", "-q", "src/k.c"]);
    fx.svn(&["propset", "-q", "svn:keywords", "Id", "src/k.c"]);
    fx.svn(&["commit", "-q", "-m", "kw"]);
    fx.svn(&["update", "-q"]);
    let r = run(d, &[d.join("src/a.c"), d.join("src/k.c")], &[]);
    assert_eq!(r.state, SourceState::Clean, "{r:#?}");
    let c = caveat(&r);
    assert!(!c.contains("svn status alone"), "{c:?}");
    // the checksum caveat counts only the files compared by hash
    assert!(c.contains("1 file(s) the build used were compared with the base checksums"), "{c:?}");
}

// ---- links and `..` on the path the build named (review of 5b3d964) ------

/// As for git: a versioned symlink retargeted since the base -- svn status
/// says `M` -- is modified, whether the line tables give its absolute name
/// or a relative one that its MD5 places; a versioned directory that a link
/// stands in for -- `~`, obstructed -- is modified too; and a link the
/// revision does not hold is followed.
#[test]
fn a_versioned_symlink_retargeted_since_the_base_is_modified() {
    let b = "int b(int x) {\n  return x * 5;\n}\n";
    let Some(fx) = repo_with(
        "relink",
        &[
            ("src/a.c", "int a(void) {\n  return 1;\n}\n"),
            ("a2.c", "int a2(int x) {\n  return x * 7;\n}\n"),
            ("b.c", b),
            ("inc/util.h", "#define U 1\n"),
            ("vendor/util.h", "#define U 1\n"),
        ],
    ) else {
        return;
    };
    let d = &fx.wc;
    std::os::unix::fs::symlink("a2.c", d.join("link.c")).unwrap();
    fx.svn(&["add", "-q", "link.c"]);
    fx.svn(&["commit", "-q", "-m", "link"]);
    fx.svn(&["update", "-q"]);
    let app = [d.join("src/a.c")];
    let r = run(d, &app, &[d.join("link.c")]);
    assert_eq!((r.state.clone(), r.verified_count), (SourceState::Clean, 3), "the control: {r:#?}");
    fs::remove_file(d.join("link.c")).unwrap();
    std::os::unix::fs::symlink("b.c", d.join("link.c")).unwrap();
    assert_eq!(fx.svn(&["status", "link.c"]), "M       link.c", "the control: svn sees the link retargeted");
    let modified = vec![("link.c".to_string(), Change::Content)];
    let r = run(d, &app, &[d.join("link.c")]);
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, modified.clone()), "{r:#?}");
    let r = run_recorded(d, &app, &[(PathBuf::from("link.c"), md5_of(b))]);
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, modified), "{r:#?}");

    fs::remove_dir_all(d.join("inc")).unwrap();
    std::os::unix::fs::symlink("vendor", d.join("inc")).unwrap();
    let r = run(d, &app, &[d.join("inc/util.h")]);
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("inc".to_string(), Change::Content)]), "{r:#?}");

    std::os::unix::fs::symlink("vendor", d.join("unversioned")).unwrap();
    let r = run(d, &app, &[d.join("unversioned/util.h")]);
    assert_eq!((r.state.clone(), r.verified_count), (SourceState::Clean, 2), "{r:#?}");
}

/// As for git: with `link -> a/b`, `<wc>/link/../util.c` is `a/util.c`,
/// which the build read, not the top-level `util.c` its text folds to. With
/// only the versioned link removed since, the link is missing, and with a
/// directory or a file in its place it is obstructed: modified either way,
/// not clean over the top-level `util.c` (review of 96981a4). A `..` after
/// a name no directory is at, which svn holds nothing at either, is
/// unknown.
#[test]
fn dotdot_after_a_symlinked_directory_names_the_file_the_kernel_reaches() {
    let Some(fx) = repo_with(
        "dotdot-link",
        &[
            ("src/a.c", "int a(void) {\n  return 1;\n}\n"),
            ("util.c", "int util(int x) {\n  return x * 2;\n}\n"),
            ("a/util.c", "int util(int x) {\n  return x * 4;\n}\n"),
            ("a/b/keep", "keep\n"),
        ],
    ) else {
        return;
    };
    let d = &fx.wc;
    std::os::unix::fs::symlink("a/b", d.join("link")).unwrap();
    fx.svn(&["add", "-q", "link"]);
    // not `-m link`: svn refuses a log message that names a versioned path
    // (E205005)
    fx.svn(&["commit", "-q", "-m", "Add directory symlink for revision test"]);
    fx.svn(&["update", "-q"]);
    let app = [d.join("src/a.c")];
    let name = d.join("link/../util.c");
    let top = d.canonicalize().unwrap();
    let r = run(d, &app, std::slice::from_ref(&name));
    assert_eq!((r.state.clone(), r.verified_count), (SourceState::Clean, 3), "the control: {r:#?}");
    let nowhere = d.join("nowhere/../util.c");
    let why = unknown_reason(&run(d, &app, std::slice::from_ref(&nowhere)));
    let doubt =
        format!("{} (no directory is at {} now): the line tables give it with a `..` after a name that no directory is at now", nowhere.display(), top.join("nowhere").display());
    assert!(why.starts_with(&doubt), "{why}");
    write(d, "a/util.c", "int util(int x) {\n  return x * 5; /* edit */\n}\n");
    let r = run(d, &app, std::slice::from_ref(&name));
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("a/util.c".to_string(), Change::Content)]), "{r:#?}");
    fs::remove_file(d.join("link")).unwrap();
    let r = run(d, &app, std::slice::from_ref(&name));
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("link".to_string(), Change::Missing)]), "{r:#?}");
    let lost = format!("(no directory is at {} now)", top.join("link").display());
    assert!(r.notes.iter().any(|n| n.contains(&lost)), "{r:#?}");
    fs::create_dir(d.join("link")).unwrap();
    assert_eq!(fx.svn(&["status", "link"]), "~       link", "the control: svn sees the link obstructed");
    let r = run(d, &app, std::slice::from_ref(&name));
    assert_eq!((r.state.clone(), changes(&r), r.verified_count), (SourceState::Modified, vec![("link".to_string(), Change::Content)], 3), "{r:#?}");
    fs::remove_dir(d.join("link")).unwrap();
    fs::write(d.join("link"), "a/b\n").unwrap();
    assert_eq!(fx.svn(&["status", "link"]), "~       link", "the control: a file in its place is obstructed too");
    let r = run(d, &app, &[name]);
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("link".to_string(), Change::Content)]), "{r:#?}");
    assert!(r.notes.iter().any(|n| n.contains(&lost)), "{r:#?}");
}

/// `clang` on `PATH`, if there is one.
fn clang() -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join("clang")).find(|c| c.is_file()))
}

/// Through ingest, as the review of 96981a4 ran it: one object, compiled
/// with clang's DWARF 4 line tables -- which record no MD5 -- from
/// `link/../util.c`, with `link -> a/b` and `a/util.c` edited, reads that
/// file modified; with only the versioned link removed since, the same
/// object reads the link missing, not clean over the top-level `util.c` the
/// name's text leads to. The same through a link outside the working copy,
/// `alias -> <wc>/a/b`: with only that link removed, the object reads
/// unknown, and the name is not listed as outside (review of 3e06950).
#[test]
fn ingest_judges_a_dotdot_name_by_the_link_it_went_through_and_its_removal() {
    let Some(clang) = clang() else {
        butterfly_testsupport::fixture_missing("clang on PATH, to compile the object whose line tables this reads");
        return;
    };
    let Some(fx) = repo_with(
        "ingest-dotdot",
        &[
            ("src/a.c", "int a(void) {\n  return 1;\n}\n"),
            ("util.c", "int util(int x) {\n  return x * 2;\n}\n"),
            ("a/util.c", "int util(int x) {\n  return x * 4;\n}\n"),
            ("a/b/keep", "keep\n"),
        ],
    ) else {
        return;
    };
    let d = &fx.wc;
    std::os::unix::fs::symlink("a/b", d.join("link")).unwrap();
    fx.svn(&["add", "-q", "link"]);
    fx.svn(&["commit", "-q", "-m", "Add directory symlink for revision test"]);
    fx.svn(&["update", "-q"]);
    write(d, "a/util.c", "int util(int x) {\n  return x * 5; /* edit */\n}\n");
    let out = scratch("ingest-dotdot-out");
    let a = d.join("src/a.c");
    fs::write(out.join("coverage.json"), export(&[a.to_str().unwrap()])).unwrap();
    let object = out.join("u.o");
    let cc = Command::new(&clang).current_dir(d).env("PWD", d).args(["-c", "-O0", "-gdwarf-4", "link/../util.c", "-o"]).arg(&object).output().unwrap();
    assert!(cc.status.success(), "clang: {}", String::from_utf8_lossy(&cc.stderr));
    let revision_of = |object: &Path| {
        let opts =
            butterfly_ingest::IngestOptions { coverage_json: out.join("coverage.json"), objects: vec![object.to_path_buf()], source_root: Some(d.clone()), ..Default::default() };
        let ev = butterfly_ingest::ingest(&opts).unwrap();
        assert!(ev.validate().is_ok());
        ev.provenance.source_revision.unwrap()
    };
    let revision = || revision_of(&object);
    let r = revision();
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("a/util.c".to_string(), Change::Content)]), "the control: {r:#?}");
    fs::remove_file(d.join("link")).unwrap();
    let r = revision();
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("link".to_string(), Change::Missing)]), "{r:#?}");
    fx.svn(&["revert", "-q", "link"]);
    assert!(d.join("link").symlink_metadata().is_ok_and(|m| m.file_type().is_symlink()), "svn revert put the link back");

    // through a link OUTSIDE the working copy, into it (review of 3e06950):
    // `{work}/alias -> {wc}/a/b`, so `{work}/alias/../util.c` is a/util.c. The
    // same object, with only that link removed since, reads unknown: its
    // text leads to `{work}/util.c`, outside, but the build read a/util.c, so
    // the name is not listed as outside either
    let work = scratch("ingest-dotdot-work");
    std::os::unix::fs::symlink(d.join("a/b"), work.join("alias")).unwrap();
    let outside = out.join("alias.o");
    let cc = Command::new(&clang).current_dir(&work).env("PWD", &work).args(["-c", "-O0", "-gdwarf-4", "alias/../util.c", "-o"]).arg(&outside).output().unwrap();
    assert!(cc.status.success(), "clang: {}", String::from_utf8_lossy(&cc.stderr));
    let r = revision_of(&outside);
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("a/util.c".to_string(), Change::Content)]), "the control, the link intact: {r:#?}");
    fs::remove_file(work.join("alias")).unwrap();
    let r = revision_of(&outside);
    assert!(changes(&r).is_empty(), "{r:#?}");
    let why = unknown_reason(&r);
    let name = work.join("alias/../util.c");
    assert!(why.starts_with(&format!("{} (no directory is at {} now): the line tables give it with a `..`", name.display(), work.join("alias").display())), "{why}");
    assert!(!r.unversioned.iter().any(|u| u.ends_with("util.c")), "listed as outside the working copy: {r:#?}");
}

/// As for git: an image whose line tables were not read names none of the
/// files its code was compiled from, so the record is unknown and names it,
/// unless a file is modified.
#[test]
fn images_whose_line_tables_were_not_read_leave_the_record_unknown() {
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    let app = [d.join("src/a.c")];
    assert_eq!(run(d, &app, &[]).state, SourceState::Clean, "the control");
    let r = inspect_req(d, &app, &[], |q| q.unread_lines = vec![("/out/img".into(), "there are none, and no .dSYM is beside it".into())]);
    let why = unknown_reason(&r);
    assert!(why.starts_with("the DWARF line tables of /out/img were not read (there are none, and no .dSYM is beside it)"), "{why}");
    write(d, "src/a.c", "int a(void) {\n  return 2;\n}\n");
    let r = inspect_req(d, &app, &[], |q| q.unread_lines = vec![("/out/img".into(), "there are none".into())]);
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("src/a.c".to_string(), Change::Content)]), "{r:#?}");
}

/// A working copy with a versioned link `lib/util.c -> target`.
fn with_link(tag: &str, target: &str) -> Option<Fx> {
    let fx = repo_with(tag, &[("src/app.c", "int app(void) { return 0; }\n"), ("util.c", "int util(void) { return 1; }\n"), ("other.c", "int other;\n"), ("lib/keep", "k\n")])?;
    std::os::unix::fs::symlink(target, fx.wc.join("lib/util.c")).unwrap();
    fx.svn(&["add", "-q", "lib/util.c"]);
    fx.svn(&["commit", "-q", "-m", "link"]);
    fx.svn(&["update", "-q"]);
    Some(fx)
}

/// A versioned link is another name a placed file could have been read by,
/// judged by where it leads: its target edited to the placed file's content,
/// or the link retargeted at the placed file, gives another record, so the
/// placement is ambiguous, not clean (review of 4d39dca).
#[test]
fn a_versioned_link_a_placed_file_could_be_read_by_is_judged_by_what_it_leads_to() {
    let util = "int util(void) { return 1; }\n";
    let ambiguous = |r: &SourceRevision| matches!(&r.state, SourceState::Unknown(why) if why.starts_with("util.c (util.c, lib/util.c)"));
    let Some(fx) = with_link("link-target", "../other.c") else { return };
    let d = &fx.wc;
    let app = [d.join("src/app.c")];
    let named = [(PathBuf::from("util.c"), md5_of(util))];
    assert_eq!(run_recorded(d, &app, &named).state, SourceState::Clean, "the link leads to another content");
    write(d, "other.c", util);
    let r = run_recorded(d, &app, &named);
    assert!(ambiguous(&r), "{r:#?}");
    write(d, "other.c", "int other;\n");
    fs::remove_file(d.join("lib/util.c")).unwrap();
    std::os::unix::fs::symlink("../util.c", d.join("lib/util.c")).unwrap();
    let r = run_recorded(d, &app, &named);
    assert!(ambiguous(&r), "{r:#?}");
}

/// A link scheduled for deletion and kept is not taken as svn holds it:
/// svn status says nothing of where it points (review of 4d39dca).
#[test]
fn a_link_scheduled_for_deletion_is_a_doubt() {
    let Some(fx) = with_link("link-deleted", "../other.c") else { return };
    let d = &fx.wc;
    fx.svn(&["rm", "-q", "--keep-local", "lib/util.c"]);
    fs::remove_file(d.join("lib/util.c")).unwrap();
    std::os::unix::fs::symlink("../util.c", d.join("lib/util.c")).unwrap();
    let r = run(d, &[d.join("src/app.c")], &[d.join("lib/util.c")]);
    assert!(unknown_reason(&r).contains("lib/util.c is a link scheduled for deletion"), "{r:#?}");
}

/// A file replaced since the build is judged by the MD5 the line tables
/// record first, as an edited one is: the build read the revision's.
#[test]
fn a_replaced_file_is_judged_by_the_recorded_md5_first() {
    let util = "int util(void) { return 1; }\n";
    let Some(fx) = repo_with("replaced-md5", &[("src/app.c", "int app(void) { return 0; }\n"), ("util.c", util)]) else { return };
    let d = &fx.wc;
    fx.svn(&["rm", "-q", "util.c"]);
    write(d, "util.c", "int util(void) { return 42; }\n");
    fx.svn(&["add", "-q", "util.c"]);
    let r = run_recorded(d, &[d.join("src/app.c")], &[(d.join("util.c"), md5_of(util))]);
    assert!(unknown_reason(&r).starts_with("util.c: the line tables record an MD5 for it that the file there has not"), "{r:#?}");
    // and with the bytes the build read, not in the revision
    let r = run_recorded(d, &[d.join("src/app.c")], &[(d.join("util.c"), md5_of("int util(void) { return 42; }\n"))]);
    assert_eq!((r.state.clone(), changes(&r)), (SourceState::Modified, vec![("util.c".to_string(), Change::NotInRevision)]), "{r:#?}");
}

/// A link that cannot be followed for want of permission, versioned or
/// not, may lead to the placed file's content: it is judged unread, not
/// passed over (review of the fix for 4d39dca).
#[test]
fn a_link_that_cannot_be_followed_leaves_the_name_ambiguous() {
    use std::os::unix::fs::PermissionsExt;
    let util = "int util(void) { return 1; }\n";
    let out = scratch("svn-link-eacces-target");
    fs::create_dir_all(out.join("locked")).unwrap();
    fs::write(out.join("locked/util.c"), util).unwrap();
    let target = out.join("locked/util.c");
    let versioned = with_link("link-eacces", &target.to_string_lossy());
    let unversioned = repo_with("link-eacces-unversioned", &[("src/app.c", "int app(void) { return 0; }\n"), ("util.c", util), ("lib/keep", "k\n")]);
    for fx in [versioned, unversioned].into_iter().flatten() {
        let d = &fx.wc;
        if d.join("lib/util.c").symlink_metadata().is_err() {
            std::os::unix::fs::symlink(&target, d.join("lib/util.c")).unwrap();
        }
        fs::set_permissions(out.join("locked"), fs::Permissions::from_mode(0o000)).unwrap();
        // run as root, permission does not stop it
        let stopped = fs::metadata(d.join("lib/util.c")).is_err();
        let r = run_recorded(d, &[d.join("src/app.c")], &[(PathBuf::from("util.c"), md5_of(util))]);
        fs::set_permissions(out.join("locked"), fs::Permissions::from_mode(0o755)).unwrap();
        if stopped {
            assert!(matches!(&r.state, SourceState::Unknown(why) if why.contains("lib/util.c (unread)")), "{}: {r:#?}", d.display());
        }
    }
}

#[test]
fn a_remapped_copy_cannot_hide_an_edited_original() {
    let Some(fx) = repo_with("origin", &[("caller.c", "a"), ("orig.c", "b"), ("copy.c", "b")]) else { return };
    let d = &fx.wc;
    let run = || {
        run_recorded_with(d, &[d.join("caller.c")], &[(d.join("copy.c"), Recorded::Nothing)], |req| {
            req.line_units.entry(d.join("copy.c")).or_default();
        })
    };
    assert_eq!(run().state, SourceState::Clean);
    let original = d.join("orig.c");
    let time = fs::metadata(&original).unwrap().modified().unwrap();
    fs::write(&original, "c").unwrap();
    fs::File::options().write(true).open(&original).unwrap().set_modified(time).unwrap();
    assert!(matches!(run().state, SourceState::Unknown(_)));
}

#[test]
fn revision_audit_covers_unversioned_subtrees_and_unusual_suffixes() {
    let Some(fx) = standard() else { return };
    let d = &fx.wc;
    let inspect = || {
        inspect_req(d, &[], &[d.join("src/a.c")], |q| {
            q.line_units.entry(d.join("src/a.c")).or_default();
        })
    };
    assert_eq!(inspect().state, SourceState::Clean);
    write(d, "pkg/fault.c", "int is_fault(int n) { return n > 0; }");
    assert!(unknown_reason(&inspect()).contains("pkg"));
    fs::remove_file(d.join("pkg/fault.c")).unwrap();
    fs::remove_dir(d.join("pkg")).unwrap();
    assert_eq!(inspect().state, SourceState::Clean);
    write(d, "fault.in", "fn is_fault(n: i32) -> bool { n > 0 }");
    assert!(unknown_reason(&inspect()).contains("fault.in"));
}

#[test]
fn an_unversioned_selector_cannot_establish_a_build_destination() {
    let Some(fx) = repo_with("loose-selector", &[("aaa.c", "a"), ("bbb.c", "b")]) else { return };
    let d = &fx.wc;
    let link = d.join("active.c");
    let audit = || inspect_req(d, &[], std::slice::from_ref(&link), |q| q.audit_checkout = true);
    for target in ["aaa.c", "bbb.c"] {
        std::os::unix::fs::symlink(target, &link).unwrap();
        assert!(unknown_reason(&audit()).contains("active.c"));
        fs::remove_file(&link).unwrap();
    }
    std::os::unix::fs::symlink("aaa.c", &link).unwrap();
    fx.svn(&["add", "active.c"]);
    assert!(unknown_reason(&audit()).contains("active.c"));
}

#[test]
fn a_versioned_selector_is_compared_even_when_its_length_and_time_match() {
    let Some(fx) = repo_with("cached-selector", &[("aaa.c", "a"), ("bbb.c", "b")]) else { return };
    let d = &fx.wc;
    let link = d.join("active.c");
    std::os::unix::fs::symlink("aaa.c", &link).unwrap();
    fx.svn(&["add", "active.c"]);
    fx.svn(&["commit", "-q", "-m", "record link"]);
    fx.svn(&["update", "-q"]);
    let audit = || inspect_req(d, &[], std::slice::from_ref(&link), |q| q.audit_checkout = true);
    let before = audit();
    assert_eq!(before.state, SourceState::Clean);
    assert_eq!(before.svn.unwrap().status_only, 0);
    let stamp = scratch("link-stamp").join("time");
    let time = fs::symlink_metadata(&link).unwrap().modified().unwrap();
    fs::File::create(&stamp).unwrap().set_modified(time).unwrap();
    fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink("bbb.c", &link).unwrap();
    assert!(Command::new("touch").args(["-h", "-r"]).arg(&stamp).arg(&link).status().unwrap().success());
    assert_eq!(fx.svn(&["status", "active.c"]), "");
    assert_eq!(changes(&audit()), vec![("active.c".to_string(), Change::Content)]);
    fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink("aaa.c", &link).unwrap();
    assert_eq!(audit().state, SourceState::Clean);
}

#[test]
fn unrelated_keyword_file_is_compared_with_expanded_base() {
    let Some(fx) = repo_with("outside-keywords", &[("a.c", "a"), ("LICENSE", "release $Id$\n")]) else { return };
    let d = &fx.wc;
    fx.svn(&["propset", "svn:keywords", "Id", "LICENSE"]);
    fx.svn(&["commit", "-q", "-m", "expand Id"]);
    fx.svn(&["update", "-q"]);
    let audit = || inspect_req(d, &[], &[d.join("a.c")], |q| q.audit_checkout = true);
    assert_eq!(audit().state, SourceState::Clean);
    let file = d.join("LICENSE");
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("$Id:"));
    let time = fs::metadata(&file).unwrap().modified().unwrap();
    write(d, "LICENSE", text.replace("release", "Release"));
    fs::File::options().write(true).open(&file).unwrap().set_modified(time).unwrap();
    assert_eq!(fx.svn(&["status", "LICENSE"]), "");
    assert!(unknown_reason(&audit()).contains("LICENSE"));
    write(d, "LICENSE", &text);
    assert_eq!(audit().state, SourceState::Clean);
}

#[test]
fn svn_changelist_cannot_hide_a_copied_replacement() {
    let Some(fx) = repo_with("changelist", &[("a.c", "negative"), ("b.c", "positive")]) else { return };
    let inspect = |path: &str| inspect_req(&fx.wc, &[], &[fx.wc.join(path)], |q| q.audit_checkout = true);
    fx.svn(&["changelist", "review", "a.c"]);
    assert_eq!(inspect("a.c").state, SourceState::Clean);
    fx.svn(&["delete", "a.c"]);
    fx.svn(&["copy", "b.c", "a.c"]);
    fx.svn(&["changelist", "review", "a.c"]);
    let xml = fx.svn(&["status", "--xml"]);
    assert!(xml.contains("<changelist") && xml.contains("item=\"replaced\""), "{xml}");
    assert_eq!(changes(&inspect("a.c")), vec![("a.c".into(), Change::NotInRevision)]);
    assert!(unknown_reason(&inspect("b.c")).contains("a.c"));
    fx.svn(&["changelist", "--remove", "a.c"]);
    assert_eq!(inspect("a.c").state, SourceState::Modified);
    fx.svn(&["revert", "a.c"]);
    assert_eq!(inspect("a.c").state, SourceState::Clean);
}

#[test]
fn svn_copied_parent_cannot_verify_its_own_descendants() {
    let Some(fx) = repo_with("changed-parent", &[("code/sub/a.c", "negative"), ("code/sub/b.c", "negative"), ("code2/sub/a.c", "positive"), ("code2/sub/b.c", "positive")]) else {
        return;
    };
    let audit = |names: &[&str]| inspect_req(&fx.wc, &[], &names.iter().map(|s| fx.wc.join(s)).collect::<Vec<_>>(), |q| q.audit_checkout = true);
    let children = ["code/sub/a.c", "code/sub/b.c"];
    assert_eq!(audit(&children).state, SourceState::Clean);
    fx.svn(&["delete", "code"]);
    fx.svn(&["copy", "code2", "code"]);
    let r = audit(&children);
    assert_eq!(changes(&r), vec![("code".into(), Change::NotInRevision)]);
    assert_eq!(r.modified_count, 1);
    assert_eq!(r.outside_build, Some(0));
    assert!(unknown_reason(&audit(&["code2/sub/a.c"])).contains("code"));
    fx.svn(&["revert", "-R", "code"]);
    assert_eq!(audit(&children).state, SourceState::Clean);
}

#[test]
fn a_partial_svn_inventory_cannot_certify_a_copied_file() {
    let Some(fx) = repo_with("status-shape", &[("a.c", "negative"), ("b.c", "positive"), ("c.c", "unchanged")]) else { return };
    let tools = scratch("status-shape");
    let real = tool("svn").unwrap();
    let inspect = |answer: &str, files: &[&str]| {
        let wrapper = stub(&tools, "svn", &format!("if [ \"$1\" = status ]; then {answer}; exit 0; fi\nexec '{}' \"$@\"", real.display()));
        let named: Vec<_> = files.iter().map(|n| fx.wc.join(n)).collect();
        inspect_req(&fx.wc, &[], &named, |q| {
            q.audit_checkout = true;
            q.svn = Some(wrapper);
        })
    };
    let empty = r#"echo '<status><target path="."/></status>'"#;
    assert_eq!(inspect(empty, &["a.c"]).state, SourceState::Clean);
    let cases = [
        r#"echo 'svn: warning: omitted subtree' >&2; echo '<status><target path="."/></status>'"#,
        "echo '<status/>'",
        r#"echo '<status><target path="wrong"/></status>'"#,
        r#"echo '<status><target path="."/><target path="."/></status>'"#,
        r#"echo '<status><target path="."><entry path="a.c"><wc-status item="unrecognized"/></entry></target></status>'"#,
        r#"echo '<status><target path="."/><changelist name="x"><entry path="a.c"/></changelist></status>'"#,
        r#"echo '<status><target path="."><entry path="a.c"><wc-status item="normal" item="modified"/></entry></target></status>'"#,
        r#"echo '<other/><status><target path="."/></status>'"#,
        "echo '<status><target>'",
    ];
    // Detect malformed results even when svn info supplies no other clue.
    for case in cases {
        assert!(unknown_reason(&inspect(case, &["a.c"])).contains("svn status"), "{case}");
    }
    fx.svn(&["delete", "a.c"]);
    fx.svn(&["copy", "b.c", "a.c"]);
    fx.svn(&["changelist", "review", "a.c"]);
    for case in cases.into_iter().chain([empty]) {
        assert!(unknown_reason(&inspect(case, &["a.c"])).contains("svn status"), "{case}");
    }
    write(&fx.wc, "c.c", "changed");
    assert_eq!(changes(&inspect(empty, &["a.c", "c.c"])), vec![("c.c".to_string(), Change::Content)]);
}

#[test]
fn u1_svn_first_diagnostic_survives_later_directories() {
    let Some(fx) = repo_with("first-doubt", &[("a.c", "source"), ("A_README", "unchanged")]) else { return };
    let audit = || inspect_req(&fx.wc, &[], &[fx.wc.join("a.c")], |q| q.audit_checkout = true);
    write(&fx.wc, "A_README", "changed");
    write(&fx.wc, "z_out2/out", "two");
    write(&fx.wc, "z_out1/out", "one");
    let r = audit();
    let why = unknown_reason(&r);
    assert!(why.starts_with("A_README:") && why.contains("Commit or restore"), "{why}");
    assert_eq!(r.outside_build, Some(3));
    fx.svn(&["revert", "A_README"]);
    let r = audit();
    assert!(unknown_reason(&r).starts_with("z_out1:"), "{r:?}");
    assert_eq!(r.outside_build, Some(2));
}

#[cfg(unix)]
#[test]
fn u1_svn_read_error_is_not_an_edit() {
    use std::os::unix::fs::PermissionsExt;
    let Some(fx) = repo_with("read-doubt", &[("a.c", "source"), ("A_README", "unchanged")]) else { return };
    let audit = || inspect_req(&fx.wc, &[], &[fx.wc.join("a.c")], |q| q.audit_checkout = true);
    let path = fx.wc.join("A_README");
    let saved = fs::metadata(&path).unwrap().permissions();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    let locked = fs::read(&path).is_err().then(audit);
    fs::set_permissions(&path, saved).unwrap();
    if let Some(r) = locked {
        let why = unknown_reason(&r);
        assert!(why.contains("A_README") && why.contains("read permissions") && !why.contains("Commit or restore"), "{why}");
    }
    assert_eq!(audit().state, SourceState::Clean);
}

#[cfg(unix)]
#[test]
fn u1_svn_collapsed_link_cannot_give_coverage_to_a_sibling() {
    let Some(fx) = repo_with("svn-collapse", &[("a/sub/keep", ""), ("a/f.c", "int f(void){\nreturn 1;\n}\n"), ("b/f.c", "int f(void){\nreturn 0;\n}\n")]) else { return };
    std::os::unix::fs::symlink("../a/sub", fx.wc.join("b/link")).unwrap();
    fx.svn(&["add", "b/link"]);
    fx.svn(&["commit", "-m", "link"]);
    fx.svn(&["update"]);
    let out = scratch("svn-collapse-out");
    let opts = butterfly_ingest::IngestOptions { coverage_json: out.join("coverage.json"), source_root: Some(fx.wc.clone()), ..Default::default() };
    let probe = |p: &str| {
        fs::write(&opts.coverage_json, export(&[fx.wc.join(p).to_str().unwrap()])).unwrap();
        butterfly_ingest::ingest(&opts).map(|ev| ev.provenance.source_revision.unwrap()).map_err(|e| format!("{e:#}"))
    };
    assert_eq!(probe("a/f.c").unwrap().state, SourceState::Clean);
    assert!(probe("b/f.c").unwrap_err().contains("ambiguous coverage source"));
}

#[cfg(unix)]
#[test]
fn u1_svn_intermediate_alias_and_suffix_link() {
    let Some(fx) = repo_with("svn-junction", &[("a/sub/keep", ""), ("a/f.c", "int f(void){\nreturn 1;\n}\n"), ("c/f.c", "int f(void){\nreturn 0;\n}\n"), ("long/keep", "")]) else {
        return;
    };
    for (target, path) in [("long", "b"), ("../a/sub", "long/link"), ("../c/f.c", "long/f.c")] {
        std::os::unix::fs::symlink(target, fx.wc.join(path)).unwrap();
        fx.svn(&["add", path]);
    }
    fx.svn(&["commit", "-m", "aliases"]);
    fx.svn(&["update"]);
    let out = scratch("svn-junction-out");
    let opts = butterfly_ingest::IngestOptions { coverage_json: out.join("coverage.json"), source_root: Some(fx.wc.clone()), ..Default::default() };
    let probe = |p: &str| {
        fs::write(&opts.coverage_json, export(&[fx.wc.join(p).to_str().unwrap()])).unwrap();
        butterfly_ingest::ingest(&opts).map(|ev| ev.provenance.source_revision.unwrap()).map_err(|e| format!("{e:#}"))
    };
    assert_eq!(probe("b/link/../f.c").unwrap().state, SourceState::Clean);
    assert!(probe("b/f.c").unwrap_err().contains("ambiguous coverage source"));
}

#[cfg(unix)]
#[test]
fn u1_v4_svn_links_above_source_root_and_nested_parents() {
    let src = "int f(void){\n return 1;\n}\n";
    let Some(fx) = repo_with("svn-v4", &[("a/sub/deep/keep", ""), ("a/f.c", src), ("b/f.c", src), ("b/n/sub/keep", ""), ("b/n/b/g.c", src), ("b/g.c", src), ("b/only.c", src)])
    else {
        return;
    };
    for (target, path) in [("..", "b/up"), ("a/sub/deep", "pick"), ("b/n/sub", "select")] {
        std::os::unix::fs::symlink(target, fx.wc.join(path)).unwrap();
        fx.svn(&["add", path]);
    }
    fx.svn(&["commit", "-m", "directory links"]);
    fx.svn(&["update"]);
    let out = scratch("svn-v4-out");
    for root in [fx.wc.clone(), fx.wc.join("b")] {
        let opts = butterfly_ingest::IngestOptions { coverage_json: out.join("coverage.json"), source_root: Some(root), ..Default::default() };
        let probe = |p: &str| {
            fs::write(&opts.coverage_json, export(&[fx.wc.join(p).to_str().unwrap()])).unwrap();
            butterfly_ingest::ingest(&opts).map(|ev| ev.provenance.source_revision.unwrap()).map_err(|e| format!("{e:#}"))
        };
        // b/up/.. leaves this working copy. A sibling's apparent
        // uniqueness cannot exclude an erased external hop.
        assert!(probe("b/only.c").unwrap_err().contains("can leave the checkout"));
        for p in ["b/f.c", "b/g.c"] {
            assert!(probe(p).unwrap_err().contains("ambiguous coverage source"), "{p}");
        }
    }
}

#[cfg(unix)]
#[test]
fn u1_v5_svn_an_ignored_directory_can_hold_a_cancelled_selector() {
    let src = "int f(void){\n return 1;\n}\n";
    let Some(fx) = repo_with("svn-loose", &[("a/d/sub/keep", ""), ("a/f.c", src), ("b/f.c", src), ("b/only.c", src)]) else {
        return;
    };
    fx.svn(&["propset", "svn:ignore", "generated", "b"]);
    fx.svn(&["commit", "-m", "ignore generated directory"]);
    fx.svn(&["update"]);
    fs::create_dir(fx.wc.join("b/generated")).unwrap();
    std::os::unix::fs::symlink("../../a/d/sub", fx.wc.join("b/generated/pick")).unwrap();
    assert_eq!(fx.wc.join("b/generated/pick/../../f.c").canonicalize().unwrap(), fx.wc.join("a/f.c"));
    let out = scratch("svn-loose-out");
    let opts = butterfly_ingest::IngestOptions { coverage_json: out.join("coverage.json"), source_root: Some(fx.wc.join("b")), ..Default::default() };
    let probe = |file: &str| {
        fs::write(&opts.coverage_json, export(&[fx.wc.join(file).to_str().unwrap()])).unwrap();
        butterfly_ingest::ingest(&opts).map(|e| e.provenance.source_revision.unwrap()).map_err(|e| format!("{e:#}"))
    };
    assert_eq!(probe("b/only.c").unwrap().state, SourceState::Clean);
    assert!(probe("b/f.c").unwrap_err().contains("ambiguous coverage source"));
}

#[cfg(unix)]
#[test]
fn u1_v6_svn_does_not_skip_a_directory_just_because_it_is_named_git() {
    let src = "int f(void){\n return 1;\n}\n";
    let Some(fx) = repo_with("admin-name", &[("a/d/sub/keep", ""), ("a/f.c", src), ("b/f.c", src), ("b/other.c", src)]) else {
        return;
    };
    fx.svn(&["propset", "svn:ignore", ".git", "b"]);
    fx.svn(&["commit", "-m", "ignore .git"]);
    fx.svn(&["update"]);
    fs::create_dir(fx.wc.join("b/.git")).unwrap();
    std::os::unix::fs::symlink("../../a/d/sub", fx.wc.join("b/.git/pick")).unwrap();
    assert!(fx.svn(&["status"]).is_empty());
    let out = scratch("admin-name-out");
    let opts = butterfly_ingest::IngestOptions { coverage_json: out.join("coverage.json"), source_root: Some(fx.wc.clone()), ..Default::default() };
    let probe = |file: &str| {
        fs::write(&opts.coverage_json, export(&[fx.wc.join(file).to_str().unwrap()])).unwrap();
        butterfly_ingest::ingest(&opts).map(|e| e.provenance.source_revision.unwrap().state).map_err(|e| format!("{e:#}"))
    };
    assert!(probe("b/f.c").unwrap_err().contains("ambiguous coverage source"));
    assert_eq!(probe("b/other.c").unwrap(), SourceState::Clean);
}

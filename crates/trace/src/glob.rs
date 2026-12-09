// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The globs of `[trace.files]`: expanded against the configuration's
//! directory, and every file they match read.
//!
//! `*` and `?` match within one path component, `**` matches any number of
//! whole components (none included). A pattern is relative and written with
//! `/`. Leading `..` components are allowed, so a configuration can name a
//! sibling directory; a `..` after a wildcard is not, since it would make the
//! walk's extent depend on what the wildcard matched.
//!
//! # Only a missing path is an empty match
//!
//! A glob that cannot see part of the tree has not shown what it matches,
//! and the records below that part would be absent without a word. So every
//! question the walk asks the filesystem either gets an answer or ends the
//! expansion with an error naming the path. The only answer read as
//! "nothing here" is that the path does not exist (`ENOENT`, or `ENOTDIR`
//! when a component on the way is a file). A partial file list is never
//! returned.
//!
//! # What a wildcard finds is read where it was found
//!
//! The part of a pattern before its first wildcard is the operator's own
//! naming: it is resolved as written, symbolic links included, and a pattern
//! with no wildcard names its file the same way. Everything a wildcard finds
//! is *discovered*, and is held to what ingest holds a discovered file to
//! (#341, #248), with no gap between looking and reading:
//!
//! - each directory the walk enters is held open, and everything in it is
//!   listed, looked at and opened relative to that descriptor -- never by a
//!   path resolved again later, so a directory renamed, or replaced by a
//!   link, after the walk entered it changes nothing it reads;
//! - each name is looked at without following a link (`fstatat` with
//!   `AT_SYMLINK_NOFOLLOW`), and then opened with `O_NOFOLLOW` and checked
//!   (`fstat`) to be the very object it looked at: a name swapped for a
//!   link, or for another file or directory, in between is an error;
//! - a link the walk would have to go through -- a matched name it would
//!   read, or a directory it would descend into -- is an error naming it. A
//!   link it would not go through (one to a file, met while looking for
//!   directories) is no concern of the glob's;
//! - a file it finds is read through the descriptor it was opened by, then
//!   and there; a regular file with more than one hard link is refused, as
//!   ingest refuses one (#248).

use butterfly_model::limits::{self, Limits};
use regex::Regex;
use std::ffi::{CStr, CString, OsStr, OsString};
use std::fs::File;
use std::io::ErrorKind;
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// The most directory entries one pattern may visit.
const MAX_ENTRIES: usize = 200_000;

/// One file a glob matched, and what was read from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Relative to the root, written with `/`.
    pub path: String,
    /// Reached through a wildcard rather than named whole by the operator.
    pub discovered: bool,
    /// The device and inode of the object read: one file reached two ways
    /// is read once.
    pub id: (u64, u64),
    /// Its text, or why it could not be read as a record file.
    pub text: Result<String, String>,
}

/// A point in the walk, for a test to act at: the window between a look
/// and an open, and the moment a directory is held. Not for anything else.
#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub enum Moment<'a> {
    /// A discovered name has been looked at and is about to be opened.
    WillOpen(&'a Path),
    /// A discovered directory is held open; nothing in it has been looked
    /// at yet.
    Holding(&'a Path),
}

fn is_wild(component: &str) -> bool {
    component.contains(['*', '?'])
}

/// Is `pattern` a glob this module accepts?
pub fn check(pattern: &str) -> Result<(), String> {
    check_as(pattern, false)
}

/// Is `pattern` one [`matches`] accepts? As [`check`], except that it may end
/// in `**` -- "everything below" -- since it is matched against paths
/// already known rather than walked to find files.
pub fn check_match(pattern: &str) -> Result<(), String> {
    check_as(pattern, true)
}

fn check_as(pattern: &str, trailing_double_star: bool) -> Result<(), String> {
    if pattern.trim().is_empty() {
        return Err("an empty glob".into());
    }
    if pattern.starts_with('/') || Path::new(pattern).is_absolute() {
        return Err(format!("glob {pattern:?} is absolute; write it relative to the directory of butterfly.toml"));
    }
    if pattern.contains('\\') {
        return Err(format!("glob {pattern:?}: write paths with `/`"));
    }
    let mut seen_wild = false;
    for c in pattern.split('/') {
        if c.is_empty() {
            return Err(format!("glob {pattern:?} has an empty path component"));
        }
        if c == "." {
            return Err(format!("glob {pattern:?} has a `.` component; write the path without it"));
        }
        if c == ".." && seen_wild {
            return Err(format!("glob {pattern:?}: `..` may only come before the first wildcard"));
        }
        if c.contains("**") && c != "**" {
            return Err(format!("glob {pattern:?}: `**` must be a whole path component"));
        }
        seen_wild |= is_wild(c);
    }
    if !trailing_double_star && pattern.split('/').next_back() == Some("**") {
        return Err(format!("glob {pattern:?} ends in `**`; name the files, for example `**/*.yaml`"));
    }
    Ok(())
}

/// One component as a regex, unanchored: a `$` or `^` in it is escaped,
/// and stays part of the name.
fn component_body(c: &str) -> String {
    let mut r = String::new();
    for ch in c.chars() {
        match ch {
            '*' => r.push_str("[^/]*"),
            '?' => r.push_str("[^/]"),
            other => r.push_str(&regex::escape(&other.to_string())),
        }
    }
    r
}

fn component_re(c: &str) -> Regex {
    Regex::new(&format!("^{}$", component_body(c))).expect("an escaped component is a valid regex")
}

/// Does `path` (relative, written with `/`) match `pattern`?
///
/// For patterns matched against paths already known -- `[trace] exclude`
/// against the evidence's source files -- rather than walked. Same syntax
/// as the walk: `*` and `?` within a component, `**` for any number of
/// whole components, or at the end for everything below. `pattern` must
/// pass [`check_match`].
pub fn matches(pattern: &str, path: &str) -> bool {
    let parts: Vec<&str> = pattern.split('/').collect();
    let mut r = String::from("^");
    for (i, c) in parts.iter().enumerate() {
        if *c == "**" {
            r.push_str(if i + 1 == parts.len() { ".+" } else { "(?:[^/]+/)*" });
            continue;
        }
        r.push_str(&component_body(c));
        if i + 1 < parts.len() {
            r.push('/');
        }
    }
    r.push('$');
    Regex::new(&r).is_ok_and(|re| re.is_match(path))
}

/// Nothing is there: the one failure that is an empty match.
fn missing(e: &std::io::Error) -> bool {
    matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

/// The files `pattern` matches under `root`, each read, sorted by path.
///
/// `Err` when the walk could not see everything it had to; see the module
/// documentation. A partial list is never returned.
pub fn expand(root: &Path, pattern: &str, limits: &Limits) -> Result<Vec<Found>, String> {
    expand_observed(root, pattern, limits, &mut |_| {})
}

/// [`expand`], calling `observe` at each [`Moment`] of the walk.
#[doc(hidden)]
pub fn expand_observed(root: &Path, pattern: &str, limits: &Limits, observe: &mut dyn FnMut(Moment<'_>)) -> Result<Vec<Found>, String> {
    check(pattern)?;
    let parts: Vec<&str> = pattern.split('/').collect();
    let Some(first_wild) = parts.iter().position(|c| is_wild(c)) else {
        return named(root, pattern, limits);
    };
    let base_rel: Vec<&str> = parts[..first_wild].to_vec();
    let base_path = base_rel.iter().fold(root.to_path_buf(), |acc, c| acc.join(c));
    // the operator's own naming: resolved as written, links included
    let base = match std::fs::OpenOptions::new().read(true).custom_flags(libc::O_DIRECTORY | libc::O_CLOEXEC).open(&base_path) {
        Ok(fd) => Dir { fd, path: base_path },
        Err(e) if missing(&e) => return Ok(Vec::new()),
        Err(e) => return Err(format!("glob {pattern:?}: cannot read directory {}: {e}", base_path.display())),
    };
    let rest: Vec<&str> = parts[first_wild..].to_vec();
    let mut w = Walk { pattern, limits, observe, out: Vec::new(), visited: 0 };
    w.walk(&base, &base_rel.join("/"), &rest)?;
    let mut out = w.out;
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out.dedup_by(|a, b| a.path == b.path);
    Ok(out)
}

/// A pattern with no wildcard: the operator's file, resolved as written.
fn named(root: &Path, pattern: &str, limits: &Limits) -> Result<Vec<Found>, String> {
    let p = root.join(pattern);
    // O_NONBLOCK: a fifo at the name cannot hang the open
    let file = match std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC).open(&p) {
        Ok(f) => f,
        Err(e) if missing(&e) => return Ok(Vec::new()),
        Err(e) => return Err(format!("glob {pattern:?}: cannot read {}: {e}", p.display())),
    };
    let meta = file.metadata().map_err(|e| format!("glob {pattern:?}: cannot read {}: {e}", p.display()))?;
    if meta.is_dir() {
        // a directory is not a file: it matched no file
        return Ok(Vec::new());
    }
    if !meta.is_file() {
        return Err(format!("glob {pattern:?}: {} is not a regular file", p.display()));
    }
    let text = limits::read_bounded_string_from(file, &p, limits::Kind::Auxiliary, limits);
    Ok(vec![Found { path: pattern.to_string(), discovered: false, id: (meta.dev(), meta.ino()), text }])
}

/// A directory held open. `path` is for messages only: nothing is ever
/// looked up through it.
struct Dir {
    fd: File,
    path: PathBuf,
}

/// What a name in a held directory is, asked without following a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum What {
    File,
    Dir,
    Link,
    /// A fifo, socket or device: nothing a record can be read from.
    Other,
}

/// A name looked at: what it is, and which object it is.
#[derive(Debug, Clone, Copy)]
struct Look {
    what: What,
    id: (u64, u64),
}

fn kind_of(mode: libc::mode_t) -> What {
    match mode & libc::S_IFMT {
        libc::S_IFLNK => What::Link,
        libc::S_IFDIR => What::Dir,
        libc::S_IFREG => What::File,
        _ => What::Other,
    }
}

fn cstr(name: &OsStr) -> Result<CString, String> {
    CString::new(name.as_bytes()).map_err(|_| format!("{name:?} has a NUL byte in it"))
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn clear_errno() {
    unsafe { *libc::__errno_location() = 0 }
}
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd", target_os = "dragonfly"))]
fn clear_errno() {
    unsafe { *libc::__error() = 0 }
}
#[cfg(any(target_os = "netbsd", target_os = "openbsd"))]
fn clear_errno() {
    unsafe { *libc::__errno() = 0 }
}

struct Walk<'a, 'o> {
    pattern: &'a str,
    limits: &'a Limits,
    observe: &'o mut dyn FnMut(Moment<'_>),
    out: Vec<Found>,
    visited: usize,
}

impl Walk<'_, '_> {
    fn walk(&mut self, dir: &Dir, rel: &str, rest: &[&str]) -> Result<(), String> {
        let Some((head, tail)) = rest.split_first() else { return Ok(()) };
        let join = |name: &str| if rel.is_empty() { name.to_string() } else { format!("{rel}/{name}") };
        if *head == "**" {
            // zero components
            self.walk(dir, rel, tail)?;
            // one or more: every subdirectory, keeping `**` in front
            for name in self.names(dir)? {
                let Some(look) = self.look(dir, &name)? else { continue };
                match look.what {
                    What::Dir => {
                        if let Some(sub) = self.enter(dir, &name, look)? {
                            self.walk(&sub, &join(&utf8(&dir.path, &name, self.pattern)?), rest)?;
                        }
                    }
                    What::Link => self.refuse_if_dir(dir, &name)?,
                    What::File | What::Other => {}
                }
            }
            return Ok(());
        }
        if !is_wild(head) {
            let name = OsStr::new(head);
            return match self.look(dir, name)? {
                Some(look) => self.visit(dir, name, join(head), look, tail),
                None => Ok(()),
            };
        }
        let re = component_re(head);
        for name in self.names(dir)? {
            let s = utf8(&dir.path, &name, self.pattern)?;
            if !re.is_match(&s) {
                continue;
            }
            if let Some(look) = self.look(dir, &name)? {
                self.visit(dir, &name, join(&s), look, tail)?;
            }
        }
        Ok(())
    }

    /// A name the pattern matched so far, with `tail` still to match below.
    fn visit(&mut self, dir: &Dir, name: &OsStr, rel: String, look: Look, tail: &[&str]) -> Result<(), String> {
        let pattern = self.pattern;
        let path = dir.path.join(name);
        if tail.is_empty() {
            return match look.what {
                What::File => {
                    if let Some(found) = self.read(dir, name, rel, look)? {
                        self.out.push(found);
                    }
                    Ok(())
                }
                // a directory is not a file
                What::Dir => Ok(()),
                What::Link => Err(format!(
                    "glob {pattern:?}: {} is a symbolic link; a file a glob finds is read only as the file at that name, never through a link. Name the file it points to instead",
                    path.display()
                )),
                What::Other => Err(format!("glob {pattern:?}: {} is not a regular file", path.display())),
            };
        }
        match look.what {
            What::Dir => match self.enter(dir, name, look)? {
                Some(sub) => self.walk(&sub, &rel, tail),
                None => Ok(()),
            },
            What::Link => self.refuse_if_dir(dir, name),
            // nothing lies below a file: the rest of the path does not exist
            What::File | What::Other => Ok(()),
        }
    }

    /// Open `name` in `dir` with `flags` (always `O_NOFOLLOW`), and check it
    /// is the object `look` saw. `None` when it is gone: removed since, so
    /// there is nothing to read.
    fn open(&mut self, dir: &Dir, name: &OsStr, look: Look, flags: libc::c_int) -> Result<Option<File>, String> {
        let pattern = self.pattern;
        let path = dir.path.join(name);
        (self.observe)(Moment::WillOpen(&path));
        let c = cstr(name)?;
        let fd = unsafe { libc::openat(dir.fd.as_raw_fd(), c.as_ptr(), flags | libc::O_NOFOLLOW | libc::O_CLOEXEC) };
        if fd < 0 {
            let e = std::io::Error::last_os_error();
            return match e.raw_os_error() {
                Some(libc::ENOENT) => Ok(None),
                // a link where a file or a directory was a moment ago (Linux
                // says ENOTDIR for a link opened O_DIRECTORY, both say ELOOP)
                Some(libc::ELOOP) | Some(libc::ENOTDIR) => {
                    Err(format!("glob {pattern:?}: {} changed while the glob was reading it: it is no longer what was looked at ({e})", path.display()))
                }
                _ => Err(format!("glob {pattern:?}: cannot read {} {}: {e}", if flags & libc::O_DIRECTORY != 0 { "directory" } else { "file" }, path.display())),
            };
        }
        let file = unsafe { File::from_raw_fd(fd) };
        let meta = file.metadata().map_err(|e| format!("glob {pattern:?}: cannot read {}: {e}", path.display()))?;
        if (meta.dev(), meta.ino()) != look.id {
            return Err(format!("glob {pattern:?}: {} changed while the glob was reading it: another object now has that name", path.display()));
        }
        Ok(Some(file))
    }

    /// Hold the directory `name` in `dir` open, for everything below it.
    fn enter(&mut self, dir: &Dir, name: &OsStr, look: Look) -> Result<Option<Dir>, String> {
        let Some(fd) = self.open(dir, name, look, libc::O_RDONLY | libc::O_DIRECTORY)? else { return Ok(None) };
        let d = Dir { fd, path: dir.path.join(name) };
        (self.observe)(Moment::Holding(&d.path));
        Ok(Some(d))
    }

    /// Read the file `name` in `dir`, through the descriptor it is opened by.
    fn read(&mut self, dir: &Dir, name: &OsStr, rel: String, look: Look) -> Result<Option<Found>, String> {
        let path = dir.path.join(name);
        // O_NONBLOCK: what was a file when looked at cannot hang the open
        let Some(file) = self.open(dir, name, look, libc::O_RDONLY | libc::O_NONBLOCK)? else { return Ok(None) };
        let meta = file.metadata().map_err(|e| format!("glob {:?}: cannot read {}: {e}", self.pattern, path.display()))?;
        let text = if meta.nlink() > 1 {
            Err(format!("{}: not read: it has {} hard links ({})", path.display(), meta.nlink(), butterfly_ingest::fsauth::LINKED_REASON))
        } else {
            limits::read_bounded_string_from(file, &path, limits::Kind::Auxiliary, self.limits)
        };
        Ok(Some(Found { path: rel, discovered: true, id: look.id, text }))
    }

    /// What `name` in `dir` is, without following a link. `None` when it
    /// does not exist.
    fn look(&mut self, dir: &Dir, name: &OsStr) -> Result<Option<Look>, String> {
        let c = cstr(name)?;
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        if unsafe { libc::fstatat(dir.fd.as_raw_fd(), c.as_ptr(), &mut st, libc::AT_SYMLINK_NOFOLLOW) } == 0 {
            return Ok(Some(Look { what: kind_of(st.st_mode), id: (st.st_dev as u64, st.st_ino as u64) }));
        }
        let e = std::io::Error::last_os_error();
        if missing(&e) {
            return Ok(None);
        }
        Err(format!("glob {:?}: cannot read {}: {e}", self.pattern, dir.path.join(name).display()))
    }

    /// A link met where the walk would descend: an error if it leads to a
    /// directory, since the walk would have had to go through it.
    fn refuse_if_dir(&mut self, dir: &Dir, name: &OsStr) -> Result<(), String> {
        let pattern = self.pattern;
        let path = dir.path.join(name);
        let c = cstr(name)?;
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        if unsafe { libc::fstatat(dir.fd.as_raw_fd(), c.as_ptr(), &mut st, 0) } == 0 {
            return if kind_of(st.st_mode) == What::Dir {
                Err(format!(
                    "glob {pattern:?}: {} is a symbolic link to a directory; a glob does not walk through links. Name that directory in [trace.files] instead",
                    path.display()
                ))
            } else {
                Ok(())
            };
        }
        let e = std::io::Error::last_os_error();
        // a dangling link leads nowhere to descend into
        if missing(&e) || e.raw_os_error() == Some(libc::ELOOP) {
            return Ok(());
        }
        Err(format!("glob {pattern:?}: cannot read where the link {} leads: {e}", path.display()))
    }

    /// The names in the held directory `dir`, sorted, without `.` and `..`.
    fn names(&mut self, dir: &Dir) -> Result<Vec<OsString>, String> {
        let pattern = self.pattern;
        let err = |e: std::io::Error| format!("glob {pattern:?}: cannot read directory {}: {e}", dir.path.display());
        // fdopendir takes its descriptor over, so it is given a copy
        let fd = unsafe { libc::fcntl(dir.fd.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 0) };
        if fd < 0 {
            return Err(err(std::io::Error::last_os_error()));
        }
        let d = unsafe { libc::fdopendir(fd) };
        if d.is_null() {
            let e = std::io::Error::last_os_error();
            unsafe { libc::close(fd) };
            return Err(err(e));
        }
        // a copy shares the original's offset: start from the top
        unsafe { libc::rewinddir(d) };
        let mut out = Vec::new();
        let result = loop {
            // readdir says "no more" and "failed" the same way, with NULL;
            // only errno tells them apart, so it is cleared first
            clear_errno();
            let ent = unsafe { libc::readdir(d) };
            if ent.is_null() {
                let e = std::io::Error::last_os_error();
                break if e.raw_os_error().unwrap_or(0) == 0 { Ok(()) } else { Err(err(e)) };
            }
            let name = unsafe { CStr::from_ptr((*ent).d_name.as_ptr()) };
            if name.to_bytes() == b"." || name.to_bytes() == b".." {
                continue;
            }
            self.visited += 1;
            if self.visited > MAX_ENTRIES {
                break Err(format!("glob {pattern:?} visited more than {MAX_ENTRIES} directory entries; narrow it"));
            }
            out.push(OsStr::from_bytes(name.to_bytes()).to_os_string());
        };
        unsafe { libc::closedir(d) };
        result?;
        out.sort();
        Ok(out)
    }
}

fn utf8(dir: &Path, name: &OsStr, pattern: &str) -> Result<String, String> {
    name.to_str().map(str::to_string).ok_or_else(|| format!("glob {pattern:?}: {} is not a UTF-8 name", dir.join(name).display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> PathBuf {
        let d = butterfly_testsupport::scratch_dir("trace-glob");
        for f in ["a.yaml", "b.yml", "reqs/x.yaml", "reqs/deep/y.yaml", "reqs/deep/z.txt", "other/w.yaml"] {
            let p = d.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, format!("# {f}\n")).unwrap();
        }
        d
    }

    fn ex(d: &Path, pattern: &str) -> Result<Vec<Found>, String> {
        expand(d, pattern, &Limits::default())
    }

    fn paths(r: Result<Vec<Found>, String>) -> Vec<String> {
        r.unwrap().into_iter().map(|f| f.path).collect()
    }

    #[test]
    fn star_stays_within_a_component_and_double_star_crosses() {
        let d = tree();
        assert_eq!(paths(ex(&d, "*.yaml")), vec!["a.yaml"]);
        assert_eq!(paths(ex(&d, "reqs/*.yaml")), vec!["reqs/x.yaml"]);
        assert_eq!(paths(ex(&d, "reqs/**/*.yaml")), vec!["reqs/deep/y.yaml", "reqs/x.yaml"]);
        assert_eq!(paths(ex(&d, "**/*.yaml")), vec!["a.yaml", "other/w.yaml", "reqs/deep/y.yaml", "reqs/x.yaml"]);
        assert_eq!(paths(ex(&d, "?.yml")), vec!["b.yml"]);
        assert_eq!(paths(ex(&d, "*/deep/y.yaml")), vec!["reqs/deep/y.yaml"]);
    }

    #[test]
    fn each_file_found_is_read_and_identified() {
        let d = tree();
        let f = ex(&d, "reqs/**/*.yaml").unwrap();
        assert_eq!(f[0].text.as_deref(), Ok("# reqs/deep/y.yaml\n"));
        assert_eq!(f[1].text.as_deref(), Ok("# reqs/x.yaml\n"));
        let m = std::fs::metadata(d.join("reqs/x.yaml")).unwrap();
        assert_eq!(f[1].id, (m.dev(), m.ino()));
    }

    #[test]
    fn what_a_wildcard_finds_is_discovered_and_a_whole_name_is_not() {
        let d = tree();
        let named = ex(&d, "a.yaml").unwrap();
        assert_eq!((named[0].path.as_str(), named[0].discovered), ("a.yaml", false));
        let found = ex(&d, "reqs/*.yaml").unwrap();
        assert_eq!((found[0].path.as_str(), found[0].discovered), ("reqs/x.yaml", true));
    }

    #[test]
    fn only_a_missing_path_is_an_empty_match() {
        let d = tree();
        assert!(paths(ex(&d, "missing.yaml")).is_empty());
        assert!(paths(ex(&d, "reqs")).is_empty(), "a directory is not a file");
        assert!(paths(ex(&d, "nowhere/*.yaml")).is_empty());
        assert!(paths(ex(&d, "a.yaml/*.yaml")).is_empty(), "below a file nothing exists");
        assert!(paths(ex(&d, "*/missing/x.yaml")).is_empty());
        assert!(paths(ex(&d, "*/nothing.yaml")).is_empty());
    }

    #[test]
    fn a_pattern_matches_a_known_path_as_the_walk_would() {
        assert!(matches("src/tests.c", "src/tests.c"));
        assert!(!matches("src/tests.c", "lib/src/tests.c"));
        assert!(matches("tests/**/*.c", "tests/a.c"));
        assert!(matches("tests/**/*.c", "tests/x/y/a.c"));
        assert!(!matches("tests/**/*.c", "src/tests/a.c"));
        assert!(matches("**/test_*.c", "a/b/test_x.c"));
        assert!(matches("**/test_*.c", "test_x.c"));
        assert!(!matches("*.c", "a/b.c"), "* stays within a component");
        assert!(matches("src/?.c", "src/a.c"));
        // a trailing ** is everything below, and only below
        assert!(check("tests/**").is_err() && check_match("tests/**").is_ok());
        assert!(matches("tests/**", "tests/t.c"));
        assert!(matches("tests/**", "tests/a/b.c"));
        assert!(!matches("tests/**", "tests"));
        assert!(!matches("tests/**", "src/tests/t.c"));
        // a `$` or `^` is part of a name, wherever it stands in it
        assert!(matches("dir$/**", "dir$/a.c") && !matches("dir$/**", "dir/a.c"));
        assert!(matches("^a/b$.c", "^a/b$.c") && !matches("^a/b$.c", "a/b.c"));
    }

    #[test]
    fn malformed_globs_are_refused() {
        for g in ["", "/abs/*.yaml", "a/**", "a/**b/c", "*/../x", "a//b", "a\\b", "./a.yaml", "r/./x.yaml"] {
            assert!(check(g).is_err(), "{g:?} should be refused");
        }
        assert!(check("../sibling/*.yaml").is_ok());
    }

    #[test]
    fn a_link_the_walk_would_go_through_is_an_error_naming_it() {
        use std::os::unix::fs::symlink;
        // a linked directory under **
        let d = tree();
        symlink(d.join("reqs"), d.join("link")).unwrap();
        let e = ex(&d, "**/*.yaml").unwrap_err();
        assert!(e.contains("link") && e.contains("symbolic link to a directory"), "{e}");
        // a linked directory a wildcard matches, with more pattern below it
        let e = ex(&d, "*/x.yaml").unwrap_err();
        assert!(e.contains("symbolic link to a directory"), "{e}");
        // a linked file a wildcard matches
        let d = tree();
        symlink(d.join("a.yaml"), d.join("reqs/l.yaml")).unwrap();
        let e = ex(&d, "reqs/*.yaml").unwrap_err();
        assert!(e.contains("l.yaml") && e.contains("is a symbolic link"), "{e}");
        // a linked file under a literal name after a wildcard
        let e = ex(&d, "*/l.yaml").unwrap_err();
        assert!(e.contains("is a symbolic link"), "{e}");
    }

    #[test]
    fn a_link_the_walk_would_not_go_through_is_not_its_concern() {
        use std::os::unix::fs::symlink;
        let d = tree();
        // a link to a file, met while looking for directories, matching nothing
        symlink(d.join("a.yaml"), d.join("reqs/notes.txt")).unwrap();
        symlink(d.join("nowhere"), d.join("reqs/dangling")).unwrap();
        symlink("loop", d.join("reqs/loop")).unwrap();
        assert_eq!(paths(ex(&d, "reqs/**/*.yaml")), vec!["reqs/deep/y.yaml", "reqs/x.yaml"]);
        // and a whole name the operator wrote is followed, as ingest does (#341)
        symlink(d.join("a.yaml"), d.join("named.yaml")).unwrap();
        let named = ex(&d, "named.yaml").unwrap();
        assert_eq!((named[0].path.as_str(), named[0].discovered, named[0].text.as_deref()), ("named.yaml", false, Ok("# a.yaml\n")));
        // so is the part before the first wildcard
        symlink(d.join("reqs"), d.join("via")).unwrap();
        assert_eq!(paths(ex(&d, "via/*.yaml")), vec!["via/x.yaml"]);
    }
}

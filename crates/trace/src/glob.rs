// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The globs of `[trace.files]`, expanded against the configuration's
//! directory.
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
//! when a component on the way is a file).
//!
//! # Links
//!
//! The part of a pattern before its first wildcard is the operator's own
//! naming: it is resolved as written, symbolic links included, and a pattern
//! with no wildcard names its file the same way. Everything a wildcard finds
//! is *discovered*, and is held to what ingest holds a discovered file to
//! (#341): it is read only as the file at that name, never through a link.
//! A link the walk would have to go through -- a matched name it would read,
//! or a directory it would descend into -- is an error naming it, never a
//! silent skip. A link it would not go through (one to a file, met while
//! looking for directories) is no concern of the glob's. The file a glob
//! finds is opened with `O_NOFOLLOW` when it is read (see `records`), so the
//! check and the read cannot be told apart by swapping the name between
//! them.

use regex::Regex;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// The most directory entries one pattern may visit.
const MAX_ENTRIES: usize = 200_000;

/// One file a glob matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Relative to the root, written with `/`.
    pub path: String,
    /// Reached through a wildcard rather than named whole by the operator:
    /// read only as the file at that name, never through a link.
    pub discovered: bool,
}

fn is_wild(component: &str) -> bool {
    component.contains(['*', '?'])
}

/// Is `pattern` a glob this module accepts?
pub fn check(pattern: &str) -> Result<(), String> {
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
    if pattern.split('/').next_back() == Some("**") {
        return Err(format!("glob {pattern:?} ends in `**`; name the files, for example `**/*.yaml`"));
    }
    Ok(())
}

fn component_re(c: &str) -> Regex {
    let mut r = String::from("^");
    for ch in c.chars() {
        match ch {
            '*' => r.push_str("[^/]*"),
            '?' => r.push_str("[^/]"),
            other => r.push_str(&regex::escape(&other.to_string())),
        }
    }
    r.push('$');
    Regex::new(&r).expect("an escaped component is a valid regex")
}

/// Nothing is there: the one failure that is an empty match.
fn missing(e: &std::io::Error) -> bool {
    matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

/// What is at a discovered name, asked without following a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum What {
    File,
    Dir,
    Link,
    /// A fifo, socket or device: nothing a record can be read from.
    Other,
}

fn what_of(t: std::fs::FileType) -> What {
    if t.is_symlink() {
        What::Link
    } else if t.is_dir() {
        What::Dir
    } else if t.is_file() {
        What::File
    } else {
        What::Other
    }
}

/// The files `pattern` matches under `root`, sorted by path.
///
/// `Err` when the walk could not see everything it had to; see the module
/// documentation. A partial list is never returned.
pub fn expand(root: &Path, pattern: &str) -> Result<Vec<Found>, String> {
    check(pattern)?;
    let parts: Vec<&str> = pattern.split('/').collect();
    let Some(first_wild) = parts.iter().position(|c| is_wild(c)) else {
        // named whole by the operator: resolved as written, links included
        let p = root.join(pattern);
        return match std::fs::metadata(&p) {
            Ok(m) if m.is_file() => Ok(vec![Found { path: pattern.to_string(), discovered: false }]),
            // a directory is not a file: it matched no file
            Ok(m) if m.is_dir() => Ok(Vec::new()),
            Ok(_) => Err(format!("glob {pattern:?}: {} is not a regular file", p.display())),
            Err(e) if missing(&e) => Ok(Vec::new()),
            Err(e) => Err(format!("glob {pattern:?}: cannot read {}: {e}", p.display())),
        };
    };
    let base_rel: Vec<&str> = parts[..first_wild].to_vec();
    let base = base_rel.iter().fold(root.to_path_buf(), |acc, c| acc.join(c));
    let rest: Vec<&str> = parts[first_wild..].to_vec();
    let mut w = Walk { pattern, out: Vec::new(), visited: 0 };
    w.walk(&base, &base_rel.join("/"), &rest)?;
    let mut out = w.out;
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out.dedup();
    Ok(out)
}

struct Walk<'a> {
    pattern: &'a str,
    out: Vec<Found>,
    visited: usize,
}

impl Walk<'_> {
    fn walk(&mut self, dir: &Path, rel: &str, rest: &[&str]) -> Result<(), String> {
        let Some((head, tail)) = rest.split_first() else { return Ok(()) };
        let join = |name: &str| if rel.is_empty() { name.to_string() } else { format!("{rel}/{name}") };
        if *head == "**" {
            // zero components
            self.walk(dir, rel, tail)?;
            // one or more: every subdirectory, keeping `**` in front
            for (name, path, what) in self.entries(dir)? {
                match what {
                    What::Dir => self.walk(&path, &join(&name), rest)?,
                    What::Link => self.refuse_if_dir(&path)?,
                    What::File | What::Other => {}
                }
            }
            return Ok(());
        }
        if !is_wild(head) {
            let path = dir.join(head);
            let what = match std::fs::symlink_metadata(&path) {
                Ok(m) => what_of(m.file_type()),
                Err(e) if missing(&e) => return Ok(()),
                Err(e) => return Err(format!("glob {:?}: cannot read {}: {e}", self.pattern, path.display())),
            };
            return self.visit(&path, join(head), what, tail);
        }
        let re = component_re(head);
        for (name, path, what) in self.entries(dir)? {
            if re.is_match(&name) {
                self.visit(&path, join(&name), what, tail)?;
            }
        }
        Ok(())
    }

    /// A discovered name the pattern matched so far, with `tail` still to
    /// match below it.
    fn visit(&mut self, path: &Path, rel: String, what: What, tail: &[&str]) -> Result<(), String> {
        let pattern = self.pattern;
        if tail.is_empty() {
            return match what {
                What::File => {
                    self.out.push(Found { path: rel, discovered: true });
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
        match what {
            What::Dir => self.walk(path, &rel, tail),
            What::Link => self.refuse_if_dir(path),
            // nothing lies below a file: the rest of the path does not exist
            What::File | What::Other => Ok(()),
        }
    }

    /// A link met where the walk would descend: an error if it leads to a
    /// directory, since the walk would have had to go through it.
    fn refuse_if_dir(&self, link: &Path) -> Result<(), String> {
        let pattern = self.pattern;
        match std::fs::metadata(link) {
            Ok(m) if m.is_dir() => Err(format!(
                "glob {pattern:?}: {} is a symbolic link to a directory; a glob does not walk through links. Name that directory in [trace.files] instead",
                link.display()
            )),
            Ok(_) => Ok(()),
            // a dangling link leads nowhere to descend into
            Err(e) if missing(&e) => Ok(()),
            Err(e) => Err(format!("glob {pattern:?}: cannot read where the link {} leads: {e}", link.display())),
        }
    }

    /// The entries of `dir`, sorted: name, path, and what each is, without
    /// following links. A directory that does not exist has none; every
    /// other failure is an error naming the path.
    fn entries(&mut self, dir: &Path) -> Result<Vec<(String, PathBuf, What)>, String> {
        let pattern = self.pattern;
        let rd = match std::fs::read_dir(dir) {
            Ok(rd) => rd,
            Err(e) if missing(&e) => return Ok(Vec::new()),
            Err(e) => return Err(format!("glob {pattern:?}: cannot read directory {}: {e}", dir.display())),
        };
        let mut v = Vec::new();
        for e in rd {
            let e = e.map_err(|err| format!("glob {pattern:?}: cannot read an entry of {}: {err}", dir.display()))?;
            self.visited += 1;
            if self.visited > MAX_ENTRIES {
                return Err(format!("glob {pattern:?} visited more than {MAX_ENTRIES} directory entries; narrow it"));
            }
            let name = e.file_name().to_str().map(str::to_string).ok_or_else(|| format!("glob {pattern:?}: {} is not a UTF-8 name", e.path().display()))?;
            let t = e.file_type().map_err(|err| format!("glob {pattern:?}: cannot read the type of {}: {err}", e.path().display()))?;
            v.push((name, e.path(), what_of(t)));
        }
        v.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> PathBuf {
        let d = butterfly_testsupport::scratch_dir("trace-glob");
        for f in ["a.yaml", "b.yml", "reqs/x.yaml", "reqs/deep/y.yaml", "reqs/deep/z.txt", "other/w.yaml"] {
            let p = d.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        d
    }

    fn paths(r: Result<Vec<Found>, String>) -> Vec<String> {
        r.unwrap().into_iter().map(|f| f.path).collect()
    }

    #[test]
    fn star_stays_within_a_component_and_double_star_crosses() {
        let d = tree();
        assert_eq!(paths(expand(&d, "*.yaml")), vec!["a.yaml"]);
        assert_eq!(paths(expand(&d, "reqs/*.yaml")), vec!["reqs/x.yaml"]);
        assert_eq!(paths(expand(&d, "reqs/**/*.yaml")), vec!["reqs/deep/y.yaml", "reqs/x.yaml"]);
        assert_eq!(paths(expand(&d, "**/*.yaml")), vec!["a.yaml", "other/w.yaml", "reqs/deep/y.yaml", "reqs/x.yaml"]);
        assert_eq!(paths(expand(&d, "?.yml")), vec!["b.yml"]);
        assert_eq!(paths(expand(&d, "*/deep/y.yaml")), vec!["reqs/deep/y.yaml"]);
    }

    #[test]
    fn what_a_wildcard_finds_is_discovered_and_a_whole_name_is_not() {
        let d = tree();
        assert_eq!(expand(&d, "a.yaml").unwrap(), vec![Found { path: "a.yaml".into(), discovered: false }]);
        assert_eq!(expand(&d, "reqs/*.yaml").unwrap(), vec![Found { path: "reqs/x.yaml".into(), discovered: true }]);
    }

    #[test]
    fn only_a_missing_path_is_an_empty_match() {
        let d = tree();
        assert!(paths(expand(&d, "missing.yaml")).is_empty());
        assert!(paths(expand(&d, "reqs")).is_empty(), "a directory is not a file");
        assert!(paths(expand(&d, "nowhere/*.yaml")).is_empty());
        assert!(paths(expand(&d, "a.yaml/*.yaml")).is_empty(), "below a file nothing exists");
        assert!(paths(expand(&d, "*/missing/x.yaml")).is_empty());
        assert!(paths(expand(&d, "*/nothing.yaml")).is_empty());
    }

    #[test]
    fn malformed_globs_are_refused() {
        for g in ["", "/abs/*.yaml", "a/**", "a/**b/c", "*/../x", "a//b", "a\\b", "./a.yaml", "r/./x.yaml"] {
            assert!(check(g).is_err(), "{g:?} should be refused");
        }
        assert!(check("../sibling/*.yaml").is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_the_walk_would_go_through_is_an_error_naming_it() {
        use std::os::unix::fs::symlink;
        // a linked directory under **
        let d = tree();
        symlink(d.join("reqs"), d.join("link")).unwrap();
        let e = expand(&d, "**/*.yaml").unwrap_err();
        assert!(e.contains("link") && e.contains("symbolic link to a directory"), "{e}");
        // a linked directory a wildcard matches, with more pattern below it
        let e = expand(&d, "*/x.yaml").unwrap_err();
        assert!(e.contains("symbolic link to a directory"), "{e}");
        // a linked file a wildcard matches
        let d = tree();
        symlink(d.join("a.yaml"), d.join("reqs/l.yaml")).unwrap();
        let e = expand(&d, "reqs/*.yaml").unwrap_err();
        assert!(e.contains("l.yaml") && e.contains("is a symbolic link"), "{e}");
        // a linked file under a literal name after a wildcard
        let e = expand(&d, "*/l.yaml").unwrap_err();
        assert!(e.contains("is a symbolic link"), "{e}");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_the_walk_would_not_go_through_is_not_its_concern() {
        use std::os::unix::fs::symlink;
        let d = tree();
        // a link to a file, met while looking for directories, matching nothing
        symlink(d.join("a.yaml"), d.join("reqs/notes.txt")).unwrap();
        symlink(d.join("nowhere"), d.join("reqs/dangling")).unwrap();
        assert_eq!(paths(expand(&d, "reqs/**/*.yaml")), vec!["reqs/deep/y.yaml", "reqs/x.yaml"]);
        // and a whole name the operator wrote is followed, as ingest does (#341)
        symlink(d.join("a.yaml"), d.join("named.yaml")).unwrap();
        assert_eq!(expand(&d, "named.yaml").unwrap(), vec![Found { path: "named.yaml".into(), discovered: false }]);
        // so is the part before the first wildcard
        symlink(d.join("reqs"), d.join("via")).unwrap();
        assert_eq!(paths(expand(&d, "via/*.yaml")), vec!["via/x.yaml"]);
    }
}

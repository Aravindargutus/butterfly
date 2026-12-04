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
//! Directories reached through a symbolic link are not walked into: a link
//! to `/` would otherwise make one pattern read the machine. A file named
//! exactly, with no wildcard, is taken as written.

use regex::Regex;
use std::path::{Path, PathBuf};

/// The most directory entries one pattern may visit.
const MAX_ENTRIES: usize = 200_000;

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

/// The files `pattern` matches under `root`, as paths relative to `root`
/// written with `/`, sorted. A pattern without a wildcard matches its file
/// when that is a file (or a link to one).
pub fn expand(root: &Path, pattern: &str) -> Result<Vec<String>, String> {
    check(pattern)?;
    let parts: Vec<&str> = pattern.split('/').collect();
    let first_wild = parts.iter().position(|c| is_wild(c));
    let Some(first_wild) = first_wild else {
        let p = root.join(pattern);
        return Ok(if p.is_file() { vec![pattern.to_string()] } else { Vec::new() });
    };
    let base_rel: Vec<&str> = parts[..first_wild].to_vec();
    let base = base_rel.iter().fold(root.to_path_buf(), |acc, c| acc.join(c));
    let rest: Vec<&str> = parts[first_wild..].to_vec();
    let mut out = Vec::new();
    let mut visited = 0usize;
    walk(&base, &base_rel.join("/"), &rest, &mut out, &mut visited, pattern)?;
    out.sort();
    out.dedup();
    Ok(out)
}

fn walk(dir: &Path, rel: &str, rest: &[&str], out: &mut Vec<String>, visited: &mut usize, pattern: &str) -> Result<(), String> {
    let Some((head, tail)) = rest.split_first() else { return Ok(()) };
    let join = |name: &str| if rel.is_empty() { name.to_string() } else { format!("{rel}/{name}") };
    if *head == "**" {
        // zero components
        walk(dir, rel, tail, out, visited, pattern)?;
        // one or more: every real subdirectory, keeping `**` in front
        for (name, path, is_dir) in entries(dir, visited, pattern)? {
            if is_dir {
                walk(&path, &join(&name), rest, out, visited, pattern)?;
            }
        }
        return Ok(());
    }
    if !is_wild(head) {
        let path = dir.join(head);
        if tail.is_empty() {
            if path.is_file() {
                out.push(join(head));
            }
        } else if is_real_dir(&path) {
            walk(&path, &join(head), tail, out, visited, pattern)?;
        }
        return Ok(());
    }
    let re = component_re(head);
    for (name, path, is_dir) in entries(dir, visited, pattern)? {
        if !re.is_match(&name) {
            continue;
        }
        if tail.is_empty() {
            if path.is_file() {
                out.push(join(&name));
            }
        } else if is_dir {
            walk(&path, &join(&name), tail, out, visited, pattern)?;
        }
    }
    Ok(())
}

fn is_real_dir(p: &Path) -> bool {
    std::fs::symlink_metadata(p).map(|m| m.is_dir()).unwrap_or(false)
}

/// The entries of `dir`: name, path, and whether it is a real directory
/// (a symbolic link to one is not).
///
/// A directory that does not exist has no entries: the glob simply matched
/// nothing there, which `TR-I-09` reports for a required glob. Every other
/// failure -- a directory that cannot be read, an entry whose type cannot
/// be read, a name that is not UTF-8 -- is an error naming the path. Read
/// as "no entries", an unreadable directory would leave a required glob
/// satisfied by its readable siblings and the records below it absent
/// without a word.
fn entries(dir: &Path, visited: &mut usize, pattern: &str) -> Result<Vec<(String, PathBuf, bool)>, String> {
    let rd = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("glob {pattern:?}: cannot read directory {}: {e}", dir.display())),
    };
    let mut v = Vec::new();
    for e in rd {
        let e = e.map_err(|err| format!("glob {pattern:?}: cannot read an entry of {}: {err}", dir.display()))?;
        *visited += 1;
        if *visited > MAX_ENTRIES {
            return Err(format!("glob {pattern:?} visited more than {MAX_ENTRIES} directory entries; narrow it"));
        }
        let name = e.file_name().to_str().map(str::to_string).ok_or_else(|| format!("glob {pattern:?}: {} is not a UTF-8 name", e.path().display()))?;
        let is_dir = e.file_type().map_err(|err| format!("glob {pattern:?}: cannot read the type of {}: {err}", e.path().display()))?.is_dir();
        v.push((name, e.path(), is_dir));
    }
    v.sort();
    Ok(v)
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

    #[test]
    fn star_stays_within_a_component_and_double_star_crosses() {
        let d = tree();
        assert_eq!(expand(&d, "*.yaml").unwrap(), vec!["a.yaml"]);
        assert_eq!(expand(&d, "reqs/*.yaml").unwrap(), vec!["reqs/x.yaml"]);
        assert_eq!(expand(&d, "reqs/**/*.yaml").unwrap(), vec!["reqs/deep/y.yaml", "reqs/x.yaml"]);
        assert_eq!(expand(&d, "**/*.yaml").unwrap(), vec!["a.yaml", "other/w.yaml", "reqs/deep/y.yaml", "reqs/x.yaml"]);
        assert_eq!(expand(&d, "?.yml").unwrap(), vec!["b.yml"]);
    }

    #[test]
    fn a_plain_path_matches_only_an_existing_file() {
        let d = tree();
        assert_eq!(expand(&d, "a.yaml").unwrap(), vec!["a.yaml"]);
        assert!(expand(&d, "missing.yaml").unwrap().is_empty());
        assert!(expand(&d, "reqs").unwrap().is_empty(), "a directory is not a file");
        assert!(expand(&d, "nowhere/*.yaml").unwrap().is_empty());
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
    fn symlinked_directories_are_not_walked() {
        let d = tree();
        std::os::unix::fs::symlink(d.join("reqs"), d.join("link")).unwrap();
        let got = expand(&d, "**/*.yaml").unwrap();
        assert!(!got.iter().any(|p| p.starts_with("link/")), "{got:?}");
    }
}

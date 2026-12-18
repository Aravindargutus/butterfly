// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! BF-TRACE-027. Inspect only the configured script on the local filesystem.
//! A name from a run is historical evidence, never a path to open here.

use std::path::{Component, Path};

/// What can corroborate the version Monarch was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Proof {
    Ordinary,
    NeedObservation,
    // A canonical artifact name loses the link spelling at collection.
    Linked,
    Unavailable(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Location {
    pub absolute: Option<String>,
    pub suffix: Option<String>,
    pub proof: Proof,
}

impl Location {
    pub(crate) fn inspect(root: &Path, script: &str) -> Self {
        let mut here = Self { absolute: None, suffix: None, proof: Proof::Unavailable("the script's canonical identity is unavailable") };
        let Ok(target) = root.join(script).canonicalize() else { return here };
        let Some(name) = target.to_str() else { return here };
        here.absolute = Some(name.to_owned());
        let Ok(root) = root.canonicalize() else { return here };
        let Ok(relative) = target.strip_prefix(&root) else {
            here.proof = Proof::Unavailable("the script resolves outside the configuration directory");
            return here;
        };
        here.suffix = relative.to_str().map(str::to_owned);
        here.proof = proof(&root, Path::new(script), relative).unwrap_or(here.proof);
        here
    }
}

fn proof(root: &Path, declared: &Path, physical: &Path) -> Option<Proof> {
    // Comparing the two final strings alone loses a link that comes back
    // to the same location. Do not count aliases of the config root.
    let mut path = root.to_owned();
    let mut linked = false;
    // Path components already discard interior dots and repeated
    // separators. Ignore a leading CurDir too, without resolving parents
    // or hiding a symlink, an alias or a case difference.
    let mut restricted = !declared.components().filter(|c| *c != Component::CurDir).eq(physical.components());
    for part in declared.components() {
        match part {
            Component::CurDir => continue,
            Component::Normal(name) => {
                path.push(name);
                linked |= path.symlink_metadata().ok()?.is_symlink();
                restricted |= !portable(name.to_str()?);
            }
            _ => return Some(Proof::Unavailable("the script path traverses a parent directory")),
        }
    }
    let meta = path.metadata().ok()?;
    if !meta.is_file() {
        return Some(Proof::Unavailable("the script is not a regular file"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 {
            return Some(Proof::Unavailable("the script does not have a unique hard link"));
        }
    }
    if !cfg!(any(target_os = "macos", target_os = "linux")) {
        return Some(Proof::Unavailable("the script's local filesystem identity is unsupported"));
    }
    Some(if linked {
        Proof::Linked
    } else if restricted {
        Proof::NeedObservation
    } else {
        Proof::Ordinary
    })
}

fn portable(name: &str) -> bool {
    !name.ends_with([' ', '.']) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b" ._-".contains(&b)) && !device(name)
}

fn device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "AUX" | "NUL" | "PRN") || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && matches!(stem.as_bytes()[3], b'1'..=b'9'))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Read {
    Script,
    MayBe,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Spelling {
    Posix,
    Mac,
    Ios,
    Windows,
    Unknown,
}

impl Spelling {
    pub(crate) fn of(host: Option<&str>) -> Self {
        match host {
            Some("linux") => Self::Posix,
            Some("macos") => Self::Mac,
            Some("ios") => Self::Ios,
            Some("windows") => Self::Windows,
            _ => Self::Unknown,
        }
    }

    pub(crate) fn local(self) -> bool {
        self == Self::of(Some(std::env::consts::OS)) && matches!(self, Self::Posix | Self::Mac)
    }

    fn components(self, path: &str) -> Vec<&str> {
        path.split(|c| c == '/' || (self == Self::Windows && c == '\\')).filter(|p| !p.is_empty() && *p != ".").collect()
    }

    fn possible(self, a: &str, b: &str) -> bool {
        if a == b || self == Self::Posix {
            return a == b;
        }
        // Neither lowercase nor Unicode normalization alone models a volume.
        // A different aligned ASCII component can still rule out this path.
        if !a.is_ascii() || !b.is_ascii() || a.eq_ignore_ascii_case(b) {
            return true;
        }
        if self != Self::Windows {
            return false;
        }
        // NTFS's unnamed stream (file::$DATA) is the file itself. Do not
        // prove identity from stream syntax, or use it to rule a file out.
        // The drive prefix has already been consumed by interpret().
        fn base(name: &str) -> &str {
            name.split_once(':').map_or(name, |(file, _)| file).trim_end_matches(['.', ' '])
        }
        let a = base(a);
        a.eq_ignore_ascii_case(base(b)) || short_alias(a) || device(a)
    }
}

fn short_alias(name: &str) -> bool {
    name.split('.').next().and_then(|s| s.rsplit_once('~')).is_some_and(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Keep both suffixes. Monarch may have recorded the target of a link in
/// another checkout, even when the configured filename was quite different.
pub(crate) struct Names<'a> {
    declared: Vec<&'a str>,
    physical: Option<Vec<&'a str>>,
    absolute: Option<&'a str>,
}

impl<'a> Names<'a> {
    pub(crate) fn new(declared: &'a str, location: &'a Location) -> Self {
        let local = if cfg!(windows) { Spelling::Windows } else { Spelling::Posix };
        Self { declared: local.components(declared), physical: location.suffix.as_deref().map(|s| local.components(s)), absolute: location.absolute.as_deref() }
    }

    pub(crate) fn classify(&self, path: &str, host: Spelling) -> Read {
        if self.absolute == Some(path) {
            return Read::Script;
        }
        if host == Spelling::Unknown {
            let one = self.interpret(path, Spelling::Posix);
            return if [Spelling::Mac, Spelling::Windows].into_iter().all(|h| self.interpret(path, h) == one) { one } else { Read::MayBe };
        }
        self.interpret(path, host)
    }

    fn interpret(&self, path: &str, host: Spelling) -> Read {
        let windows = host == Spelling::Windows;
        let drive = windows && path.as_bytes().get(1) == Some(&b':') && path.as_bytes()[0].is_ascii_alphabetic();
        let rooted = drive || path.starts_with('/') || (windows && path.starts_with('\\'));
        let read = host.components(if drive { &path[2..] } else { path });
        if read.is_empty() {
            return Read::Other;
        }
        if !rooted && !read.contains(&"..") && read == self.declared {
            return Read::Script;
        }

        // A traversal through an unknown directory might cross a link.
        // Only the tail after the last parent is dependable for exclusion.
        let uncertain = read.iter().rposition(|s| *s == "..");
        let tail = uncertain.map_or(read.as_slice(), |i| &read[i + 1..]);
        let fits = |suffix: &[&str]| {
            let suffix = suffix.rsplit(|s| *s == "..").next().unwrap_or_default();
            !suffix.is_empty()
                && !tail.is_empty()
                && (uncertain.is_some() || tail.len() >= suffix.len())
                && tail.iter().rev().zip(suffix.iter().rev()).all(|(a, b)| host.possible(a, b))
        };
        if fits(&self.declared) || self.physical.as_deref().is_some_and(fits) {
            Read::MayBe
        } else {
            Read::Other
        }
    }
}

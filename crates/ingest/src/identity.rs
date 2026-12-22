// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Whether each source a measurement is credited to is the source the image
//! was compiled from (review of d099efa, P1-A).
//!
//! A clean checkout says the files are their commit's; it does not say the
//! executable was built from that commit. An executable left from an
//! earlier commit, collected again after the sources changed and were
//! committed, would lay its counts over lines it was never compiled from.
//! What the build itself recorded of each file settles it: the MD5 that a
//! DWARF 5 line table carries for every file it names (clang writes one by
//! default). A source is proven only when the line tables name it, every
//! entry naming it carries an MD5, they agree, and it is the MD5 of the
//! bytes read now. A unit missing from the debug information, a table
//! without checksums (DWARF 4), or two checksums for one name prove
//! nothing, and say so.

use crate::objectcode::{normalize, NameMd5};
use std::collections::BTreeMap;
use std::path::Path;

fn md5(bytes: &[u8]) -> [u8; 16] {
    use md5::Digest;
    md5::Md5::digest(bytes).into()
}

/// Why a source no line of the debug information belongs to is unproven:
/// no instruction is mapped to it, so none is mapped to a wrong line of it.
pub const NOT_NAMED: &str = "the debug information names no unit compiled from it";

/// Why each of `sources` -- a name as the coverage gives it, and its bytes
/// as read now -- is not proven to be what the image was compiled from,
/// by the line tables' `tables`. Empty when every one is.
pub fn unproven(sources: &[(&str, &[u8])], tables: &BTreeMap<String, NameMd5>) -> Vec<String> {
    let mut why = Vec::new();
    // a name that reaches the same file another way (`/tmp` and
    // `/private/tmp`) is found by the file it resolves to; resolved once,
    // and only when some name is not found as the tables give it
    let mut resolved: Option<BTreeMap<std::path::PathBuf, &NameMd5>> = None;
    for (name, bytes) in sources {
        let direct = tables.get(&normalize(Path::new(name)));
        let r = direct.or_else(|| {
            let real = std::fs::canonicalize(name).ok()?;
            let all = resolved.get_or_insert_with(|| tables.iter().filter_map(|(k, v)| Some((std::fs::canonicalize(k).ok()?, v))).collect());
            all.get(&real).copied()
        });
        let Some(r) = r else {
            why.push(format!("{name}: {NOT_NAMED}"));
            continue;
        };
        if r.md5.is_empty() {
            why.push(format!("{name}: the debug information records no checksum of it, so the source is not shown to be the one compiled (DWARF 5 records one: build with -gdwarf-5; Clang can leave it out of a whole unit when one file it reads has none, as was seen with C++ standard library headers)"));
        } else if r.md5.len() > 1 {
            why.push(format!("{name}: the debug information records more than one checksum for it"));
        } else if r.without {
            why.push(format!("{name}: a unit of the debug information names it without a checksum"));
        } else if r.md5.first() != Some(&md5(bytes)) {
            why.push(format!("{name}: it is not the file the executable was compiled from (its MD5 is not the one the debug information records)"));
        }
    }
    why
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tables(entries: &[(&str, &[[u8; 16]], bool)]) -> BTreeMap<String, NameMd5> {
        entries.iter().map(|(n, m, without)| (n.to_string(), NameMd5 { md5: m.iter().copied().collect(), without: *without })).collect()
    }

    #[test]
    fn only_a_named_file_with_one_matching_checksum_is_proven() {
        let (a, b) = (b"int a;\n".as_slice(), b"int b;\n".as_slice());
        let t = tables(&[("/p/a.c", &[md5(a)], false), ("/p/b.c", &[], true), ("/p/c.c", &[md5(a), md5(b)], false), ("/p/d.c", &[md5(a)], true)]);
        assert!(unproven(&[("/p/a.c", a), ("/p/./x/../a.c", a)], &t).is_empty(), "named and matching, by its normalised name too");
        let why = |n: &str, bytes: &[u8]| unproven(&[(n, bytes)], &t).join("");
        assert!(why("/p/a.c", b).contains("not the file the executable was compiled from"));
        assert!(why("/p/b.c", b).contains("records no checksum"));
        assert!(why("/p/c.c", a).contains("more than one checksum"));
        assert!(why("/p/d.c", a).contains("without a checksum"));
        assert!(why("/p/e.c", a).contains("names no unit compiled from it"));
    }
}

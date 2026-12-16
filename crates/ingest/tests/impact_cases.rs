// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Change impact, phase 3: the re-verification ruleset. Pure -- no git --
//! so every case is a hand-built evidence with a hand-built change history.
//!
//! These encode the *intended* behaviour. A failing test here is a finding
//! about the implementation, not about the test.

mod common;

use butterfly_ingest::impact::{self, Level};
use butterfly_model::*;
use std::collections::BTreeMap;

// ---------------------------------------------------------------- helpers

/// `(subject, tickets, functions touched)` per commit; `bounded` = a --since
/// was given, so "changed" means "changed since the certified baseline".
fn changes(commits: &[(&str, &[&str], &[usize])], bounded: bool) -> Changes {
    let mut tickets: Vec<Ticket> = Vec::new();
    let mut out: Vec<Commit> = Vec::new();
    for (i, (subj, tks, fns)) in commits.iter().enumerate() {
        let mut tix = Vec::new();
        for t in tks.iter() {
            let ti = match tickets.iter().position(|x| x.id == *t) {
                Some(p) => p,
                None => {
                    tickets.push(Ticket { id: t.to_string(), ..Default::default() });
                    tickets.len() - 1
                }
            };
            tickets[ti].commits.push(i);
            for f in fns.iter() {
                if !tickets[ti].functions.contains(f) {
                    tickets[ti].functions.push(*f);
                }
            }
            tix.push(ti);
        }
        out.push(Commit {
            sha: format!("{i:040x}"),
            short: format!("{i:012x}"),
            author: "t".into(),
            date: "2026-01-01T00:00:00+00:00".into(),
            date_unix: 1000 + i as u64,
            subject: subj.to_string(),
            tickets: tix,
            functions: fns.to_vec(),
            files: vec![],
        });
    }
    for t in tickets.iter_mut() {
        t.functions.sort_unstable();
    }
    let unticketed = out.iter().enumerate().filter(|(_, c)| c.tickets.is_empty()).map(|(i, _)| i).collect();
    Changes {
        repo: "/r".into(),
        head: "h".repeat(40),
        since: bounded.then(|| "v1".to_string()),
        since_sha: bounded.then(|| "s".repeat(40)),
        created_unix: 1,
        patterns: vec![],
        commits: out,
        tickets,
        unticketed,
        files: vec![],
        caveats: vec![],
        impact: None,
        deleted: vec![],
    }
}

/// Evidence with `n` executed, fully covered, requirement-tagged functions
/// in one file, then the given change history attached.
fn ev(n: usize, commits: &[(&str, &[&str], &[usize])], bounded: bool) -> Evidence {
    let lines: Vec<String> = (0..n * 4).map(|i| format!("line {i}")).collect();
    let lref: Vec<&str> = lines.iter().map(String::as_str).collect();
    let counts: Vec<Option<u64>> = lref.iter().map(|_| Some(1)).collect();
    let mut file = common::file(&lref, &counts);
    let mut fns = Vec::new();
    for i in 0..n {
        let mut f = common::function(i, &format!("f{i}"), (i * 4 + 1) as u32, (i * 4 + 3) as u32);
        f.count = 1;
        f.lines_total = 3;
        f.lines_covered = 3;
        f.requirements = vec![format!("LLR-{i}")];
        file.function_ids.push(i);
        fns.push(f);
    }
    let mut e = common::evidence(vec![file], fns);
    let c = changes(commits, bounded);
    for (ci, cm) in c.commits.iter().enumerate() {
        for &f in &cm.functions {
            e.functions[f].commits.push(ci);
        }
    }
    e.changes = Some(c);
    e
}

fn res(keys: &[&str]) -> Resolutions {
    Resolutions {
        schema: RESOLUTIONS_SCHEMA.into(),
        entries: keys
            .iter()
            .map(|k| Resolution { key: k.to_string(), category: "a".into(), justification: "j".into(), author: "a".into(), date: "d".into(), object: None })
            .collect(),
    }
}

fn kinds(imp: &Impact, fid: usize) -> Vec<String> {
    imp.obligations.iter().filter(|o| o.function_id == Some(fid)).map(|o| o.kind.clone()).collect()
}

fn of_kind<'a>(imp: &'a Impact, kind: &str) -> Vec<&'a Obligation> {
    imp.obligations.iter().filter(|o| o.kind == kind).collect()
}

const ONE_TICKETED: &[(&str, &[&str], &[usize])] = &[("ABC-1: change f0", &["ABC-1"], &[0])];

// ===================================================================== rules

#[test]
fn i01_changed_but_never_executed_is_a_blocker() {
    let mut e = ev(1, ONE_TICKETED, true);
    e.functions[0].count = 0;
    let imp = impact::compute(&e, &res(&[])).unwrap();
    let o = of_kind(&imp, "not-exercised");
    assert_eq!(o.len(), 1);
    assert_eq!(o[0].severity, "blocker");
    assert_eq!(o[0].function_id, Some(0));
}

#[test]
fn i02_clean_change_yields_exactly_one_retest_obligation() {
    let e = ev(1, ONE_TICKETED, true);
    let imp = impact::compute(&e, &res(&[])).unwrap();
    assert_eq!(kinds(&imp, 0), vec!["retest-requirement"]);
    let o = &imp.obligations[0];
    assert_eq!(o.severity, "advisory");
    assert_eq!(o.requirement.as_deref(), Some("LLR-0"));
    assert_eq!(imp.functions_changed, vec![0]);
    assert!(imp.bounded);
}

/// A requirement a changed function cites in a verifies tag, above it or on
/// a line, is one whose tests must run again too: it implements nothing,
/// but the code that verifies it changed (tag audit, finding 7).
#[test]
fn i02v_a_requirement_cited_by_a_verifies_tag_is_retested_too() {
    let mut e = ev(1, ONE_TICKETED, true);
    e.functions[0].requirements.clear();
    e.functions[0].verifies = vec!["LLR-V".into()];
    e.functions[0].line_verifies = BTreeMap::from([(2u32, vec!["LLR-W".to_string()])]);
    let imp = impact::compute(&e, &res(&[])).unwrap();
    let mut retest: Vec<&str> = of_kind(&imp, "retest-requirement").iter().filter_map(|o| o.requirement.as_deref()).collect();
    retest.sort();
    assert_eq!(retest, ["LLR-V", "LLR-W"]);
}

#[test]
fn i03_uncovered_lines_in_a_changed_function_are_major() {
    let mut e = ev(1, ONE_TICKETED, true);
    e.functions[0].lines_total = 5;
    e.functions[0].lines_covered = 3;
    let imp = impact::compute(&e, &res(&[])).unwrap();
    let o = of_kind(&imp, "uncovered-lines");
    assert_eq!(o.len(), 1);
    assert_eq!(o[0].severity, "major");
    assert!(o[0].detail.contains("2 of 5"), "{}", o[0].detail);
}

#[test]
fn i04_incomplete_mcdc_is_major_and_complete_is_silent() {
    let mut e = ev(1, ONE_TICKETED, true);
    e.functions[0].decisions.push(Decision { line: 2, mcdc_covered: false, ..Default::default() });
    let imp = impact::compute(&e, &res(&[])).unwrap();
    assert_eq!(of_kind(&imp, "mcdc-incomplete").len(), 1);
    assert_eq!(of_kind(&imp, "mcdc-incomplete")[0].severity, "major");
    e.functions[0].decisions[0].mcdc_covered = true;
    let imp2 = impact::compute(&e, &res(&[])).unwrap();
    assert!(of_kind(&imp2, "mcdc-incomplete").is_empty());
}

#[test]
fn i05_existing_source_to_object_review_becomes_stale() {
    let e = ev(2, ONE_TICKETED, true);
    let imp = impact::compute(&e, &res(&["s2o:f0", "s2o:f1"])).unwrap();
    let o = of_kind(&imp, "stale-review");
    assert_eq!(o.len(), 1, "only the changed function's review goes stale");
    assert_eq!(o[0].function_id, Some(0));
    assert_eq!(o[0].severity, "blocker");
    assert_eq!(o[0].key.as_deref(), Some("s2o:f0"));
}

/// #22: a review saved under a name-only key -- short, or a long name's
/// bounded `s2o:#<hash>` -- whose name a second declaration now shares is
/// still each changed declaration's stale review: a blocker for every one,
/// not for none. Neither is credited with the review either way.
#[test]
fn i05b_a_name_only_review_now_ambiguous_is_stale_for_every_changed_declaration() {
    let long = format!("ns::{}::step(int)", "very_long_template_namespace".repeat(19));
    assert!(format!("s2o:{long}").len() > 512, "a name whose review key is stored hashed");
    let mut e = ev(4, &[("ABC-1: change both, and overload each", &["ABC-1"], &[0, 1, 2, 3])], true);
    for (i, name) in [(0, "step(int)"), (1, "step(int)"), (2, long.as_str()), (3, long.as_str())] {
        e.functions[i].name = name.to_string();
    }
    let short_key = "s2o:step(int)".to_string();
    // as an earlier Butterfly bounded a long name-only key
    let long_key = format!("s2o:#{:016x}", butterfly_model::fnv1a64(long.as_bytes()));
    assert!(long_key.starts_with("s2o:#"), "{long_key}");
    let imp = impact::compute(&e, &res(&[&short_key, &long_key])).unwrap();
    let stale = |key: &str| {
        let mut ids: Vec<usize> = of_kind(&imp, "stale-review").iter().filter(|o| o.key.as_deref() == Some(key)).filter_map(|o| o.function_id).collect();
        ids.sort_unstable();
        ids
    };
    assert_eq!(stale(&short_key), vec![0, 1], "the short name's review is stale for both declarations");
    assert_eq!(stale(&long_key), vec![2, 3], "and so is the long name's, saved under its hash");
    let ix = butterfly_model::S2oIndex::new(&e);
    assert!(!ix.is_credited(&short_key) && !ix.is_credited(&long_key), "neither credits a declaration");
}

/// #22: a review saved under a declaration key while its name was shared,
/// whose sibling overload has since been removed, is still the surviving
/// declaration's when that changes: one stale-review blocker, and the blocker
/// gate fails (`butterfly impact --fail-on blocker` exits 3). The survivor is
/// not credited with it: its key is now the name-only one.
#[test]
fn i05c_a_declaration_review_is_stale_after_its_sibling_is_removed() {
    let mut e = ev(1, ONE_TICKETED, true);
    e.functions[0].name = "step(int)".into();
    e.functions[0].col_start = Some(33);
    let display = e.files[0].display.clone();
    let saved = format!("s2o:step(int)|{display}|L{}C33", e.functions[0].line_start);
    let imp = impact::compute(&e, &res(&[&saved])).unwrap();
    let o = of_kind(&imp, "stale-review");
    assert_eq!(o.len(), 1, "one blocker, for the survivor: {o:?}");
    assert_eq!((o[0].function_id, o[0].severity.as_str(), o[0].key.as_deref()), (Some(0), "blocker", Some(saved.as_str())));
    assert!(impact::fails(&imp, impact::Level::Blocker), "the blocker gate fails");
    let ix = butterfly_model::S2oIndex::new(&e);
    assert!(ix.key(0).starts_with("s2o:step(int)|") && ix.key(0) != saved);
    assert!(!ix.is_credited(&saved), "the survivor is unreviewed");
}

/// #22: removing an overload above the survivor moves its line, so the
/// declaration key its review was saved under -- `L7C35` -- names no
/// declaration now. Who owns it cannot be established, so it is the stale
/// review of every function of the name it was saved for, read from the key,
/// or from a hashed key's name hash: the changed survivor is one blocker, the
/// gate fails, and the survivor is not credited.
#[test]
fn i05d_a_declaration_review_is_stale_when_its_function_moves_lines() {
    let long = format!("ns::{}::step(int)", "very_long_template_namespace".repeat(19));
    let long_path = format!("{}/unit.cpp", "deep_source_directory".repeat(24));
    assert!(long_path.len() > 500);
    // (function name, file as displayed): short and long names; a short name
    // whose long path hashes its key; a `|` in the file, and in the name
    let cases = [
        ("step(int)".to_string(), "unit.cpp".to_string()),
        (long, "unit.cpp".to_string()),
        ("step(int)".to_string(), long_path),
        ("step(int)".to_string(), "lib|v1/unit.cpp".to_string()),
        ("Mask::operator|(Mask)".to_string(), "lib|v1/unit.cpp".to_string()),
    ];
    for (name, display) in cases {
        let mut e = ev(2, &[("ABC-1: remove the overload above, change the survivor", &["ABC-1"], &[1])], true);
        e.functions[1].name = name.clone();
        e.functions[1].col_start = Some(35);
        e.files[0].display = display.clone();
        assert_eq!(e.functions[1].line_start, 5, "the survivor is now on line 5");
        // a position key, bounded as an earlier draft of #22 bounded it
        let at = format!("s2o:{name}|{display}|L7C35");
        let h = |s: &str| butterfly_model::fnv1a64(s.as_bytes());
        let saved = if at.len() > 512 { format!("s2o:#{:016x}-{:016x}", h(&name), h(&at)) } else { at };
        let imp = impact::compute(&e, &res(&[&saved])).unwrap();
        let o = of_kind(&imp, "stale-review");
        assert_eq!(o.len(), 1, "{saved}: one blocker, for the survivor: {o:?}");
        assert_eq!((o[0].function_id, o[0].severity.as_str()), (Some(1), "blocker"));
        assert!(impact::fails(&imp, impact::Level::Blocker), "{saved}: the blocker gate fails");
        let ix = butterfly_model::S2oIndex::new(&e);
        assert!(!ix.is_credited(&saved), "the survivor is unreviewed");
    }
}

/// A review saved under the key an earlier draft of #22 wrote for a long
/// name -- the whole key hashed, `s2o:#<hash>` -- is stale for each changed
/// function of that name, name-only or per declaration.
#[test]
fn i05e_a_review_under_an_earlier_drafts_hashed_key_is_still_stale() {
    let long = format!("ns::{}::step(int)", "very_long_template_namespace".repeat(19));
    let draft = |k: &str| format!("s2o:#{:016x}", butterfly_model::fnv1a64(k.as_bytes()));
    let mut e = ev(2, &[("ABC-1: change both overloads", &["ABC-1"], &[0, 1])], true);
    e.functions[0].name = long.clone();
    e.functions[1].name = long.clone();
    let name_only = draft(&format!("s2o:{long}"));
    let imp = impact::compute(&e, &res(&[&name_only])).unwrap();
    let mut o: Vec<usize> = of_kind(&imp, "stale-review").iter().filter_map(|o| o.function_id).collect();
    o.sort_unstable();
    assert_eq!(o, vec![0, 1], "the name-only review is stale for both overloads");
    assert!(impact::fails(&imp, impact::Level::Blocker));

    let display = e.files[0].display.clone();
    // A position names no function for certain: after a rebuild another
    // overload may stand there. Unresolved, it flags each changed function
    // of the name, and says why.
    let decl = draft(&format!("s2o:{long}|{display}|L5"));
    let imp = impact::compute(&e, &res(&[&decl])).unwrap();
    let o = of_kind(&imp, "stale-review");
    let mut ids: Vec<Option<usize>> = o.iter().map(|o| o.function_id).collect();
    ids.sort_unstable();
    assert_eq!(ids, vec![Some(0), Some(1)], "the position's review may be either overload's");
    assert!(o.iter().all(|o| o.detail.contains("cannot be established")), "{o:?}");
}

/// Two overloads that demangle alike, keyed by symbol, file, position and
/// source text -- the literals `ui/source_copies.test.cjs` checks the viewer
/// against. Swapped to each other's exact position and the reviewed one
/// changed: the sibling has no credit, nor has the changed one, and the
/// blocker is the reviewed one's, by its C++ symbol. With Rust symbols,
/// which a block inserted above renumbers, whose the review was is
/// unresolved; and a file-local symbol that repeats is told apart by its
/// file (#22 review).
#[test]
fn i05f_a_review_credits_only_the_function_as_reviewed() {
    use butterfly_model::{S2oIndex, S2oOwner};
    let name = "int flight::step<int>(int)";
    let (two, three, sib) =
        ("template <class T> int step(int x) { return x * 2; }", "template <class T> int step(int x) { return x * 3; }", "template <class T> int step(T   x) { return x + 1; }");
    // f0 is the reviewed overload; f1 the sibling. `ev` puts f0 on lines
    // 1-3 and f1 on 5-7; each is narrowed to its first line here.
    let fixture = |r_text: &str, swapped: bool, syms: [&str; 2]| {
        let mut e = ev(2, &[("ABC-2: swap the overloads, change step(int)", &["ABC-2"], &[0])], true);
        let (r_line, s_line) = if swapped { (1, 5) } else { (5, 1) };
        for (f, (m, l)) in e.functions.iter_mut().zip([(syms[0], r_line), (syms[1], s_line)]) {
            f.name = name.into();
            f.mangled = m.into();
            (f.line_start, f.line_end, f.col_start) = (l, l, Some(36));
        }
        e.files[0].display = "flight.cpp".into();
        e.files[0].text = (1..=8)
            .map(|l| {
                if l == r_line {
                    r_text
                } else if l == s_line {
                    sib
                } else {
                    ""
                }
                .to_string()
            })
            .collect();
        e
    };
    let cpp = ["_ZN6flight4stepIiEEii", "_ZN6flight4stepIiEEiT_"];
    let key = format!("s2o:{name}|sym:_ZN6flight4stepIiEEii|flight.cpp|h:74906b0fc6d8083f");

    let e = fixture(two, false, cpp);
    let ix = S2oIndex::new(&e);
    assert_eq!(ix.key(0), key);
    assert_eq!(ix.key(1), format!("s2o:{name}|sym:_ZN6flight4stepIiEEiT_|flight.cpp|h:ce789d3d2c011df8"));
    assert!(ix.is_credited(&key));

    let e = fixture(three, true, cpp);
    let ix = S2oIndex::new(&e);
    assert_eq!(ix.key(1), format!("s2o:{name}|sym:_ZN6flight4stepIiEEiT_|flight.cpp|h:ce789d3d2c011df8"));
    assert!(!ix.is_credited(&key), "neither the sibling at the reviewed position nor the changed reviewed one");
    assert_eq!(ix.resolve(&key), S2oOwner::Identified(0), "the C++ symbol says whose it was");
    let imp = impact::compute(&e, &res(&[&key])).unwrap();
    let o = of_kind(&imp, "stale-review");
    assert_eq!(o.iter().map(|o| o.function_id).collect::<Vec<_>>(), vec![Some(0)]);
    assert!(o[0].detail.contains("must be redone"), "{}", o[0].detail);
    assert!(impact::fails(&imp, impact::Level::Blocker));

    // Rust: the reviewed symbol is now new code's, at the reviewed position
    let rs = ["_RNvNvCs3l5j5c5PuOE_4demos_1__3run", "_RNvNvCs3l5j5c5PuOE_4demo1__3run"];
    let rkey = format!("s2o:{name}|sym:{}|flight.cpp|h:74906b0fc6d8083f", rs[1]);
    let e = fixture(two, true, rs);
    let ix = S2oIndex::new(&e);
    assert!(!ix.is_credited(&rkey), "other text at the reviewed position and symbol");
    assert_eq!(ix.resolve(&rkey), S2oOwner::Unresolved(vec![0, 1]), "a Rust symbol does not say whose it was");
    assert!(butterfly_model::stable_symbol("_ZN6flight4stepIiEEii") && butterfly_model::stable_symbol("unit.cpp:_ZL6helperi"));
    for m in ["_RNvCs1_4demo3run", "_ZN4demo3run17h0123456789abcdefE", "_ZZ4mainENKUlvE_clEv", "_ZZ4mainENK3$_0clEv"] {
        assert!(!butterfly_model::stable_symbol(m), "{m}");
    }

    // a position key, saved by an earlier draft: either overload's
    let e = fixture(three, true, cpp);
    let ix = S2oIndex::new(&e);
    assert_eq!(ix.resolve(&format!("s2o:{name}|flight.cpp|L5C36")), S2oOwner::Unresolved(vec![0, 1]));
    let imp = impact::compute(&e, &res(&[&format!("s2o:{name}|flight.cpp|L5C36")])).unwrap();
    let o = of_kind(&imp, "stale-review");
    assert_eq!(o.iter().map(|o| o.function_id).collect::<Vec<_>>(), vec![Some(0)], "flagged on the overload that changed");
    assert!(o[0].detail.contains("cannot be established"), "{}", o[0].detail);
    assert_eq!(ix.resolve(&format!("s2o:{name}|lib|v1/flight.cpp|L9C1|h:74906b0fc6d8083f")), S2oOwner::Unresolved(vec![0, 1]));
}

/// `static helper` in `a/unit.cpp` and `b/unit.cpp`: one name and one
/// symbol, `unit.cpp:_ZL6helperi`, in both. The file in the key tells them
/// apart, and says whose a review was once it moves (#22 review).
#[test]
fn i05g_a_file_local_symbol_that_repeats_is_told_apart_by_its_file() {
    use butterfly_model::{S2oIndex, S2oOwner};
    let (name, m) = ("unit.cpp:helper(int)", "unit.cpp:_ZL6helperi");
    let mut e = ev(2, &[("ABC-3: change a/unit.cpp's helper", &["ABC-3"], &[0])], true);
    let mut b = e.files[0].clone();
    b.display = "b/unit.cpp".into();
    b.path = "/w/b/unit.cpp".into();
    b.text = vec!["static int helper(int x) { return x * 2; }".into()];
    b.function_ids = vec![1];
    e.files[0].display = "a/unit.cpp".into();
    e.files[0].path = "/w/a/unit.cpp".into();
    e.files[0].text = vec!["static int helper(int x) { return x + 1; }".into()];
    e.files[0].function_ids = vec![0];
    e.files.push(b);
    for (i, f) in e.functions.iter_mut().enumerate() {
        f.name = name.into();
        f.mangled = m.into();
        (f.file_id, f.line_start, f.line_end, f.col_start) = (i, 1, 1, Some(26));
    }
    let ix = S2oIndex::new(&e);
    let a = format!("s2o:{name}|sym:{m}|a/unit.cpp|h:da6a07bb994cf309");
    assert_eq!(ix.key(0), a);
    assert_eq!(ix.key(1), format!("s2o:{name}|sym:{m}|b/unit.cpp|h:76f9cbf65ea8b2bb"));
    assert!(ix.is_credited(&a));
    let moved = format!("s2o:{name}|sym:{m}|a/unit.cpp|h:0000000000000000");
    assert_eq!(ix.resolve(&moved), S2oOwner::Identified(0));
    let imp = impact::compute(&e, &res(&[&moved])).unwrap();
    assert_eq!(of_kind(&imp, "stale-review").iter().map(|o| o.function_id).collect::<Vec<_>>(), vec![Some(0)], "a/unit.cpp's, not b/unit.cpp's");

    // #23 review: b/unit.cpp deleted, a/unit.cpp untouched. b's review names
    // its symbol and its file; the symbol is not a/unit.cpp's, and a's
    // object code is not the code b's review was of: no blocker on a.
    let b_review = butterfly_model::Resolution {
        key: ix.key(1).into(),
        category: "traceable".into(),
        justification: "j".into(),
        author: "a".into(),
        date: "d".into(),
        object: Some("b".repeat(64)),
    };
    let mut gone = ev(1, &[("ABC-4: delete b/unit.cpp", &["ABC-4"], &[])], true);
    gone.files = vec![e.files[0].clone()];
    gone.functions = vec![e.functions[0].clone()];
    gone.functions[0].commits.clear();
    gone.functions[0].object_fingerprint = Some("a".repeat(64));
    assert!(!matches!(S2oIndex::new(&gone).resolve(&b_review.key), S2oOwner::Identified(_)), "b's symbol alone is not a's");
    let r = Resolutions { schema: RESOLUTIONS_SCHEMA.into(), entries: vec![b_review] };
    assert!(of_kind(&impact::compute(&gone, &r).unwrap(), "stale-review").is_empty(), "no false blocker on a/unit.cpp");
}

/// #22 review P1: reviewed while its display name was unique, then
/// replaced by another function of that display name with another symbol.
/// The replacement is not what was reviewed: no credit, and when it changes,
/// one blocker saying whose the review was cannot be established.
#[test]
fn i05h_a_replacement_of_the_same_display_name_inherits_no_review() {
    use butterfly_model::{S2oIndex, S2oOwner};
    let name = "int flight::step<int>(int)";
    let mut e = ev(1, ONE_TICKETED, true);
    e.functions[0].name = name.into();
    e.functions[0].mangled = "_ZN6flight4stepINS_3NumEEEiT_".into();
    let saved = S2oIndex::new(&e).key(0).to_string();
    assert!(saved.contains("|sym:_ZN6flight4stepINS_3NumEEEiT_|"), "a unique name is keyed by its symbol: {saved}");
    e.functions[0].mangled = "_ZN6flight4stepIiEEii".into();
    e.files[0].text[0] = "template <class T> int step(int x) { return x * 2; }".into();
    let ix = S2oIndex::new(&e);
    assert!(!ix.is_credited(&saved), "the replacement inherits nothing");
    assert_eq!(ix.resolve(&saved), S2oOwner::Unresolved(vec![0]));
    let imp = impact::compute(&e, &res(&[&saved])).unwrap();
    let o = of_kind(&imp, "stale-review");
    assert_eq!(o.iter().map(|o| o.function_id).collect::<Vec<_>>(), vec![Some(0)]);
    assert!(o[0].detail.contains("cannot be established"), "{}", o[0].detail);
    // an earlier Butterfly's name-only review credits no function either
    assert!(!ix.is_credited(&format!("s2o:{name}")));
}

/// #22 review P2: the overload swap under a long source path. The bounded
/// key carries the symbol's hash, so the blocker is the reviewed symbol's
/// alone, as with a short path.
#[test]
fn i05i_a_long_path_keeps_whose_the_review_is() {
    use butterfly_model::{S2oIndex, S2oOwner};
    let name = "int flight::step<int>(int)";
    let long = format!("{}/flight.cpp", "deep_source_directory".repeat(24));
    let mut e = ev(2, &[("ABC-2: swap the overloads, change step(int)", &["ABC-2"], &[0, 1])], true);
    e.files[0].display = long.clone();
    for (f, m) in e.functions.iter_mut().zip(["_ZN6flight4stepIiEEii", "_ZN6flight4stepIiEEiT_"]) {
        f.name = name.into();
        f.mangled = m.into();
    }
    let saved = S2oIndex::new(&e).key(0).to_string();
    assert!(saved.starts_with("s2o:#") && saved.len() < 100, "{saved}");
    // swapped: each on the other's lines, each with other text
    let (a, b) = ((e.functions[0].line_start, e.functions[0].line_end), (e.functions[1].line_start, e.functions[1].line_end));
    (e.functions[0].line_start, e.functions[0].line_end) = b;
    (e.functions[1].line_start, e.functions[1].line_end) = a;
    e.files[0].text[(b.0 - 1) as usize] = "template <class T> int step(int x) { return x * 3; }".into();
    let ix = S2oIndex::new(&e);
    assert!(!ix.is_credited(&saved));
    assert_eq!(ix.resolve(&saved), S2oOwner::Identified(0));
    let imp = impact::compute(&e, &res(&[&saved])).unwrap();
    let o = of_kind(&imp, "stale-review");
    assert_eq!(o.iter().map(|o| o.function_id).collect::<Vec<_>>(), vec![Some(0)], "one blocker, the reviewed symbol's");
    assert!(impact::fails(&imp, impact::Level::Blocker));
}

/// #22 review: lines inserted above `line_value() { return __LINE__; }`
/// change its instructions with no line of it changed, so git names no
/// change. Its review, stamped with the object code reviewed, is stale by
/// that alone: one blocker, the gate fails. `fixed_value`'s object code is
/// unchanged, and its review stands. Named by git as well, still one.
#[test]
fn i05j_a_review_is_stale_when_its_object_code_changes_with_no_line_changed() {
    use butterfly_model::{Resolution, S2oIndex};
    let mut e = ev(2, &[("ABC-1: insert two lines above", &["ABC-1"], &[])], true);
    e.functions[0].name = "line_value".into();
    e.functions[1].name = "fixed_value".into();
    e.functions[0].object_fingerprint = Some("b".repeat(64));
    e.functions[1].object_fingerprint = Some("c".repeat(64));
    let ix = S2oIndex::new(&e);
    let review = |i: usize, object: &str| Resolution {
        key: ix.key(i).into(),
        category: "traceable".into(),
        justification: "j".into(),
        author: "a".into(),
        date: "d".into(),
        object: Some(object.into()),
    };
    // line_value was reviewed when it compiled to other code
    let res = Resolutions { schema: RESOLUTIONS_SCHEMA.into(), entries: vec![review(0, &"a".repeat(64)), review(1, &"c".repeat(64))] };
    assert!(e.functions.iter().all(|f| f.commits.is_empty()), "git names no changed function");
    assert!(!ix.credits(&res.entries[0]) && ix.credits(&res.entries[1]), "only fixed_value's review stands");
    let imp = impact::compute(&e, &res).unwrap();
    let o = of_kind(&imp, "stale-review");
    assert_eq!(o.iter().map(|o| o.function_id).collect::<Vec<_>>(), vec![Some(0)], "one blocker, line_value's");
    assert!(o[0].detail.contains("no longer compiles to"), "{}", o[0].detail);
    assert!(impact::fails(&imp, impact::Level::Blocker));

    // git names it too: still one blocker
    let mut e2 = ev(2, &[("ABC-2: change line_value", &["ABC-2"], &[0])], true);
    e2.functions = e.functions.clone();
    e2.functions[0].commits = vec![0];
    let o2: Vec<_> = of_kind(&impact::compute(&e2, &res).unwrap(), "stale-review").iter().map(|o| o.function_id).collect();
    assert_eq!(o2, vec![Some(0)]);

    // a review saved before fingerprints: not credited, and with nothing to
    // compare it with, no blocker unless git names a change
    let legacy = Resolutions { schema: RESOLUTIONS_SCHEMA.into(), entries: vec![Resolution { object: None, ..review(1, "") }] };
    assert!(!ix.credits(&legacy.entries[0]));
    assert!(of_kind(&impact::compute(&e, &legacy).unwrap(), "stale-review").is_empty());
}

/// #23 review: a Rust function's symbol is numbered by declaration order,
/// so it identifies nothing across builds. When its symbol and object code
/// change with no line changed, the review's key names no function's key
/// now and resolves only by name; the function's changed code is still a
/// stale review. One that still compiles to the reviewed code is not.
#[test]
fn i05l_an_unresolved_review_is_stale_when_its_candidates_code_changed() {
    use butterfly_model::{Resolution, S2oIndex, S2oOwner};
    let mut e = ev(1, &[("ABC-1: unrelated", &["ABC-1"], &[])], true);
    e.functions[0].name = "<demo::Alerter>::update".into();
    e.functions[0].mangled = "_RNvMNtCs1_4demo7AlerterB2_6update".into();
    e.functions[0].object_fingerprint = Some("a".repeat(64));
    let review = Resolution {
        key: S2oIndex::new(&e).key(0).into(),
        category: "traceable".into(),
        justification: "j".into(),
        author: "a".into(),
        date: "d".into(),
        object: Some("a".repeat(64)),
    };
    let res = Resolutions { schema: RESOLUTIONS_SCHEMA.into(), entries: vec![review] };
    // rebuilt: another crate disambiguator, other instructions
    e.functions[0].mangled = "_RNvMNtCs9_4demo7AlerterB2_6update".into();
    e.functions[0].object_fingerprint = Some("b".repeat(64));
    assert!(matches!(S2oIndex::new(&e).resolve(&res.entries[0].key), S2oOwner::Unresolved(_)));
    let o: Vec<_> = of_kind(&impact::compute(&e, &res).unwrap(), "stale-review").iter().map(|o| o.function_id).collect();
    assert_eq!(o, vec![Some(0)], "the changed code is a stale review");
    // the same code under the new symbol: nothing to redo
    e.functions[0].object_fingerprint = Some("a".repeat(64));
    assert!(of_kind(&impact::compute(&e, &res).unwrap(), "stale-review").is_empty());
}

/// #23 review: evidence that leaves out a function's objectFingerprint
/// still has its object code, and a change to it is still found.
#[test]
fn i05m_an_omitted_fingerprint_does_not_hide_a_change() {
    use butterfly_model::{Block, Instr, ObjectFn, Resolution, S2oIndex};
    let mut e = ev(1, &[("ABC-1: unrelated", &["ABC-1"], &[])], true);
    let code = |op: &str| ObjectFn {
        blocks: vec![Block { instrs: vec![Instr { mnemonic: "mov".into(), operands: op.into(), ..Default::default() }], ..Default::default() }],
        ..Default::default()
    };
    e.functions[0].object = Some(code("w0, #1"));
    let was = butterfly_model::object_fingerprint(&e.functions[0]).unwrap();
    let res = Resolutions {
        schema: RESOLUTIONS_SCHEMA.into(),
        entries: vec![Resolution {
            key: S2oIndex::new(&e).key(0).into(),
            category: "traceable".into(),
            justification: "j".into(),
            author: "a".into(),
            date: "d".into(),
            object: Some(was),
        }],
    };
    e.functions[0].object = Some(code("w0, #2"));
    e.functions[0].object_fingerprint = None;
    e.validate().unwrap();
    let o: Vec<_> = of_kind(&impact::compute(&e, &res).unwrap(), "stale-review").iter().map(|o| o.function_id).collect();
    assert_eq!(o, vec![Some(0)]);
}

/// #23 review: whose review is whose depends on each function's file as
/// displayed and its source text, so a saved impact is stale when they
/// change.
#[test]
fn i05n_a_saved_impact_is_stale_when_the_files_change() {
    let e = ev(1, ONE_TICKETED, true);
    let r = res(&[]);
    let imp = impact::compute(&e, &r).unwrap();
    assert!(impact::staleness(&imp, &e, &r).is_none());
    let mut moved = e.clone();
    moved.files[0].display = "elsewhere/a.c".into();
    assert!(impact::staleness(&imp, &moved, &r).is_some());
}

/// #23 review: gcov names an anonymous-namespace function by its bare
/// symbol (no `unit.cpp:` prefix, no `_ZL`). It is file-local all the same:
/// with b/unit.cpp deleted, b's review is not a/unit.cpp's.
#[test]
fn i05o_an_anonymous_namespace_symbol_is_file_local() {
    use butterfly_model::S2oIndex;
    let (name, m) = ("(anonymous namespace)::helper(int)", "_ZN12_GLOBAL__N_16helperEi");
    let mut e = ev(2, &[("ABC-3: x", &["ABC-3"], &[])], true);
    let mut b = e.files[0].clone();
    b.display = "b/unit.cpp".into();
    b.path = "/w/b/unit.cpp".into();
    b.text = vec!["namespace { int helper(int x) { return x * 2; } }".into()];
    b.function_ids = vec![1];
    e.files[0].display = "a/unit.cpp".into();
    e.files[0].path = "/w/a/unit.cpp".into();
    e.files[0].text = vec!["namespace { int helper(int x) { return x + 1; } }".into()];
    e.files[0].function_ids = vec![0];
    e.files.push(b);
    for (i, f) in e.functions.iter_mut().enumerate() {
        f.name = name.into();
        f.mangled = m.into();
        (f.file_id, f.line_start, f.line_end, f.col_start, f.col_end) = (i, 1, 1, None, None);
    }
    let ix = S2oIndex::new(&e);
    let b_review = butterfly_model::Resolution {
        key: ix.key(1).into(),
        category: "traceable".into(),
        justification: "j".into(),
        author: "a".into(),
        date: "d".into(),
        object: Some("b".repeat(64)),
    };
    let mut gone = ev(1, &[("ABC-4: delete b/unit.cpp", &["ABC-4"], &[])], true);
    gone.files = vec![e.files[0].clone()];
    gone.functions = vec![e.functions[0].clone()];
    gone.functions[0].commits.clear();
    gone.functions[0].object_fingerprint = Some("a".repeat(64));
    let r = Resolutions { schema: RESOLUTIONS_SCHEMA.into(), entries: vec![b_review] };
    let st: Vec<_> = of_kind(&impact::compute(&gone, &r).unwrap(), "stale-review").iter().map(|o| o.function_id).collect();
    assert!(st.is_empty(), "false blocker on untouched a/unit.cpp: {st:?}");
}

/// #23 review: a review keyed by the file's display still names the file
/// once another file is displayed alike and the key uses the path.
#[test]
fn i05p_a_key_names_its_file_by_display_or_path() {
    use butterfly_model::{Resolution, S2oIndex, S2oOwner};
    let mut e = ev(1, &[("ABC-1: unrelated", &["ABC-1"], &[])], true);
    e.files[0].display = "src/lib.rs".into();
    e.files[0].path = "/w/a/src/lib.rs".into();
    e.functions[0].name = "<demo::Alerter>::update".into();
    e.functions[0].mangled = "_RNvMNtCs1_4demo7AlerterB2_6update".into();
    e.functions[0].object_fingerprint = Some("a".repeat(64));
    let review = Resolution {
        key: S2oIndex::new(&e).key(0).into(),
        category: "traceable".into(),
        justification: "j".into(),
        author: "a".into(),
        date: "d".into(),
        object: Some("a".repeat(64)),
    };
    let res = Resolutions { schema: RESOLUTIONS_SCHEMA.into(), entries: vec![review] };
    // rebuild: another file displayed alike joins; symbol and code change
    let mut other = e.files[0].clone();
    other.id = 1;
    other.path = "/w/b/src/lib.rs".into();
    other.function_ids = vec![];
    e.files.push(other);
    e.functions[0].mangled = "_RNvMNtCs9_4demo7AlerterB2_6update".into();
    e.functions[0].object_fingerprint = Some("b".repeat(64));
    let ix = S2oIndex::new(&e);
    assert!(matches!(ix.resolve(&res.entries[0].key), S2oOwner::Unresolved(_)));
    let o: Vec<_> = of_kind(&impact::compute(&e, &res).unwrap(), "stale-review").iter().map(|o| o.function_id).collect();
    assert_eq!(o, vec![Some(0)], "changed code of the reviewed function is not reported");
}

/// #22 review: a saved impact is bound to the resolutions it was derived
/// from, and a review's object fingerprint decides whether it is stale. Two
/// sidecars differing only in that fingerprint -- or in having one at all --
/// digest apart, so a cached result is never read against the other.
#[test]
fn i05k_the_resolutions_digest_covers_the_object_fingerprint() {
    let with = |object: Option<&str>| Resolutions {
        schema: RESOLUTIONS_SCHEMA.into(),
        entries: vec![Resolution {
            key: "s2o:f|f.c|h:0".into(),
            category: "traceable".into(),
            justification: "j".into(),
            author: "a".into(),
            date: "d".into(),
            object: object.map(Into::into),
        }],
    };
    let digests: Vec<String> = [None, Some(""), Some("a"), Some("b")].into_iter().map(|o| impact::resolutions_digest(&with(o))).collect();
    let unique: std::collections::BTreeSet<&String> = digests.iter().collect();
    assert_eq!(unique.len(), 4, "absent, empty and each fingerprint digest apart: {digests:?}");
    // and a saved impact derived from one is stale against another
    let e = ev(1, ONE_TICKETED, true);
    let imp = impact::compute(&e, &with(Some("a"))).unwrap();
    assert!(impact::staleness(&imp, &e, &with(Some("a"))).is_none());
    assert!(impact::staleness(&imp, &e, &with(Some("b"))).is_some());
    assert!(impact::staleness(&imp, &e, &with(None)).is_some());
}

#[test]
fn i06_resolutions_keyed_to_the_changed_function_become_stale() {
    let mut e = ev(2, ONE_TICKETED, true);
    e.functions[0].object = Some(ObjectFn { gaps: vec![Gap { key: "_f0@helperCall@100".into(), ..Default::default() }], ..Default::default() });
    e.functions[1].object = Some(ObjectFn { gaps: vec![Gap { key: "_f1@helperCall@200".into(), ..Default::default() }], ..Default::default() });
    let r = res(&[
        "_f0@helperCall@100", // gap of f0
        "_f1@helperCall@200", // gap of f1 -- unchanged
        "cond:0:2:5:1",       // condition in f0
        "branch:0:2:5:T",     // branch outcome in f0
        "fn:0",               // function-level in f0
        "line:0:2",           // line 2 is inside f0 (1..=3)
        "line:0:6",           // line 6 is inside f1 (5..=7)
        "dead:f0",
        "cond:1:6:1:0",
    ]);
    let imp = impact::compute(&e, &r).unwrap();
    let mut keys: Vec<&str> = of_kind(&imp, "stale-resolution").iter().map(|o| o.key.as_deref().unwrap()).collect();
    keys.sort_unstable();
    assert_eq!(keys, vec!["_f0@helperCall@100", "branch:0:2:5:T", "cond:0:2:5:1", "dead:f0", "fn:0", "line:0:2"]);
    assert!(of_kind(&imp, "stale-resolution").iter().all(|o| o.function_id == Some(0) && o.severity == "blocker"));
}

#[test]
fn i07_change_without_a_requirement_tag_is_a_blocker() {
    let mut e = ev(1, ONE_TICKETED, true);
    e.functions[0].requirements.clear();
    let imp = impact::compute(&e, &res(&[])).unwrap();
    assert_eq!(of_kind(&imp, "no-requirement").len(), 1);
    assert_eq!(of_kind(&imp, "no-requirement")[0].severity, "blocker");
    assert!(of_kind(&imp, "retest-requirement").is_empty());
    // a line-level tag is a requirement too
    e.functions[0].line_requirements.insert(2, vec!["LLR-X.1".into()]);
    let imp2 = impact::compute(&e, &res(&[])).unwrap();
    assert!(of_kind(&imp2, "no-requirement").is_empty());
    assert_eq!(of_kind(&imp2, "retest-requirement")[0].requirement.as_deref(), Some("LLR-X.1"));
}

#[test]
fn i08_unticketed_commit_is_a_blocker_naming_the_commit() {
    let e = ev(1, &[("ABC-1: ok", &["ABC-1"], &[0]), ("no ticket", &[], &[0])], true);
    let imp = impact::compute(&e, &res(&[])).unwrap();
    let o = of_kind(&imp, "unticketed");
    assert_eq!(o.len(), 1);
    assert_eq!(o[0].severity, "blocker");
    assert_eq!(o[0].commit, Some(1));
    assert!(o[0].detail.contains("no ticket"), "{}", o[0].detail);
}

#[test]
fn i09_callers_of_a_changed_function_must_be_retested() {
    let mut e = ev(3, ONE_TICKETED, true);
    e.functions[0].callers = vec![
        CallEdge { function_id: Some(1), ..Default::default() },
        CallEdge { function_id: Some(2), ..Default::default() },
        CallEdge { function_id: None, symbol: "external".into(), ..Default::default() },
        CallEdge { function_id: Some(0), ..Default::default() }, // recursion: not a coupling item
    ];
    let imp = impact::compute(&e, &res(&[])).unwrap();
    let o = of_kind(&imp, "retest-caller");
    let mut targets: Vec<usize> = o.iter().map(|x| x.target_function.unwrap()).collect();
    targets.sort_unstable();
    assert_eq!(targets, vec![1, 2]);
    assert!(o.iter().all(|x| x.severity == "advisory" && x.function_id == Some(0)));
    assert!(o.iter().any(|x| x.detail.contains("LLR-1")), "caller's requirements named: {:?}", o.iter().map(|x| &x.detail).collect::<Vec<_>>());
}

#[test]
fn i10_readers_of_a_global_the_change_writes_are_coupled() {
    let mut e = ev(3, ONE_TICKETED, true);
    e.globals.push(Global { id: 0, name: "g_state".into(), writers: vec![0], readers: vec![1, 0], ..Default::default() });
    e.globals.push(Global { id: 1, name: "only_read".into(), writers: vec![2], readers: vec![0], ..Default::default() });
    let imp = impact::compute(&e, &res(&[])).unwrap();
    let o = of_kind(&imp, "data-coupling");
    assert_eq!(o.len(), 1, "one reader of a global f0 writes; f0 reading its own global is not coupling; a global f0 only reads is not f0's impact");
    assert_eq!(o[0].target_function, Some(1));
    assert_eq!(o[0].key.as_deref(), Some("g_state"));
    assert_eq!(o[0].severity, "advisory");
}

#[test]
fn i11_changed_dead_code_is_a_blocker() {
    let mut e = ev(1, ONE_TICKETED, true);
    e.image = Some(Image { dead_candidates: vec![DeadCandidate { function_id: Some(0), name: "f0".into(), ..Default::default() }], ..Default::default() });
    let imp = impact::compute(&e, &res(&[])).unwrap();
    assert_eq!(of_kind(&imp, "dead-changed").len(), 1);
    assert_eq!(of_kind(&imp, "dead-changed")[0].severity, "blocker");
}

#[test]
fn i12_unchanged_functions_get_nothing() {
    let mut e = ev(3, ONE_TICKETED, true);
    e.functions[1].count = 0; // would be a blocker if it had changed
    e.functions[2].requirements.clear();
    let imp = impact::compute(&e, &res(&["s2o:f1", "s2o:f2"])).unwrap();
    assert!(imp.obligations.iter().all(|o| o.function_id == Some(0)), "{:?}", imp.obligations);
    assert_eq!(imp.functions_changed, vec![0]);
}

#[test]
fn i13_grouping_by_ticket_kind_and_severity() {
    let mut e = ev(3, &[("ABC-1: f0", &["ABC-1"], &[0]), ("ABC-2: f1 f2", &["ABC-2"], &[1, 2]), ("no ticket", &[], &[2])], true);
    e.functions[0].count = 0;
    e.functions[2].requirements.clear();
    let imp = impact::compute(&e, &res(&[])).unwrap();
    let c = e.changes.as_ref().unwrap();
    let t1 = imp.by_ticket.iter().find(|t| c.tickets[t.ticket].id == "ABC-1").unwrap();
    let t2 = imp.by_ticket.iter().find(|t| c.tickets[t.ticket].id == "ABC-2").unwrap();
    assert!(t1.obligations.iter().all(|&i| imp.obligations[i].function_id == Some(0)));
    assert_eq!(t1.blockers, 1, "f0 not exercised");
    assert!(t2.obligations.iter().all(|&i| [Some(1), Some(2)].contains(&imp.obligations[i].function_id)));
    assert_eq!(t2.blockers, 2, "f2: no requirement + unticketed commit");
    assert_eq!(imp.by_kind["not-exercised"], 1);
    assert_eq!(imp.by_kind["retest-requirement"], 2, "f0 and f1 carry requirements; f2 has none");
    assert_eq!(imp.by_severity["blocker"], 3);
    assert_eq!(imp.by_severity["advisory"], 2);
}

#[test]
fn i14_ordering_is_by_severity_then_function_then_kind_and_deterministic() {
    let mut e = ev(3, &[("ABC-1: all", &["ABC-1"], &[0, 1, 2])], true);
    e.functions[2].count = 0;
    e.functions[0].lines_total = 4;
    e.functions[0].lines_covered = 1;
    e.functions[1].callers = vec![CallEdge { function_id: Some(0), ..Default::default() }];
    let a = impact::compute(&e, &res(&[])).unwrap();
    let b = impact::compute(&e, &res(&[])).unwrap();
    assert_eq!(serde_json::to_string(&a).unwrap(), serde_json::to_string(&b).unwrap());
    let rank = |s: &str| match s {
        "blocker" => 0,
        "major" => 1,
        _ => 2,
    };
    let sev: Vec<i32> = a.obligations.iter().map(|o| rank(&o.severity)).collect();
    let mut sorted = sev.clone();
    sorted.sort_unstable();
    assert_eq!(sev, sorted, "blockers, then majors, then advisories: {:?}", a.obligations.iter().map(|o| (&o.severity, o.function_id, &o.kind)).collect::<Vec<_>>());
    assert_eq!(a.obligations[0].kind, "not-exercised");
    assert_eq!(a.obligations[1].kind, "uncovered-lines");
}

#[test]
fn i15_fail_levels() {
    let mut e = ev(2, &[("ABC-1: all", &["ABC-1"], &[0, 1])], true);
    let advisory_only = impact::compute(&e, &res(&[])).unwrap();
    assert!(!impact::fails(&advisory_only, Level::None));
    assert!(!impact::fails(&advisory_only, Level::Blocker));
    assert!(!impact::fails(&advisory_only, Level::Major));
    assert!(impact::fails(&advisory_only, Level::Any));
    e.functions[0].lines_total = 3;
    e.functions[0].lines_covered = 1;
    let with_major = impact::compute(&e, &res(&[])).unwrap();
    assert!(!impact::fails(&with_major, Level::Blocker));
    assert!(impact::fails(&with_major, Level::Major));
    e.functions[1].count = 0;
    let with_blocker = impact::compute(&e, &res(&[])).unwrap();
    assert!(impact::fails(&with_blocker, Level::Blocker));
    assert!(!impact::fails(&with_blocker, Level::None));
    assert_eq!(Level::parse("major").unwrap(), Level::Major);
    assert_eq!(Level::parse("BLOCKER").unwrap(), Level::Blocker);
    assert!(Level::parse("bogus").is_err());
}

// =================================================================== abnormal

#[test]
fn a16_evidence_without_change_history_is_an_error_that_says_what_to_run() {
    let e = common::evidence(vec![], vec![]);
    let err = impact::compute(&e, &res(&[])).unwrap_err();
    assert!(err.contains("butterfly changes"), "{err}");
}

#[test]
fn a17_unbounded_history_computes_but_says_every_function_counts_as_changed() {
    let e = ev(2, &[("ABC-1: all", &["ABC-1"], &[0, 1])], false);
    let imp = impact::compute(&e, &res(&[])).unwrap();
    assert!(!imp.bounded);
    assert_eq!(imp.functions_changed, vec![0, 1]);
    assert!(imp.caveats.iter().any(|c| c.contains("--since")), "{:?}", imp.caveats);
}

#[test]
fn a18_resolutions_for_unknown_functions_are_ignored_without_panicking() {
    let e = ev(1, ONE_TICKETED, true);
    let imp = impact::compute(&e, &res(&["fn:99", "cond:99:1:1:0", "line:7:3", "s2o:nobody", "garbage", "line:0:notanumber"])).unwrap();
    assert!(of_kind(&imp, "stale-resolution").is_empty() && of_kind(&imp, "stale-review").is_empty());
}

#[test]
fn a19_malformed_indices_do_not_panic() {
    let mut e = ev(2, ONE_TICKETED, true);
    e.functions[0].commits = vec![0, 99]; // out of range commit
    e.functions[0].callers = vec![CallEdge { function_id: Some(99), ..Default::default() }];
    e.globals.push(Global { id: 0, name: "g".into(), writers: vec![0, 99], readers: vec![99, 1], ..Default::default() });
    e.image = Some(Image { dead_candidates: vec![DeadCandidate { function_id: Some(99), ..Default::default() }], ..Default::default() });
    let r = impact::compute(&e, &res(&[]));
    assert!(r.is_ok(), "{:?}", r.err());
    let imp = r.unwrap();
    assert!(imp
        .obligations
        .iter()
        .all(|o| o.function_id.map(|f| f < 2).unwrap_or(true) && o.target_function.map(|t| t < 2).unwrap_or(true) && o.commit.map(|c| c < 1).unwrap_or(true)));
    assert_eq!(of_kind(&imp, "data-coupling").len(), 1, "the valid reader survives, the bogus one is dropped");
}

#[test]
fn a20_same_finding_reached_through_two_commits_is_reported_once() {
    let mut e = ev(1, &[("ABC-1: first", &["ABC-1"], &[0]), ("ABC-2: second", &["ABC-2"], &[0])], true);
    e.functions[0].count = 0;
    let imp = impact::compute(&e, &res(&["s2o:f0"])).unwrap();
    assert_eq!(of_kind(&imp, "not-exercised").len(), 1);
    assert_eq!(of_kind(&imp, "stale-review").len(), 1);
    assert_eq!(of_kind(&imp, "retest-requirement").len(), 1);
    // but both tickets see them
    assert_eq!(imp.by_ticket.len(), 2);
    assert!(imp.by_ticket.iter().all(|t| t.blockers == 2));
}

// ================================================================= robustness

#[test]
fn r21_impact_round_trips_and_validates() {
    let mut e = ev(2, &[("ABC-1: f0", &["ABC-1"], &[0]), ("none", &[], &[1])], true);
    e.functions[1].count = 0;
    let imp = impact::compute(&e, &res(&["s2o:f0"])).unwrap();
    e.changes.as_mut().unwrap().impact = Some(imp);
    e.validate().unwrap();
    let s = serde_json::to_string(&e).unwrap();
    let back: Evidence = serde_json::from_str(&s).unwrap();
    back.validate().unwrap();
    assert_eq!(serde_json::to_string(&back.changes).unwrap(), serde_json::to_string(&e.changes).unwrap());
}

#[test]
fn r22_validate_rejects_bad_impact_indices() {
    let mut e = ev(2, ONE_TICKETED, true);
    let imp = impact::compute(&e, &res(&[])).unwrap();
    e.changes.as_mut().unwrap().impact = Some(imp);
    e.validate().unwrap();
    let base = e.clone();
    let mut bad = base.clone();
    bad.changes.as_mut().unwrap().impact.as_mut().unwrap().obligations[0].function_id = Some(99);
    assert!(bad.validate().is_err());
    let mut bad = base.clone();
    bad.changes.as_mut().unwrap().impact.as_mut().unwrap().obligations[0].target_function = Some(99);
    assert!(bad.validate().is_err());
    let mut bad = base.clone();
    bad.changes.as_mut().unwrap().impact.as_mut().unwrap().obligations[0].commit = Some(99);
    assert!(bad.validate().is_err());
    let mut bad = base.clone();
    bad.changes.as_mut().unwrap().impact.as_mut().unwrap().functions_changed = vec![99];
    assert!(bad.validate().is_err());
    let mut bad = base.clone();
    bad.changes.as_mut().unwrap().impact.as_mut().unwrap().by_ticket[0].ticket = 99;
    assert!(bad.validate().is_err());
    let mut bad = base.clone();
    bad.changes.as_mut().unwrap().impact.as_mut().unwrap().by_ticket[0].obligations = vec![99];
    assert!(bad.validate().is_err());
}

#[test]
fn r23_line_keys_use_the_function_file_not_just_any_file() {
    // f0 is in file 0, lines 1..=3. A `line:1:2` key is file 1 -- not f0's.
    let e = ev(1, ONE_TICKETED, true);
    let imp = impact::compute(&e, &res(&["line:1:2"])).unwrap();
    assert!(of_kind(&imp, "stale-resolution").is_empty());
    let imp2 = impact::compute(&e, &res(&["line:0:3"])).unwrap();
    assert_eq!(of_kind(&imp2, "stale-resolution").len(), 1);
    let imp3 = impact::compute(&e, &res(&["line:0:4"])).unwrap();
    assert!(of_kind(&imp3, "stale-resolution").is_empty(), "line 4 is outside f0");
}

#[test]
fn r24_many_functions_stay_fast_and_bounded() {
    let n = 400;
    let fns: Vec<usize> = (0..n).collect();
    let mut e = ev(n, &[("ABC-1: everything", &["ABC-1"], &fns)], true);
    for i in 0..n {
        e.functions[i].callers = (0..n).step_by(50).map(|c| CallEdge { function_id: Some(c), ..Default::default() }).collect();
    }
    let t = std::time::Instant::now();
    let imp = impact::compute(&e, &res(&[])).unwrap();
    assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
    assert_eq!(imp.by_kind["retest-requirement"], n);
    assert_eq!(imp.by_ticket[0].obligations.len(), imp.obligations.len());
    let _ = BTreeMap::<String, usize>::new();
}

/// #249: a persisted impact is bound to the resolution set and evidence
/// revision it was derived from, so a consumer can tell when it has gone stale
/// rather than present an old count as current.
#[test]
fn a_persisted_impact_is_bound_to_its_inputs() {
    let e = ev(2, &[("c0", &["ABC-1"], &[0])], true);
    let r = res(&["s2o:f0"]);
    let imp = impact::compute(&e, &r).unwrap();
    assert!(!imp.resolutions_digest.is_empty() && !imp.evidence_digest.is_empty());

    // Against the very inputs it was derived from, it is current.
    assert!(impact::staleness(&imp, &e, &r).is_none());

    // A changed resolution set is detected.
    let reason = impact::staleness(&imp, &e, &res(&["s2o:f0", "s2o:f1"])).unwrap();
    assert!(reason.contains("resolutions"), "{reason}");

    // A changed evidence revision (re-walked to a different HEAD) is detected.
    let mut e2 = e.clone();
    e2.changes.as_mut().unwrap().head = "d".repeat(40);
    let reason = impact::staleness(&imp, &e2, &r).unwrap();
    assert!(reason.contains("evidence"), "{reason}");

    // A changed derived record with the SAME build inputs and HEAD is detected
    // too: re-attributing a function (an analysis change, not a rebuild or
    // re-walk) must invalidate the cached impact (#249).
    let mut e3 = e.clone();
    e3.functions[1].commits.push(0);
    assert!(impact::staleness(&imp, &e3, &r).is_some(), "a changed function record with the same provenance/HEAD must invalidate the cache");

    // An impact written before the binding existed is unverifiable, not
    // silently trusted.
    let mut old = imp.clone();
    old.resolutions_digest.clear();
    old.evidence_digest.clear();
    assert!(impact::staleness(&old, &e, &r).unwrap().contains("recorded before"));
}

/// The data-coupling obligations compute() raises from `ev.globals` are part of
/// the impact, so a change to a global's reader/writer set -- an analysis
/// re-attribution with the same build inputs and HEAD -- must move the evidence
/// digest and make a cached impact stale (#249). Before globals were folded in,
/// the two revisions below shared a digest, so a persisted impact carrying the
/// old obligation read as current for the new relationship.
#[test]
fn a_changed_global_relationship_invalidates_the_cached_impact() {
    // f0 is the changed function; the global it writes is read by f1.
    let mut e = ev(3, &[("c0", &["ABC-1"], &[0])], true);
    e.globals.push(Global { id: 0, name: "g_state".into(), writers: vec![0], readers: vec![1], ..Default::default() });
    let r = res(&[]);
    let imp = impact::compute(&e, &r).unwrap();

    let coupling = |imp: &butterfly_model::Impact| -> Vec<(Option<usize>, Option<usize>)> {
        imp.obligations.iter().filter(|o| o.kind == "data-coupling").map(|o| (o.function_id, o.target_function)).collect()
    };
    // The obligation is f0 -> f1 against the inputs it was derived from.
    assert_eq!(coupling(&imp), vec![(Some(0), Some(1))]);
    assert!(impact::staleness(&imp, &e, &r).is_none());

    // Re-attribute the reader to f2, same provenance/HEAD, no other field
    // touched. The obligation changes...
    let mut e2 = e.clone();
    e2.globals[0].readers = vec![2];
    let imp2 = impact::compute(&e2, &r).unwrap();
    assert_eq!(coupling(&imp2), vec![(Some(0), Some(2))], "the new reader must produce a different obligation");

    // ...and the impact cached against the old relationship must now be stale.
    let reason = impact::staleness(&imp, &e2, &r).expect("a changed global reader with the same provenance/HEAD must invalidate the cache");
    assert!(reason.contains("evidence"), "{reason}");
}

// ============================================ Monarch discharges retests (#18)

use butterfly_model::monarch::{Disposition, TestStatus};

fn discharged(imp: &Impact) -> Vec<(usize, &str, Vec<String>)> {
    imp.discharged.iter().map(|d| (d.function_id, d.requirement.as_str(), d.tests.clone())).collect()
}

/// `common::monarch`'s run with every registered test executed.
fn complete(mut tr: butterfly_model::monarch::TestResults) -> butterfly_model::monarch::TestResults {
    tr.registered_tests = tr.tests.len() as u64;
    tr.not_executed.clear();
    tr.complete = true;
    tr
}

#[test]
fn i40_bound_passing_results_discharge_the_retest() {
    let mut e = ev(2, &[("ABC-1: change f0 f1", &["ABC-1"], &[0, 1])], true);
    e.test_results = Some(complete(common::monarch(&[("t::a", &["LLR-0"], TestStatus::Pass), ("t::b", &["LLR-0"], TestStatus::Pass)], true)));
    let imp = impact::compute(&e, &res(&[])).unwrap();
    assert_eq!(discharged(&imp), vec![(0, "LLR-0", vec!["t::a".to_string(), "t::b".to_string()])]);
    assert!(kinds(&imp, 0).is_empty(), "f0's retest is no longer open");
    // f1's requirement has no Monarch test: still open, and says so
    let o = of_kind(&imp, "retest-requirement");
    assert_eq!(o.len(), 1);
    assert_eq!(o[0].requirement.as_deref(), Some("LLR-1"));
    assert!(o[0].detail.ends_with("no test in the Monarch run cites it"), "{}", o[0].detail);
    assert_eq!(imp.by_kind.get("retest-requirement"), Some(&1), "only the open one is counted");
    assert!(impact::fails(&imp, Level::Any), "f1 is still open");
    assert_eq!(imp.discharged[0].monarch_sha256, "d".repeat(64));
}

/// A saved impact depends on the Monarch results that discharged its
/// retests, so changing them -- another run, or its binding -- makes it
/// stale (review of #19).
#[test]
fn i45_a_saved_impact_is_stale_when_the_monarch_results_change() {
    let mut e = ev(1, ONE_TICKETED, true);
    e.test_results = Some(complete(common::monarch(&[("t::a", &["LLR-0"], TestStatus::Pass)], true)));
    let r = res(&[]);
    let imp = impact::compute(&e, &r).unwrap();
    assert!(impact::staleness(&imp, &e, &r).is_none());
    let mut unbound = e.clone();
    unbound.test_results = Some(complete(common::monarch(&[("t::a", &["LLR-0"], TestStatus::Pass)], false)));
    assert!(impact::staleness(&imp, &unbound, &r).is_some(), "an unbound run discharges nothing: the saved impact is stale");
    let mut failing = e.clone();
    failing.test_results = Some(complete(common::monarch(&[("t::a", &["LLR-0"], TestStatus::Fail)], true)));
    assert!(impact::staleness(&imp, &failing, &r).is_some());
}

/// A saved discharge is checked on load like the rest of the impact.
#[test]
fn i46_a_malformed_discharge_is_refused_on_load() {
    let mut e = ev(1, ONE_TICKETED, true);
    e.test_results = Some(complete(common::monarch(&[("t::a", &["LLR-0"], TestStatus::Pass)], true)));
    let imp = impact::compute(&e, &res(&[])).unwrap();
    assert_eq!(imp.discharged.len(), 1);
    e.changes.as_mut().unwrap().impact = Some(imp);
    // the fixture's results have no provenance input; the impact is what is checked
    e.test_results = None;
    e.validate().unwrap();
    type Break = fn(&mut butterfly_model::Discharge);
    let broken: [(&str, Break); 3] =
        [("functionId", |d| d.function_id = 99), ("no passing test", |d| d.tests.clear()), ("monarchSha256", |d| d.monarch_sha256 = "not-a-digest".into())];
    for (why, f) in broken {
        let mut bad = e.clone();
        f(&mut bad.changes.as_mut().unwrap().impact.as_mut().unwrap().discharged[0]);
        let err = bad.validate().unwrap_err();
        assert!(err.contains(why), "{why}: {err}");
    }
}

#[test]
fn i41_a_failure_keeps_the_retest_open_even_explained() {
    let mut e = ev(1, ONE_TICKETED, true);
    let mut tr = common::monarch(&[("t::a", &["LLR-0"], TestStatus::Pass), ("t::b", &["LLR-0"], TestStatus::Fail)], true);
    tr.tests[1].disposition = Some(Disposition { explanation: "PR-9".into(), reviewer: "QA".into(), date: "2026-11-27".into(), problem_report: None, legacy: false });
    e.test_results = Some(tr);
    let imp = impact::compute(&e, &res(&[])).unwrap();
    assert!(imp.discharged.is_empty());
    let o = of_kind(&imp, "retest-requirement");
    assert_eq!(o.len(), 1);
    assert!(o[0].detail.ends_with("in the Monarch run, t::b did not pass"), "{}", o[0].detail);
}

#[test]
fn i42_unbound_results_discharge_nothing() {
    let mut e = ev(1, ONE_TICKETED, true);
    e.test_results = Some(common::monarch(&[("t::a", &["LLR-0"], TestStatus::Pass)], false));
    let imp = impact::compute(&e, &res(&[])).unwrap();
    assert!(imp.discharged.is_empty());
    let o = of_kind(&imp, "retest-requirement");
    assert!(o[0].detail.contains("not bound to this build"), "{}", o[0].detail);
}

/// The reviewer's finding: a filtered run discharged a retest although a
/// registered test it skipped may verify the requirement too.
#[test]
fn i44_a_filtered_run_discharges_nothing() {
    let mut e = ev(1, ONE_TICKETED, true);
    e.test_results = Some(common::monarch(&[("t::a", &["LLR-0"], TestStatus::Pass)], true));
    let imp = impact::compute(&e, &res(&[])).unwrap();
    assert!(imp.discharged.is_empty());
    let o = of_kind(&imp, "retest-requirement");
    assert_eq!(o.len(), 1);
    assert!(o[0].detail.ends_with("the Monarch run did not execute 1 of its 2 registered test(s), any of which may also verify it"), "{}", o[0].detail);
    // The same run, complete, discharges it.
    e.test_results = Some(complete(common::monarch(&[("t::a", &["LLR-0"], TestStatus::Pass)], true)));
    assert_eq!(discharged(&impact::compute(&e, &res(&[])).unwrap()), vec![(0, "LLR-0", vec!["t::a".to_string()])]);
}

#[test]
fn i43_without_results_the_obligation_reads_as_before() {
    let e = ev(1, ONE_TICKETED, true);
    let imp = impact::compute(&e, &res(&[])).unwrap();
    assert!(imp.discharged.is_empty());
    assert_eq!(of_kind(&imp, "retest-requirement")[0].detail, "re-run the tests for LLR-0");
    let v = serde_json::to_value(&imp).unwrap();
    assert!(v.get("discharged").is_none(), "absent, so impacts without Monarch serialise as before");
}

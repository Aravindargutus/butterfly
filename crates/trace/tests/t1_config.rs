// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The `[trace]` configuration: what it refuses, and what it fills in.

use butterfly_trace::config::{self, CodeLink, FileGroup, Retries};
use butterfly_trace::model::{Class, Level, Obligation, Profile, Setting};
use std::path::{Path, PathBuf};

fn parse(t: &str) -> Result<Option<config::Config>, String> {
    config::parse(t, Path::new("proj/butterfly.toml"))
}

const BASE: &str = "[trace]\nlevel = \"C\"\n[trace.files]\nr = [\"*.yaml\"]\n";

/// `BASE` with `extra` added: bare keys under `[trace]`, tables after.
fn refused(extra: &str, says: &str) {
    let text = if extra.starts_with('[') { format!("{BASE}{extra}") } else { format!("[trace]\nlevel = \"C\"\n{extra}[trace.files]\nr = [\"*.yaml\"]\n") };
    let e = parse(&text).expect_err(extra);
    assert!(e.contains(says), "{extra:?}: {e}");
    assert!(e.contains("proj/butterfly.toml"), "names the file: {e}");
}

#[test]
fn without_a_trace_section_nothing_is_configured() {
    assert!(parse("[requirements]\nscope = \"header\"\n[change]\nexclude = []\n").unwrap().is_none());
    assert!(!config::opted_in("[requirements]\n"));
    assert!(config::opted_in(BASE));
}

#[test]
fn the_level_is_required_with_no_default() {
    let e = parse("[trace]\n[trace.files]\nr = [\"a.yaml\"]\n").unwrap_err();
    assert!(e.contains("level is required"), "{e}");
    for bad in ["E", "c", "DAL-C", ""] {
        let e = parse(&format!("[trace]\nlevel = \"{bad}\"\n[trace.files]\nr = [\"a.yaml\"]\n")).unwrap_err();
        assert!(e.contains("not one of A, B, C or D"), "{bad}: {e}");
    }
}

#[test]
fn the_defaults_are_the_settled_ones() {
    let c = parse(BASE).unwrap().unwrap();
    assert_eq!(c.level, Level::C);
    assert_eq!(c.profile, Profile::Development);
    assert_eq!(c.code_link, CodeLink::Either);
    assert_eq!(c.retries, Retries::All);
    assert_eq!(c.files, vec![FileGroup { name: "r".into(), globs: vec!["*.yaml".into()], required: true }]);
    assert_eq!((c.containers.requirements.as_str(), c.containers.test_cases.as_str(), c.containers.test_procedures.as_str()), ("requirements", "test_cases", "test_procedures"));
    assert_eq!(
        (c.ids.system.as_str(), c.ids.high_level.as_str(), c.ids.low_level.as_str(), c.ids.test_case.as_str(), c.ids.test_procedure.as_str()),
        ("SYS-", "HLR-", "LLR-", "TC-", "TP-")
    );
    for (s, class) in [
        ("approved", Class::Active),
        ("accepted", Class::Active),
        ("implemented", Class::Active),
        ("verified", Class::Active),
        ("planned", Class::Planned),
        ("proposed", Class::Draft),
        ("in-work", Class::Draft),
        ("deleted", Class::Retired),
        ("rejected", Class::Retired),
        ("obsolete", Class::Retired),
        ("Approved", Class::Unknown),
    ] {
        assert_eq!(c.class_of(s), class, "{s}");
    }
    assert_eq!(c.release.accept_declared, vec![Obligation::ReqOther]);
    assert!(!c.release.accept_waivers);
    assert!(c.release.obligations.is_empty());
    assert_eq!(c.root, PathBuf::from("proj"));
}

#[test]
fn every_setting_can_be_given() {
    let c = parse(
        "[trace]\nlevel = \"A\"\ndefault_profile = \"release\"\ncode_link = \"both\"\nretries = \"last\"\n\
         [trace.files]\nreqs = { globs = [\"r/*.yaml\", \"more.yaml\"], required = false }\n\
         [trace.containers]\nrequirements = \"reqs\"\n[trace.ids]\nsystem = \"S-\"\n\
         [trace.status]\nactive = [\"baselined\"]\n\
         [trace.profile.release]\nobligations = { \"O-HLR-DOWN\" = \"off\", \"O-REQ-ROB\" = \"warn\" }\naccept_declared = []\naccept_waivers = true\n",
    )
    .unwrap()
    .unwrap();
    assert_eq!((c.level, c.profile, c.code_link, c.retries), (Level::A, Profile::Release, CodeLink::Both, Retries::Last));
    assert_eq!(c.files[0].globs.len(), 2);
    assert!(!c.files[0].required);
    assert_eq!(c.containers.requirements, "reqs");
    assert_eq!(c.ids.system, "S-");
    assert_eq!(c.class_of("baselined"), Class::Active);
    assert_eq!(c.class_of("approved"), Class::Unknown, "a class named replaces its default list");
    assert_eq!(c.release.obligations.get(&Obligation::HlrDown), Some(&Setting::Off));
    assert_eq!(c.release.obligations.get(&Obligation::ReqRob), Some(&Setting::Warn));
    assert!(c.release.accept_declared.is_empty());
    assert!(c.release.accept_waivers);
}

#[test]
fn a_misspelt_or_unknown_key_is_refused_rather_than_ignored() {
    refused("obligatons = 1\n", "obligatons");
    refused("[trace.idz]\nsystem = \"S-\"\n", "idz");
    refused("[trace.status]\nactiv = [\"x\"]\n", "activ");
    refused("[trace.profile.release]\nobligatons = {}\n", "obligatons");
    // inside [trace.files], which BASE leaves open
    for (entry, says) in [("q = { globs = [\"a\"], requird = false }\n", "requird"), ("q = \"a.yaml\"\n", "a list of globs"), ("q = [1]\n", "a list of globs")] {
        let e = parse(&format!("{BASE}{entry}")).expect_err(entry);
        assert!(e.contains(says), "{entry}: {e}");
    }
}

#[test]
fn unknown_profiles_obligations_and_settings_are_refused() {
    refused("default_profile = \"ci\"\n", "not a profile");
    refused("[trace.profile.ci]\naccept_waivers = true\n", "not a profile");
    refused("[trace.profile.release]\nobligations = { \"O-HLR-DWON\" = \"required\" }\n", "O-HLR-DWON");
    refused("[trace.profile.release]\nobligations = { \"O-HLR-DOWN\" = \"mandatory\" }\n", "use required, warn or off");
    refused("[trace.profile.release]\naccept_declared = [\"O-REQ-OTHR\"]\n", "O-REQ-OTHR");
    // under development a declared outcome never fails, so a list there would
    // change nothing: refused, not ignored (review of 23c9bba)
    refused("[trace.profile.development]\naccept_declared = []\n", "no effect");
    refused("code_link = \"any\"\n", "code_link");
    refused("retries = \"first\"\n", "retries");
}

#[test]
fn ambiguous_statuses_prefixes_and_containers_are_refused() {
    refused("[trace.status]\nactive = [\"planned\"]\n", "both");
    refused("[trace.ids]\ntest_case = \"T\"\n", "overlap");
    refused("[trace.ids]\nsystem = \"\"\n", "empty");
    refused("[trace.containers]\ntest_cases = \"requirements\"\n", "distinct");
    refused("[trace.containers]\ntest_cases = \" \"\n", "distinct");
}

#[test]
fn files_must_name_globs_this_reader_accepts() {
    let e = parse("[trace]\nlevel = \"C\"\n").unwrap_err();
    assert!(e.contains("names no files"), "{e}");
    let e = parse("[trace]\nlevel = \"C\"\n[trace.files]\nr = []\n").unwrap_err();
    assert!(e.contains("names no glob"), "{e}");
    for (g, says) in [
        ("/etc/*.yaml", "absolute"),
        ("reqs/**", "ends in `**`"),
        ("*/../x.yaml", "`..` may only come before"),
        ("a//b.yaml", "empty path component"),
        ("a**b/c.yaml", "whole path component"),
        ("./reqs/r.yaml", "`.` component"),
    ] {
        let e = parse(&format!("[trace]\nlevel = \"C\"\n[trace.files]\nr = [\"{g}\"]\n")).unwrap_err();
        assert!(e.contains(says), "{g}: {e}");
    }
    assert!(parse("[trace]\nlevel = \"C\"\n[trace.files]\nr = [\"../shared/**/*.yaml\"]\n").is_ok());
}

/// `[trace] derived_parents`: refuse (the default) or allow, any other value
/// refused naming the key; the effective configuration carries it only when
/// allowed, so a configuration written without it keeps its digest.
#[test]
fn derived_parents_is_refuse_or_allow_and_counts_only_when_allowed() {
    let with = |v: &str| parse(&format!("[trace]\nlevel = \"C\"\nderived_parents = \"{v}\"\n[trace.files]\nr = [\"*.yaml\"]\n"));
    let plain = parse(BASE).unwrap().unwrap();
    assert!(!plain.derived_parents);
    let refuse = with("refuse").unwrap().unwrap();
    assert!(!refuse.derived_parents);
    assert_eq!(refuse.digest(), plain.digest(), "the default, written, changes nothing");
    let allow = with("allow").unwrap().unwrap();
    assert!(allow.derived_parents);
    assert_eq!(allow.effective()["derivedParents"], "allow");
    assert!(plain.effective().get("derivedParents").is_none());
    assert_ne!(allow.digest(), plain.digest());
    refused("derived_parents = \"yes\"\n", "[trace] derived_parents \"yes\" is not one of refuse, allow");
}

/// `[trace.status.<kind>]`: one status word may mean another class for
/// another kind (a high-level requirement `specified` is in force; a
/// low-level one `specified` has no code yet). A word listed there takes
/// that class for that kind only; the rest fall back to `[trace.status]`.
/// No defaults are filled in for a kind's table, `derived` is no kind, and a
/// configuration without such a table keeps its digest.
#[test]
fn a_kind_may_give_a_status_its_own_class() {
    use butterfly_trace::model::Kind;
    let global = "[trace.status]\nactive = [\"implemented\", \"baselined\"]\nplanned = [\"specified\"]\ndraft = [\"planned\"]\n";
    let c = parse(&format!("{BASE}{global}[trace.status.high-level]\nactive = [\"specified\"]\n")).unwrap().unwrap();
    assert_eq!(c.class_for(Some(Kind::HighLevel), "specified"), Class::Active);
    assert_eq!(c.class_for(Some(Kind::LowLevel), "specified"), Class::Planned);
    assert_eq!(c.class_for(None, "specified"), Class::Planned);
    assert_eq!(c.class_for(Some(Kind::HighLevel), "implemented"), Class::Active, "falls back");
    assert_eq!(c.class_for(Some(Kind::HighLevel), "approved"), Class::Unknown, "no defaults for a kind");
    assert_eq!(c.class_of("specified"), Class::Planned);
    assert_eq!(c.statuses_for(Some(Kind::HighLevel)), ["baselined", "deleted", "implemented", "obsolete", "planned", "rejected", "specified"], "retired keeps its defaults");
    // a word only one kind knows
    let c2 = parse(&format!("{BASE}{global}[trace.status.test-case]\nactive = [\"reviewed\"]\n")).unwrap().unwrap();
    assert_eq!(c2.class_for(Some(Kind::TestCase), "reviewed"), Class::Active);
    assert_eq!(c2.class_for(Some(Kind::LowLevel), "reviewed"), Class::Unknown);
    // the digest moves only with a table
    let plain = parse(&format!("{BASE}{global}")).unwrap().unwrap();
    assert_ne!(c.digest(), plain.digest());
    assert!(plain.effective().get("statusByKind").is_none());
    // refused
    refused("[trace.status.low-level]\nactive = [\"x\"]\nplanned = [\"x\"]\n", "[trace.status.low-level] \"x\" is listed as both active and planned");
    refused("[trace.status.derived]\nactive = [\"x\"]\n", "a derived requirement is high-level or low-level");
    refused("[trace.status.high-levl]\nactive = [\"x\"]\n", "high-levl");
    refused("[trace.status.high-level]\nactiv = [\"x\"]\n", "activ");
}

/// What a status table must not be (review of aa24a4b): an array where a
/// table is read, which serde would take by position and so make a status
/// active with no class named; a name blank or with spaces around it, which
/// a record's trimmed status never matches, leaving it in another class;
/// and, where an implicit procedure is declared, `implicit`, its status,
/// which is always active.
#[test]
fn a_status_table_is_a_table_of_trimmed_names_and_leaves_implicit_alone() {
    let arrays = [
        ("[trace.status]\nhigh-level = [[\"proposed\"], [], [], []]\n", "[trace.status.high-level] must be a table"),
        ("status = [[\"proposed\"], [], [], []]\n", "[trace.status] must be a table"),
        ("ids = [\"S-\"]\n", "[trace.ids] must be a table"),
        ("[trace.profile]\nrelease = [[]]\n", "[trace.profile.release] must be a table"),
    ];
    for (extra, says) in arrays {
        refused(extra, says);
    }
    refused("[trace.status.high-level]\ndraft = [\"approved\", \"approved\"]\n", "[trace.status.high-level] \"approved\" is listed twice as draft");
    refused("[trace.status.high-level]\ndraft = [\"approved \"]\n", "[trace.status.high-level] status \"approved \" is blank or has spaces around it");
    refused("[trace.status]\nactive = [\" \"]\n", "[trace.status] status \" \" is blank");
    let implicit = "[trace.procedures.implicit]\nid = \"TP-I\"\nscript = \"v.sh\"\nimplements = []\nexecutes = []\n";
    for t in ["[trace.status]\nretired = [\"implicit\"]\n", "[trace.status.test-procedure]\nretired = [\"implicit\"]\n"] {
        refused(&format!("{t}{implicit}"), "lists \"implicit\": that is the status of the implicit procedure");
        // with no implicit procedure, `implicit` is a status like any
        assert!(parse(&format!("{BASE}{t}")).is_ok(), "{t}");
    }
}

/// Both project settings are in the effective configuration, each changing
/// its digest on its own, so a sidecar saved under one is stale under the
/// other.
#[test]
fn derived_parents_and_kind_status_tables_each_change_the_digest() {
    let text = |dp: &str, kinds: &str| format!("[trace]\nlevel = \"C\"\n{dp}[trace.files]\nr = [\"*.yaml\"]\n{kinds}");
    let tables = "[trace.status.high-level]\nactive = [\"specified\"]\n";
    let d = |dp: &str, kinds: &str| parse(&text(dp, kinds)).unwrap().unwrap().digest();
    let allow = "derived_parents = \"allow\"\n";
    let all = [d("", ""), d(allow, ""), d("", tables), d(allow, tables)];
    for i in 0..all.len() {
        for j in i + 1..all.len() {
            assert_ne!(all[i], all[j], "{i} and {j}");
        }
    }
    let both = parse(&text(allow, tables)).unwrap().unwrap().effective();
    assert_eq!((both["derivedParents"].as_str(), both["statusByKind"]["high-level"]["specified"].as_str()), (Some("allow"), Some("active")));
}

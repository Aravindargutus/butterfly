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

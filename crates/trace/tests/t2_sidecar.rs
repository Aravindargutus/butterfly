// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The sidecar (design draft 3, §9): what `trace build` binds, the one
//! currency check every consumer makes, and the trace data `trace export`
//! writes from a current sidecar.

mod common;
use butterfly_model::{Evidence, Function, InputArtifact, SourceFile};
use butterfly_trace::export;
use butterfly_trace::model::Profile;
use butterfly_trace::sidecar::{self, Sidecar};
use common::*;
use std::path::{Path, PathBuf};

const TOOL: &str = "butterfly test";

/// A small, complete project: one requirement per level, a normal and a
/// robustness case, a procedure, a waiver register, and evidence holding the
/// function the LLR claims.
fn project_with_evidence() -> (PathBuf, Evidence) {
    let body = format!(
        "{}{}{}",
        reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved"), llr("LLR-1", "HLR-1", "approved") + "    traceability:\n      code: [src/a.c::f]\n",]),
        cases(&[
            tc("TC-1N", "HLR-1", "normal", "approved"),
            tc("TC-1R", "HLR-1", "robustness", "approved"),
            tc("TC-2N", "LLR-1", "normal", "approved"),
            tc("TC-2R", "LLR-1", "robustness", "approved")
        ]),
        procs(&[tp("TP-1", &["TC-1N", "TC-1R", "TC-2N", "TC-2R"])])
    );
    let d = project(
        "[trace]\nlevel = \"C\"\n\n[trace.files]\nrecords = [\"r/*.yaml\"]\nwaivers = { globs = [\"waivers.yaml\"], required = false }\n",
        &[("r/records.yaml", &body), ("waivers.yaml", &waiver("W-1", "r1", "generic", "t::tc-1n", &["TC-1N"]))],
    );
    let mut ev = Evidence::default();
    ev.files.push(SourceFile {
        id: 0,
        path: d.join("src/a.c").display().to_string(),
        display: "src/a.c".into(),
        text: vec!["int f(void) { return 0; }".into()],
        ..Default::default()
    });
    ev.functions.push(Function { id: 0, name: "f".into(), file_id: 0, line_start: 1, line_end: 1, ..Default::default() });
    ev.provenance.inputs.push(InputArtifact { role: "object".into(), path: "app".into(), sha256: "aa".repeat(32), bytes: 1 });
    (d, ev)
}

fn text(ev: &Evidence) -> String {
    serde_json::to_string(ev).unwrap()
}

fn build(d: &Path, ev: &Evidence, variant: Option<&str>) -> Sidecar {
    let cfg = load(d);
    sidecar::build(&cfg, Profile::Development, &d.join("evidence.json"), &text(ev), ev, variant, TOOL).expect("builds").0
}

/// The currency of `side` against `ev` and the project as it is, under
/// development -- the profile it was built under.
fn current(side: &Sidecar, d: &Path, ev: &Evidence, variant: Option<&str>) -> sidecar::Currency {
    sidecar::currency(side, &load(d), Profile::Development, &d.join("evidence.json"), &text(ev), ev, variant, TOOL)
}

/// The reasons a sidecar is stale now, against `ev` and the project as it is.
fn reasons(side: &Sidecar, d: &Path, ev: &Evidence, variant: Option<&str>) -> Vec<String> {
    current(side, d, ev, variant).reasons
}

/// What an export is checked against, for the export functions.
fn checked<'a>(side: &'a Sidecar, cur: &'a sidecar::Currency) -> export::Checked<'a> {
    export::Checked { binding: cur.binding.as_ref().expect("current"), recorded_by: &side.tool, checked_by: TOOL }
}

fn has(rs: &[String], needle: &str) -> bool {
    rs.iter().any(|r| r.contains(needle))
}

#[test]
fn an_unchanged_project_is_current_and_its_check_is_run_again() {
    let (d, ev) = project_with_evidence();
    let side = build(&d, &ev, None);
    assert_eq!(side.schema, "butterfly-trace/1");
    assert_eq!(side.binding.evidence.objects, vec!["aa".repeat(32)]);
    let files: Vec<&str> = side.binding.inputs.iter().flat_map(|g| g.files.iter().map(|f| f.path.as_str())).collect();
    assert_eq!(files, vec!["r/records.yaml", "waivers.yaml"]);
    let cur = current(&side, &d, &ev, None);
    assert!(cur.current(), "{:?}", cur.reasons);
    assert!(cur.report().is_some(), "a current sidecar yields the report run afresh");
}

// §9.3: none of these may produce a current trace.

#[test]
fn variant_as_sidecar_beside_variant_b_is_stale() {
    let (d, ev) = project_with_evidence();
    let side = build(&d, &ev, Some("O0"));
    // the same evidence, named for another variant
    assert!(has(&reasons(&side, &d, &ev, Some("O2")), "built for variant \"O0\", and is used with variant \"O2\""));
    // and variant B's own evidence: another object
    let mut other = ev.clone();
    other.provenance.inputs[0].sha256 = "bb".repeat(32);
    let rs = reasons(&side, &d, &other, Some("O2"));
    assert!(has(&rs, "the evidence is not the file the trace was built from"), "{rs:?}");
    assert!(has(&rs, "the analysed object differs"), "{rs:?}");
}

#[test]
fn a_new_file_that_matches_an_existing_glob_is_noticed() {
    let (d, ev) = project_with_evidence();
    let side = build(&d, &ev, None);
    std::fs::write(d.join("r/more.yaml"), reqs(&[sys("SYS-2")])).unwrap();
    let rs = reasons(&side, &d, &ev, None);
    assert!(has(&rs, "\"r/*.yaml\" now also matches r/more.yaml"), "{rs:?}");
}

#[test]
fn a_changed_field_mapping_alone_is_stale() {
    let (d, ev) = project_with_evidence();
    let side = build(&d, &ev, None);
    let toml = std::fs::read_to_string(d.join("butterfly.toml")).unwrap();
    // only a key mapping: the records still read the same (no file uses it)
    std::fs::write(d.join("butterfly.toml"), format!("{toml}\n[trace.ids]\ntest_procedure = \"PROC-\"\n")).unwrap();
    let rs = reasons(&side, &d, &ev, None);
    assert!(has(&rs, "the [trace] configuration changed"), "{rs:?}");
    // and so is any other setting: a tag pattern
    std::fs::write(d.join("butterfly.toml"), format!("{toml}\n[trace.tags]\nimplements = ['@implements\\s+(\\S+)']\n")).unwrap();
    assert!(has(&reasons(&side, &d, &ev, None), "the [trace] configuration changed"));
}

#[test]
fn a_changed_waiver_register_alone_is_stale() {
    let (d, ev) = project_with_evidence();
    let side = build(&d, &ev, None);
    std::fs::write(d.join("waivers.yaml"), waiver("W-1", "r1", "generic", "t::tc-1n", &["TC-1N"]) + &waiver("W-2", "r1", "generic", "t::tc-1r", &["TC-1R"])).unwrap();
    assert_eq!(reasons(&side, &d, &ev, None), vec!["waivers.yaml changed since the trace was built"]);
}

#[test]
fn an_edited_removed_or_unreadable_record_file_is_stale() {
    let (d, ev) = project_with_evidence();
    let side = build(&d, &ev, None);
    let f = d.join("r/records.yaml");
    let body = std::fs::read_to_string(&f).unwrap();
    std::fs::write(&f, body.replace("The system shall do SYS-1.", "The system shall do it.")).unwrap();
    assert_eq!(reasons(&side, &d, &ev, None), vec!["r/records.yaml changed since the trace was built"]);
    std::fs::remove_file(&f).unwrap();
    assert!(has(&reasons(&side, &d, &ev, None), "\"r/records.yaml\" no longer matches \"r/*.yaml\""));
}

#[test]
fn an_edited_object_or_revision_in_the_sidecar_is_stale_beside_the_same_evidence() {
    let (d, ev) = project_with_evidence();
    let mut side = build(&d, &ev, None);
    side.binding.evidence.objects = vec!["bb".repeat(32)];
    let rs = reasons(&side, &d, &ev, None);
    assert!(has(&rs, "the analysed object differs"), "{rs:?}");
    assert!(!has(&rs, "the evidence is not the file"), "the evidence is the same file: {rs:?}");
    let mut side = build(&d, &ev, None);
    side.binding.evidence.revision = Some("0".repeat(40));
    assert!(has(&reasons(&side, &d, &ev, None), "the source revision differs"));
}

#[test]
fn a_recorded_verdict_that_its_inputs_do_not_give_is_stale() {
    let (d, ev) = project_with_evidence();
    let mut side = build(&d, &ev, None);
    // every binding still holds; only the verdict in the file was edited
    side.report["exit"] = serde_json::json!(if side.report["exit"] == 0 { 3 } else { 0 });
    let rs = reasons(&side, &d, &ev, None);
    assert_eq!(rs, vec!["the recorded result is not what its inputs give: the sidecar was edited, or an input changed while it was built"]);
    // recorded by another Butterfly, the reason says which
    side.tool = "butterfly 0.1.0".into();
    let rs = reasons(&side, &d, &ev, None);
    assert!(has(&rs, "not what this Butterfly (butterfly test) computes") && has(&rs, "recorded by \"butterfly 0.1.0\""), "{rs:?}");
}

#[test]
fn moving_the_project_changes_nothing() {
    let (d, ev) = project_with_evidence();
    let side = build(&d, &ev, None);
    // the same project, somewhere else: the configuration's digest is of
    // what the project says, not of where it sits
    let moved = butterfly_testsupport::scratch_dir("trace-moved");
    for f in ["butterfly.toml", "r/records.yaml", "waivers.yaml"] {
        std::fs::create_dir_all(moved.join(f).parent().unwrap()).unwrap();
        std::fs::copy(d.join(f), moved.join(f)).unwrap();
    }
    assert_eq!(load(&moved).digest(), side.binding.config.sha256, "the digest the sidecar recorded");
}

#[test]
fn a_file_that_is_not_a_sidecar_is_refused() {
    let d = butterfly_testsupport::scratch_dir("trace-side");
    std::fs::write(d.join("a.json"), "{\"schema\": \"butterfly-evidence/1\"}").unwrap();
    let e = sidecar::load(&d.join("a.json")).unwrap_err();
    assert!(e.contains("not a trace sidecar") && e.contains("butterfly-evidence/1"), "{e}");
    std::fs::write(d.join("b.json"), "not json").unwrap();
    assert!(sidecar::load(&d.join("b.json")).unwrap_err().contains("not a trace sidecar"));
    // a sidecar survives the round trip through its file
    let (p, ev) = project_with_evidence();
    let side = build(&p, &ev, None);
    std::fs::write(d.join("trace.json"), serde_json::to_string_pretty(&side).unwrap()).unwrap();
    let back = sidecar::load(&d.join("trace.json")).unwrap();
    assert!(current(&back, &p, &ev, None).current());
}

#[test]
fn the_export_holds_every_association_once_with_both_ends() {
    let (d, ev) = project_with_evidence();
    let side = build(&d, &ev, None);
    let cur = current(&side, &d, &ev, None);
    let r = cur.report().unwrap();
    let links = export::links(r);
    let has_link = |role: &str, from: &str, to: &str| links.iter().any(|l| l.role == role && l.from == from && l.to == to && l.resolution == "resolved");
    assert!(has_link("decomposes", "HLR-1", "SYS-1"));
    assert!(has_link("decomposes", "LLR-1", "HLR-1"));
    assert!(has_link("verifies", "TC-1N", "HLR-1"));
    assert!(has_link("realises", "TP-1", "TC-2R"));
    assert!(has_link("implements", "LLR-1", "src/a.c::f"));
    let exec = links.iter().find(|l| l.role == "executes" && l.to == "generic:t::tc-1n").expect("an execution");
    // an execution carries what its test came to: here no results were given
    assert_eq!((exec.resolution.as_str(), exec.detail.as_str()), ("not checked: no results given", "cases: TC-1N"));

    let csv = export::csv(r);
    assert!(csv.starts_with("role,from,from_kind,to,to_kind,source,resolution,detail\r\n"));
    assert!(csv.contains("implements,LLR-1,LLR,src/a.c::f,code,claim src/a.c::f,resolved,\r\n"), "{csv}");

    let json = export::json(&side, &checked(&side, &cur), r);
    assert_eq!(json["schema"], "butterfly-trace-export/1");
    assert_eq!(json["links"].as_array().unwrap().len(), links.len());
    // the binding as checked now: the same digests, the paths actually read
    assert_eq!(json["binding"]["evidence"]["sha256"], serde_json::json!(side.binding.evidence.sha256));
    assert_eq!(json["binding"]["config"]["sha256"], serde_json::json!(side.binding.config.sha256));
    assert_eq!(json["recordedBy"], "butterfly test");
}

#[test]
fn what_the_export_shows_from_the_records_is_escaped_and_never_a_formula() {
    // a record ID and a claim carrying markup and a spreadsheet formula
    let hostile = "  - id: =HYPERLINK(\"x\")\n    type: system\n    status: approved\n    text: The system shall <b>work</b>.\n".to_string();
    let claim = llr("LLR-1", "HLR-1", "approved") + "    traceability:\n      code: ['src/<img src=x>.c::f']\n";
    // the hostile ID is an HLR's parent, so it is an end of a link
    let pointing = hlr("HLR-2", "'=HYPERLINK(\"x\")'", "approved");
    let d = project(&toml("C"), &[("r.yaml", &reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved"), claim, hostile, pointing]))]);
    let mut ev = Evidence::default();
    ev.files.push(SourceFile { id: 0, path: d.join("src/a.c").display().to_string(), display: "src/a.c".into(), text: vec!["int f(void) {}".into()], ..Default::default() });
    ev.functions.push(Function { id: 0, name: "f".into(), file_id: 0, line_start: 1, line_end: 1, ..Default::default() });
    let side = build(&d, &ev, None);
    let cur = current(&side, &d, &ev, None);
    let r = cur.report().unwrap();
    let html = export::html(&side, &checked(&side, &cur), r);
    assert!(!html.contains("<img") && html.contains("&lt;img src=x&gt;"), "markup from the records is shown, not run");
    assert!(html.contains("Content-Security-Policy") && !html.contains("<script"));
    let csv = export::csv(r);
    assert!(csv.contains("decomposes,HLR-2,HLR,\"'=HYPERLINK(\"\"x\"\")\""), "the link is there, guarded and quoted: {csv}");
    assert!(!csv.lines().any(|l| l.split(',').any(|c| c.starts_with('='))), "{csv}");
}

#[test]
fn the_profile_a_sidecar_records_chooses_nothing() {
    let (d, ev) = project_with_evidence();
    let side = build(&d, &ev, None);
    // checked under another profile than it was built under: stale
    let cur = sidecar::currency(&side, &load(&d), Profile::Release, &d.join("evidence.json"), &text(&ev), &ev, None, TOOL);
    assert_eq!(cur.reasons, vec!["the trace was built under the development profile, and is used under release"]);
    // and editing what the sidecar records does not change what it is checked under
    let mut edited = side.clone();
    edited.profile = Profile::Release;
    assert!(has(&reasons(&edited, &d, &ev, None), "built under the release profile, and is used under development"));
}

#[test]
fn only_a_parent_is_exported_as_to_be_decided() {
    let records = reqs(&[sys("SYS-1"), llr("LLR-1", "TBD-1", "approved")]) + &cases(&[tc("TC-1", "TBD-2", "normal", "approved")]);
    let d = project(&toml("C"), &[("r.yaml", &records)]);
    let r = run(&d, Profile::Development);
    let to = |id: &str| export::links(&r).into_iter().find(|l| l.to == id).map(|l| (l.role, l.resolution)).unwrap();
    assert_eq!(to("TBD-1"), ("decomposes", "unresolved: to be decided".to_string()));
    assert_eq!(to("TBD-2"), ("verifies", "unresolved: not defined".to_string()), "the check reads it as TR-L-01");
}

#[test]
fn a_link_that_credits_nothing_is_exported_as_such() {
    // the review of T2: disputed, retired, undefined and excluded links were
    // exported as resolved
    let retired = "  - id: LLR-OLD\n    type: low-level\n    status: obsolete\n".to_string();
    let disputed = llr("LLR-2", "HLR-1", "approved") + "    traceability:\n      code: [src/a.c::f]\n";
    let body = reqs(&[sys("SYS-1"), hlr("HLR-1", "SYS-1", "approved"), disputed, retired]);
    let d = project("[trace]\nlevel = \"C\"\nexclude = [\"tests/**\"]\n[trace.files]\nrecords = [\"*.yaml\"]\n", &[("r.yaml", &body)]);
    let mut ev = Evidence::default();
    let a = ["int f(void) { return 0; }", "/* @satisfies LLR-2 @satisfies LLR-OLD @satisfies LLR-404 */", "int g(void) { return 1; }"];
    ev.files.push(SourceFile {
        id: 0,
        path: d.join("src/a.c").display().to_string(),
        display: "src/a.c".into(),
        text: a.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    });
    ev.files.push(SourceFile {
        id: 1,
        path: d.join("tests/t.c").display().to_string(),
        display: "t.c".into(),
        text: vec!["/* @satisfies LLR-2 */".into(), "void t(void) {}".into()],
        ..Default::default()
    });
    ev.functions.push(Function { id: 0, name: "f".into(), file_id: 0, line_start: 1, line_end: 1, ..Default::default() });
    ev.functions.push(Function { id: 1, name: "g".into(), file_id: 0, line_start: 3, line_end: 3, ..Default::default() });
    ev.functions.push(Function { id: 2, name: "t".into(), file_id: 1, line_start: 2, line_end: 2, ..Default::default() });
    let cfg = load(&d);
    let (side, _) = sidecar::build(&cfg, Profile::Development, &d.join("evidence.json"), &text(&ev), &ev, None, TOOL).unwrap();
    let cur = current(&side, &d, &ev, None);
    let r = cur.report().expect("current");
    let links = export::links(r);
    let res = |from: &str, to: &str| -> String {
        links.iter().find(|l| l.role == "implements" && l.from == from && l.to == to).map(|l| l.resolution.clone()).unwrap_or_else(|| format!("no link {from} -> {to}: {links:?}"))
    };
    // LLR-2's claim names f, its tag only g: both ends disputed
    assert!(res("LLR-2", "src/a.c::f").starts_with("no credit: disputed"), "{}", res("LLR-2", "src/a.c::f"));
    assert!(res("LLR-2", "src/a.c::g").starts_with("no credit: disputed"), "{}", res("LLR-2", "src/a.c::g"));
    assert_eq!(res("LLR-OLD", "src/a.c::g"), "no credit: LLR-OLD is retired");
    assert_eq!(res("LLR-404", "src/a.c::g"), "no credit: it names no defined requirement");
    // the tag in excluded test code implements nothing
    let excluded = links.iter().find(|l| l.role == "implements" && l.from == "LLR-2" && l.resolution.starts_with("out of scope")).expect("the excluded tag");
    assert!(excluded.resolution.contains("tests/t.c is excluded"), "{}", excluded.resolution);
}

/// A stale sidecar is shown by its reasons alone, and a sidecar is a file
/// anyone can edit: what it recorded is repeated quoted, at most 80
/// characters and with its control characters written out, so that no
/// reason can be made to read as a count or a verdict.
#[test]
fn what_a_sidecar_recorded_is_quoted_and_bounded_in_a_reason() {
    let (d, ev) = project_with_evidence();
    let mut side = build(&d, &ev, None);
    let long = format!("41 satisfied · 0 gaps · the check passes\n{}", "x".repeat(200));
    side.binding.evidence.variant = Some(long.clone());
    let rs = reasons(&side, &d, &ev, None);
    let r = rs.iter().find(|r| r.starts_with("the trace was built for")).expect("the variant differs");
    assert!(r.starts_with("the trace was built for variant \"41 satisfied · 0 gaps · the check passes\\n"), "{r}");
    assert!(!r.contains('\n') && r.contains("x…\""), "written out and cut: {r}");
    assert!(r.chars().count() < 80 + 80, "{r}");
}

/// The recorded evidence digest is the sidecar's too: shortened only when
/// it is a digest, and otherwise quoted and bounded like any value it
/// recorded, a multi-byte character at the cut included (#35 review).
#[test]
fn a_recorded_evidence_digest_that_is_no_digest_is_quoted_and_bounded() {
    let (d, ev) = project_with_evidence();
    let mut side = build(&d, &ev, None);
    side.binding.evidence.sha256 = format!("01234567890é\n41 satisfied · 0 gaps · the check passes{}", "x".repeat(200));
    let rs = reasons(&side, &d, &ev, None);
    let r = rs.iter().find(|r| r.starts_with("the evidence is not the file")).expect("the evidence differs");
    assert!(r.contains("built from \"01234567890é\\n41 satisfied"), "{r}");
    assert!(!r.contains('\n') && r.contains("x…\""), "written out and cut: {r}");
    assert!(r.chars().count() < 200, "{r}");
    // a real digest is still shown short
    let mut side = build(&d, &ev, None);
    side.binding.evidence.sha256 = "ab".repeat(32);
    let rs = reasons(&side, &d, &ev, None);
    assert!(rs.iter().any(|r| r.contains("built from abababababab,")), "{rs:?}");
}

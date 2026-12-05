// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! The report's object-code MC/DC section and deciding tile
//! (object-mcdc-cli-and-viewer.md §5, §9; BF-OMCDC-070, 071, 074, 076).

mod common;

use butterfly_model::{Evidence, Resolutions};
use butterfly_view::report;
use common::omcdc;
use std::path::PathBuf;

fn render(ev: &Evidence, min_mcdc: Option<f64>) -> String {
    report::render_judged(ev, &Resolutions::default(), None, None, &[], min_mcdc)
}

/// The text of the deciding tile.
fn tile(html: &str) -> String {
    let at = html.find("<div class=\"tile deciding\">").expect("a deciding tile");
    let end = html[at..].find("</div>").unwrap();
    html[at..at + end].to_string()
}

fn sections(html: &str) -> Vec<usize> {
    html.match_indices("<h2>").map(|(i, _)| html[i + 4..].split('.').next().unwrap().parse().unwrap()).collect()
}

#[test]
fn the_fixtures_are_evidence_that_loads() {
    for (name, ev) in [("mixed", omcdc::mixed()), ("image G", omcdc::image_g()), ("states", omcdc::states())] {
        let ev: Evidence = serde_json::from_str(&serde_json::to_string(&ev).unwrap()).unwrap();
        ev.validate().unwrap_or_else(|e| panic!("{name}: {e}"));
        ev.check_summary_derivation().unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    let d = |ev: Evidence| {
        let d = ev.object_mcdc.unwrap().deciding;
        (d.numerator, d.denominator, d.conditionally_witnessed)
    };
    assert_eq!(d(omcdc::mixed()), (1, 2, 0));
    assert_eq!(d(omcdc::image_g()), (0, 2, 2));
    assert_eq!(d(omcdc::states()), (1, 3, 0));
}

/// The viewer's tests read these documents; a change to the fixtures above
/// must reach them. `BUTTERFLY_BLESS=1` rewrites them.
#[test]
fn object_mcdc_fixtures_are_the_committed_documents() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for (name, ev) in [
        ("object-mcdc-mixed.json", omcdc::mixed()),
        ("object-mcdc-image-g.json", omcdc::image_g()),
        ("object-mcdc-states.json", omcdc::states()),
        ("object-mcdc-same-symbol.json", omcdc::same_symbol()),
    ] {
        let want = serde_json::to_string_pretty(&ev).unwrap() + "\n";
        let path = dir.join(name);
        if std::env::var_os("BUTTERFLY_BLESS").is_some() {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, &want).unwrap();
        }
        let got = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(got == want, "{} is not the fixture the tests build: run with BUTTERFLY_BLESS=1", path.display());
    }
    // What the report shows for each fixture, so the viewer's tests can
    // hold the viewer to the same words (checklist B1, B3): the deciding
    // line as `DecidingView::text` gives it, and the categories per form.
    let mut expect = serde_json::Map::new();
    for (name, ev) in [("mixed", omcdc::mixed()), ("image-g", omcdc::image_g()), ("states", omcdc::states()), ("same-symbol", omcdc::same_symbol())] {
        let res = Resolutions::default();
        let o = ev.object_mcdc.as_ref().unwrap();
        let categories: serde_json::Map<String, serde_json::Value> =
            ["unique-cause", "masking"].iter().map(|f| (f.to_string(), serde_json::to_value(o.categories(f)).unwrap())).collect();
        let at50 = butterfly_ingest::gate::deciding(&ev, &res, Some(50.0), "--min-mcdc").unwrap();
        expect.insert(
            name.into(),
            serde_json::json!({
                "deciding": butterfly_ingest::gate::deciding(&ev, &res, None, "--min-mcdc").unwrap().text(),
                "decidingAt50": at50.text(),
                "categories": categories,
            }),
        );
    }
    // One rounding rule (review of d437262): exact half-tenths and either
    // side, which Rust's `{:.1}` and JavaScript's `toFixed(1)` round apart.
    let pairs = [(1usize, 16usize), (1, 8), (1, 3), (2, 3), (1, 2), (1, 1600), (3, 1600), (5, 32), (1, 6), (0, 7), (7, 7)];
    expect.insert("percent".into(), serde_json::json!(pairs.iter().map(|&(n, d)| serde_json::json!([n, d, butterfly_ingest::gate::pct_text(n, d)])).collect::<Vec<_>>()));
    let want = serde_json::to_string_pretty(&expect).unwrap() + "\n";
    let path = dir.join("object-mcdc-expected.json");
    if std::env::var_os("BUTTERFLY_BLESS").is_some() {
        std::fs::write(&path, &want).unwrap();
    }
    let got = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(got == want, "{} is not what the report gives: run with BUTTERFLY_BLESS=1", path.display());
}

/// B1: LLVM 100%, object trace 1/2, the saved object-trace policy at 90%.
#[test]
fn the_deciding_tile_shows_the_stored_fraction_beside_its_threshold() {
    let html = render(&omcdc::mixed(), None);
    let t = tile(&html);
    assert!(t.contains("1/2 (50%), failed against 90% (butterfly.toml)"), "{t}");
    assert!(t.contains("class=\" bad\""), "a failed verdict is drawn as one: {t}");
    assert!(t.contains("conditions of 1 declared decision, not reconciled against the build"), "{t}");
    // LLVM's 100% is still there, and says it does not decide.
    assert!(html.contains("MC/DC decisions (LLVM, informational)"));
    // The same 1/2 passes at 50% given on the command line, and says so.
    let t = tile(&render(&omcdc::mixed(), Some(50.0)));
    assert!(t.contains("1/2 (50%), passed against 50% (--min-mcdc)"), "{t}");
    assert!(!t.contains("butterfly.toml"), "{t}");
    // With no saved or given threshold: the fraction alone.
    let mut ev = omcdc::mixed();
    ev.mcdc_policy.as_mut().unwrap().threshold = None;
    ev.object_mcdc.as_mut().unwrap().policy.threshold = None;
    let t = tile(&render(&ev, None));
    assert!(t.contains("1/2 (50%)") && !t.contains("passed against") && !t.contains("failed against"), "{t}");
}

/// B1: image G gates at 0/2; its two conditionally witnessed conditions are
/// beside the fraction, never in it, and never drawn as proven.
#[test]
fn image_g_shows_zero_of_two_with_two_conditionally_witnessed_beside_it() {
    let html = render(&omcdc::image_g(), None);
    let t = tile(&html);
    assert!(t.contains("0/2 (0%)") && t.contains("+2 conditionally witnessed, not counted"), "{t}");
    assert!(!t.contains("passed against") && !t.contains("failed against"), "no threshold, no verdict: {t}");
    assert!(html.contains("conditionally witnessed, not counted</span>"));
    assert!(!html.contains("<span class=ok>proven</span>"), "nothing in image G is proven");
    // The exclusion it rests on, with who wrote and reviewed it.
    assert!(html.contains("REVIEW-0042") && html.contains("a reviewer") && html.contains("an author"));
    assert!(html.contains("<code>0x40080200–0x40080240</code> (64 B)"), "the excluded range");
    // Not anchored: said, not hidden.
    assert!(html.contains("not anchored to a function: its copies are in 2 functions"));
}

/// B2: a refusal, a copy that never ran, a contradicted copy and an
/// incomplete evaluation each have their own words.
#[test]
fn the_four_states_are_told_apart() {
    let html = render(&omcdc::states(), None);
    assert!(html.contains("refused at mapping (shape-differs)</span>: edge to 0x40080400 leaves the function"));
    assert!(html.contains("never executed in this start"));
    assert!(html.contains("<span class=bad>contradicted</span>: the entry check failed at 0x40080004"));
    assert!(html.contains("<span class=warn>1 incomplete</span>"));
    // The checks are shown as they are: none that did not run reads passed.
    let row = |run: &str| {
        // the copy's table follows the starts table
        let at = html.rfind(&format!("<tr><td><code>{run}</code></td><td>")).unwrap_or_else(|| panic!("{run}"));
        html[at..at + html[at..].find("</tr>").unwrap()].to_string()
    };
    let never = row("inv-2");
    assert!(!never.contains("passed") && !never.contains("failed"), "{never}");
    assert_eq!(never.matches("unavailable</span>").count(), 4, "{never}");
    assert!(never.contains("inapplicable"), "{never}");
    let contra = row("inv-3");
    assert!(contra.contains("<span class=bad>failed</span>") && !contra.contains("passed"), "{contra}");
    let ok = row("inv-1");
    assert_eq!(ok.matches("passed</span>").count(), 4, "outcome, operands, path and entry: {ok}");
    assert!(ok.contains("inapplicable"), "template: {ok}");
}

/// B3: every category of §9.4, per form; justified is 0 by policy and the
/// two this milestone cannot establish say so instead of showing 0.
#[test]
fn the_summary_categories_are_delivered_or_marked_not_available() {
    let html = render(&omcdc::states(), None);
    let at = html.find("Summary categories (BF-OMCDC-071)").unwrap();
    let table = &html[at..at + html[at..].find("</table>").unwrap()];
    assert!(table.contains("<th>masking (deciding form)</th>"), "{table}");
    let row = |name: &str| {
        let i = table.find(&format!("<tr><td>{name}</td>")).unwrap_or_else(|| panic!("{name}"));
        table[i..i + table[i..].find("</tr>").unwrap()].to_string()
    };
    for (name, n) in [
        ("inventoried", "2"),
        ("accepted", "1"),
        ("refused", "1"),
        ("absent", "0"),
        ("outcome-check-dependent", "0"),
        ("conditions proven", "1"),
        ("conditions conditionally witnessed", "0"),
        ("conditions unproven", "2"),
        ("justified", "0"),
    ] {
        assert!(row(name).contains(&format!("<td>{n}</td><td>{n}</td>")), "{name}: {}", row(name));
    }
    assert!(row("refused").contains("shape-differs 1"));
    assert!(row("justified").contains("0 by policy"));
    for name in ["not analysed", "not flight code"] {
        let r = row(name);
        assert_eq!(r.matches("not available</td>").count(), 2, "{r}");
        assert!(!r.contains("<td>0</td>"), "{r}");
    }
}

/// B2: the flight-object label only where the flight ELF was verified;
/// QEMU named as where it ran.
#[test]
fn the_flight_label_is_given_only_to_a_verified_campaign() {
    let html = render(&omcdc::mixed(), None);
    assert!(html.contains("Source-level MC/DC measured on flight object code (emulator)"));
    assert!(html.contains("Executed under QEMU, an emulator, not the target computer."));
    let mut ev = omcdc::mixed();
    let o = ev.object_mcdc.as_mut().unwrap();
    o.refused_input = Some("no object of this ingest is the campaign's flight ELF".into());
    for d in &mut o.decisions {
        d.results = butterfly_model::object_mcdc::ObjectMcdc::derive(d, true, true);
    }
    o.deciding = o.deciding_of();
    let html = render(&ev, None);
    assert!(!html.contains("measured on flight object code"));
    assert!(html.contains("The object-trace input was refused</b>: no object of this ingest is the campaign"));
    let t = tile(&html);
    assert!(t.contains("not attested, failed against 90% (butterfly.toml)"), "fails at any threshold: {t}");
}

#[test]
fn the_object_section_is_numbered_among_the_sections_present() {
    for ev in [omcdc::mixed(), omcdc::image_g()] {
        let html = render(&ev, None);
        let n = sections(&html);
        assert_eq!(n, (1..=n.len()).collect::<Vec<_>>());
        assert!(html.contains(". Object-code MC/DC, measured under QEMU"));
    }
}

/// B3: evidence with no saved policy (every `/1` file) shows no deciding
/// tile and no object section: its report is what it was.
#[test]
fn evidence_without_a_policy_reports_as_before() {
    let mut ev = omcdc::mixed();
    ev.schema = butterfly_model::SCHEMA_V1.into();
    ev.object_mcdc = None;
    ev.mcdc_policy = None;
    ev.validate().unwrap();
    let html = render(&ev, None);
    assert!(!html.contains("tile deciding") && !html.contains("Object-code MC/DC, measured under QEMU"));
    assert!(html.contains("MC/DC decisions · obj 5"));
    assert_eq!(html, report::render(&ev, &Resolutions::default(), None, None));
    // A threshold given for it judges LLVM, and says so.
    let t = tile(&render(&ev, Some(90.0)));
    assert!(t.contains("2/2 (100%), passed against 90% (--min-mcdc)") && t.contains("LLVM MC/DC"), "{t}");
}

/// The saved policy selects object-trace but the evidence holds none: no
/// fraction, and LLVM's is not shown in its place.
#[test]
fn an_object_policy_without_object_evidence_attests_nothing() {
    let mut ev = omcdc::mixed();
    ev.object_mcdc = None;
    let html = render(&ev, None);
    let t = tile(&html);
    assert!(t.contains("not attested, failed against 90% (butterfly.toml)"), "{t}");
    assert!(!t.contains("2/2"), "{t}");
    assert!(html.contains("holds no object-trace MC/DC: no fraction is attested"));
}

/// `serve --min-mcdc N`: the viewer is told the threshold (it judges and
/// names it), and the served report is judged against it too (§5).
#[test]
fn serve_min_mcdc_reaches_the_viewer_and_the_served_report() {
    use std::io::{Read, Write};
    let dir = tempfile::tempdir().unwrap();
    let ev = dir.path().join("evidence.json");
    std::fs::write(&ev, serde_json::to_string(&omcdc::mixed()).unwrap()).unwrap();
    let get = |port: u16, path: &str| -> Option<String> {
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).ok()?;
        write!(s, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n").ok()?;
        let mut b = String::new();
        s.read_to_string(&mut b).ok()?;
        b.starts_with("HTTP/1.1 200").then_some(b)
    };
    for (min, variants, verdict) in [(Some(50.0), "\"minMcdc\":50.0", "passed against 50% (--min-mcdc)"), (None, "\"minMcdc\":null", "failed against 90% (butterfly.toml)")] {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let o = butterfly_view::ServeOptions {
            listen: format!("127.0.0.1:{port}"),
            allow_remote: false,
            insecure_http: false,
            read_only: true,
            token: None,
            allow_unauthenticated_remote: false,
            source_root: Some(dir.path().to_path_buf()),
            repo: None,
            min_mcdc: min,
        };
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let task = rt.spawn(butterfly_view::serve(vec![ev.clone()], dir.path().join("resolutions.json"), o));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let body = loop {
            if let Some(b) = get(port, "/api/variants") {
                break b;
            }
            assert!(!task.is_finished() && std::time::Instant::now() < deadline, "the server did not start");
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert!(body.contains(variants), "{body}");
        let report = get(port, "/api/report").expect("the served report");
        assert!(tile(&report).contains(verdict), "{}", tile(&report));
        rt.shutdown_background();
    }
}

/// Copies that share a symbol are told apart by their identity: each
/// witness pair and each copy's table name the copy, not just the symbol
/// (review of d437262).
#[test]
fn copies_that_share_a_symbol_are_named_by_identity() {
    let ev = omcdc::same_symbol();
    ev.validate().unwrap();
    let html = render(&ev, None);
    for id in ["guard#if@guard:", "guard#if@guard@0x10:"] {
        assert_eq!(html.matches(&format!("<span class=muted>{id}</span>")).count(), 4, "one pair per condition and form: {id}");
    }
    assert!(html.contains("<b>Copy</b> <code>guard#if@guard@0x10</code> (symbol <code>guard</code>)"));
    // The function matrix gives guard's share, and LLVM's column says it is
    // informational under the object-trace policy.
    assert!(html.contains("<th>MC/DC (LLVM, informational)</th><th>object MC/DC share (masking)</th>"));
    assert!(html.contains("<td>2/2</td><td>2/2</td>"), "LLVM 2/2, then the object share 2/2");
}

/// One rounding rule, and the gate on the exact ratio: 1/16 is 6.25%,
/// shown as 6.3%, and still fails a 6.3% floor.
#[test]
fn a_half_tenth_rounds_up_and_the_gate_judges_the_exact_ratio() {
    use butterfly_ingest::gate::pct_text;
    assert_eq!(pct_text(1, 16), "6.3%");
    assert_eq!(pct_text(1, 2001), "0%");
    assert_eq!(pct_text(1, 2000), "0.1%");
    assert_eq!(pct_text(1, 1999), "0.1%");
    assert_eq!(pct_text(1, 8), "12.5%");
    assert_eq!(pct_text(1, 1600), "0.1%");
    assert_eq!(pct_text(1, 3), "33.3%");
    assert_eq!(pct_text(2, 3), "66.7%");
    assert_eq!(pct_text(1, 2), "50%");
    let mut ev = omcdc::mixed();
    let o = ev.object_mcdc.as_mut().unwrap();
    o.deciding.numerator = 1;
    o.deciding.denominator = 16;
    let v = butterfly_ingest::gate::deciding(&ev, &Resolutions::default(), Some(6.3), "--min-mcdc").unwrap();
    assert_eq!(v.fraction(), "1/16 (6.3%)");
    assert_eq!(v.passed, Some(false), "6.25 < 6.3: the ratio decides, not the rounded text");
}

// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! A source-to-object review stays with the compiled function it was of when
//! a rebuild swaps two overloads (#22 review), end to end on a real C++
//! build.
//!
//! `template <class T> int step(T)` at `int` and `template <class T> int
//! step(int)` both demangle to `int flight::step<int>(int)`; their symbols,
//! `_ZN6flight4stepIiEEiT_` and `_ZN6flight4stepIiEEii`, differ. Both bodies
//! start at the same column, so when the second commit swaps them, each
//! stands exactly where the other stood. A review keyed by position would
//! pass to the sibling, and the blocker for the changed reviewed function
//! would name the sibling instead -- with the gate still exiting 3, which
//! hid it. Keyed by symbol, file and text, the review is saved through the
//! server's write path (the viewer's). After the swap it credits neither
//! function, and the report's unmatched review and `impact --json`'s blocker
//! both name the reviewed symbol, and only it.
//!
//! Needs clang++ with its own llvm-profdata and llvm-cov
//! (`examples/llvm-env.sh`), and git: what the C++ examples need.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const NAME: &str = "int flight::step<int>(int)";
const REVIEWED: &str = "_ZN6flight4stepIiEEii";
const SIBLING: &str = "_ZN6flight4stepIiEEiT_";

// The same column for both bodies (`T   x` is as wide as `int x`): after
// the swap each is where the other was, to the column.
const V1: &str = "namespace flight {
template <class T> int step(T   x) { return x + 1; }

template <class T> int step(int x) { return x * 2; }
}
int main() { return flight::step(1) + flight::step<int>(2) - 6; }
";
const V2: &str = "namespace flight {
template <class T> int step(int x) { return x * 3; }

template <class T> int step(T   x) { return x + 1; }
}
int main() { return flight::step(1) + flight::step<int>(2) - 8; }
";

fn butterfly(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_butterfly")).args(args).current_dir(dir).output().expect("spawn butterfly")
}

fn ok(o: Output, what: &str) -> Output {
    assert!(o.status.success(), "{what}: {}\n{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    o
}

/// llvm-profdata and llvm-cov of the clang++ that compiles, as the examples
/// find them.
fn tools() -> Option<(PathBuf, PathBuf)> {
    let env = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/llvm-env.sh");
    let o = Command::new("sh").arg("-c").arg(format!(". '{}' && printf '%s\\n%s' \"$LLVM_PROFDATA\" \"$LLVM_COV\"", env.display())).env("LLVM_FROM", "clang++").output().ok()?;
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    let (pd, cov) = out.split_once('\n')?;
    (o.status.success() && Path::new(pd).exists() && Path::new(cov).exists()).then(|| (PathBuf::from(pd), PathBuf::from(cov)))
}

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git").args(args).current_dir(dir).output().expect("spawn git");
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

/// Compile and run `flight.cpp` as it is now, and ingest it with its object
/// code into `dir/<tag>.json`.
fn build(dir: &Path, (profdata, cov): &(PathBuf, PathBuf), tag: &str) -> butterfly_model::Evidence {
    let b = dir.join(tag);
    fs::create_dir_all(&b).unwrap();
    let exe = b.join("flight");
    let st = Command::new("clang++").args(["-g", "-O0", "-fprofile-instr-generate", "-fcoverage-mapping", "flight.cpp", "-o"]).arg(&exe).current_dir(dir).status().unwrap();
    assert!(st.success(), "clang++");
    let st = Command::new(&exe).env("LLVM_PROFILE_FILE", b.join("f.profraw")).status().unwrap();
    assert!(st.success(), "the program exits 0");
    let st = Command::new(profdata).arg("merge").arg("-o").arg(b.join("f.profdata")).arg(b.join("f.profraw")).status().unwrap();
    assert!(st.success(), "llvm-profdata");
    let o = Command::new(cov).arg("export").arg(&exe).arg(format!("-instr-profile={}", b.join("f.profdata").display())).output().unwrap();
    assert!(o.status.success(), "llvm-cov export");
    fs::write(b.join("coverage.json"), o.stdout).unwrap();
    if cfg!(target_os = "macos") {
        // the object's line table lives in its dSYM
        let _ = Command::new("dsymutil").arg(&exe).output();
    }
    let bin = cov.parent().unwrap();
    let out = dir.join(format!("{tag}.json"));
    ok(
        butterfly(
            dir,
            &[
                "ingest",
                "--coverage",
                b.join("coverage.json").to_str().unwrap(),
                "--object",
                exe.to_str().unwrap(),
                "--source-root",
                dir.to_str().unwrap(),
                "--llvm-bin",
                bin.to_str().unwrap(),
                "-o",
                out.to_str().unwrap(),
            ],
        ),
        "ingest",
    );
    serde_json::from_str(&fs::read_to_string(&out).unwrap()).unwrap()
}

fn by_symbol<'a>(ev: &'a butterfly_model::Evidence, sym: &str) -> &'a butterfly_model::Function {
    ev.functions.iter().find(|f| f.mangled == sym).unwrap_or_else(|| panic!("no function {sym}"))
}

/// The stale-review blockers of `impact --json`, by the symbol each names,
/// and the exit status of the blocker gate.
fn stale_reviews(dir: &Path, evidence: &str, ev: &butterfly_model::Evidence) -> (Vec<String>, Option<i32>) {
    let o = butterfly(dir, &["impact", evidence, "--resolutions", "resolutions.json", "--fail-on", "blocker", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("impact --json: {e}: {}", String::from_utf8_lossy(&o.stderr)));
    let syms = v["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|x| x["kind"] == "stale-review")
        .map(|x| ev.functions[x["functionId"].as_u64().unwrap() as usize].mangled.clone())
        .collect();
    (syms, o.status.code())
}

/// The report's reviewed functions: the compiled symbol of each row of its
/// review table, with the verdict.
fn report_reviews(dir: &Path, evidence: &str) -> String {
    ok(butterfly(dir, &["report", evidence, "--resolutions", "resolutions.json", "-o", "report.html"]), "report");
    fs::read_to_string(dir.join("report.html")).unwrap()
}

#[test]
fn a_review_stays_with_its_compiled_function_when_overloads_swap() {
    let Some(tools) = tools() else {
        butterfly_testsupport::fixture_missing("clang++ with its own llvm-profdata and llvm-cov (examples/llvm-env.sh)");
        return;
    };
    let dir = butterfly_testsupport::scratch_dir("review-ownership").canonicalize().unwrap();
    git(&dir, &["init", "-q"]);
    git(&dir, &["config", "user.email", "t@example.invalid"]);
    git(&dir, &["config", "user.name", "t"]);
    git(&dir, &["config", "commit.gpgsign", "false"]);
    fs::write(dir.join("flight.cpp"), V1).unwrap();
    git(&dir, &["add", "flight.cpp"]);
    git(&dir, &["commit", "-qm", "ABC-1: two overloads"]);
    let v1 = git(&dir, &["rev-parse", "HEAD"]);

    // ---- build 1: both demangle alike, at the same column ----
    let ev1 = build(&dir, &tools, "ev1");
    let (r1, s1) = (by_symbol(&ev1, REVIEWED), by_symbol(&ev1, SIBLING));
    assert_eq!((r1.name.as_str(), s1.name.as_str()), (NAME, NAME), "the two demangle alike");
    assert_eq!(r1.col_start, s1.col_start, "and start at the same column");
    assert!(r1.object.is_some() && s1.object.is_some(), "each has its object code");
    let ix = butterfly_model::S2oIndex::new(&ev1);
    let key = ix.key(r1.id).to_string();
    assert_eq!(
        key,
        format!("s2o:{NAME}|sym:{REVIEWED}|flight.cpp|h:{:016x}", butterfly_model::source_text_hash(&ev1, r1)),
        "the review is keyed by the symbol inspected, its file and its text"
    );

    // saved through the write path the viewer uses
    fs::copy(dir.join("ev1.json"), dir.join("evidence.json")).unwrap();
    let mut srv = common::serve(Command::new(env!("CARGO_BIN_EXE_butterfly")).arg("serve").arg(dir.join("evidence.json")).current_dir(&dir));
    let body =
        serde_json::json!({"key": key, "category": "traceable", "justification": "object listing compared", "author": "me", "date": "2026-11-30", "object": r1.object_fingerprint})
            .to_string();
    let (status, reply) = common::request(&mut srv, "POST", "/api/resolutions", &[("Content-Type", "application/json")], &body);
    srv.stop();
    assert_eq!(status, 200, "{reply}");

    // ---- control: the same build, nothing changed ----
    ok(butterfly(&dir, &["changes", "ev1.json", "--since", &v1, "--repo", dir.to_str().unwrap(), "--cache", "c1.json"]), "changes v1");
    let ev1: butterfly_model::Evidence = serde_json::from_str(&fs::read_to_string(dir.join("ev1.json")).unwrap()).unwrap();
    let ix = butterfly_model::S2oIndex::new(&ev1);
    assert!(ix.is_credited(&key) && ix.key(by_symbol(&ev1, REVIEWED).id) == key, "the reviewed function has the credit");
    assert_ne!(ix.key(by_symbol(&ev1, SIBLING).id), key, "the sibling has none");
    assert_eq!(stale_reviews(&dir, "ev1.json", &ev1), (vec![], Some(0)), "nothing changed: no stale review");
    let html = report_reviews(&dir, "ev1.json");
    assert!(html.contains(&format!("<td class=mono>{REVIEWED}</td><td>traceable</td>")), "the report's verdict is the reviewed symbol's");
    assert!(!html.contains(&format!("<td class=mono>{SIBLING}</td><td>traceable</td>")), "and not the sibling's");

    // ---- build 2: the overloads swapped, the reviewed one changed ----
    fs::write(dir.join("flight.cpp"), V2).unwrap();
    git(&dir, &["commit", "-qam", "ABC-2: swap the overloads, change step(int)"]);
    let ev2 = build(&dir, &tools, "ev2");
    let r2 = by_symbol(&ev2, REVIEWED);
    assert_eq!((r2.line_start, r2.col_start), (s1.line_start, s1.col_start), "the reviewed one now stands where the sibling stood");
    ok(butterfly(&dir, &["changes", "ev2.json", "--since", &v1, "--repo", dir.to_str().unwrap(), "--cache", "c2.json"]), "changes v2");
    let ev2: butterfly_model::Evidence = serde_json::from_str(&fs::read_to_string(dir.join("ev2.json")).unwrap()).unwrap();
    let ix = butterfly_model::S2oIndex::new(&ev2);
    assert!(!ix.is_credited(&key), "credits no function: the sibling inherits nothing from the position, and the reviewed one has changed");
    assert_eq!(ix.resolve(&key), butterfly_model::S2oOwner::Identified(by_symbol(&ev2, REVIEWED).id), "but it is still the reviewed function's, by its symbol");
    let (stale, code) = stale_reviews(&dir, "ev2.json", &ev2);
    assert_eq!(stale, vec![REVIEWED.to_string()], "one stale-review blocker, on the changed reviewed function");
    assert_eq!(code, Some(3), "the blocker gate fails");
    let html = report_reviews(&dir, "ev2.json");
    assert!(!html.contains(&format!("<td class=mono>{REVIEWED}</td><td>traceable</td>")), "the changed function is not reported reviewed");
    assert!(!html.contains(&format!("<td class=mono>{SIBLING}</td><td>traceable</td>")), "the sibling stays unreviewed in the report");
    assert!(html.contains("1 saved review(s) credit no function"), "the review is listed as unmatched");
    let unmatched = &html[html.find("1 saved review(s) credit no function").unwrap()..];
    let row = &unmatched[..unmatched.find("</tr></table>").unwrap()];
    assert!(row.contains(REVIEWED) && !row.contains(SIBLING), "against the reviewed symbol only: {row}");
    let _ = fs::remove_dir_all(&dir);
}

/// #22 review: a source move can change the instructions reviewed. Two
/// lines inserted above `line_value() { return __LINE__; }` change the
/// constant it returns with no line of it changed, so git names no change;
/// `fixed_value() { return 42; }` compiles alike. Both reviews are saved
/// through the server's write path, which stamps each with its function's
/// object fingerprint. On the unchanged build both are current. After the
/// insertion only line_value's is withdrawn -- in the report and from the
/// credit -- and `impact --json` names its symbol in the one stale-review
/// blocker, exiting 3; fixed_value keeps its review.
#[test]
fn a_review_is_withdrawn_when_a_move_changes_the_object_code_reviewed() {
    let Some(tools) = tools() else {
        butterfly_testsupport::fixture_missing("clang++ with its own llvm-profdata and llvm-cov (examples/llvm-env.sh)");
        return;
    };
    const LINE: &str = "_Z10line_valuev";
    const FIXED: &str = "_Z11fixed_valuev";
    let v1 = "int line_value() { return __LINE__; }\nint fixed_value() { return 42; }\nint main() { return line_value() + fixed_value() - 43; }\n";
    let v2 = format!("// two lines inserted above\n//\n{}", v1.replace("- 43;", "- 45;"));
    let dir = butterfly_testsupport::scratch_dir("review-object").canonicalize().unwrap();
    git(&dir, &["init", "-q"]);
    git(&dir, &["config", "user.email", "t@example.invalid"]);
    git(&dir, &["config", "user.name", "t"]);
    git(&dir, &["config", "commit.gpgsign", "false"]);
    fs::write(dir.join("flight.cpp"), v1).unwrap();
    git(&dir, &["add", "flight.cpp"]);
    git(&dir, &["commit", "-qm", "ABC-1: two values"]);
    let base = git(&dir, &["rev-parse", "HEAD"]);

    let ev1 = build(&dir, &tools, "ev1");
    let ix = butterfly_model::S2oIndex::new(&ev1);
    let keys: Vec<String> = [LINE, FIXED].iter().map(|s| ix.key(by_symbol(&ev1, s).id).to_string()).collect();
    fs::copy(dir.join("ev1.json"), dir.join("evidence.json")).unwrap();
    let mut srv = common::serve(Command::new(env!("CARGO_BIN_EXE_butterfly")).arg("serve").arg(dir.join("evidence.json")).current_dir(&dir));
    for (k, s) in keys.iter().zip([LINE, FIXED]) {
        let body = serde_json::json!({"key": k, "category": "traceable", "justification": "object listing compared", "author": "me", "date": "2026-11-30", "object": by_symbol(&ev1, s).object_fingerprint}).to_string();
        let (status, reply) = common::request(&mut srv, "POST", "/api/resolutions", &[("Content-Type", "application/json")], &body);
        assert_eq!(status, 200, "{reply}");
    }
    srv.stop();
    let res: butterfly_model::Resolutions = serde_json::from_str(&fs::read_to_string(dir.join("resolutions.json")).unwrap()).unwrap();
    assert!(res.entries.iter().all(|e| e.object.is_some()), "each review is stamped with the object code reviewed");

    // ---- unchanged: both current ----
    ok(butterfly(&dir, &["changes", "ev1.json", "--since", &base, "--repo", dir.to_str().unwrap(), "--cache", "c1.json"]), "changes v1");
    let ev1: butterfly_model::Evidence = serde_json::from_str(&fs::read_to_string(dir.join("ev1.json")).unwrap()).unwrap();
    let ix = butterfly_model::S2oIndex::new(&ev1);
    assert!(res.entries.iter().all(|e| ix.credits(e)), "both reviews are current");
    assert_eq!(stale_reviews(&dir, "ev1.json", &ev1), (vec![], Some(0)));
    let html = report_reviews(&dir, "ev1.json");
    for s in [LINE, FIXED] {
        assert!(html.contains(&format!("<td class=mono>{s}</td><td>traceable</td>")), "{s} reported reviewed");
    }

    // ---- two lines inserted above, rebuilt ----
    fs::write(dir.join("flight.cpp"), v2).unwrap();
    git(&dir, &["commit", "-qam", "ABC-2: two lines above"]);
    let ev2 = build(&dir, &tools, "ev2");
    let (l1, l2) = (by_symbol(&ev1, LINE), by_symbol(&ev2, LINE));
    assert_ne!(l1.object_fingerprint, l2.object_fingerprint, "line_value's instructions changed");
    assert_eq!(by_symbol(&ev1, FIXED).object_fingerprint, by_symbol(&ev2, FIXED).object_fingerprint, "fixed_value's did not");
    ok(butterfly(&dir, &["changes", "ev2.json", "--since", &base, "--repo", dir.to_str().unwrap(), "--cache", "c2.json"]), "changes v2");
    let ev2: butterfly_model::Evidence = serde_json::from_str(&fs::read_to_string(dir.join("ev2.json")).unwrap()).unwrap();
    assert!(by_symbol(&ev2, LINE).commits.is_empty(), "git names no change to line_value");
    let ix = butterfly_model::S2oIndex::new(&ev2);
    let credits = |s: &str| res.entries.iter().any(|e| ix.owner(&e.key) == Some(by_symbol(&ev2, s).id) && ix.credits(e));
    assert!(!credits(LINE), "line_value's review is withdrawn");
    assert!(credits(FIXED), "fixed_value's stands");
    let (stale, code) = stale_reviews(&dir, "ev2.json", &ev2);
    assert_eq!(stale, vec![LINE.to_string()], "one stale-review blocker, naming line_value");
    assert_eq!(code, Some(3), "the blocker gate fails");
    let html = report_reviews(&dir, "ev2.json");
    assert!(!html.contains(&format!("<td class=mono>{LINE}</td><td>traceable</td>")), "line_value is not reported reviewed");
    assert!(html.contains(&format!("<td class=mono>{FIXED}</td><td>traceable</td>")), "fixed_value is");
    assert!(html.contains("the object code has changed since it was reviewed"), "and the report says why");

    // ---- a cached impact is never shown against other fingerprints ----
    // Re-reviewed: the same records, line_value's stamped with its new
    // object code. The two sidecars differ only in that fingerprint.
    let mut redone = res.clone();
    let fp2 = by_symbol(&ev2, LINE).object_fingerprint.clone();
    for e in &mut redone.entries {
        if ix.owner(&e.key) == Some(by_symbol(&ev2, LINE).id) {
            e.object = fp2.clone();
        }
    }
    fs::write(dir.join("old.json"), serde_json::to_vec(&res).unwrap()).unwrap();
    fs::write(dir.join("new.json"), serde_json::to_vec(&redone).unwrap()).unwrap();
    // what a fresh impact says for a sidecar: its blockers, and line_value's
    let fresh = |sidecar: &str| {
        let o = butterfly(&dir, &["impact", "ev2.json", "--resolutions", sidecar, "--json"]);
        let v: serde_json::Value = serde_json::from_slice(&o.stdout).expect("impact --json");
        let line = v["obligations"].as_array().unwrap().iter().filter(|x| x["kind"] == "stale-review").count();
        (v["bySeverity"]["blocker"].as_u64().unwrap(), line)
    };
    let (old_blockers, old_stale) = fresh("old.json");
    let (new_blockers, new_stale) = fresh("new.json");
    assert_eq!((old_stale, new_stale), (1, 0), "only the old fingerprint leaves line_value's review stale");
    assert_eq!(old_blockers, new_blockers + 1);
    for (written, exported, expect) in [("new.json", "old.json", old_blockers), ("old.json", "new.json", new_blockers)] {
        ok(butterfly(&dir, &["impact", "ev2.json", "--resolutions", written, "--write"]), "impact --write");
        ok(butterfly(&dir, &["report", "ev2.json", "--resolutions", exported, "-o", "report.html"]), "report");
        let html = fs::read_to_string(dir.join("report.html")).unwrap();
        assert!(
            html.contains(&format!("<span class=bad>{expect} blocker</span>")),
            "impact saved with {written}, report exported with {exported}: the count is a fresh impact's for {exported} ({expect})"
        );
        assert!(html.contains("Change impact recomputed for this report"), "and says the saved result was out of date");
    }
    let _ = fs::remove_dir_all(&dir);
}

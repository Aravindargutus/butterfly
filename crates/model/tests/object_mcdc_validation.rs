// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Object-code MC/DC evidence as it is saved and reloaded
//! (docs/design/object-mcdc-cli-and-viewer.md §4.5, §7.1, §7.3).
//!
//! The section here has image G's shape: the guard decision `a && b` with
//! two compiled copies (`guarded` and `guarded_cold`), each holding a pair
//! for both conditions under both forms, and an inventory that relied on the
//! justification for `guarded_cold`'s code (the core fixture in
//! crates/omcdc/tests/copies.rs gives proven [F, F] and proven_if_accepted
//! [T, T] for that mapping).

use butterfly_model::object_mcdc::*;

const RUN: &str = "inv-1";
/// The justification for guarded_cold's code, and its identity.
fn exclusion() -> Exclusion {
    let e = butterfly_omcdc::map::Exclusion {
        addr: 0x4008_0200,
        len: 64,
        sha256: "b".repeat(64),
        reason: "library object without debug information; holds no decision".into(),
        evidence: "REVIEW-0042".into(),
        author: "an author".into(),
        reviewer: "a reviewer".into(),
        date: "2026-12-02".into(),
    };
    Exclusion {
        identity: butterfly_omcdc::project::exclusion_identity(&e),
        addr: e.addr,
        len: e.len,
        sha256: e.sha256,
        reason: e.reason,
        evidence: e.evidence,
        author: e.author,
        reviewer: e.reviewer,
        date: e.date,
    }
}

fn chk(state: &str, count: u64) -> Check {
    Check { state: state.into(), count, reason: (state != "passed").then(|| format!("{state} in the fixture")) }
}

fn eval(copy: &str, at: u64, values: [Value; 2], outcome: bool) -> Evaluation {
    Evaluation {
        id: EvalRef { run_id: RUN.into(), copy: copy.into(), records: (at, at + 3) },
        ordinal: 1,
        test: "t::guard".into(),
        values: values.to_vec(),
        outcome,
        passed: true,
        traced: true,
        eligible: true,
        reason: None,
    }
}

fn r(e: &Evaluation) -> EvalRef {
    e.id.clone()
}

/// Image G's shape, relying on the exclusion or not.
fn section(relied: bool) -> ObjectMcdc {
    use Value::*;
    let mut evaluations = Vec::new();
    let mut copies = Vec::new();
    for (n, copy) in ["guard#if@guarded", "guard#if@guarded_cold"].into_iter().enumerate() {
        let base = 100 * (n as u64 + 1);
        let tt = eval(copy, base, [Observed(true), Observed(true)], true);
        let tf = eval(copy, base + 10, [Observed(true), Observed(false)], false);
        let fx = eval(copy, base + 20, [Observed(false), NotEvaluated], false);
        let mut witnesses = Vec::new();
        for form in ["unique-cause", "masking"] {
            witnesses.push(Witness { form: form.into(), condition: 0, pair: Some((r(&tt), r(&fx))) });
            witnesses.push(Witness { form: form.into(), condition: 1, pair: Some((r(&tt), r(&tf))) });
        }
        let checks = Checks { outcome: chk("passed", 3), operands: chk("passed", 5), path: chk("passed", 3), template: chk("inapplicable", 0), entry: chk("passed", 5) };
        copies.push(Copy {
            id: copy.into(),
            symbol: copy.split('@').nth(1).unwrap().into(),
            points: vec![Point { addr: 0x4008_0000 + base, role: "condition".into(), condition: Some(0) }],
            boots: vec![CopyBoot { run_id: RUN.into(), executed: true, complete: 3, incomplete: 0, contradicted: None, checks }],
            witnesses,
        });
        evaluations.extend([tt, tf, fx]);
    }
    evaluations.sort_by(|a, b| a.id.cmp(&b.id));
    let mut d = Decision {
        id: "guard#if".into(),
        file: "src/main.rs".into(),
        text: "a && b".into(),
        conditions: vec![Condition { index: 0, line: 20, cols: (28, 28) }, Condition { index: 1, line: 20, cols: (33, 37) }],
        function_id: None,
        anchor: Some("its copies are in 2 functions: not anchored to one".into()),
        refused: None,
        relied_on: if relied { vec![exclusion().identity] } else { Vec::new() },
        copies,
        evaluations,
        results: Vec::new(),
    };
    d.results = ObjectMcdc::derive(&d, true, false);
    let mut o = ObjectMcdc {
        policy: Policy { source: "object-trace".into(), form: "masking".into(), scope: "declared".into(), justifications: vec![], test_image_equivalence: false, threshold: None },
        campaign: Campaign {
            invocation: "inv".into(),
            elf_sha256: "e".into(),
            decisions_sha256: "d".into(),
            exclusions_sha256: relied.then(|| "x".into()),
            declared_set_sha256: "s".into(),
            plan_sha256: "p".into(),
            campaign_sha256: "c".into(),
            manifest_sha256: "m".into(),
            results_sha256: "r".into(),
            decoder_version: "LLVM version 22".into(),
            decoder_sha256: "o".into(),
            opt_level: "0".into(),
            opt_level_from: "build-info.txt RUSTFLAGS".into(),
            archive_index_sha256: "a".repeat(64),
        },
        configuration: Some(Configuration {
            qemu_sha256: "q".into(),
            plugin_sha256: "g".into(),
            machine: "virt".into(),
            cpu: "cortex-a57".into(),
            options: "M;cpu".into(),
            plugin_api: 6,
            approval: Some("approved".into()),
        }),
        exclusions: if relied { vec![exclusion()] } else { Vec::new() },
        boots: vec![
            Boot { run_id: "inv-0".into(), ordinal: 0, test: None, status: None, traced: false, reconstructed: false, note: "listing".into() },
            Boot { run_id: RUN.into(), ordinal: 1, test: Some("t::guard".into()), status: Some("pass".into()), traced: true, reconstructed: true, note: "reconstructed".into() },
        ],
        decisions: vec![d],
        refused_input: None,
        ignored_files: Vec::new(),
        deciding: Deciding { numerator: 0, denominator: 0, conditionally_witnessed: 0, unknown: None },
        caveats: Vec::new(),
    };
    o.deciding = o.deciding_of();
    o
}

fn reload(o: &ObjectMcdc) -> ObjectMcdc {
    serde_json::from_str(&serde_json::to_string(o).unwrap()).unwrap()
}

#[test]
fn object_mcdc_guarded_cold_exclusion_stays_conditional() {
    let o = section(true);
    for o in [o.clone(), reload(&o)] {
        o.check().unwrap();
        let d = &o.decisions[0];
        // Both copies keep their witnesses for both conditions under both
        // forms, and the exclusion they rest on.
        assert!(d.copies.iter().all(|c| c.witnesses.len() == 4 && c.witnesses.iter().all(|w| w.pair.is_some())));
        assert_eq!(d.relied_on, [exclusion().identity]);
        assert!(d.results.iter().all(|r| r.result == Outcome::ConditionallyWitnessed), "{:?}", d.results);
        // The gate: 0/2, with 2 conditionally witnessed beside it.
        assert_eq!((o.deciding.numerator, o.deciding.denominator, o.deciding.conditionally_witnessed), (0, 2, 2));
    }
    // A saved unconditional 2/2 with the dependency kept is refused.
    let mut t = section(true);
    for r in &mut t.decisions[0].results {
        r.result = Outcome::Proven;
    }
    t.deciding = t.deciding_of();
    assert_eq!((t.deciding.numerator, t.deciding.denominator), (2, 2));
    assert!(t.check().unwrap_err().contains("stored results are not the ones"));
    // So is a saved fraction alone changed to 2/2.
    let mut t = section(true);
    t.deciding.numerator = 2;
    assert!(t.check().unwrap_err().contains("deciding"));
    // A changed rationale under the old identity is refused, and so is the
    // same exclusion listed twice.
    let mut t = section(true);
    t.exclusions[0].reason = "a better-sounding reason".into();
    assert!(t.check().unwrap_err().contains("not the exclusion that identity names"));
    let mut t = section(true);
    let again = t.exclusions[0].clone();
    t.exclusions.push(again);
    assert!(t.check().unwrap_err().contains("listed twice"));
    // A relied-on identity the evidence does not hold is refused.
    let mut t = section(true);
    t.exclusions.clear();
    assert!(t.check().unwrap_err().contains("which the evidence does not hold"));
}

#[test]
fn object_mcdc_exclusion_free_copies_earn_full_credit() {
    let o = section(false);
    for o in [o.clone(), reload(&o)] {
        o.check().unwrap();
        assert!(o.decisions[0].results.iter().all(|r| r.result == Outcome::Proven));
        assert_eq!((o.deciding.numerator, o.deciding.denominator, o.deciding.conditionally_witnessed), (2, 2, 0));
    }
}

/// The witness checks of A8, each refused on load.
#[test]
fn a_saved_witness_that_is_not_a_pair_of_its_copy_is_refused() {
    let edit = |f: &dyn Fn(&mut Decision)| {
        let mut o = section(false);
        f(&mut o.decisions[0]);
        o.check().unwrap_err()
    };
    // A copy's pair whose half is the other copy's evaluation.
    let e = edit(&|d| {
        let other = d.copies[1].witnesses[0].pair.clone().unwrap().0;
        d.copies[0].witnesses[0].pair.as_mut().unwrap().0 = other;
    });
    assert!(e.contains("another copy's"), "{e}");
    // One evaluation as both halves.
    let e = edit(&|d| {
        let p = d.copies[0].witnesses[0].pair.as_mut().unwrap();
        p.1 = p.0.clone();
    });
    assert!(e.contains("both halves"), "{e}");
    // A half of a start whose test traces to no requirement, the start
    // saying so too: its evaluations are all not eligible, and the witness
    // that still names one is refused for that (review of 0440d16: with the
    // start left as it was, the start's disagreement was all these reached).
    let untraced_start = |o: &mut ObjectMcdc, relabel: bool| {
        let run = o.decisions[0].copies[0].witnesses[0].pair.clone().unwrap().0.run_id;
        for b in o.boots.iter_mut().filter(|b| b.run_id == run) {
            b.traced = false;
        }
        for e in o.decisions.iter_mut().flat_map(|d| d.evaluations.iter_mut()).filter(|e| e.id.run_id == run) {
            e.traced = false;
            e.eligible = relabel;
        }
    };
    let mut o = section(false);
    untraced_start(&mut o, false);
    let e = o.check().unwrap_err();
    assert!(e.contains("a half is not eligible"), "{e}");
    // The same evaluations relabelled eligible although their test traces
    // to no requirement.
    let mut o = section(false);
    untraced_start(&mut o, true);
    let e = o.check().unwrap_err();
    assert!(e.contains("stored as eligible") && e.contains("make it not eligible"), "{e}");
    // A pair stored for the wrong condition: (TT, TF) differs in b, not a.
    let e = edit(&|d| {
        let p = d.copies[0].witnesses[1].pair.clone();
        d.copies[0].witnesses[0].pair = p;
    });
    assert!(e.contains("not a pair under this form"), "{e}");
    // A copy's pair removed while its saved results stay proven.
    let e = edit(&|d| {
        d.copies[1].witnesses[3].pair = None;
    });
    assert!(e.contains("stored results are not the ones"), "{e}");
    // A pair from another start.
    let e = edit(&|d| {
        d.copies[0].witnesses[0].pair.as_mut().unwrap().1.run_id = "inv-2".into();
    });
    assert!(e.contains("different starts"), "{e}");
}

/// A /1 file has no objectMcdc; a /2 file may. (Compatibility, §8.)
#[test]
fn a_v1_file_holds_no_object_mcdc() {
    let mut ev = butterfly_model::Evidence {
        schema: butterfly_model::SCHEMA_V1.into(),
        provenance: Default::default(),
        summary: Default::default(),
        files: vec![],
        functions: vec![],
        tests: vec![],
        requirements_universe: vec![],
        tag_notes: vec![],
        symbols: vec![],
        globals: vec![],
        image: None,
        measured: None,
        ozone_report: None,
        baseline: None,
        changes: None,
        test_results: None,
        object_mcdc: None,
        mcdc_policy: None,
    };
    ev.validate().unwrap();
    ev.object_mcdc = Some(section(false));
    ev.mcdc_policy = Some(section(false).policy);
    assert!(ev.validate().unwrap_err().contains("not part of butterfly-evidence/1"));
    // In /2, objectMcdc needs its policy saved as mcdcPolicy too.
    ev.schema = butterfly_model::SCHEMA.into();
    ev.validate().unwrap();
    // A decision anchored to a function the evidence does not have is
    // refused, as every other function index is (review of 0440d16).
    ev.object_mcdc.as_mut().unwrap().decisions[0].function_id = Some(99);
    assert!(ev.validate().unwrap_err().contains("functionId 99"));
}

/// The reviewer's three inconsistent versions of real evidence (review of
/// 4566559, A8): each is refused on load, and the original still loads.
#[test]
fn evaluations_must_be_walks_attributed_to_their_start_and_copy() {
    section(false).check().unwrap();
    let refused = |f: &dyn Fn(&mut ObjectMcdc)| {
        let mut o = section(false);
        f(&mut o);
        o.check().unwrap_err()
    };
    // Every outcome inverted: no longer what the tree gives.
    let e = refused(&|o| o.decisions[0].evaluations.iter_mut().for_each(|e| e.outcome = !e.outcome));
    assert!(e.contains("not a walk of the decision"), "{e}");
    // A value the walk never evaluates stored as observed.
    let e = refused(&|o| {
        let ev = o.decisions[0].evaluations.iter_mut().find(|e| e.values[1] == Value::NotEvaluated).unwrap();
        ev.values[1] = Value::Observed(true);
    });
    assert!(e.contains("not a walk of the decision"), "{e}");
    // Every start marked requirement-unlinked, the evaluations left traced.
    let e = refused(&|o| o.boots.iter_mut().for_each(|b| b.traced = false));
    assert!(e.contains("disagrees with its start"), "{e}");
    // The evaluations' test and ordinal changed.
    let e = refused(&|o| {
        for ev in &mut o.decisions[0].evaluations {
            ev.test = "t::other".into();
            ev.ordinal = 7;
        }
    });
    assert!(e.contains("not attributed to its start"), "{e}");
    // An evaluation of a start that was not reconstructed.
    let e = refused(&|o| o.boots[1].reconstructed = false);
    assert!(e.contains("not attributed to its start"), "{e}");
    // A copy record that does not count its evaluations.
    let e = refused(&|o| o.decisions[0].copies[0].boots[0].complete = 2);
    assert!(e.contains("its record says 2 complete"), "{e}");
}

/// A saved failed check cannot keep credit (review of 8c0fbef, A8.3): a
/// failure makes its copy contradicted in that start, and a contradicted
/// copy keeps no evaluation, so a file recording one beside surviving
/// witnesses is refused on load, one check at a time.
#[test]
fn a_failed_check_beside_surviving_credit_is_refused() {
    let base = || {
        let mut o = section(false);
        o.deciding = o.deciding_of();
        o
    };
    base().check().unwrap();
    let refused = |f: &dyn Fn(&mut ObjectMcdc)| {
        let mut o = base();
        f(&mut o);
        o.check().unwrap_err()
    };
    let fail = |c: &mut Check| {
        c.state = "failed".into();
        c.count = 0;
        c.reason = Some("observed otherwise".into());
    };
    // Every executed copy records a failed path check, credit retained.
    let e = refused(&|o| o.decisions[0].copies.iter_mut().for_each(|c| fail(&mut c.boots[0].checks.path)));
    assert!(e.contains("path check failed, yet it is not contradicted"), "{e}");
    // Mark a copy contradicted in its first start, and that start's
    // evaluations of it not eligible, as a contradiction makes them: what is
    // left to refuse is the copy's own record (review of 0440d16: with them
    // left eligible, their eligibility was all these reached).
    let contradict = |o: &mut ObjectMcdc, copy: usize| {
        let d = &mut o.decisions[0];
        let (id, run) = (d.copies[copy].id.clone(), d.copies[copy].boots[0].run_id.clone());
        d.copies[copy].boots[0].contradicted = Some("path check".into());
        for e in d.evaluations.iter_mut().filter(|e| e.id.copy == id && e.id.run_id == run) {
            e.eligible = false;
        }
    };
    // The same, also marked contradicted: the evaluations it keeps are refused.
    let e = refused(&|o| {
        for c in 0..o.decisions[0].copies.len() {
            fail(&mut o.decisions[0].copies[c].boots[0].checks.path);
            contradict(o, c);
        }
    });
    assert!(e.contains("contradicted, yet keeps 3 evaluation(s)"), "{e}");
    // One check at a time.
    for which in ["outcome", "operands", "entry"] {
        let e = refused(&|o| {
            let ch = &mut o.decisions[0].copies[0].boots[0].checks;
            fail(match which {
                "outcome" => &mut ch.outcome,
                "operands" => &mut ch.operands,
                _ => &mut ch.entry,
            });
        });
        assert!(e.contains(&format!("its {which} check failed")), "{which}: {e}");
    }
    // A template failure is impossible in this version.
    let e = refused(&|o| fail(&mut o.decisions[0].copies[0].boots[0].checks.template));
    assert!(e.contains("template check is not inapplicable"), "{e}");
    // A contradiction with no failed check, and a check state that is none.
    let e = refused(&|o| contradict(o, 0));
    assert!(e.contains("contradicted, yet no check failed"), "{e}");
    let e = refused(&|o| o.decisions[0].copies[0].boots[0].checks.entry.state = "skipped".into());
    assert!(e.contains("not a check state"), "{e}");
    // Outcome or path counts that are not the complete evaluations.
    let e = refused(&|o| o.decisions[0].copies[0].boots[0].checks.path.count = 5);
    assert!(e.contains("its path check (passed 5)"), "{e}");

    // Controls: a genuinely contradicted copy (no evaluations, no witnesses,
    // unproven) loads; so do valid unavailable and inapplicable states.
    let mut o = base();
    {
        let d = &mut o.decisions[0];
        let c = &mut d.copies[0];
        fail(&mut c.boots[0].checks.path);
        c.boots[0].checks.outcome = Check { state: "passed".into(), count: 1, reason: None };
        c.boots[0].contradicted = Some("path check".into());
        c.boots[0].complete = 0;
        c.witnesses.iter_mut().for_each(|w| w.pair = None);
        let id = c.id.clone();
        d.evaluations.retain(|e| e.id.copy != id);
        d.results = ObjectMcdc::derive(d, true, false);
    }
    o.deciding = o.deciding_of();
    o.check().unwrap();
    assert_eq!(o.deciding.numerator, 0);
    let mut o = base();
    o.decisions[0].copies[0].boots[0].checks.operands = Check { state: "unavailable".into(), count: 0, reason: Some("no immediate compare".into()) };
    o.decisions[0].copies[0].boots[0].checks.entry = Check { state: "inapplicable".into(), count: 0, reason: Some("no lead".into()) };
    o.check().unwrap();
}

/// Each evaluation maps to exactly one start and copy record, and every
/// saved summary is re-derived (review of 8c0fbef, A8.4).
#[test]
fn duplicate_identities_and_changed_summaries_are_refused() {
    let base = || {
        let mut o = section(false);
        o.deciding = o.deciding_of();
        o
    };
    let refused = |f: &dyn Fn(&mut ObjectMcdc)| {
        let mut o = base();
        f(&mut o);
        o.check().unwrap_err()
    };
    // A second record for the same start, differing in its facts.
    let e = refused(&|o| {
        let mut b = o.boots[1].clone();
        b.traced = false;
        o.boots.push(b);
    });
    assert!(e.contains("lists one start or ordinal twice"), "{e}");
    // Two copy records for one start.
    let e = refused(&|o| {
        let b = o.decisions[0].copies[0].boots[0].clone();
        o.decisions[0].copies[0].boots.push(b);
    });
    assert!(e.contains("not one for each reconstructed start"), "{e}");
    // A copy listed twice.
    let e = refused(&|o| {
        let c = o.decisions[0].copies[0].clone();
        o.decisions[0].copies.push(c);
    });
    assert!(e.contains("a copy is listed twice"), "{e}");
    // A witness record removed, or one form's record duplicated.
    let e = refused(&|o| {
        o.decisions[0].copies[0].witnesses.pop();
    });
    assert!(e.contains("not one witness record per form and condition"), "{e}");
    // The listing given a test, or a reconstructed start whose test failed.
    let e = refused(&|o| o.boots[0].test = Some("t::guard".into()));
    assert!(e.contains("only the listing"), "{e}");
    let e = refused(&|o| o.boots[1].status = Some("fail".into()));
    assert!(e.contains("did not pass") || e.contains("disagrees with its start"), "{e}");
    // A changed result, numerator, denominator or form.
    let e = refused(&|o| o.decisions[0].results[0].result = Outcome::Unproven);
    assert!(e.contains("stored results are not"), "{e}");
    let e = refused(&|o| o.deciding.numerator = 1);
    assert!(e.contains("deciding is not the fraction"), "{e}");
    let e = refused(&|o| o.deciding.denominator = 4);
    assert!(e.contains("deciding is not the fraction"), "{e}");
    let e = refused(&|o| o.decisions[0].copies[0].witnesses[0].form = "masking".into());
    assert!(e.contains("not one witness record per form and condition"), "{e}");
}

/// The operand check runs after the entry check (review of d61be5e): saved
/// operand passes beside an inapplicable or missing entry check are refused.
#[test]
fn an_operand_check_needs_the_entry_check_that_precedes_it() {
    let base = || {
        let mut o = section(false);
        o.deciding = o.deciding_of();
        o
    };
    base().check().unwrap();
    let refused = |f: &dyn Fn(&mut ObjectMcdc)| {
        let mut o = base();
        f(&mut o);
        o.check().unwrap_err()
    };
    let inapplicable = || Check { state: "inapplicable".into(), count: 0, reason: Some("no condition point of this copy has a lead".into()) };
    let unavailable = || Check { state: "unavailable".into(), count: 0, reason: Some("not evaluated in this start".into()) };
    // The reviewer's case: both supplying copies, operands passed, entry inapplicable.
    let e = refused(&|o| o.decisions[0].copies.iter_mut().for_each(|c| c.boots[0].checks.entry = inapplicable()));
    assert!(e.contains("entry check, which runs first, is inapplicable"), "{e}");
    let e = refused(&|o| o.decisions[0].copies[0].boots[0].checks.entry = unavailable());
    assert!(e.contains("which runs first, is unavailable"), "{e}");
    let e = refused(&|o| o.decisions[0].copies[0].boots[0].checks.operands.count = 9);
    assert!(e.contains("more than its entry check"), "{e}");
    // Controls: no lead (both not run), and a lead with no immediate compare.
    let mut o = base();
    for c in &mut o.decisions[0].copies {
        c.boots[0].checks.entry = inapplicable();
        c.boots[0].checks.operands = Check { state: "unavailable".into(), count: 0, reason: Some("no condition point's operand is a register compared with an immediate".into()) };
    }
    o.check().unwrap();
    let mut o = base();
    o.decisions[0].copies[0].boots[0].checks.operands = unavailable();
    o.check().unwrap();
}

/// Evidence from before the archive index was recorded (8c0fbef) still
/// loads; `omcdc replay` asks for it to be ingested again.
#[test]
fn evidence_without_an_archive_index_still_loads() {
    let mut v = serde_json::to_value(section(false)).unwrap();
    v["campaign"].as_object_mut().unwrap().remove("archiveIndexSha256");
    let o: ObjectMcdc = serde_json::from_value(v).unwrap();
    assert_eq!(o.campaign.archive_index_sha256, "");
    let mut o = o;
    o.deciding = o.deciding_of();
    o.check().unwrap();
}

/// Each check holds only a state reconstruction can give it (review of
/// 5404fcd): outcome, operands and path are never inapplicable.
#[test]
fn each_check_holds_only_a_state_reconstruction_gives_it() {
    let base = || {
        let mut o = section(false);
        o.deciding = o.deciding_of();
        o
    };
    let inapplicable = || Check { state: "inapplicable".into(), count: 0, reason: Some("no reason reconstruction gives".into()) };
    // The reviewer's case: operands inapplicable in both supplying copies, entry passed.
    let mut o = base();
    o.decisions[0].copies.iter_mut().for_each(|c| c.boots[0].checks.operands = inapplicable());
    let e = o.check().unwrap_err();
    assert!(e.contains("operands check is stored as inapplicable"), "{e}");
    for which in ["outcome", "path"] {
        let mut o = base();
        let ch = &mut o.decisions[0].copies[0].boots[0].checks;
        *(if which == "outcome" { &mut ch.outcome } else { &mut ch.path }) = inapplicable();
        let e = o.check().unwrap_err();
        assert!(e.contains(&format!("{which} check is stored as inapplicable")), "{which}: {e}");
    }
    // The genuine no-lead record still loads: entry inapplicable, operands unavailable.
    let mut o = base();
    for c in &mut o.decisions[0].copies {
        c.boots[0].checks.entry = Check { state: "inapplicable".into(), count: 0, reason: Some("no condition point of this copy has a lead".into()) };
        c.boots[0].checks.operands = Check { state: "unavailable".into(), count: 0, reason: Some("no condition point's operand is a register compared with an immediate".into()) };
    }
    o.check().unwrap();
}

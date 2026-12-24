//! The Sandbox model on its committed scenarios (ADR-0070 S1): the trials on the real program, the races the first
//! drafts found (chronos#3), and what nobody has tried yet.

use super::outcome::outcome;
use super::scenario::{run, AuthorityRun, AuthorityScenario};
use super::Model;
use crate::evidence::Json;
use crate::scenario::report::Check;
use std::collections::BTreeSet;

macro_rules! committed {
    ($name:literal) => {
        include_str!(concat!("../../scenarios/sandbox/", $name, ".json"))
    };
}

fn read(text: &str) -> AuthorityScenario {
    AuthorityScenario::from_json(&Json::parse(text).unwrap()).unwrap()
}

pub fn failed(run: &AuthorityRun) -> Vec<&'static str> {
    let bad = |c: &&Check| !c.violations.is_empty();
    run.report.checks.iter().filter(bad).map(|c| c.id).collect()
}

fn not_struck(run: &AuthorityRun) -> Option<i128> {
    let extra = run.report.extra.as_ref().unwrap();
    extra
        .measurements
        .get("faults_not_struck")
        .unwrap()
        .as_int()
}

/// A scenario's file, what its callers hear and its log holds, and the checks it fails.
pub type Expected = (&'static str, &'static str, &'static [&'static str]);

pub fn as_expected(model: Model, cases: &[Expected]) {
    for (text, shows, fails) in cases {
        let scenario = AuthorityScenario::read_as(&Json::parse(text).unwrap(), model).unwrap();
        // The steps' lengths must not decide it: as written, and with up to 2 more ticks for each step.
        for (seed, jitter) in (0..=20).map(|seed| (seed, i64::from(seed > 0) * 2)) {
            let scenario = AuthorityScenario {
                seed,
                jitter,
                ..scenario.clone()
            };
            let run = run(&scenario).unwrap();
            let name = &scenario.name;
            assert_eq!(
                outcome(run.network.trace(), scenario.workload.len()),
                *shows,
                "{name}, seed {seed}"
            );
            assert_eq!(failed(&run), *fails, "{name}, seed {seed}");
            assert_eq!(not_struck(&run), Some(0), "{name}, seed {seed}");
        }
    }
}

const B1: &str = "b1-revoked-is-over";
const B2: &str = "b2-no-success-after-revoked-row";
const B3: &str = "b3-extension-has-its-row";
const B4: &str = "b4-failed-renewal-changes-nothing";
const B6: &str = "b6-ends-with-its-lease";
const B7: &str = "b7-nothing-new-without-a-log";
const B8: &str = "b8-success-has-its-stop-row";
const B10: &str = "b10-revocable-without-a-log";
const B11: &str = "b11-one-host-at-a-time";
const B12: &str = "b12-no-grant-after-revocation";
const B13: &str = "b13-granted-row-takes-effect";
const B14: &str = "b14-nothing-after-the-result";
const B15: &str = "b15-no-orphan-beside-an-attempt";

/// What the trials on Sandbox at the same commit showed; the answers and rows are theirs, not the model's.
#[test]
fn the_trials_on_the_real_program_come_out_the_same() {
    as_expected(Model::B5bd38c, &[
        (
            committed!("t1-revocation-not-stored"),
            "1:succeeded 2:error log:1.session.start,1.session.ready,2.session.revoked,1.session.stop",
            &[B2],
        ),
        (
            committed!("t2-killed-while-revoking"),
            "1:error/broker_unavailable 2:lost 3:succeeded log:1.session.start,1.session.ready,2.session.revoked,3.session.start,3.session.ready,3.session.stop",
            &[B2],
        ),
        (
            committed!("t3-renewal-not-recorded"),
            "1:expired/lease_expired 2:error log:1.session.start,1.session.ready,1.session.stop",
            &[B3, B4, B7],
        ),
        (
            committed!("t4-end-not-recorded"),
            "1:succeeded log:1.session.start,1.session.ready",
            &[B8],
        ),
        (
            committed!("t5-revoked-without-a-log"),
            "1:succeeded 2:error log:1.session.start,1.session.ready,1.session.stop",
            &[B10],
        ),
        (
            committed!("t6-revoked-while-outputs-read"),
            "1:succeeded 2:ok log:1.session.start,1.session.ready,2.session.revoked,1.session.stop",
            &[B1, B2],
        ),
        (
            committed!("control-end"),
            "1:succeeded log:1.session.start,1.session.ready,1.session.stop",
            &[],
        ),
        (
            committed!("control-revoked"),
            "1:cancelled/revoked 2:ok 3:refused/revoked log:1.session.start,1.session.ready,2.session.revoked,1.session.stop,3.launch_refused",
            &[],
        ),
        (
            committed!("control-lease-ends"),
            "1:expired/lease_expired log:1.session.start,1.session.ready,1.session.stop",
            &[],
        ),
        (
            committed!("control-renewed"),
            "1:succeeded 2:ok log:1.session.start,1.session.ready,2.lease.renewed,1.session.stop",
            &[],
        ),
    ]);
}

/// Read from the source; no trial has compared them.
#[test]
fn what_sandbox_promises_holds_without_a_fault() {
    as_expected(Model::B5bd38c, &[
        (
            committed!("control-fences"),
            "1:cancelled/superseded 2:succeeded 3:refused/superseded log:1.session.start,1.session.ready,1.session.stop,2.session.start,2.session.ready,3.launch_refused,2.session.stop",
            &[],
        ),
        (
            committed!("control-hand-over"),
            "1:expired/lease_expired 2:succeeded log:1.session.start,1.session.ready,1.session.stop,2.session.start,2.session.ready,2.session.stop",
            &[],
        ),
        (
            committed!("control-grant"),
            "1:cancelled/revoked 2:done 3:ok 4:done 5:ok 6:error log:1.session.start,1.session.ready,3.approval.granted,5.session.revoked,1.session.stop",
            &[],
        ),
        (
            committed!("control-policy"),
            "1:succeeded 2:done 3:refused/policy_mismatch 4:succeeded log:1.session.start,1.session.ready,3.launch_refused,4.session.start,4.session.ready,1.session.stop,4.session.stop",
            &[],
        ),
        (
            committed!("control-capability"),
            "1:cancelled/revoked 2:ok 3:refused/capability_invalid log:1.session.start,1.session.ready,2.capability.revoked,1.session.stop,3.launch_refused",
            &[],
        ),
        (
            committed!("control-macos-daemon-dies"),
            "1:error/broker_unavailable 2:succeeded log:1.session.start,1.session.ready,2.session.start,2.session.ready,2.session.stop",
            &[],
        ),
    ]);
}

/// chronos#3's races, each with Sandbox's repair of it taken away. With the repair the same faults break no check.
#[test]
fn the_old_races_come_back_without_their_repairs_and_only_then() {
    let races: [(&str, &[&str]); 5] = [
        (committed!("old-l2-success-after-revocation"), &[B1, B2]),
        (committed!("old-l3-runs-after-result"), &[B14]),
        (committed!("old-l4-orphan-beside-retry"), &[B14, B15]),
        (committed!("old-a1-grant-after-revocation"), &[B12]),
        (committed!("old-a2-row-without-grant"), &[B13]),
    ];
    for (text, fails) in races {
        let old = read(text);
        assert!(!old.without.is_empty(), "{}", old.name);
        let found = run(&old).unwrap();
        assert_eq!(failed(&found), fails, "{}", old.name);
        assert_eq!(not_struck(&found), Some(0), "{}", old.name);
        let repaired = AuthorityScenario {
            without: BTreeSet::new(),
            ..old
        };
        let found = run(&repaired).unwrap();
        assert_eq!(failed(&found), [""; 0], "{}", repaired.name);
        assert_eq!(not_struck(&found), Some(0), "{}", repaired.name);
    }
}

/// chronos#5's: the lease rule fails when its margin is left out, or when a clock is further off than the margin.
#[test]
fn the_lease_rule_needs_its_margin_and_its_bound_on_the_clocks() {
    let early = read(committed!("old-x1-early-hand-over"));
    let behind = read(committed!("old-x1-clock-behind"));
    assert_eq!(failed(&run(&early).unwrap()), [B11]);
    assert_eq!(failed(&run(&behind).unwrap()), [B11]);
    let with_margin = AuthorityScenario {
        margin: behind.margin,
        ..early
    };
    assert_eq!(failed(&run(&with_margin).unwrap()), [""; 0]);
}

/// Predictions only: nobody has tried these on Sandbox.
#[test]
fn what_has_not_been_tried_is_predicted() {
    let predicted: [(&str, &[&str]); 8] = [
        (committed!("untried-revoked-between-row-and-file"), &[B2]),
        (committed!("untried-revocation-dropped-by-clock"), &[B1, B2]),
        (committed!("untried-capability-not-stored"), &[B2]),
        (committed!("untried-granted-across-revocation"), &[B12]),
        (committed!("untried-macos-killed-before-ready"), &[B14]),
        (committed!("untried-daemon-stands-still"), &[B6, B11]),
        (committed!("untried-renewal-answer-lost"), &[B11]),
        // The same loss, and a scheduler that counts what it asked for.
        (committed!("untried-renewal-counted"), &[]),
    ];
    for (text, fails) in predicted {
        let scenario = read(text);
        let run = run(&scenario).unwrap();
        assert_eq!(failed(&run), fails, "{}", scenario.name);
        assert_eq!(not_struck(&run), Some(0), "{}", scenario.name);
    }
}

#[test]
fn a_run_is_its_seed_and_a_scenario_survives_its_resolved_form() {
    let mut scenario = read(committed!("control-revoked"));
    scenario.jitter = 3;
    let sha = |s: &AuthorityScenario| run(s).unwrap().trace_sha256;
    assert_eq!(sha(&scenario), sha(&scenario));
    let other = AuthorityScenario {
        seed: 2,
        ..scenario.clone()
    };
    assert_ne!(sha(&scenario), sha(&other));
    for text in [
        committed!("untried-renewal-counted"),
        committed!("untried-revocation-dropped-by-clock"),
        committed!("old-l4-orphan-beside-retry"),
        committed!("t2-killed-while-revoking"),
        committed!("t3-renewal-not-recorded"),
        committed!("t6-revoked-while-outputs-read"),
        committed!("control-capability"),
        committed!("control-grant"),
        committed!("control-policy"),
        committed!("untried-daemon-stands-still"),
    ] {
        let scenario = read(text);
        let again = AuthorityScenario::from_json(&scenario.resolved()).unwrap();
        assert_eq!(again, scenario);
    }
}

#[test]
fn a_scenario_is_read_strictly() {
    let good = committed!("untried-renewal-answer-lost");
    for (from, to, says) in [
        (
            "sandbox-authority-b5bd38c",
            "sandbox-1",
            "Expected the model",
        ),
        ("\"loss\": 0", "\"loss\": 5", "loss must be 0"),
        ("\"hosts\": 2", "\"hosts\": 3", "hosts"),
        ("\"hosts\": 2", "\"hosts\": 1", "n2"),
        (
            "\"hosts\": 2",
            "\"hosts\": 2, \"scheduler\": \"wise\"",
            "heard or asked",
        ),
        (
            "\"hosts\": 2",
            "\"hosts\": 2, \"without\": [\"hope\"]",
            "Unknown repair",
        ),
        ("\"node\": \"n2\"", "\"node\": \"n3\"", "Unknown node"),
        (
            "\"fence\": 1, \"lease\"",
            "\"lease\"",
            "A lease needs a fence",
        ),
        ("\"lose-answer\"", "\"lose-hope\"", "Unknown fault"),
        ("\"lose-answer\"", "\"kill\"", "one step"),
        (
            "\"lose-answer\"",
            "\"kill\", \"before\": \"sleep\"",
            "Unknown step",
        ),
        ("\"ttl\": 150", "\"ttl\": 5000", "ttl"),
        ("\"renew\"", "\"review\"", "review"),
    ] {
        assert!(good.contains(from), "{from}");
        let bad = Json::parse(&good.replacen(from, to, 1)).unwrap();
        let error = AuthorityScenario::from_json(&bad).unwrap_err().to_string();
        assert!(error.contains(says), "{from} -> {to}: {error}");
    }
}

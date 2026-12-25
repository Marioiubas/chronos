//! The model of Sandbox's repair (its ADR-076, commit `5b294e4`) on the scenarios of the first model and on its own.

use super::scenario::{run, AuthorityScenario, Fault, Work};
use super::tests::{as_expected, failed};
use super::{Command, Model, Repair, Scope, Start, Step};
use crate::core::NodeId;
use crate::evidence::Json;
use crate::sandbox::daemon::{Blow, Strike};
use crate::scenario::report::{Check, INVARIANT};
use crate::simulation::SplitMix64;
use std::collections::BTreeSet;

macro_rules! committed {
    ($name:literal) => {
        include_str!(concat!("../../scenarios/sandbox/", $name, ".json"))
    };
}

fn repaired(text: &str) -> AuthorityScenario {
    AuthorityScenario::read_as(&Json::parse(text).unwrap(), Model::R5b294e4).unwrap()
}

/// The trials on the real program at `5b294e4`, on Linux: the answers and rows are theirs, not the model's.
#[test]
fn the_trials_on_the_repaired_program_come_out_the_same() {
    as_expected(Model::R5b294e4, &[
        (
            committed!("t1-revocation-not-stored"),
            "1:cancelled/revoked 2:ok log:1.session.start,1.session.ready,2.session.revoked,1.session.stop",
            &[],
        ),
        (
            committed!("t2-killed-while-revoking"),
            "1:error/broker_unavailable 2:lost 3:refused/revoked log:1.session.start,1.session.ready,2.session.revoked,3.launch_refused",
            &[],
        ),
        (
            committed!("t3-renewal-not-recorded"),
            "1:expired/lease_expired 2:error log:1.session.start,1.session.ready,1.session.stop",
            &[],
        ),
        (
            committed!("t4-end-not-recorded"),
            "1:error/broker_unavailable log:1.session.start,1.session.ready",
            &[],
        ),
        // Sandbox leaves this one to its owner.
        (
            committed!("t5-revoked-without-a-log"),
            "1:succeeded 2:error log:1.session.start,1.session.ready,1.session.stop",
            &["b10-revocable-without-a-log"],
        ),
        (
            committed!("t6-revoked-while-outputs-read"),
            "1:cancelled/revoked 2:ok log:1.session.start,1.session.ready,2.session.revoked,1.session.stop",
            &[],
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
            committed!("control-renewed"),
            "1:succeeded 2:ok log:1.session.start,1.session.ready,2.lease.renewed,1.session.stop",
            &[],
        ),
    ]);
}

/// Sandbox's ADR-076 beyond the six trials. Two were tried on the program afterwards, 3 times each
/// (EXP-0080): `fix-revocation-ran-out` and `fix-unfiled-then-retried`.
#[test]
fn what_the_repair_promises_beyond_the_trials_holds() {
    as_expected(Model::R5b294e4, &[
        (
            committed!("fix-revocation-ran-out"),
            "1:cancelled/revoked 2:ok log:1.session.start,1.session.ready,2.session.revoked,1.session.stop",
            &[],
        ),
        (
            committed!("fix-lease-ends-while-read"),
            "1:expired/lease_expired log:1.session.start,1.session.ready,1.session.stop",
            &[],
        ),
        (
            committed!("fix-fence-while-read"),
            "1:cancelled/superseded 2:succeeded log:1.session.start,1.session.ready,1.session.stop,2.session.start,2.session.ready,2.session.stop",
            &[],
        ),
        (
            committed!("fix-lapsed-while-recorded"),
            "1:expired/lease_expired 2:error log:1.session.start,1.session.ready,2.lease.renewed,1.session.stop",
            &[],
        ),
        (
            committed!("fix-result-first"),
            "1:succeeded 2:ok log:1.session.start,1.session.ready,1.session.stop,2.session.revoked",
            &[],
        ),
        (
                committed!("fix-unfiled-then-retried"),
                "1:cancelled/revoked 2:ok 3:refused/revoked log:1.session.start,1.session.ready,2.session.revoked,1.session.stop,3.launch_refused",
                &[],
            ),
            (
            committed!("fix-restart-without-files"),
            "1:error/broker_unavailable 2:lost 3:refused/revoked log:1.session.start,1.session.ready,2.session.revoked,3.launch_refused",
            &[],
        ),
        (
            committed!("fix-capability-after-restart"),
            "1:error/broker_unavailable 2:lost 3:refused/capability_invalid log:1.session.start,1.session.ready,2.capability.revoked,3.launch_refused",
            &[],
        ),
        (
            committed!("untried-revoked-between-row-and-file"),
            "1:cancelled/revoked 2:ok log:1.session.start,1.session.ready,2.session.revoked,1.session.stop",
            &[],
        ),
        (
            committed!("untried-capability-not-stored"),
            "1:cancelled/revoked 2:ok log:1.session.start,1.session.ready,2.capability.revoked,1.session.stop",
            &[],
        ),
        (
            committed!("untried-revocation-dropped-by-clock"),
            "1:cancelled/revoked 2:ok 3:ok 4:refused/revoked log:1.session.start,1.session.ready,2.session.revoked,1.session.stop,3.session.revoked,4.launch_refused",
            &[],
        ),
    ]);
}

/// What the repair does not touch: the questions for the owner, and what Sandbox names as a limit.
#[test]
fn what_the_repair_leaves_alone_is_predicted_as_before() {
    let left: [(&str, &[&str]); 6] = [
        // Not among them, but which comes first depends on the steps: the grant or the revocation.
        (committed!("untried-granted-across-revocation"), &[]),
        (
            committed!("untried-daemon-stands-still"),
            &["b6-ends-with-its-lease", "b11-one-host-at-a-time"],
        ),
        (
            committed!("untried-macos-killed-before-ready"),
            &["b14-nothing-after-the-result"],
        ),
        (
            committed!("untried-renewal-answer-lost"),
            &["b11-one-host-at-a-time"],
        ),
        (committed!("untried-renewal-counted"), &[]),
        (
            committed!("old-x1-clock-behind"),
            &["b11-one-host-at-a-time"],
        ),
    ];
    for (text, fails) in left {
        let scenario = repaired(text);
        assert_eq!(failed(&run(&scenario).unwrap()), fails, "{}", scenario.name);
    }
}

/// Trial T7: a lease is not kept while the daemon waits for its log, at the first two commits. The answers and rows are the
/// program's.
#[test]
fn a_lease_is_overrun_while_the_ready_row_waits() {
    for model in [Model::B5bd38c, Model::R5b294e4] {
        as_expected(
            model,
            &[(
                committed!("t7-ready-row-waits"),
                "1:expired/lease_expired log:1.session.start,1.session.ready,1.session.stop",
                &["b6-ends-with-its-lease"],
            )],
        );
    }
}

/// Each repair of ADR-076, taken away alone, brings a failure back. So none of them is there for nothing, and the
/// checks would see it if one were missing.
#[test]
fn each_repair_is_needed() {
    let needed: [(Repair, &str, &[&str]); 7] = [
        (
            Repair::RowIsEnough,
            committed!("fix-unfiled-then-retried"),
            &["b2-no-success-after-revoked-row"],
        ),
        (
            Repair::ReadTheLog,
            committed!("t2-killed-while-revoking"),
            &["b2-no-success-after-revoked-row"],
        ),
        (
            Repair::OneStep,
            committed!("t6-revoked-while-outputs-read"),
            &[
                "b1-revoked-is-over",
                "b2-no-success-after-revoked-row",
                "b16-revoked-while-there",
            ],
        ),
        (
            Repair::Watch,
            committed!("fix-revocation-ran-out"),
            &["b16-revoked-while-there"],
        ),
        (
            Repair::KeepExpired,
            committed!("untried-revocation-dropped-by-clock"),
            &["b1-revoked-is-over", "b2-no-success-after-revoked-row"],
        ),
        (
            Repair::RowBeforeLease,
            committed!("t3-renewal-not-recorded"),
            &[
                "b3-extension-has-its-row",
                "b4-failed-renewal-changes-nothing",
                "b7-nothing-new-without-a-log",
            ],
        ),
        (
            Repair::NoRowNoSuccess,
            committed!("t4-end-not-recorded"),
            &["b8-success-has-its-stop-row"],
        ),
    ];
    assert_eq!(needed.map(|n| n.0), Repair::ALL[5..12]);
    for (repair, text, fails) in needed {
        let without = AuthorityScenario {
            without: BTreeSet::from([repair]),
            ..repaired(text)
        };
        assert_eq!(failed(&run(&without).unwrap()), fails, "{}", repair.word());
        assert_eq!(failed(&run(&repaired(text)).unwrap()), [""; 0]);
    }
}

/// The two models are read strictly: a file for the first one cannot name what only the second one has.
#[test]
fn a_file_may_only_name_what_its_commit_has() {
    let text = committed!("t2-killed-while-revoking");
    let with = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}");
        Json::parse(&text.replacen(from, to, 1)).unwrap()
    };
    let step = with("\"before\": \"store-book\"", "\"before\": \"decide\"");
    let repair = with("\"hosts\": 1", "\"hosts\": 1, \"without\": [\"watch\"]");
    for (json, says) in [
        (step, "Unknown step decide"),
        (repair, "Unknown repair watch"),
    ] {
        let error = AuthorityScenario::from_json(&json).unwrap_err().to_string();
        assert!(error.contains(says), "{error}");
        AuthorityScenario::read_as(&json, Model::R5b294e4).unwrap();
    }
}

/// One host, up to three attempts, up to six commands about them, and up to two faults, all drawn from `seed`. A
/// daemon that is late to look at a lease is left out: that is trial T7, which breaks `b6` at both commits.
fn drawn(model: Model, seed: i64) -> AuthorityScenario {
    let mut stream = SplitMix64::stream(seed, &[70]);
    let mut draw = |bound: i64| stream.next_bounded(bound).unwrap();
    let node = NodeId::of(1);
    let (mut workload, mut faults) = (Vec::new(), Vec::new());
    let fenced = draw(2) == 0;
    let mut at = 1;
    for i in 0..1 + draw(3) {
        let start = Start {
            attempt: format!("a{}", 1 + draw(2)),
            fence: fenced.then_some(i as u64 + 1),
            lease: (fenced && draw(2) == 0).then(|| 20 + draw(100)),
            work: 1 + draw(80),
            outputs: draw(3) * draw(40),
            policy: 1,
            capability: (draw(3) == 0).then(|| "c1".to_string()),
            mcp: 0,
            mcp_start: 0,
            hand_over: false,
        };
        let line = Command::Start(start);
        workload.push(Work { at, node, line });
        at += draw(120);
    }
    for _ in 0..draw(7) {
        let attempt = format!("a{}", 1 + draw(2));
        let line = match draw(8) {
            0 | 1 if fenced => Command::Renew {
                fence: 1 + draw(3) as u64,
                ttl: 1 + draw(120),
            },
            0..=2 => Command::Ask { attempt },
            3 | 4 => Command::Grant { attempt },
            _ => Command::Revoke {
                ticks: (draw(3) > 0).then(|| 1 + draw(150)),
                scope: match draw(4) {
                    0 => Scope::Workload,
                    1 => Scope::Capability("c1".into()),
                    _ => Scope::Attempt(attempt),
                },
            },
        };
        // Soon after something else, for that is where the races are.
        let near = workload[draw(workload.len() as i64) as usize].at;
        let at = near + draw(80);
        workload.push(Work { at, node, line });
    }
    // A revocation that has run out, is dropped with the next one, and comes back with the clock: the draws above
    // hardly ever make one.
    if draw(16) == 0 {
        let scope = Scope::Attempt("a1".into());
        let short = 1 + draw(40);
        let other = Scope::Attempt("a3".into());
        for (at, scope, ticks) in [(300, scope, Some(short)), (360, other, None)] {
            let line = Command::Revoke { scope, ticks };
            workload.push(Work { at, node, line });
        }
        let line = Command::Start(Start {
            attempt: "a1".into(),
            fence: None,
            lease: None,
            work: 1 + draw(40),
            outputs: 0,
            policy: 1,
            capability: None,
            mcp: 0,
            mcp_start: 0,
            hand_over: false,
        });
        workload.push(Work {
            at: 380,
            node,
            line,
        });
        faults.push(Fault::Clock {
            at: 370,
            node,
            by: -100,
        });
    }
    let steps: Vec<Step> = Step::ALL
        .iter()
        .copied()
        .filter(|s| model.has_step(*s))
        .collect();
    for _ in 0..draw(3) {
        let near = workload[draw(workload.len() as i64) as usize].at;
        let at = near + draw(20);
        let ticks = Some(1 + draw(60));
        let step = steps[draw(steps.len() as i64) as usize];
        let what = match draw(2) {
            0 => Blow::Kill {
                after: draw(2) == 0,
            },
            _ => Blow::Slow {
                ticks: 1 + draw(60),
            },
        };
        let late = matches!(step, Step::ReadyRow | Step::Supervise);
        let still = late && matches!(what, Blow::Slow { .. });
        faults.push(match draw(5) {
            0 => Fault::LogDown { at, node, ticks },
            1 => Fault::RecordsDown { at, node, ticks },
            2 => Fault::Clock {
                at,
                node,
                by: draw(200) - 100,
            },
            _ if still => continue,
            _ => Fault::Strike {
                node,
                strike: Strike { at, step, what },
            },
        });
    }
    AuthorityScenario {
        model,
        name: format!("drawn-{seed}"),
        scenario: "drawn".into(),
        seed,
        jitter: draw(3),
        workload,
        faults,
        hosts: 1,
        margin: 0,
        dies_with_daemon: true,
        counts_asked: false,
        without: BTreeSet::new(),
        horizon: 2000,
        description: None,
    }
}

/// What the invariants say about a drawn run; the hypotheses are questions, not promises.
fn broken(scenario: &AuthorityScenario) -> BTreeSet<&'static str> {
    let run = run(scenario).unwrap();
    let bad = |c: &&Check| c.kind == INVARIANT && !c.violations.is_empty();
    run.report.checks.iter().filter(bad).map(|c| c.id).collect()
}

/// A search for a schedule that breaks the repair. `CHRONOS_DRAWS` and `CHRONOS_FROM` make it a longer or another one.
#[test]
fn no_drawn_schedule_breaks_what_the_repair_promises() {
    let set = |name: &str, usual: i64| std::env::var(name).map_or(usual, |n| n.parse().unwrap());
    let from = set("CHRONOS_FROM", 0);
    for seed in from..from + set("CHRONOS_DRAWS", 3000) {
        let fails = broken(&drawn(Model::R5b294e4, seed));
        assert_eq!(fails, BTreeSet::new(), "seed {seed}");
    }
}

/// The same draws find what is wrong with the first model, and notice each of the seven repairs when it is taken away.
#[test]
fn the_drawn_schedules_can_find_what_is_wrong() {
    let first = |fails: &dyn Fn(i64) -> bool| (0..20_000).find(|seed| fails(*seed));
    for id in [
        "b1-revoked-is-over",
        "b2-no-success-after-revoked-row",
        "b3-extension-has-its-row",
        "b8-success-has-its-stop-row",
    ] {
        let seed = first(&|seed| broken(&drawn(Model::B5bd38c, seed)).contains(id));
        println!("first model, {id}: {seed:?}");
        assert!(seed.is_some(), "{id}");
    }
    for repair in &Repair::ALL[5..12] {
        let seed = first(&|seed| {
            let mut scenario = drawn(Model::R5b294e4, seed);
            scenario.without.insert(*repair);
            !broken(&scenario).is_empty()
        });
        println!("without {}: {seed:?}", repair.word());
        assert!(seed.is_some(), "{}", repair.word());
    }
}

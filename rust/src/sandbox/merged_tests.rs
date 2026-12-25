//! The model of Sandbox's `main` at `4ede5de` (its ADR-076 to ADR-082) on the scenarios of the first two models and on
//! its own.

use super::scenario::{run, AuthorityScenario, Fault, Work};
use super::tests::{as_expected, failed};
use super::{
    Command, Model, Note, Repair, Row, Scope, Start, Step, CANCELLED, SIGNALLED, SUCCEEDED,
};
use crate::core::NodeId;
use crate::evidence::Json;
use crate::network::TraceEvent;
use crate::sandbox::daemon::{Blow, Strike};
use crate::scenario::report::{Check, INVARIANT};
use crate::simulation::SplitMix64;
use std::collections::BTreeSet;

const MERGED: Model = Model::M4ede5de;
const B10: &str = "b10-revocable-without-a-log";

macro_rules! committed {
    ($name:literal) => {
        include_str!(concat!("../../scenarios/sandbox/", $name, ".json"))
    };
}

fn merged(text: &str) -> AuthorityScenario {
    AuthorityScenario::read_as(&Json::parse(text).unwrap(), MERGED).unwrap()
}

/// The first eleven trials and the thirteenth on the real program, on Linux (EXP-0081 to EXP-0084). What its callers
/// heard is theirs, not the model's. T8 and T12, T14 to T18 are about things that are not modeled.
#[test]
fn the_trials_on_the_merged_program_come_out_the_same() {
    as_expected(MERGED, &[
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
        // The owner's answer: the revocation still fails, but the attempt is stopped.
        (
            committed!("t5-revoked-without-a-log"),
            "1:cancelled/cancelled 2:error log:1.session.start,1.session.ready",
            &[B10],
        ),
        (
            committed!("t6-revoked-while-outputs-read"),
            "1:cancelled/revoked 2:ok log:1.session.start,1.session.ready,2.session.revoked,1.session.stop",
            &[],
        ),
        (
            committed!("t7-ready-row-waits"),
            "1:expired/lease_expired log:1.session.start,1.session.ready,1.session.stop",
            &[],
        ),
        (
            committed!("t9-call-of-a-revoked-attempt"),
            "1:cancelled/revoked 2:ok log:1.session.start,1.session.ready,2.session.revoked,1.session.stop",
            &[],
        ),
        (
            committed!("t9-call-past-the-lease"),
            "1:expired/lease_expired log:1.session.start,1.session.ready,1.session.stop",
            &[],
        ),
        (
            committed!("t9-call-after-a-normal-end"),
            "1:succeeded log:1.session.start,1.session.ready,1.session.stop",
            &[],
        ),
        (
            committed!("t9-call-and-the-next-attempt"),
            "1:succeeded 2:succeeded log:1.session.start,1.session.ready,1.session.stop,2.session.start,2.session.ready,2.session.stop",
            &[],
        ),
        (
            committed!("t10-granted-after-it-ran-out"),
            "1:cancelled/revoked 2:done 3:ok 4:error log:1.session.start,1.session.ready,3.session.revoked,1.session.stop",
            &[],
        ),
        (
            committed!("t10-granted-when-superseded"),
            "1:cancelled/superseded 2:done 3:succeeded 4:error log:1.session.start,1.session.ready,1.session.stop,3.session.start,3.session.ready,3.session.stop",
            &[],
        ),
        (
            committed!("t10-granted-past-the-lease"),
            "1:expired/lease_expired 2:done 3:error log:1.session.start,1.session.ready,1.session.stop",
            &[],
        ),
        (
            committed!("t11-caller-dies-while-it-starts"),
            "1:lost log:1.session.start,1.session.ready,1.session.stop",
            &[],
        ),
        (
            committed!("t13-revoked-while-read-for-long"),
            "1:cancelled/revoked 2:ok log:1.session.start,1.session.ready,2.session.revoked,1.session.stop",
            &[],
        ),
        (
            committed!("t13-next-attempt-while-read"),
            "1:cancelled/superseded 2:succeeded log:1.session.start,1.session.ready,1.session.stop,2.session.start,2.session.ready,2.session.stop",
            &[],
        ),
        (
            committed!("t13-lease-ends-while-read"),
            "1:expired/lease_expired log:1.session.start,1.session.ready,1.session.stop",
            &[],
        ),
    ]);
}

/// What ADR-077 to ADR-082 promise beyond the trials. Nobody has tried these on the program as they are here.
#[test]
fn what_the_later_repairs_promise_beyond_the_trials_holds() {
    as_expected(MERGED, &[
        (
            committed!("over-stopped-and-requested-again"),
            "1:cancelled/cancelled 2:error 3:succeeded log:1.session.start,1.session.ready,3.session.start,3.session.ready,3.session.stop",
            &[B10],
        ),
        (
            committed!("over-stopped-by-its-capability"),
            "1:cancelled/cancelled 2:succeeded 3:error log:1.session.start,1.session.ready,2.session.start,2.session.ready,2.session.stop",
            &[B10],
        ),
        (
            committed!("over-stopped-while-read"),
            "1:cancelled/cancelled 2:error log:1.session.start,1.session.ready",
            &[],
        ),
        (
            committed!("over-lapsed-before-launch"),
            "1:refused/lease_expired log:1.launch_refused",
            &[],
        ),
        (
            committed!("over-revoked-before-launch"),
            "1:refused/revoked 2:ok log:2.session.revoked,1.launch_refused",
            &[],
        ),
        (
            committed!("over-caller-dies-while-it-runs"),
            "1:lost log:1.session.start,1.session.ready,1.session.stop",
            &[],
        ),
        (
            committed!("over-caller-dies-as-it-ends"),
            "1:lost log:1.session.start,1.session.ready,1.session.stop",
            &[],
        ),
        // Tried three times on the real program: refused, and the server's first row comes too late to start anything.
        (
            committed!("over-no-ready-row-no-call"),
            "1:refused/launch_refused log:1.session.start",
            &[],
        ),
        // Sandbox names it as a limit on macOS: nobody is left to end it until the next daemon starts.
        (
            committed!("over-orphan-past-its-lease"),
            "1:error/broker_unavailable log:1.session.start",
            &["b6-ends-with-its-lease", "b14-nothing-after-the-result"],
        ),
        (
            committed!("over-restart-beside-a-call"),
            "1:error/broker_unavailable 2:succeeded log:1.session.start,1.session.ready,2.session.start,2.session.ready,2.session.stop",
            &[],
        ),
    ]);
}

/// What the row says when nobody is there to hear it.
#[test]
fn a_dead_callers_attempt_is_recorded_as_it_ended() {
    let recorded = |scenario: &AuthorityScenario| {
        let run = run(scenario).unwrap();
        let rows = run.network.trace().iter();
        let mut rows = rows.filter_map(|e| match e {
            TraceEvent::Observed(
                _,
                _,
                Note::Row {
                    row: Row::Stop,
                    end,
                    ..
                },
            ) => *end,
            _ => None,
        });
        rows.next().unwrap()
    };
    let starts = merged(committed!("t11-caller-dies-while-it-starts"));
    let runs = merged(committed!("over-caller-dies-while-it-runs"));
    let ends = merged(committed!("over-caller-dies-as-it-ends"));
    assert_eq!(recorded(&starts), SIGNALLED);
    assert_eq!(recorded(&runs), SIGNALLED);
    assert_eq!(recorded(&ends), SUCCEEDED);
    // It ended by itself, but its caller had gone before that and its outputs are not read.
    let mut read = starts;
    let Command::Start(start) = &mut read.workload[0].line else {
        panic!("the first command is a start")
    };
    (start.work, start.outputs) = (1, 50);
    let Fault::Strike { strike, .. } = &mut read.faults[0] else {
        panic!("the fault is a strike")
    };
    strike.step = Step::StartRow;
    assert_eq!(recorded(&read), CANCELLED);
}

/// The second model's own scenarios, and the questions that were left: the later repairs break nothing there.
#[test]
fn what_held_before_still_holds() {
    let all: [(&str, &[&str]); 17] = [
        (committed!("control-end"), &[]),
        (committed!("control-revoked"), &[]),
        (committed!("control-renewed"), &[]),
        (committed!("control-hand-over"), &[]),
        (committed!("control-grant"), &[]),
        (committed!("fix-revocation-ran-out"), &[]),
        (committed!("fix-lease-ends-while-read"), &[]),
        (committed!("fix-fence-while-read"), &[]),
        (committed!("fix-lapsed-while-recorded"), &[]),
        (committed!("fix-result-first"), &[]),
        (committed!("fix-unfiled-then-retried"), &[]),
        (committed!("fix-restart-without-files"), &[]),
        (committed!("fix-capability-after-restart"), &[]),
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
        (
            committed!("old-x1-clock-behind"),
            &["b11-one-host-at-a-time"],
        ),
    ];
    for (text, fails) in all {
        let scenario = merged(text);
        assert_eq!(failed(&run(&scenario).unwrap()), fails, "{}", scenario.name);
    }
}

/// Each of the later repairs, taken away alone, brings a failure back.
#[test]
fn each_later_repair_is_needed() {
    let needed: [(Repair, &str, &[&str]); 6] = [
        (
            Repair::StopUnrecorded,
            committed!("t5-revoked-without-a-log"),
            &[B10, "b18-over-is-ended-soon", "b19-over-cannot-succeed"],
        ),
        (
            Repair::Enforcer,
            committed!("t7-ready-row-waits"),
            &["b6-ends-with-its-lease"],
        ),
        (
            Repair::GrantAsksOver,
            committed!("t10-granted-after-it-ran-out"),
            &["b17-over-is-granted-nothing"],
        ),
        (
            Repair::ServersToo,
            committed!("t9-call-of-a-revoked-attempt"),
            &["b20-servers-end-too"],
        ),
        (
            Repair::CallerSeen,
            committed!("t11-caller-dies-while-it-starts"),
            &["b21-an-end-has-its-row"],
        ),
        (
            Repair::StopReading,
            committed!("t13-revoked-while-read-for-long"),
            &["b22-over-is-read-no-further"],
        ),
    ];
    assert_eq!(needed.map(|n| n.0), Repair::ALL[12..]);
    for (repair, text, fails) in needed {
        let without = AuthorityScenario {
            without: BTreeSet::from([repair]),
            ..merged(text)
        };
        assert_eq!(failed(&run(&without).unwrap()), fails, "{}", repair.word());
    }
}

/// Only this model's files may have what the earlier commits were not modeled with.
#[test]
fn the_earlier_models_have_no_dying_callers_and_no_servers() {
    for (text, says) in [
        (committed!("t9-call-of-a-revoked-attempt"), "mcp"),
        (
            committed!("t11-caller-dies-while-it-starts"),
            "Unknown fault caller-dies",
        ),
    ] {
        let json = Json::parse(text).unwrap();
        for model in [Model::B5bd38c, Model::R5b294e4] {
            let error = AuthorityScenario::read_as(&json, model).unwrap_err();
            assert!(error.to_string().contains(says), "{error}");
        }
    }
    let text = committed!("t11-caller-dies-while-it-starts").replace("ready-row", "revoke-row");
    let error = AuthorityScenario::from_json(&Json::parse(&text).unwrap()).unwrap_err();
    assert!(error
        .to_string()
        .contains("A caller dies before one of admit"));
}

/// How the fences of a drawn run go.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fences {
    No,
    Rising,
    /// Any of three, falling and repeated ones too, or none.
    Mixed,
}

/// One or two hosts, up to three attempts, some with an MCP server, up to six commands about them, and up to three
/// faults, all drawn from `seed`. Unlike the second model's draws, single commands are held up anywhere, callers die,
/// fences fall, and sandboxes may outlive their daemon. A daemon that stands still as a whole is left out: it keeps no
/// time at all, which `untried-daemon-stands-still` shows.
fn drawn(seed: i64) -> AuthorityScenario {
    let mut stream = SplitMix64::stream(seed, &[71]);
    let mut draw = |bound: i64| stream.next_bounded(bound).unwrap();
    let hosts = 1 + i64::from(draw(4) == 0);
    let fences = [Fences::No, Fences::Rising, Fences::Rising, Fences::Mixed][draw(4) as usize];
    let (mut workload, mut faults) = (Vec::new(), Vec::new());
    let mut at = 1;
    for i in 0..1 + draw(3) {
        let fence = match fences {
            Fences::No => None,
            Fences::Rising => Some(i as u64 + 1),
            Fences::Mixed => (draw(4) > 0).then(|| 1 + draw(3) as u64),
        };
        let lease = fence.filter(|_| draw(2) == 0).map(|_| 20 + draw(100));
        let node = NodeId::of(1 + draw(hosts) as u32);
        let start = Start {
            attempt: format!("a{}", 1 + draw(2)),
            fence,
            lease,
            work: 1 + draw(80),
            outputs: draw(3) * draw(60),
            policy: 1,
            capability: (draw(3) == 0).then(|| "c1".to_string()),
            mcp: if draw(3) == 0 { 1 + draw(300) } else { 0 },
            hand_over: hosts == 2 && lease.is_some() && draw(2) == 0,
        };
        let line = Command::Start(start);
        workload.push(Work { at, node, line });
        at += draw(120);
    }
    for _ in 0..draw(7) {
        let attempt = format!("a{}", 1 + draw(2));
        let line = match draw(8) {
            0 | 1 if fences != Fences::No => Command::Renew {
                fence: 1 + draw(3) as u64,
                ttl: 1 + draw(120),
            },
            0..=2 => Command::Ask { attempt },
            3 | 4 => Command::Grant { attempt },
            _ => match draw(4) {
                1 => Command::Revoke {
                    scope: Scope::Capability("c1".into()),
                    ticks: None,
                },
                other => Command::Revoke {
                    ticks: Some(if draw(3) > 0 { 1 + draw(150) } else { 100_000 }),
                    scope: match other {
                        0 => Scope::Workload,
                        _ => Scope::Attempt(attempt),
                    },
                },
            },
        };
        let near = workload[draw(workload.len() as i64) as usize].at;
        let at = near + draw(80);
        let node = NodeId::of(1 + draw(hosts) as u32);
        workload.push(Work { at, node, line });
    }
    // As in the second model's draws: a revocation that has run out, is dropped with the next one, and comes back with
    // the clock.
    if draw(16) == 0 {
        let node = NodeId::of(1);
        let revoke = |attempt: &str, ticks: i64| Command::Revoke {
            scope: Scope::Attempt(attempt.into()),
            ticks: Some(ticks),
        };
        let again = Command::Start(Start {
            attempt: "a1".into(),
            fence: None,
            lease: None,
            work: 1 + draw(40),
            outputs: 0,
            policy: 1,
            capability: None,
            mcp: 0,
            hand_over: false,
        });
        let short = 1 + draw(40);
        let lines = [
            (300, revoke("a1", short)),
            (360, revoke("a3", 100_000)),
            (380, again),
        ];
        workload.extend(lines.map(|(at, line)| Work { at, node, line }));
        let (at, by) = (370, -100);
        faults.push(Fault::Clock { at, node, by });
    }
    let steps: Vec<Step> = Step::ALL.to_vec();
    let called = [
        Step::Admit,
        Step::StartRow,
        Step::Launch,
        Step::ReadyRow,
        Step::Register,
        Step::Supervise,
        Step::Settle,
        Step::ReadOutputs,
    ];
    for _ in 0..draw(4) {
        let near = workload[draw(workload.len() as i64) as usize].at;
        let at = near + draw(40);
        let node = NodeId::of(1 + draw(hosts) as u32);
        let ticks = Some(1 + draw(60));
        let any = steps[draw(steps.len() as i64) as usize];
        let strike = |step: Step, what: Blow| Fault::Strike {
            node,
            strike: Strike { at, step, what },
        };
        faults.push(match draw(7) {
            0 => Fault::LogDown { at, node, ticks },
            1 => Fault::RecordsDown { at, node, ticks },
            2 => Fault::Clock {
                at,
                node,
                by: draw(200) - 100,
            },
            3 => strike(called[draw(called.len() as i64) as usize], Blow::CallerDies),
            4 => strike(
                any,
                Blow::Kill {
                    after: draw(2) == 0,
                },
            ),
            _ => strike(
                any,
                Blow::Slow {
                    ticks: 1 + draw(90),
                },
            ),
        });
    }
    AuthorityScenario {
        model: MERGED,
        name: format!("drawn-{seed}"),
        scenario: "drawn".into(),
        seed,
        jitter: draw(3),
        workload,
        faults,
        hosts,
        margin: draw(40),
        dies_with_daemon: draw(4) > 0,
        counts_asked: false,
        without: BTreeSet::new(),
        horizon: 2000,
        description: None,
    }
}

/// What the invariants say about a drawn run. Where sandboxes outlive a killed daemon, two are known to fail: only the
/// next daemon ends what is left, so it runs on after its result and past its lease (`over-orphan-past-its-lease`).
fn broken(scenario: &AuthorityScenario) -> BTreeSet<&'static str> {
    let run = run(scenario).unwrap();
    let kill = |f: &Fault| matches!(f, Fault::Strike { strike, .. } if matches!(strike.what, Blow::Kill { .. }));
    let orphans = !scenario.dies_with_daemon && scenario.faults.iter().any(kill);
    let past = ["b6-ends-with-its-lease", "b14-nothing-after-the-result"];
    let known = |c: &Check| orphans && past.contains(&c.id);
    let bad = |c: &&Check| c.kind == INVARIANT && !c.violations.is_empty() && !known(c);
    run.report.checks.iter().filter(bad).map(|c| c.id).collect()
}

/// A search for a schedule that breaks what `main` promises. `CHRONOS_DRAWS` and `CHRONOS_FROM` make it a longer or
/// another one.
#[test]
fn no_drawn_schedule_breaks_what_main_promises() {
    let set = |name: &str, usual: i64| std::env::var(name).map_or(usual, |n| n.parse().unwrap());
    let from = set("CHRONOS_FROM", 0);
    for seed in from..from + set("CHRONOS_DRAWS", 3000) {
        let scenario = drawn(seed);
        let fails = broken(&scenario);
        assert_eq!(
            fails,
            BTreeSet::new(),
            "seed {seed}: {}",
            scenario.resolved().compact()
        );
    }
}

/// The same draws notice each of the thirteen repairs since `b5bd38c` when it is taken away.
#[test]
fn the_wider_draws_can_find_what_is_wrong() {
    for repair in &Repair::ALL[5..] {
        let seed = (0..20_000).find(|seed| {
            let mut scenario = drawn(*seed);
            scenario.without.insert(*repair);
            !broken(&scenario).is_empty()
        });
        println!("without {}: {seed:?}", repair.word());
        assert!(seed.is_some(), "{}", repair.word());
    }
}

//! The model of Sandbox's `main` at `4ede5de` (its ADR-076 to ADR-082) on the scenarios of the first two models and on
//! its own.

use super::scenario::{run, run_with, AuthorityScenario, Fault, Work, CALLED};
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
use std::collections::{BTreeMap, BTreeSet};

const MERGED: Model = Model::M4ede5de;
const B10: &str = "b10-revocable-without-a-log";
const B11: &str = "b11-one-host-at-a-time";
const B13: &str = "b13-granted-row-takes-effect";
const B18: &str = "b18-over-is-ended-soon";
const B20: &str = "b20-servers-end-too";
const B23: &str = "b23-unrecorded-is-not-claimed";

macro_rules! committed {
    ($name:literal) => {
        include_str!(concat!("../../scenarios/sandbox/", $name, ".json"))
    };
}

fn merged(text: &str) -> AuthorityScenario {
    AuthorityScenario::read_as(&Json::parse(text).unwrap(), MERGED).unwrap()
}

/// The first eleven trials, the thirteenth, and T19 to T21 on the real program, on Linux (EXP-0081 to EXP-0085). What
/// its callers heard is theirs, not the model's. T8 and T12, T14 to T18 are about things that are not modeled.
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
        // These three fail at this commit, on the real program too.
        (
            committed!("t19-server-of-a-refused-attempt"),
            "1:refused/launch_refused log:1.session.start",
            &[B20],
        ),
        (
            committed!("t20-revocation-waits-for-its-file"),
            "1:cancelled/revoked 2:ok log:1.session.start,1.session.ready,2.session.revoked,1.session.stop",
            &[B18, B20],
        ),
        (
            committed!("t20-ends-a-later-attempt"),
            "1:ok 2:cancelled/revoked log:1.session.revoked,2.session.start,2.session.ready,2.session.stop",
            &[B23],
        ),
        (
            committed!("t21-granted-while-it-starts"),
            "1:succeeded 2:done 3:error log:1.session.start,1.session.ready,3.approval.granted,1.session.stop",
            &[B13],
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
        // T20 for a capability, whose revocation is written in the same order.
        (
            committed!("t20-capability-waits-for-its-file"),
            "1:cancelled/revoked 2:ok log:1.session.start,1.session.ready,2.capability.revoked,1.session.stop",
            &[B18, B20],
        ),
        (
            committed!("over-revoked-after-its-program-was-read"),
            "1:cancelled/revoked 2:ok log:2.session.revoked,1.session.start,1.session.ready,1.session.stop",
            &[],
        ),
        (
            committed!("over-server-starts-late"),
            "1:succeeded log:1.session.start,1.session.ready,1.session.stop",
            &[],
        ),
        (
            committed!("over-server-starts-too-late"),
            "1:cancelled/revoked 2:ok log:1.session.start,1.session.ready,2.session.revoked,1.session.stop",
            &[],
        ),
        (
            committed!("over-the-older-one-is-not-gone"),
            "1:cancelled/superseded 2:refused/broker_unavailable log:1.session.start,1.session.ready,2.launch_refused,1.session.stop",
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
    assert_eq!(needed.map(|n| n.0), Repair::ALL[12..18]);
    for (repair, text, fails) in needed {
        let without = AuthorityScenario {
            without: BTreeSet::from([repair]),
            ..merged(text)
        };
        assert_eq!(failed(&run(&without).unwrap()), fails, "{}", repair.word());
    }
}

/// What fails at this commit holds with the repair that is proposed for it, and with that one alone.
#[test]
fn each_proposed_repair_repairs_its_trial() {
    let repaired = [
        (
            Repair::NoteFirst,
            committed!("t20-revocation-waits-for-its-file"),
        ),
        (
            Repair::NoteFirst,
            committed!("t20-capability-waits-for-its-file"),
        ),
        (Repair::NoteFirst, committed!("t20-ends-a-later-attempt")),
        (
            Repair::RefusedEndsServers,
            committed!("t19-server-of-a-refused-attempt"),
        ),
        (
            Repair::GrantAsksRegistered,
            committed!("t21-granted-while-it-starts"),
        ),
    ];
    for (repair, text) in repaired {
        for more in Model::proposed() {
            let fails = failed(&run_with(&merged(text), &[*more]).unwrap());
            assert_eq!(fails.is_empty(), *more == repair, "{}", more.word());
        }
    }
    let text = committed!("t19-server-of-a-refused-attempt");
    let named = text.replace(r#""hosts": 1"#, r#""hosts": 1, "without": ["note-first"]"#);
    let error = AuthorityScenario::read_as(&Json::parse(&named).unwrap(), MERGED).unwrap_err();
    assert!(error.to_string().contains("Unknown repair note-first"));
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
/// fences fall, policies change, and sandboxes may outlive their daemon. Two things are left out. A daemon that stands
/// still as a whole keeps no time at all (`untried-daemon-stands-still`). A scheduler that counts a renewal it only asked
/// for breaks its own rule.
pub(super) fn drawn(model: Model, seed: i64) -> AuthorityScenario {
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
            policy: 1 + u64::from(draw(12) == 0),
            capability: (draw(3) == 0).then(|| format!("c{}", 1 + draw(2))),
            mcp: if draw(3) == 0 { 1 + draw(300) } else { 0 },
            mcp_start: 0,
            hand_over: hosts == 2 && lease.is_some() && draw(4) > 0,
        };
        let start = Start {
            mcp_start: if start.mcp > 0 { draw(2) * draw(80) } else { 0 },
            ..start
        };
        let line = Command::Start(start);
        workload.push(Work { at, node, line });
        at += draw(120);
    }
    for _ in 0..draw(7) {
        let attempt = format!("a{}", 1 + draw(2));
        let line = match draw(9) {
            8 => Command::Policy {
                version: 1 + draw(2) as u64,
            },
            0 | 1 if fences != Fences::No => Command::Renew {
                fence: 1 + draw(3) as u64,
                ttl: 1 + draw(120),
            },
            0..=2 => Command::Ask { attempt },
            3 | 4 => Command::Grant { attempt },
            _ => match draw(4) {
                1 => Command::Revoke {
                    scope: Scope::Capability(format!("c{}", 1 + draw(2))),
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
            mcp_start: 0,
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
    let steps = Step::ALL.iter().copied();
    let steps: Vec<Step> = steps.filter(|step| model.has_step(*step)).collect();
    for _ in 0..draw(4) {
        let near = workload[draw(workload.len() as i64) as usize].at;
        let at = near + draw(40);
        let node = NodeId::of(1 + draw(hosts) as u32);
        let ticks = (draw(8) > 0).then(|| 1 + draw(60));
        let any = steps[draw(steps.len() as i64) as usize];
        let strike = |step: Step, what: Blow| Fault::Strike {
            node,
            strike: Strike { at, step, what },
        };
        faults.push(match draw(8) {
            7 => Fault::LoseAnswer { at, node },
            0 => Fault::LogDown { at, node, ticks },
            1 => Fault::RecordsDown { at, node, ticks },
            2 => Fault::Clock {
                at,
                node,
                by: draw(200) - 100,
            },
            3 => strike(CALLED[draw(CALLED.len() as i64) as usize], Blow::CallerDies),
            4 => strike(
                any,
                Blow::Kill {
                    after: draw(2) == 0,
                },
            ),
            _ => {
                let most = if draw(8) == 0 { 500 } else { 90 };
                let ticks = 1 + draw(most);
                strike(any, Blow::Slow { ticks })
            }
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
        hosts,
        margin: draw(40),
        dies_with_daemon: draw(4) > 0,
        counts_asked: false,
        without: BTreeSet::new(),
        horizon: 2000,
        description: None,
    }
}

/// The repairs that were proposed for T19 to T21, all but one. With all three, nothing else may be left to find.
fn proposed(but: Option<Repair>) -> Vec<Repair> {
    let all = Model::proposed().iter().copied();
    all.filter(|r| Some(*r) != but).collect()
}

/// What fails in a drawn run with these repairs: the invariants, `b4`, and `b11` where the scheduler can keep its rule.
/// Where sandboxes outlive a killed daemon, two are known to fail for what that daemon left, and for that alone: only
/// the next daemon ends it, so it runs on after its result and past its lease (`over-orphan-past-its-lease`).
pub(super) fn broken(scenario: &AuthorityScenario, more: &[Repair]) -> BTreeSet<&'static str> {
    let run = run_with(scenario, more).unwrap();
    let (mut running, mut left) = (BTreeMap::new(), BTreeSet::new());
    for event in run.network.trace() {
        match event {
            TraceEvent::Observed(_, node, Note::Launched { command, .. }) => {
                running.insert(*command, *node);
            }
            TraceEvent::Observed(_, _, Note::Ended { run, .. }) => {
                running.remove(run);
            }
            TraceEvent::Observed(_, node, Note::Killed { .. }) => {
                let own = running.iter().filter(|(_, host)| *host == node);
                left.extend(own.map(|(run, _)| format!("attempt {run} ")));
            }
            _ => {}
        }
    }
    let past = ["b6-ends-with-its-lease", "b14-nothing-after-the-result"];
    let known = |c: &Check, says: &str| {
        past.contains(&c.id) && left.iter().any(|attempt| says.contains(attempt.as_str()))
    };
    // Every attempt has a lease and every one after the first waits for it, the clocks are right, the scheduler hears its
    // answers, and its margin covers the ends that take their time and whatever holds the daemon up: an attempt whose
    // lease was good when it was looked at may be launched later.
    let unruly = |f: &Fault| match f {
        Fault::Clock { .. } | Fault::LoseAnswer { .. } => true,
        Fault::Strike { strike, .. } => {
            matches!(strike.what, Blow::Kill { .. } | Blow::CallerDies)
        }
        _ => false,
    };
    let slow = |f: &Fault| match f {
        Fault::Strike { strike, .. } => match strike.what {
            Blow::Slow { ticks } => ticks,
            _ => 0,
        },
        _ => 0,
    };
    let mut starts = scenario.workload.iter().filter_map(|w| w.line.start());
    let ruly = scenario.margin >= 15 + scenario.faults.iter().map(slow).sum::<i64>()
        && starts.next().is_some_and(|s| s.lease.is_some())
        && starts.all(|s| s.hand_over)
        && !scenario.faults.iter().any(unruly);
    let judged = |c: &&Check| match c.id {
        B11 => ruly,
        "b4-failed-renewal-changes-nothing" => true,
        _ => c.kind == INVARIANT,
    };
    let bad = |c: &&Check| c.violations.iter().any(|v| !known(c, &v.message));
    let checks = run.report.checks.iter().filter(judged).filter(bad);
    checks.map(|c| c.id).collect()
}

/// A search for a schedule that breaks what `main` promises, in another way than T19 to T21 do. `CHRONOS_DRAWS` and
/// `CHRONOS_FROM` make it a longer or another one.
#[test]
fn no_drawn_schedule_breaks_more_than_the_three_that_are_known() {
    let set = |name: &str, usual: i64| std::env::var(name).map_or(usual, |n| n.parse().unwrap());
    let from = set("CHRONOS_FROM", 0);
    let mut as_it_is = BTreeMap::new();
    for seed in from..from + set("CHRONOS_DRAWS", 3000) {
        let scenario = drawn(MERGED, seed);
        let fails = broken(&scenario, &proposed(None));
        assert_eq!(
            fails,
            BTreeSet::new(),
            "seed {seed}: {}",
            scenario.resolved().compact()
        );
        for check in broken(&scenario, &[]) {
            as_it_is.entry(check).or_insert((0, seed)).0 += 1;
        }
    }
    println!("from {from}, without the proposed repairs, how many and the first: {as_it_is:?}");
}

/// The same draws notice each repair since `b5bd38c` when it is taken away, and each proposed one that is not there.
#[test]
fn the_wider_draws_can_find_what_is_wrong() {
    let without = |scenario: &AuthorityScenario, repair: Repair| {
        let mut scenario = scenario.clone();
        scenario.without.insert(repair);
        scenario
    };
    for repair in &Repair::ALL[5..21] {
        let seed = (0..60_000).find(|seed| {
            let scenario = drawn(MERGED, *seed);
            if Model::proposed().contains(repair) {
                return !broken(&scenario, &proposed(Some(*repair))).is_empty();
            }
            // Something fails that does not fail with it. The proposed ones are left out: one of them does more than
            // `row-is-enough` and would hide it.
            let fails = broken(&without(&scenario, *repair), &[]);
            !fails.is_subset(&broken(&scenario, &[]))
        });
        println!("without {}: {seed:?}", repair.word());
        assert!(seed.is_some(), "{}", repair.word());
    }
}

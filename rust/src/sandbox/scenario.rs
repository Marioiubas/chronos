//! Named lifecycle scenarios and the model's predictions for each configuration, as
//! `chronos-sandbox-prediction/1`. Sandbox replays the external events against a real `brokerd` and compares
//! what it observes with these predictions (Sandbox ADR-063); the comparison runs there, not here.

use super::check::violations;
use super::explore::replay;
use super::model::{enabled, step, Budget, Config, Event, Outcome, Row, Scope, State};
use super::{MODEL, PIN, PREDICTION_SCHEMA};
use crate::evidence::Json;

pub struct Scenario {
    pub name: &'static str,
    pub description: &'static str,
    /// Whether the external events can be ordered on a real system (some orderings are internal races).
    pub replayable: bool,
    pub events: Vec<Event>,
}

use Event::*;

pub fn all() -> Vec<Scenario> {
    let a1 = 0;
    let a2 = 1;
    vec![
        Scenario {
            name: "revoke-attempt-while-running",
            description: "a running attempt is revoked; a stale retry of it is refused; the next attempt runs",
            replayable: true,
            events: vec![
                Start(a1), Launch(a1), Check(a1), Revoke(Scope::Attempt(a1)), Check(a1), Finish(a1),
                Retry(a1), Start(a2), Launch(a2), Check(a2), Exit(a2), Finish(a2),
            ],
        },
        Scenario {
            name: "revoke-workload-before-start",
            description: "the workload is revoked before its first attempt is admitted",
            replayable: true,
            events: vec![Revoke(Scope::Workload), Start(a1)],
        },
        Scenario {
            name: "revocation-expires-then-stale-retry",
            description: "a revoked attempt is sent again after the revocation expired, and runs",
            replayable: true,
            events: vec![
                Start(a1), Launch(a1), Check(a1), Revoke(Scope::Attempt(a1)), Check(a1), Finish(a1),
                Tick, Tick, Retry(a1), Launch(a1), Check(a1), Exit(a1), Finish(a1),
            ],
        },
        Scenario {
            name: "daemon-crash-while-running",
            description: "brokerd is killed while an attempt runs; the CLI reports broker_unavailable",
            replayable: true,
            events: vec![Start(a1), Launch(a1), Check(a1), Crash],
        },
        Scenario {
            name: "daemon-crash-restart-next-attempt",
            description: "after the crash the daemon restarts and the scheduler runs the next attempt",
            replayable: true,
            events: vec![Start(a1), Launch(a1), Check(a1), Crash, Restart, Start(a2), Launch(a2), Check(a2)],
        },
        Scenario {
            name: "daemon-and-cli-crash-then-next-attempt",
            description: "brokerd and the CLI are killed together; no result is written, and the next attempt \
                          starts a new brokerd",
            replayable: true,
            events: vec![
                Start(a1),
                Launch(a1),
                Check(a1),
                CrashAll,
                Restart,
                Start(a2),
                Launch(a2),
                Check(a2),
            ],
        },
        Scenario {
            name: "stop-running-attempt",
            description: "the scheduler cancels a running attempt",
            replayable: true,
            events: vec![Start(a1), Launch(a1), Check(a1), Stop(a1), Finish(a1)],
        },
        Scenario {
            name: "deadline-while-running",
            description: "the request's not_after passes while the attempt runs",
            replayable: true,
            events: vec![Start(a1), Launch(a1), Check(a1), Tick, Tick, Tick, Deadline(a1), Finish(a1)],
        },
        Scenario {
            name: "revoke-between-admission-and-launch",
            description: "the revocation lands after admission and before the loop's first check",
            replayable: false,
            events: vec![Start(a1), Revoke(Scope::Attempt(a1)), Launch(a1), Check(a1), Finish(a1)],
        },
        Scenario {
            name: "exit-races-revocation",
            description: "the workload exits as the revocation lands; the loop sees the exit first",
            replayable: false,
            events: vec![Start(a1), Launch(a1), Check(a1), Revoke(Scope::Attempt(a1)), Exit(a1), Finish(a1)],
        },
        Scenario {
            name: "grant-after-revocation",
            description: "an approval is granted after the session's attempt was revoked, before teardown",
            replayable: false,
            events: vec![Start(a1), Launch(a1), Check(a1), Ask, Revoke(Scope::Attempt(a1)), GrantRecord],
        },
        Scenario {
            name: "grant-row-then-session-ends",
            description: "the grant is on record, then the session ends before the grant is applied",
            replayable: false,
            events: vec![Start(a1), Launch(a1), Check(a1), Ask, GrantRecord, Exit(a1), Finish(a1), GrantApply],
        },
    ]
}

/// What a scenario leads to under one configuration, or why it cannot run there.
pub struct Prediction {
    pub outcomes: Vec<(u8, Outcome)>,
    pub max_live: usize,
    pub live_at_end: usize,
    pub ran_after_result: bool,
    pub violated: Vec<&'static str>,
}

/// Replay a scenario's path under `config`. Events not enabled under `config` (a step that only exists with or
/// without the fixes) are an error: every scenario path is valid under every configuration.
pub fn predict(config: Config, scenario: &Scenario) -> Result<Prediction, String> {
    let budget = Budget::DEFAULT;
    let mut s = State::initial(budget);
    let (mut max_live, mut ran_after, mut violated) = (0, false, Vec::new());
    for (k, &e) in scenario.events.iter().enumerate() {
        if !enabled(&s).contains(&e) {
            return Err(format!(
                "{}: event {k} ({}) is not enabled under {}",
                scenario.name,
                e.label(),
                config.name()
            ));
        }
        s = step(config, &s, e);
        max_live = max_live.max(s.procs.len());
        for v in violations(&s) {
            if v.id == "L3-nothing-runs-after-result" {
                ran_after = true;
            }
            if !violated.contains(&v.id) {
                violated.push(v.id);
            }
        }
    }
    debug_assert!(replay(config, budget, &scenario.events).is_ok());
    let outcomes = s
        .audit
        .iter()
        .filter_map(|r| match *r {
            Row::Result {
                attempt, outcome, ..
            } => Some((attempt, outcome)),
            _ => None,
        })
        .collect();
    violated.sort();
    Ok(Prediction {
        outcomes,
        max_live,
        live_at_end: s.procs.len(),
        ran_after_result: ran_after,
        violated,
    })
}

pub fn prediction_json(scenario: &Scenario) -> Json {
    let configs = Config::all()
        .into_iter()
        .map(|c| {
            let body = match predict(c, scenario) {
                Ok(p) => Json::object([
                    (
                        "results",
                        Json::Array(
                            p.outcomes
                                .iter()
                                .map(|(a, o)| {
                                    Json::object([
                                        ("attempt", Json::str(format!("a{}", a + 1))),
                                        ("outcome", Json::str(o.name())),
                                    ])
                                })
                                .collect(),
                        ),
                    ),
                    ("max_live_processes", Json::int(p.max_live as i64)),
                    ("live_processes_at_end", Json::int(p.live_at_end as i64)),
                    ("ran_after_result", Json::Bool(p.ran_after_result)),
                    (
                        "violated",
                        Json::Array(p.violated.iter().map(|v| Json::str(*v)).collect()),
                    ),
                ]),
                Err(e) => Json::object([("not_applicable", Json::str(e))]),
            };
            Json::object([("config", Json::str(c.name())), ("prediction", body)])
        })
        .collect();
    Json::object([
        ("schema", Json::str(PREDICTION_SCHEMA)),
        ("model", Json::str(MODEL)),
        ("pin", Json::str(PIN)),
        ("scenario", Json::str(scenario.name)),
        ("description", Json::str(scenario.description)),
        ("replayable", Json::Bool(scenario.replayable)),
        (
            "events",
            Json::Array(
                scenario
                    .events
                    .iter()
                    .map(|e| {
                        Json::object([
                            ("event", Json::str(e.label())),
                            (
                                "actor",
                                Json::str(if e.external() { "external" } else { "system" }),
                            ),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("predictions", Json::Array(configs)),
    ])
}

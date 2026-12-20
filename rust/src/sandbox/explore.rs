//! Breadth-first exploration of every interleaving within a budget. Because the search is breadth first, the
//! first path to reach a violation is a shortest one: each counterexample is minimal in length, and no further
//! minimization is needed.
//!
//! The actors multiply the space (all five at once is about 10^8 states), so [`explore_small_scope`] explores
//! every budget with at most [`MAX_ACTORS`] actors active and keeps the shortest counterexample across them.
//! A path found under a smaller budget is valid under [`Budget::DEFAULT`], which is how it is replayed.

use super::check::{violations, Kind, Property, PROPERTIES};
use super::model::{enabled, step, Budget, Config, Event, Row, State};
use super::{COUNTEREXAMPLE_SCHEMA, MODEL, PIN};
use crate::evidence::Json;
use std::collections::{BTreeMap, HashSet, VecDeque};

/// The search stops at this many distinct states (a guard, far above what the default budget reaches).
pub const MAX_STATES: usize = 5_000_000;
/// The most actors (revoker, stale lease, crash, approver, canceller) active in one exploration.
pub const MAX_ACTORS: u32 = 3;

pub struct Exploration {
    pub config: Config,
    pub states: usize,
    pub depth: usize,
    /// The shortest path to each violated property, by property.
    pub counterexamples: BTreeMap<Property, Vec<Event>>,
}

pub fn explore(config: Config, budget: Budget) -> Exploration {
    let start = State::initial(budget);
    let mut seen: HashSet<State> = HashSet::new();
    seen.insert(start.clone());
    let mut queue: VecDeque<(State, Vec<Event>)> = VecDeque::from([(start, Vec::new())]);
    let mut counterexamples: BTreeMap<Property, Vec<Event>> = BTreeMap::new();
    let mut depth = 0;
    while let Some((s, path)) = queue.pop_front() {
        depth = depth.max(path.len());
        for e in enabled(&s) {
            let n = step(config, &s, e);
            if !seen.insert(n.clone()) {
                continue;
            }
            assert!(
                seen.len() <= MAX_STATES,
                "the state space outgrew its guard"
            );
            let mut p = path.clone();
            p.push(e);
            for v in violations(&n) {
                counterexamples.entry(v).or_insert_with(|| p.clone());
            }
            queue.push_back((n, p));
        }
    }
    Exploration {
        config,
        states: seen.len(),
        depth,
        counterexamples,
    }
}

/// Every budget with each actor at most once and at most [`MAX_ACTORS`] of them.
pub fn small_budgets() -> Vec<Budget> {
    (0u8..32)
        .filter(|m| m.count_ones() <= MAX_ACTORS)
        .map(|m| Budget {
            revokes: m & 1,
            retries: (m >> 1) & 1,
            crashes: (m >> 2) & 1,
            asks: (m >> 3) & 1,
            stops: (m >> 4) & 1,
        })
        .collect()
}

/// [`explore`] over [`small_budgets`]; `states` sums the explorations, `depth` is their maximum.
pub fn explore_small_scope(config: Config) -> Exploration {
    let mut all = Exploration {
        config,
        states: 0,
        depth: 0,
        counterexamples: BTreeMap::new(),
    };
    for b in small_budgets() {
        let x = explore(config, b);
        all.states += x.states;
        all.depth = all.depth.max(x.depth);
        for (p, path) in x.counterexamples {
            let keep = all.counterexamples.get(&p).is_none_or(|q| {
                path.len() < q.len() || (path.len() == q.len() && labels(&path) < labels(q))
            });
            if keep {
                all.counterexamples.insert(p, path);
            }
        }
    }
    all
}

fn labels(path: &[Event]) -> Vec<String> {
    path.iter().map(|e| e.label()).collect()
}

/// Replay `events` from the initial state; every event must be enabled where it is applied.
pub fn replay(config: Config, budget: Budget, events: &[Event]) -> Result<State, String> {
    let mut s = State::initial(budget);
    for (k, &e) in events.iter().enumerate() {
        if !enabled(&s).contains(&e) {
            return Err(format!("event {k} ({}) is not enabled", e.label()));
        }
        s = step(config, &s, e);
    }
    Ok(s)
}

fn row_json(r: &Row) -> Json {
    match *r {
        Row::Revoked {
            scope,
            at,
            not_after,
        } => Json::object([
            ("row", Json::str("session.revoked")),
            ("scope", Json::str(scope.label())),
            ("at", Json::int(at)),
            ("not_after", Json::int(not_after)),
        ]),
        Row::Started {
            attempt,
            session,
            admitted_at,
        } => Json::object([
            ("row", Json::str("session.start")),
            ("attempt", Json::str(format!("a{}", attempt + 1))),
            ("session", Json::int(session)),
            ("admitted_at", Json::int(admitted_at)),
        ]),
        Row::Result {
            attempt,
            session,
            outcome,
            at,
        } => Json::object([
            ("row", Json::str("execution.result")),
            ("attempt", Json::str(format!("a{}", attempt + 1))),
            ("session", Json::int(session)),
            ("outcome", Json::str(outcome.name())),
            ("at", Json::int(at)),
        ]),
        Row::Granted { session, at } => Json::object([
            ("row", Json::str("approval.granted")),
            ("session", Json::int(session)),
            ("at", Json::int(at)),
        ]),
        Row::Denied { session } => Json::object([
            ("row", Json::str("approval.denied")),
            ("session", Json::int(session)),
        ]),
    }
}

/// A counterexample as `chronos-sandbox-counterexample/1`.
pub fn counterexample_json(config: Config, property: &Property, events: &[Event]) -> Json {
    let end = replay(config, Budget::DEFAULT, events).expect("a found path replays");
    Json::object([
        ("schema", Json::str(COUNTEREXAMPLE_SCHEMA)),
        ("model", Json::str(MODEL)),
        ("pin", Json::str(PIN)),
        ("config", Json::str(config.name())),
        ("property", Json::str(property.id)),
        (
            "kind",
            Json::str(if property.kind == Kind::Invariant {
                "invariant"
            } else {
                "hypothesis"
            }),
        ),
        ("statement", Json::str(property.statement)),
        (
            "events",
            Json::Array(
                events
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
        (
            "audit",
            Json::Array(end.audit.iter().map(row_json).collect()),
        ),
        ("live_processes", Json::int(end.procs.len() as i64)),
        (
            "status",
            Json::str("candidate: to be confirmed or refuted on the real system"),
        ),
    ])
}

/// The summary table: for each configuration, each property found or not.
pub fn summary_json(runs: &[Exploration]) -> Json {
    Json::object([
        ("schema", Json::str("chronos-sandbox-exploration/1")),
        ("model", Json::str(MODEL)),
        ("pin", Json::str(PIN)),
        (
            "configs",
            Json::Array(
                runs.iter()
                    .map(|x| {
                        Json::object([
                            ("config", Json::str(x.config.name())),
                            ("states", Json::int(x.states as i64)),
                            ("depth", Json::int(x.depth as i64)),
                            (
                                "properties",
                                Json::Array(
                                    PROPERTIES
                                        .iter()
                                        .map(|p| {
                                            Json::object([
                                                ("property", Json::str(p.id)),
                                                (
                                                    "violated_in",
                                                    match x.counterexamples.get(p) {
                                                        Some(path) => Json::int(path.len() as i64),
                                                        None => Json::Null,
                                                    },
                                                ),
                                            ])
                                        })
                                        .collect(),
                                ),
                            ),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
}

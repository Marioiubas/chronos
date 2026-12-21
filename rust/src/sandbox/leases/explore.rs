//! Breadth-first exploration of every interleaving of the two-host lease model. Breadth first means the first
//! path to reach a property is a shortest one, so each counterexample is minimal in length (ties go to the
//! first event in [`super::model::enabled`]'s fixed order).

use super::check::{flagged, Kind, Property, PROPERTIES};
use super::model::{enabled, host_label, step, Config, Event, Receiver, State};
use super::model::{LEASE_TTL, MAX_TIME, SKEW_BOUND, TEARDOWN};
use super::{COUNTEREXAMPLE_SCHEMA, EXPLORATION_SCHEMA, MODEL, PIN};
use crate::evidence::Json;
use std::collections::{BTreeMap, HashSet, VecDeque};

/// The search stops at this many distinct states (a guard, far above what the model reaches).
pub const MAX_STATES: usize = 5_000_000;

pub struct Exploration {
    pub config: Config,
    pub states: usize,
    pub depth: usize,
    /// The shortest path to each property violated or witness reached.
    pub paths: BTreeMap<Property, Vec<Event>>,
}

impl Exploration {
    /// The invariants violated, with their shortest paths.
    pub fn counterexamples(&self) -> impl Iterator<Item = (&Property, &Vec<Event>)> {
        self.paths.iter().filter(|(p, _)| p.kind == Kind::Invariant)
    }
}

pub fn explore(config: Config) -> Exploration {
    let start = State::initial();
    let mut seen: HashSet<State> = HashSet::from([start.clone()]);
    let mut queue: VecDeque<(State, Vec<Event>)> = VecDeque::from([(start, Vec::new())]);
    let mut paths: BTreeMap<Property, Vec<Event>> = BTreeMap::new();
    let mut depth = 0;
    while let Some((s, path)) = queue.pop_front() {
        depth = depth.max(path.len());
        for e in enabled(config, &s) {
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
            for v in flagged(&n) {
                paths.entry(v).or_insert_with(|| p.clone());
            }
            queue.push_back((n, p));
        }
    }
    Exploration {
        config,
        states: seen.len(),
        depth,
        paths,
    }
}

/// Replay `events` from the initial state; every event must be enabled where it is applied. Returns every
/// state along the way, the initial one first.
pub fn replay(config: Config, events: &[Event]) -> Result<Vec<State>, String> {
    let mut states = vec![State::initial()];
    for (k, &e) in events.iter().enumerate() {
        let s = states.last().expect("at least the initial state");
        if !enabled(config, s).contains(&e) {
            return Err(format!("event {k} ({}) is not enabled", e.label()));
        }
        states.push(step(config, s, e));
    }
    Ok(states)
}

fn config_json(c: Config) -> Json {
    Json::object([
        ("name", Json::str(c.name())),
        ("policy", Json::str(c.policy.name())),
        (
            "reassign_after",
            Json::str(format!(
                "lease_expires_at + {} (skew bound {SKEW_BOUND}, teardown {TEARDOWN}; strictly after)",
                c.policy.margin()
            )),
        ),
        ("assumed_skew", Json::int(SKEW_BOUND)),
        ("actual_skew", Json::int(c.actual_skew)),
        ("lease_ttl", Json::int(LEASE_TTL)),
        ("teardown", Json::int(TEARDOWN)),
        ("max_time", Json::int(MAX_TIME)),
        ("host_ends_attempt_on_lapse", Json::Bool(c.host_lapse)),
        ("host_fences", Json::Bool(c.host_fences)),
        (
            "receiver",
            Json::str(match c.receiver {
                Receiver::Unchecked => "unchecked",
                Receiver::FenceChecked => "fence-checked",
            }),
        ),
    ])
}

/// A counterexample as `chronos-sandbox-lease-counterexample/1`.
pub fn counterexample_json(config: Config, property: &Property, events: &[Event]) -> Json {
    let states = replay(config, events).expect("a found path replays");
    let end = states.last().expect("an end state");
    Json::object([
        ("schema", Json::str(COUNTEREXAMPLE_SCHEMA)),
        ("model", Json::str(MODEL)),
        ("pin", Json::str(PIN)),
        ("evidence", Json::str("modeled behavior")),
        ("config", config_json(config)),
        ("property", Json::str(property.id)),
        ("statement", Json::str(property.statement)),
        (
            "events",
            Json::Array(
                events
                    .iter()
                    .zip(&states)
                    .map(|(e, before)| {
                        Json::object([
                            ("at", Json::int(before.now)),
                            ("event", Json::str(e.label())),
                            ("actor", Json::str(e.actor())),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "alive_at_end",
            Json::Array(
                end.procs
                    .iter()
                    .filter(|p| p.alive())
                    .map(|p| {
                        Json::object([
                            ("host", Json::str(host_label(p.host))),
                            ("fence", Json::int(p.fence)),
                            ("lease_expires_at", Json::int(p.lease)),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "status",
            Json::str(
                "candidate: modeled behavior, to be reproduced or refuted on the real system (Sandbox, ComputeMesh)",
            ),
        ),
    ])
}

/// The summary: for each configuration, the states explored and each property's shortest path length.
pub fn summary_json(runs: &[Exploration]) -> Json {
    let props = |x: &Exploration| {
        Json::Array(
            PROPERTIES
                .iter()
                .map(|p| {
                    let len = x.paths.get(p).map(|path| Json::int(path.len() as i64));
                    Json::object([
                        ("property", Json::str(p.id)),
                        (
                            "kind",
                            Json::str(match p.kind {
                                Kind::Invariant => "invariant",
                                Kind::Witness => "witness",
                            }),
                        ),
                        (
                            match p.kind {
                                Kind::Invariant => "violated_in",
                                Kind::Witness => "reached_in",
                            },
                            len.unwrap_or(Json::Null),
                        ),
                    ])
                })
                .collect(),
        )
    };
    Json::object([
        ("schema", Json::str(EXPLORATION_SCHEMA)),
        ("model", Json::str(MODEL)),
        ("pin", Json::str(PIN)),
        ("evidence", Json::str("modeled behavior")),
        (
            "configs",
            Json::Array(
                runs.iter()
                    .map(|x| {
                        Json::object([
                            ("config", config_json(x.config)),
                            ("states", Json::int(x.states as i64)),
                            ("depth", Json::int(x.depth as i64)),
                            ("properties", props(x)),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
}

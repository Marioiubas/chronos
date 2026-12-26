//! The faults of Sandbox's authority records for generated schedules, and the state each fault of a run struck (ADR-0070
//! S3). Only faults that the harness can place on the real daemon are here, so that a generated scenario can be run.

use super::Strike;
use crate::core::NodeId;
use crate::error::{argument, Error, Result};
use crate::evidence::Json;
use crate::exploration::generate::{EventKind, Lasts, Placement};
use crate::exploration::set_path;
use crate::network::TraceEvent;
use crate::sandbox::{Note, SandboxAuthority};
use std::collections::BTreeMap;

const KILL: &str = "kill";
const SLOW: &str = "slow";
const LOG_DOWN: &str = "log-down";
const RECORDS_DOWN: &str = "records-down";

/// The tick of a kill or a slow step is the one from which it waits for its step, as in a scenario file.
pub static EVENTS: [EventKind; 4] = [
    EventKind {
        name: KILL,
        on: Some("a step as HOST/before|after/STEP"),
        lasts: Lasts::Moment,
        occupies: None,
        place: |json, p| {
            let [host, when, step] = parts(p, "HOST/before|after/STEP")?;
            if !["before", "after"].contains(&when) {
                return argument(format!("{}: {when} is not before or after", p.label()));
            }
            push(json, p, host, vec![(when, Json::str(step))])
        },
    },
    EventKind {
        name: SLOW,
        on: Some("a step as HOST/STEP"),
        lasts: Lasts::Always,
        // Two waits at one step are one longer wait.
        occupies: Some(|on| format!("slow {on}")),
        place: |json, p| {
            let [host, step] = parts(p, "HOST/STEP")?;
            push(json, p, host, vec![("before", Json::str(step))])
        },
    },
    EventKind {
        name: LOG_DOWN,
        on: Some("a host"),
        lasts: Lasts::MayStay,
        occupies: Some(|on| format!("log of {on}")),
        place: |json, p| push(json, p, &p.on, Vec::new()),
    },
    EventKind {
        name: RECORDS_DOWN,
        on: Some("a host"),
        lasts: Lasts::MayStay,
        occupies: Some(|on| format!("records of {on}")),
        place: |json, p| push(json, p, &p.on, Vec::new()),
    },
];

fn parts<'a, const N: usize>(p: &'a Placement, form: &str) -> Result<[&'a str; N]> {
    let parts: Vec<&str> = p.on.split('/').collect();
    parts
        .try_into()
        .map_err(|_| Error::Argument(format!("{}: on is {form}", p.label())))
}

/// Adds the fault, with its length if it has one.
fn push(json: &mut Json, p: &Placement, host: &str, what: Vec<(&str, Json)>) -> Result<()> {
    let mut faults = match json.get("faults") {
        None => Vec::new(),
        Some(Json::Array(faults)) => faults.clone(),
        Some(_) => return argument("faults must be an array"),
    };
    let mut fault = vec![
        ("at".to_string(), Json::int(p.at)),
        ("kind".to_string(), Json::str(p.kind.name)),
        ("node".to_string(), Json::str(host)),
    ];
    fault.extend(what.into_iter().map(|(k, v)| (k.to_string(), v)));
    fault.extend(p.until.map(|t| ("ticks".to_string(), Json::int(t - p.at))));
    faults.push(Json::Object(fault));
    set_path(json, &["faults".to_string()], Json::Array(faults))
}

/// What a host has shown so far, from its notes alone.
#[derive(Default)]
struct State {
    running: usize,
    no_log: bool,
    no_records: bool,
}

impl State {
    fn words(&self) -> String {
        let mut words = vec![format!("{}-running", self.running)];
        if self.no_log {
            words.push("no-log".into());
        }
        if self.no_records {
            words.push("no-records".into());
        }
        words.join("+")
    }
}

/// Each fault of the run with the state it struck: the step, how many attempts ran on its host, and what could not be
/// written there just before the fault.
pub fn strikes(trace: &[TraceEvent<SandboxAuthority>]) -> Vec<Strike> {
    let mut hosts: BTreeMap<NodeId, State> = BTreeMap::new();
    let mut out = Vec::new();
    for event in trace {
        let TraceEvent::Observed(_, node, note) = event else {
            continue;
        };
        let state = hosts.entry(*node).or_default();
        let words = state.words();
        match note {
            Note::Killed { after, step, .. } => {
                let when = if *after { "after" } else { "before" };
                out.push(Strike::new(KILL, format!("{when}-{}+{words}", step.word())));
            }
            Note::Slowed { before, .. } => {
                out.push(Strike::new(
                    SLOW,
                    format!("before-{}+{words}", before.word()),
                ));
            }
            Note::LogWritable(false) => out.push(Strike::new(LOG_DOWN, words)),
            Note::RecordsWritable(false) => out.push(Strike::new(RECORDS_DOWN, words)),
            _ => {}
        }
        match note {
            Note::Launched { .. } => state.running += 1,
            Note::Ended { .. } => state.running = state.running.saturating_sub(1),
            Note::LogWritable(can) => state.no_log = !can,
            Note::RecordsWritable(can) => state.no_records = !can,
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::run_file::Provenance;
    use crate::exploration::Space;
    use crate::sandbox::scenario::AuthorityScenario;

    fn struck(text: &str) -> Vec<String> {
        let scenario = AuthorityScenario::from_json(&Json::parse(text).unwrap()).unwrap();
        let outputs = super::super::Scenario::run(&scenario, &Provenance::unknown()).unwrap();
        let said = |s: &Strike| format!("{} {}", s.event, s.state);
        outputs.strikes.iter().map(said).collect()
    }

    macro_rules! file {
        ($name:literal) => {
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/scenarios/sandbox/",
                $name,
                ".json"
            ))
        };
    }

    #[test]
    fn a_fault_is_told_with_the_step_and_the_state_it_struck() {
        for (text, says) in [
            (file!("t1-revocation-not-stored"), "records-down 1-running"),
            (
                file!("t2-killed-while-revoking"),
                "kill before-store-book+1-running",
            ),
            (file!("t3-renewal-not-recorded"), "log-down 1-running"),
            (
                file!("untried-revoked-between-row-and-file"),
                "slow before-store-book+0-running",
            ),
        ] {
            assert_eq!(struck(text), [says]);
        }
        assert!(struck(file!("control-revoked")).is_empty());
    }

    fn placed(events: &str) -> Result<Json> {
        let space = Space::parse(&format!(
            r#"{{"schema":"chronos-space/2","name":"s","seeds":{{"from":1,"to":1}},"axes":[],"target":"invariants",
            "base":{{"model":"sandbox-authority-169912a","scenario":"s","conditions":{{"jitter":0,"loss":0}},
            "workload":[{{"at":1,"node":"n1","start":{{"attempt":"a1","work":9}}}}]}},
            "generate":{{"events":[{events}],"ticks":{{"from":3,"to":3,"step":1}},"at_most":1}}}}"#
        ))?;
        let json = Json::parse(&space.scenario(&space.points()[1])?)?;
        AuthorityScenario::from_json(&json)?;
        Ok(json.get("faults").unwrap().clone())
    }

    #[test]
    fn events_become_the_faults_of_a_scenario_file() {
        for (event, faults) in [
            (
                r#"{"event":"kill","on":["n1/after/stop-row"]}"#,
                r#"[{"at":3,"kind":"kill","node":"n1","after":"stop-row"}]"#,
            ),
            (
                r#"{"event":"slow","on":["n1/store-book"],"for":[50]}"#,
                r#"[{"at":3,"kind":"slow","node":"n1","before":"store-book","ticks":50}]"#,
            ),
            (
                r#"{"event":"log-down","on":["n1"],"for":[7]}"#,
                r#"[{"at":3,"kind":"log-down","node":"n1","ticks":7}]"#,
            ),
            (
                r#"{"event":"records-down","on":["n1"],"for":[null]}"#,
                r#"[{"at":3,"kind":"records-down","node":"n1"}]"#,
            ),
        ] {
            assert_eq!(placed(event).unwrap(), Json::parse(faults).unwrap());
        }
    }

    #[test]
    fn an_event_on_something_else_is_refused() {
        for (event, says) in [
            (r#"{"event":"kill","on":["n1/stop-row"]}"#, "HOST/before"),
            (
                r#"{"event":"kill","on":["n1/during/stop-row"]}"#,
                "during is not",
            ),
            (
                r#"{"event":"kill","on":["n1/before/sleep"]}"#,
                "Unknown step",
            ),
            (
                r#"{"event":"slow","on":["n2/stop-row"],"for":[1]}"#,
                "Unknown node",
            ),
            (
                r#"{"event":"clock","on":["n1/5"]}"#,
                "this model has kill, slow, log-down, records-down",
            ),
        ] {
            let error = placed(event).unwrap_err().to_string();
            assert!(error.contains(says), "{event}: {error}");
        }
    }
}

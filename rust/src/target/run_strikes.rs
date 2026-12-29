//! The faults of NeuralSurgeon's runs for generated schedules, and the state each fault of a run struck (ADR-0073 N3). A
//! fault waits from its tick on for its step, as in a scenario file.

use super::Strike;
use crate::error::{argument, Error, Result};
use crate::evidence::Json;
use crate::exploration::generate::{EventKind, Lasts, Placement};
use crate::exploration::set_path;
use crate::network::TraceEvent;
use crate::neuralsurgeon::{Note, RunRecords};
use std::collections::BTreeSet;

const KILL: &str = "kill";
const PAUSE: &str = "pause";
const FULL: &str = "full";

pub static EVENTS: [EventKind; 3] = [
    EventKind {
        name: KILL,
        on: Some("a step as NODE/before|after/STEP/NUMBER"),
        lasts: Lasts::Moment,
        occupies: None,
        place: |json, p| match parts(p)[..] {
            [node, when @ ("before" | "after"), step, number] => {
                push(json, p, node, vec![step_at(p, when, "number", step, number)?])
            }
            _ => refused(p, "NODE/before|after/STEP/NUMBER"),
        },
    },
    EventKind {
        name: PAUSE,
        on: Some("a step as NODE/STEP/NUMBER"),
        lasts: Lasts::Always,
        // Two pauses before one step are one longer pause.
        occupies: Some(|on| format!("pause of {on}")),
        place: |json, p| match parts(p)[..] {
            [node, step, number] => {
                push(json, p, node, vec![step_at(p, "before", "number", step, number)?])
            }
            _ => refused(p, "NODE/STEP/NUMBER"),
        },
    },
    // There is one disk. It ends with a step and not at a tick, so its end is a part of its name.
    EventKind {
        name: FULL,
        on: Some("the step from which the disk is full, as NODE/STEP/NUMBER, and the step from which it is not, as /STEP/NUMBER; at most once in a schedule"),
        lasts: Lasts::Moment,
        occupies: Some(|_| "disk".into()),
        place: |json, p| match parts(p)[..] {
            [node, step, number] => {
                push(json, p, node, vec![step_at(p, "before", "number", step, number)?])
            }
            [node, step, number, until, until_number] => {
                let places = vec![
                    step_at(p, "before", "number", step, number)?,
                    step_at(p, "until", "until_number", until, until_number)?,
                ];
                push(json, p, node, places)
            }
            _ => refused(p, "NODE/STEP/NUMBER or NODE/STEP/NUMBER/STEP/NUMBER"),
        },
    },
];

type Fields = [(String, Json); 2];

fn parts(p: &Placement) -> Vec<&str> {
    p.on.split('/').collect()
}

fn refused(p: &Placement, form: &str) -> Result<()> {
    argument(format!("{}: on is {form}", p.label()))
}

fn step_at(p: &Placement, when: &str, key: &str, step: &str, number: &str) -> Result<Fields> {
    let number: i64 = number
        .parse()
        .map_err(|_| Error::Argument(format!("{}: {number} is not a number", p.label())))?;
    Ok([
        (when.to_string(), Json::str(step)),
        (key.to_string(), Json::int(number)),
    ])
}

/// Adds the fault, with its length if it has one.
fn push(json: &mut Json, p: &Placement, node: &str, places: Vec<Fields>) -> Result<()> {
    let mut faults = match json.get("faults") {
        None => Vec::new(),
        Some(Json::Array(faults)) => faults.clone(),
        Some(_) => return argument("faults must be an array"),
    };
    let mut fault = vec![
        ("at".to_string(), Json::int(p.at)),
        ("kind".to_string(), Json::str(p.kind.name)),
        ("node".to_string(), Json::str(node)),
    ];
    fault.extend(places.into_iter().flatten());
    fault.extend(p.until.map(|t| ("ticks".to_string(), Json::int(t - p.at))));
    faults.push(Json::Object(fault));
    set_path(json, &["faults".to_string()], Json::Array(faults))
}

/// Each fault of the run with the state it struck: the step, how many programs were at work, and whether the disk was full
/// already.
pub fn strikes(trace: &[TraceEvent<RunRecords>]) -> Vec<Strike> {
    let (mut at_work, mut no_room) = (BTreeSet::new(), false);
    let mut out = Vec::new();
    for event in trace {
        let TraceEvent::Observed(_, _, note) = event else {
            continue;
        };
        let state = |step: String| {
            let full = if no_room { "+full-disk" } else { "" };
            format!("{step}+{}-at-work{full}", at_work.len())
        };
        match note {
            Note::Killed { when, step, .. } => {
                let step = format!("{}-{}", when.word(), step.word());
                out.push(Strike::new(KILL, state(step)));
            }
            Note::Paused { before, .. } => {
                out.push(Strike::new(
                    PAUSE,
                    state(format!("before-{}", before.word())),
                ));
            }
            // Which step it was before is not in the trace.
            Note::DiskFull { full: true } => out.push(Strike::new(FULL, state("some-step".into()))),
            _ => {}
        }
        match note {
            Note::Started { command, .. } => {
                at_work.insert(*command);
            }
            Note::Killed { command, .. } | Note::Exited { command, .. } => {
                at_work.remove(command);
            }
            Note::DiskFull { full } => no_room = *full,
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
    use crate::neuralsurgeon::scenario::RunScenario;

    const BASE: &str = r#""base":{"model":"neuralsurgeon-run-afa2700","scenario":"s","conditions":{"jitter":0,"loss":0},
        "cluster":{"steps":4,"flush_every":2},"workload":[{"at":1,"node":"n1","train":{"run":"r"}}]}"#;

    fn placed(events: &str) -> Result<RunScenario> {
        let space = Space::parse(&format!(
            r#"{{"schema":"chronos-space/2","name":"s","seeds":{{"from":1,"to":1}},"axes":[],"target":"invariants",{BASE},
            "generate":{{"events":[{events}],"ticks":{{"from":1,"to":1,"step":1}},"at_most":1}}}}"#
        ))?;
        RunScenario::from_json(&Json::parse(&space.scenario(&space.points()[1])?)?)
    }

    #[test]
    fn events_become_the_faults_of_a_scenario_file_and_strike() {
        for (event, faults, struck) in [
            (
                r#"{"event":"kill","on":["n1/after/write-stats/1"]}"#,
                r#"[{"at":1,"kind":"kill","node":"n1","after":"write-stats","number":1}]"#,
                "kill after-write-stats+1-at-work",
            ),
            (
                r#"{"event":"pause","on":["n1/optimizer-step/2"],"for":[7]}"#,
                r#"[{"at":1,"kind":"pause","node":"n1","before":"optimizer-step","number":2,"ticks":7}]"#,
                "pause before-optimizer-step+1-at-work",
            ),
            (
                r#"{"event":"full","on":["n1/open-stats/1"]}"#,
                r#"[{"at":1,"kind":"full","node":"n1","before":"open-stats","number":1}]"#,
                "full some-step+1-at-work",
            ),
            (
                r#"{"event":"full","on":["n1/open-stats/0/open-stats/1"]}"#,
                r#"[{"at":1,"kind":"full","node":"n1","before":"open-stats","number":0,"until":"open-stats","until_number":1}]"#,
                "full some-step+1-at-work",
            ),
        ] {
            let scenario = placed(event).unwrap();
            let given = scenario.resolved().get("faults").unwrap().clone();
            assert_eq!(given, Json::parse(faults).unwrap());
            let outputs = super::super::Scenario::run(&scenario, &Provenance::unknown()).unwrap();
            let said = outputs
                .strikes
                .iter()
                .map(|s| format!("{} {}", s.event, s.state));
            assert_eq!(said.collect::<Vec<_>>(), [struck]);
        }
    }

    #[test]
    fn an_event_on_something_else_is_refused() {
        for (event, says) in [
            (
                r#"{"event":"kill","on":["n1/during/join/1"]}"#,
                "NODE/before|after",
            ),
            (
                r#"{"event":"kill","on":["n1/before/join"]}"#,
                "NODE/before|after",
            ),
            (
                r#"{"event":"kill","on":["n1/before/join/x"]}"#,
                "x is not a number",
            ),
            (
                r#"{"event":"kill","on":["n1/before/pick-name/1"]}"#,
                "Unknown step",
            ),
            (
                r#"{"event":"pause","on":["n1/join"],"for":[1]}"#,
                "NODE/STEP/NUMBER",
            ),
            (
                r#"{"event":"full","on":["n1/join/1/exit"]}"#,
                "NODE/STEP/NUMBER or",
            ),
            (r#"{"event":"full","on":["n2/join/1"]}"#, "Unknown node"),
            (
                r#"{"event":"clock","on":["n1"]}"#,
                "this model has kill, pause, full",
            ),
        ] {
            let error = placed(event).unwrap_err().to_string();
            assert!(error.contains(says), "{event}: {error}");
        }
    }

    /// Room that comes back is told, a program that ended is no longer at work, and two pauses at different steps do not
    /// exclude each other. Two full disks do.
    #[test]
    fn what_is_over_is_told_as_over() {
        let text = r#"{"schema":"chronos-scenario/1","name":"s","model":"neuralsurgeon-run-afa2700","scenario":"s","seed":1,
            "conditions":{"jitter":0,"loss":0},"cluster":{"nodes":2,"steps":4,"flush_every":2},
            "workload":[{"at":1,"node":"n1","train":{"run":"a"}},{"at":200,"node":"n2","train":{"run":"b"}}],
            "faults":[{"at":1,"kind":"full","node":"n1","before":"open-stats","number":0,"until":"open-stats","until_number":1},
                      {"at":1,"kind":"kill","node":"n2","before":"join"}]}"#;
        let scenario = RunScenario::from_json(&Json::parse(text).unwrap()).unwrap();
        let outputs = super::super::Scenario::run(&scenario, &Provenance::unknown()).unwrap();
        let last = outputs.strikes.last().unwrap();
        assert_eq!(last.state, "before-join+1-at-work");

        let both = |events: &str| {
            let space = Space::parse(&format!(
                r#"{{"schema":"chronos-space/2","name":"s","seeds":{{"from":1,"to":1}},"axes":[],"target":"invariants",{BASE},
                "generate":{{"events":[{events}],"ticks":{{"from":1,"to":1,"step":1}},"at_most":2}}}}"#
            ));
            let space = space.unwrap();
            space.scenario(space.points().last().unwrap())
        };
        let pauses = r#"{"event":"pause","on":["n1/join/1","n1/analyze/1"],"for":[7],"at_most":2}"#;
        assert!(both(pauses).is_ok());
        let full =
            r#"{"event":"full","on":["n1/open-stats/0/open-stats/1","n1/join/1"],"at_most":2}"#;
        assert!(both(full).unwrap_err().to_string().contains("overlap"));
    }

    /// The states before and after a fault are told apart: how many are at work, and a disk that is full already.
    #[test]
    fn a_fault_is_told_with_what_went_on() {
        let text = r#"{"schema":"chronos-scenario/1","name":"s","model":"neuralsurgeon-run-afa2700","scenario":"s","seed":1,
            "conditions":{"jitter":0,"loss":0},"cluster":{"nodes":2,"steps":4,"flush_every":2},
            "workload":[{"at":1,"node":"n1","train":{"run":"a"}},{"at":1,"node":"n2","train":{"run":"b"}}],
            "faults":[{"at":1,"kind":"full","node":"n1","before":"open-stats","number":0},
                      {"at":1,"kind":"kill","node":"n1","before":"open-stats","number":1},
                      {"at":1,"kind":"kill","node":"n2","before":"exit"}]}"#;
        let scenario = RunScenario::from_json(&Json::parse(text).unwrap()).unwrap();
        let outputs = super::super::Scenario::run(&scenario, &Provenance::unknown()).unwrap();
        let said: Vec<String> = outputs
            .strikes
            .iter()
            .map(|s| format!("{} {}", s.event, s.state))
            .collect();
        assert_eq!(
            said,
            [
                "full some-step+2-at-work",
                "kill before-open-stats+2-at-work+full-disk",
                "kill before-exit+1-at-work+full-disk"
            ]
        );
    }
}

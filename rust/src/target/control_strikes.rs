//! The faults of IntelligenceOS's control for generated schedules, and the state each fault of a run struck (ADR-0076).
//! A kill and a pause name the step that they strike, as in a scenario file.

use super::Strike;
use crate::error::{argument, Error, Result};
use crate::evidence::Json;
use crate::exploration::generate::{EventKind, Lasts, Placement};
use crate::exploration::set_path;
use crate::intelos::scenario::{Fault, What};
use crate::intelos::{Command, Control, Note};
use crate::network::TraceEvent;
use std::collections::BTreeMap;

const KILL: &str = "kill";
const PAUSE: &str = "pause";
const UNREADABLE: &str = "unreadable";
const UNWRITABLE: &str = "unwritable";
const CLOCK: &str = "clock";

const fn ledger(name: &'static str) -> EventKind {
    EventKind {
        name,
        on: None,
        lasts: Lasts::MayStay,
        occupies: Some(|_| "ledger".into()),
        place: |json, p| push(json, p, vec![]),
    }
}

pub static EVENTS: [EventKind; 5] = [
    EventKind {
        name: KILL,
        on: Some("a step of a command as COMMAND/STEP/NUMBER"),
        lasts: Lasts::Moment,
        occupies: None,
        place: |json, p| match parts(p)[..] {
            [command, step, count] => push(json, p, step_of(p, command, step, count)?),
            _ => refused(p, "COMMAND/STEP/NUMBER"),
        },
    },
    EventKind {
        name: PAUSE,
        on: Some("a step of a command as COMMAND/STEP/NUMBER/TICKS"),
        lasts: Lasts::Moment,
        occupies: None,
        place: |json, p| match parts(p)[..] {
            [command, step, count, ticks] => {
                let mut fields = step_of(p, command, step, count)?;
                fields.push(("ticks", number(p, ticks)?));
                push(json, p, fields)
            }
            _ => refused(p, "COMMAND/STEP/NUMBER/TICKS"),
        },
    },
    ledger(UNREADABLE),
    ledger(UNWRITABLE),
    EventKind {
        name: CLOCK,
        on: Some("by how many ticks it is set, below 0 for back"),
        lasts: Lasts::Moment,
        occupies: None,
        place: |json, p| push(json, p, vec![("by", number(p, &p.on)?)]),
    },
];

fn parts(p: &Placement) -> Vec<&str> {
    p.on.split('/').collect()
}

fn refused(p: &Placement, form: &str) -> Result<()> {
    argument(format!("{}: on is {form}", p.label()))
}

fn number(p: &Placement, text: &str) -> Result<Json> {
    let number: Result<i64> = text
        .parse()
        .map_err(|_| Error::Argument(format!("{}: {text} is not a number", p.label())));
    number.map(Json::int)
}

fn step_of(
    p: &Placement,
    command: &str,
    step: &str,
    count: &str,
) -> Result<Vec<(&'static str, Json)>> {
    Ok(vec![
        ("command", number(p, command)?),
        ("before", Json::str(step)),
        ("number", number(p, count)?),
    ])
}

/// Adds the fault with what it names. Whether there is such a command or step, the scenario's reader says.
fn push(json: &mut Json, p: &Placement, fields: Vec<(&'static str, Json)>) -> Result<()> {
    let mut faults = match json.get("faults") {
        None => Vec::new(),
        Some(Json::Array(faults)) => faults.clone(),
        Some(_) => return argument("faults must be an array"),
    };
    let mut fault = vec![
        ("at".to_string(), Json::int(p.at)),
        ("kind".to_string(), Json::str(p.kind.name)),
    ];
    fault.extend(fields.into_iter().map(|(k, v)| (k.to_string(), v)));
    fault.extend(p.until.map(|until| ("until".into(), Json::int(until))));
    faults.push(Json::Object(fault));
    set_path(json, &["faults".to_string()], Json::Array(faults))
}

/// Each fault of the run with the state it struck. A kill or a pause: the command, its step, and how many other programs
/// were running. A ledger that fails: the first step that failed for it, or `nothing`. The clock: which way it went.
pub fn strikes(trace: &[TraceEvent<Control>], faults: &[Fault]) -> Vec<Strike> {
    let mut running: BTreeMap<u64, &'static str> = BTreeMap::new();
    let mut out: Vec<Strike> = Vec::new();
    // The ledger's present trouble: its place in `out`, while nothing has failed for it.
    let mut waiting: Vec<usize> = Vec::new();
    for event in trace {
        let TraceEvent::Observed(_, _, note) = event else {
            continue;
        };
        match note {
            Note::Started {
                line: Command::Change(_),
                ..
            } => {}
            Note::Started { command, line } => {
                running.insert(*command, line.word());
            }
            Note::Said { command, .. } => {
                running.remove(command);
            }
            Note::Killed { commands, .. } => {
                running.retain(|command, _| !commands.contains(command));
            }
            Note::Struck { fault } => {
                let mut at_a_step = |kind, place: crate::intelos::scenario::Place| {
                    let what = running.get(&place.command).copied().unwrap_or("nothing");
                    let others = running.len().saturating_sub(1);
                    let state = format!("{what}+{}+{others}-others", place.before);
                    out.push(Strike::new(kind, state));
                };
                match faults[*fault - 1].what {
                    What::Kill(place) => at_a_step(KILL, place),
                    What::Pause(place, _) => at_a_step(PAUSE, place),
                    What::Clock(by) => {
                        let way = if by < 0 { "back" } else { "forward" };
                        out.push(Strike::new(CLOCK, way.into()));
                    }
                    what => {
                        let kind = match what {
                            What::Unreadable => UNREADABLE,
                            _ => UNWRITABLE,
                        };
                        waiting.push(out.len());
                        out.push(Strike::new(kind, "nothing".into()));
                    }
                }
            }
            Note::Failed { command, step } => {
                for i in waiting.drain(..) {
                    let what = running.get(command).copied().unwrap_or("nothing");
                    out[i].state = format!("{what}+{step}");
                }
            }
            Note::Ledger { writable: true, .. } => waiting.clear(),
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
    use crate::intelos::scenario::ControlScenario;

    const BASE: &str = r#""base":{"model":"intelos-control-f9a021b","scenario":"s","conditions":{"jitter":0,"loss":0},
        "cluster":{"models":[{"name":"a"}]},"workload":[{"at":1,"node":"n1","approve":{}},
        {"at":10,"node":"n1","evaluate":{"model":"a","result":"pass"}},{"at":20,"node":"n1","deploy":{"model":"a"}},
        {"at":21,"node":"n1","gate":{}}]}"#;

    fn placed(events: &str) -> Result<ControlScenario> {
        let space = Space::parse(&format!(
            r#"{{"schema":"chronos-space/2","name":"s","seeds":{{"from":1,"to":1}},"axes":[],"target":"invariants",{BASE},
            "generate":{{"events":[{events}],"ticks":{{"from":8,"to":8,"step":1}},"at_most":3}}}}"#
        ))?;
        let last = space.points().last().unwrap().clone();
        ControlScenario::from_json(&Json::parse(&space.scenario(&last)?)?)
    }

    #[test]
    fn events_become_the_faults_of_a_scenario_file_and_strike() {
        for (event, faults, told) in [
            (
                r#"{"event":"kill","on":["3/append/0"]}"#,
                r#"[{"at":8,"kind":"kill","command":3,"before":"append","number":0}]"#,
                "kill deploy+append+0-others",
            ),
            (
                r#"{"event":"pause","on":["3/open/0/7"]}"#,
                r#"[{"at":8,"kind":"pause","command":3,"before":"open","number":0,"ticks":7}]"#,
                "pause deploy+open+1-others",
            ),
            (
                r#"{"event":"unwritable","for":[8]}"#,
                r#"[{"at":8,"kind":"unwritable","until":16}]"#,
                "unwritable evaluate+open",
            ),
            (
                r#"{"event":"unwritable","for":[1]}"#,
                r#"[{"at":8,"kind":"unwritable","until":9}]"#,
                "unwritable nothing",
            ),
            (
                r#"{"event":"unreadable","for":[null]}"#,
                r#"[{"at":8,"kind":"unreadable"}]"#,
                "unreadable evaluate+open",
            ),
            (
                r#"{"event":"clock","on":["-9"]}"#,
                r#"[{"at":8,"kind":"clock","by":-9}]"#,
                "clock back",
            ),
            (
                r#"{"event":"clock","on":["9"]}"#,
                r#"[{"at":8,"kind":"clock","by":9}]"#,
                "clock forward",
            ),
        ] {
            let scenario = placed(event).unwrap();
            let given = scenario.resolved().get("faults").unwrap().clone();
            assert_eq!(given.compact(), Json::parse(faults).unwrap().compact());
            let outputs = super::super::Scenario::run(&scenario, &Provenance::unknown()).unwrap();
            let said = outputs.strikes.iter();
            let said: Vec<String> = said.map(|s| format!("{} {}", s.event, s.state)).collect();
            assert_eq!(said, [told]);
        }
    }

    /// Who is running when a fault strikes: not who was killed, nor who has finished. And both troubles of a ledger are
    /// told, each with the first step that fails.
    #[test]
    fn who_is_running_and_what_fails_first() {
        let strikes = |faults: &str| {
            let text = format!(
                r#"{{"schema":"chronos-scenario/1","name":"s","seed":1,{},"faults":[{faults}]}}"#,
                &BASE[8..BASE.len() - 1]
            );
            let scenario = ControlScenario::from_json(&Json::parse(&text).unwrap()).unwrap();
            let outputs = super::super::Scenario::run(&scenario, &Provenance::unknown()).unwrap();
            let said = outputs.strikes.iter();
            said.map(|s| format!("{} {}", s.event, s.state))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            strikes(
                r#"{"at":1,"kind":"kill","command":3,"before":"open"},
                {"at":1,"kind":"kill","command":4,"before":"read-evaluations"}"#
            ),
            [
                "kill deploy+open+1-others",
                "kill gate+read-evaluations+0-others"
            ]
        );
        assert_eq!(
            strikes(
                r#"{"at":8,"kind":"unwritable","until":17},{"at":9,"kind":"unreadable","until":17}"#
            ),
            ["unwritable evaluate+open", "unreadable evaluate+open"]
        );
        // A trouble that is over has struck nothing, whatever fails later.
        assert_eq!(
            strikes(
                r#"{"at":8,"kind":"unwritable","until":9},{"at":18,"kind":"unreadable","until":30}"#
            ),
            ["unwritable nothing", "unreadable deploy+open"]
        );
    }

    #[test]
    fn an_event_on_something_else_is_refused() {
        for (event, says) in [
            (
                r#"{"event":"kill","on":["3/append"]}"#,
                "COMMAND/STEP/NUMBER",
            ),
            (
                r#"{"event":"kill","on":["x/append/0"]}"#,
                "x is not a number",
            ),
            (r#"{"event":"kill","on":["9/append/0"]}"#, "command"),
            (r#"{"event":"kill","on":["3/think/0"]}"#, "think"),
            (r#"{"event":"pause","on":["3/append/0"]}"#, "TICKS"),
            (r#"{"event":"clock","on":["soon"]}"#, "soon is not a number"),
            (r#"{"event":"hang","on":["3"]}"#, "this model has kill"),
        ] {
            let error = placed(event).unwrap_err().to_string();
            assert!(error.contains(says), "{event}: {error}");
        }
    }
}

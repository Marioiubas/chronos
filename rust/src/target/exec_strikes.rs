//! The faults of Constellation's executor for generated schedules, and the state each fault of a run struck (ADR-0075
//! K3). A fault names the call, the calculation or the step that it strikes, as in a scenario file. Its tick says from
//! which command on it counts.

use super::Strike;
use crate::constellation::device::Kind;
use crate::constellation::scenario::{Fault, What};
use crate::constellation::{
    Answer, Buffer, Call, Command, Device, Execution, Note, Ticket, Trouble,
};
use crate::error::{argument, Error, Result};
use crate::evidence::Json;
use crate::exploration::generate::{EventKind, Lasts, Placement};
use crate::exploration::set_path;
use crate::network::TraceEvent;
use std::collections::{BTreeMap, BTreeSet};

const OUT_OF_MEMORY: &str = "out-of-memory";
const DEVICE_ERROR: &str = "device-error";
const TIMEOUT: &str = "timeout";
const HANG: &str = "hang";
const FULL: &str = "full";
const KILL: &str = "kill";

const CALL: &str =
    "a call as DEVICE/CALL/NUMBER, and /TIMES or /stays for more than one after the other";

/// A device that refuses a call, or fails a calculation.
const fn trouble(name: &'static str) -> EventKind {
    EventKind {
        name,
        on: Some(CALL),
        lasts: Lasts::Moment,
        occupies: None,
        place: |json, p| match parts(p)[..] {
            [device, call, number] => {
                push(json, p, &[("device", device), ("call", call)], number, None)
            }
            [device, call, number, times] => push(
                json,
                p,
                &[("device", device), ("call", call)],
                number,
                Some(times),
            ),
            _ => refused(p, "DEVICE/CALL/NUMBER, and /TIMES or /stays"),
        },
    }
}

pub static EVENTS: [EventKind; 6] = [
    trouble(OUT_OF_MEMORY),
    trouble(DEVICE_ERROR),
    trouble(TIMEOUT),
    EventKind {
        name: HANG,
        on: Some("a calculation as DEVICE/NUMBER, and /WAITS if it ends after so many waits"),
        lasts: Lasts::Moment,
        occupies: None,
        place: |json, p| match parts(p)[..] {
            [device, number] => push(json, p, &[("device", device)], number, None),
            [device, number, waits] => {
                let waits = [("device", device), ("waits", waits)];
                push(json, p, &waits, number, None)
            }
            _ => refused(p, "DEVICE/NUMBER or DEVICE/NUMBER/WAITS"),
        },
    },
    EventKind {
        name: FULL,
        on: Some("a write of a task as FILE/NUMBER"),
        lasts: Lasts::Moment,
        occupies: None,
        place: |json, p| match parts(p)[..] {
            [file, number] => push(json, p, &[("file", file)], number, None),
            _ => refused(p, "FILE/NUMBER"),
        },
    },
    EventKind {
        name: KILL,
        on: Some("a step of a task as STEP/NUMBER"),
        lasts: Lasts::Moment,
        occupies: None,
        place: |json, p| match parts(p)[..] {
            [step, number] => push(json, p, &[("before", step)], number, None),
            _ => refused(p, "STEP/NUMBER"),
        },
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

/// Adds the fault with what it names. Whether there is such a device, call, file or step, the scenario's reader says.
fn push(
    json: &mut Json,
    p: &Placement,
    names: &[(&str, &str)],
    first: &str,
    times: Option<&str>,
) -> Result<()> {
    let mut faults = match json.get("faults") {
        None => Vec::new(),
        Some(Json::Array(faults)) => faults.clone(),
        Some(_) => return argument("faults must be an array"),
    };
    let mut fault = vec![
        ("at".to_string(), Json::int(p.at)),
        ("kind".to_string(), Json::str(p.kind.name)),
    ];
    for (key, value) in names {
        let value = match *key {
            "waits" => number(p, value)?,
            _ => Json::str(*value),
        };
        fault.push((key.to_string(), value));
    }
    fault.push(("number".into(), number(p, first)?));
    match times {
        None => {}
        Some("stays") => fault.push(("stays".into(), Json::Bool(true))),
        Some(times) => fault.push(("times".into(), number(p, times)?)),
    }
    faults.push(Json::Object(fault));
    set_path(json, &["faults".to_string()], Json::Array(faults))
}

fn kind_of(what: What) -> &'static str {
    match what {
        What::Device { trouble, .. } => match trouble {
            Trouble::OutOfMemory => OUT_OF_MEMORY,
            Trouble::DeviceError => DEVICE_ERROR,
            Trouble::Timeout => TIMEOUT,
        },
        What::Hang { .. } => HANG,
        What::Full { .. } => FULL,
        What::Kill { .. } => KILL,
    }
}

/// What has happened in the present command, as far as a strike's state needs it.
#[derive(Default)]
struct During {
    command: u64,
    line: &'static str,
    /// The devices that refused a call or failed a calculation.
    failed: BTreeSet<Device>,
    /// Whether the present try at the work has failed.
    stopped: bool,
    given_up: BTreeSet<Ticket>,
    left: BTreeSet<Device>,
}

/// Each fault of the run with the state it struck: the call or the step; whether that was about something that an earlier
/// command left (`old`), about work that this one gave up on (`given-up`), after the present try had failed
/// (`recovering`) or before (`working`); how many devices had failed in this command; and what the command was.
pub fn strikes(trace: &[TraceEvent<Execution>], faults: &[Fault]) -> Vec<Strike> {
    let mut now = During::default();
    let mut tickets: BTreeMap<Ticket, u64> = BTreeMap::new();
    let mut buffers: BTreeMap<Buffer, u64> = BTreeMap::new();
    let mut struck: Option<&'static str> = None;
    let mut out = Vec::new();
    for event in trace {
        let TraceEvent::Observed(_, _, note) = event else {
            continue;
        };
        let state = |what: &str, now: &During, about: Option<&'static str>| {
            let try_is = if now.stopped { "recovering" } else { "working" };
            let about = about.unwrap_or(try_is);
            format!("{what}+{about}+{}-failed+{}", now.failed.len(), now.line)
        };
        match note {
            Note::Started { command, line } => {
                now = During {
                    command: *command,
                    line: match line {
                        Command::Run { .. } => "run",
                        Command::Restore { .. } => "restore",
                        Command::Task { .. } => "task",
                    },
                    ..During::default()
                };
            }
            Note::Planned { .. } => now.stopped = false,
            Note::Struck { fault } => {
                let what = faults[*fault - 1].what;
                // A calculation that fails is told after its `submit`, and all others before what they strike.
                match what {
                    What::Device {
                        call: Kind::Work, ..
                    } => out.push(Strike::new(kind_of(what), state("work", &now, None))),
                    _ => struck = Some(kind_of(what)),
                }
            }
            Note::Called {
                device,
                call,
                answer,
            } => {
                let older = |command: Option<&u64>| command.is_some_and(|c| *c != now.command);
                let (word, about) = match call {
                    Call::Reserve { .. } => ("reserve", None),
                    Call::CopyIn { .. } => ("copy-in", None),
                    Call::CopyOut { .. } => ("copy-out", None),
                    Call::Submit { .. } => ("submit", None),
                    Call::Wait { ticket } => {
                        let given_up = now.given_up.contains(ticket).then_some("given-up");
                        let old = older(tickets.get(ticket)).then_some("old");
                        ("wait", old.or(given_up))
                    }
                    Call::Free { buffer } => {
                        let given_up = now.left.contains(device).then_some("given-up");
                        let old = older(buffers.get(buffer)).then_some("old");
                        ("free", old.or(given_up))
                    }
                    Call::Abandon { .. } => ("abandon", None),
                };
                if let Some(kind) = struck.take() {
                    out.push(Strike::new(kind, state(word, &now, about)));
                }
                match call {
                    Call::Reserve { buffer: Some(b) } => {
                        buffers.insert(*b, now.command);
                    }
                    Call::Submit {
                        ticket: Some(t), ..
                    } => {
                        tickets.insert(*t, now.command);
                    }
                    Call::Abandon { ticket } => {
                        now.given_up.insert(*ticket);
                        now.left.insert(*device);
                    }
                    _ => {}
                }
                if *answer != Answer::Ok {
                    now.failed.insert(*device);
                    now.stopped |= about.is_none() && word != "free";
                }
            }
            Note::Killed { before, .. } => {
                if let Some(kind) = struck.take() {
                    out.push(Strike::new(
                        kind,
                        state(before.word(), &now, Some("before")),
                    ));
                }
            }
            Note::Wrote { file, .. } => {
                if let Some(kind) = struck.take() {
                    out.push(Strike::new(kind, state(file.word(), &now, Some("write"))));
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::run_file::Provenance;
    use crate::constellation::scenario::ExecScenario;
    use crate::exploration::Space;

    const BASE: &str = r#""base":{"model":"constellation-exec-f38e3d1","scenario":"s","conditions":{"jitter":0,"loss":0},
        "cluster":{"devices":2,"operations":[{"makes":"c","from":["a"],"on":["d0"]},{"makes":"d","from":["c"],"on":["d1"]}],
        "outputs":["d"]},"workload":["#;

    fn placed(commands: &str, events: &str) -> Result<ExecScenario> {
        let space = Space::parse(&format!(
            r#"{{"schema":"chronos-space/2","name":"s","seeds":{{"from":1,"to":1}},"axes":[],"target":"invariants",{BASE}{commands}]}},
            "generate":{{"events":[{events}],"ticks":{{"from":1,"to":1,"step":1}},"at_most":3}}}}"#
        ))?;
        let last = space.points().last().unwrap().clone();
        ExecScenario::from_json(&Json::parse(&space.scenario(&last)?)?)
    }

    fn struck(scenario: &ExecScenario) -> Vec<String> {
        let outputs = super::super::Scenario::run(scenario, &Provenance::unknown()).unwrap();
        let said = outputs.strikes.iter();
        said.map(|s| format!("{} {}", s.event, s.state)).collect()
    }

    const RUN: &str = r#"{"at":1,"node":"n1","run":{}}"#;
    const TASK: &str = r#"{"at":1,"node":"n1","task":{}}"#;

    #[test]
    fn events_become_the_faults_of_a_scenario_file_and_strike() {
        for (commands, event, faults, told) in [
            (
                RUN,
                r#"{"event":"device-error","on":["d1/copy-in/0"]}"#,
                r#"[{"at":1,"kind":"device-error","device":"d1","call":"copy-in","number":0,"times":1}]"#,
                "device-error copy-in+working+0-failed+run",
            ),
            (
                RUN,
                r#"{"event":"out-of-memory","on":["d0/work/0/2"]}"#,
                r#"[{"at":1,"kind":"out-of-memory","device":"d0","call":"work","number":0,"times":2}]"#,
                "out-of-memory work+working+0-failed+run",
            ),
            (
                RUN,
                r#"{"event":"timeout","on":["d0/reserve/0/stays"]}"#,
                r#"[{"at":1,"kind":"timeout","device":"d0","call":"reserve","number":0,"stays":true}]"#,
                "timeout reserve+working+0-failed+run",
            ),
            (
                RUN,
                r#"{"event":"hang","on":["d0/0/2"]}"#,
                r#"[{"at":1,"kind":"hang","device":"d0","waits":2,"number":0,"times":1}]"#,
                "hang wait+working+0-failed+run",
            ),
            (
                TASK,
                r#"{"event":"full","on":["report/0"]}"#,
                r#"[{"at":1,"kind":"full","file":"report","number":0,"times":1}]"#,
                "full report+write+0-failed+task",
            ),
            (
                TASK,
                r#"{"event":"kill","on":["rename-result/0"]}"#,
                r#"[{"at":1,"kind":"kill","before":"rename-result","number":0}]"#,
                "kill rename-result+before+0-failed+task",
            ),
        ] {
            let scenario = placed(commands, event).unwrap();
            let given = scenario.resolved().get("faults").unwrap().clone();
            assert_eq!(given.compact(), Json::parse(faults).unwrap().compact());
            assert_eq!(struck(&scenario), [told]);
        }
    }

    #[test]
    fn an_event_on_something_else_is_refused() {
        for (event, says) in [
            (
                r#"{"event":"device-error","on":["d0/work"]}"#,
                "DEVICE/CALL/NUMBER",
            ),
            (
                r#"{"event":"device-error","on":["d0/work/x"]}"#,
                "x is not a number",
            ),
            (
                r#"{"event":"device-error","on":["d0/work/0/often"]}"#,
                "often is not a number",
            ),
            (r#"{"event":"device-error","on":["d7/work/0"]}"#, "d7"),
            (r#"{"event":"device-error","on":["d0/think/0"]}"#, "think"),
            (r#"{"event":"hang","on":["d0"]}"#, "DEVICE/NUMBER"),
            (r#"{"event":"kill","on":["exit/0"]}"#, "task"),
            (
                r#"{"event":"pause","on":["d0/0"]}"#,
                "this model has out-of-memory",
            ),
        ] {
            let error = placed(RUN, event).unwrap_err().to_string();
            assert!(error.contains(says), "{event}: {error}");
        }
        for (event, says) in [
            (r#"{"event":"kill","on":["exit"]}"#, "STEP/NUMBER"),
            (r#"{"event":"full","on":["result"]}"#, "FILE/NUMBER"),
        ] {
            let error = placed(TASK, event).unwrap_err().to_string();
            assert!(error.contains(says), "{event}: {error}");
        }
    }

    /// Work of the present try, work that the run gave up on, work of an earlier run, and how many devices failed before.
    #[test]
    fn a_fault_is_told_with_what_went_on() {
        let restored = format!(
            r#"{RUN},{{"at":2,"node":"n1","restore":{{"device":"d0"}}}},{{"at":3,"node":"n1","run":{{}}}}"#
        );
        let hang = r#"{"event":"hang","on":["d0/0/3"]}"#;
        let one = placed(&restored, hang).unwrap();
        assert_eq!(struck(&one), ["hang wait+working+0-failed+run"]);
        let both = |call: &str| format!(r#"{hang},{{"event":"device-error","on":["{call}"]}}"#);
        // The second wait of d0 is for the work that was given up on, and the third is the restore's.
        for (call, told) in [
            ("d0/wait/1", "device-error wait+given-up+1-failed+run"),
            ("d0/wait/2", "device-error wait+old+0-failed+restore"),
            ("d1/copy-in/0", "device-error copy-in+working+1-failed+run"),
        ] {
            let scenario = placed(&restored, &both(call)).unwrap();
            assert_eq!(struck(&scenario).last().unwrap(), told, "{call}");
        }
        let kept =
            r#"{"event":"hang","on":["d0/0/1"]},{"event":"device-error","on":["d0/free/0/3"]}"#;
        let scenario = placed(&restored, kept).unwrap();
        let told = struck(&scenario);
        assert_eq!(
            told.last().unwrap(),
            "device-error free+given-up+1-failed+run"
        );
    }
}

//! The events of CodeProof's log for generated schedules, and the state each event of a run struck (ADR-0069 L3).

use super::Strike;
use crate::codeproof::repaired::{self, RepairedLog};
use crate::codeproof::scenario::Model;
use crate::codeproof::{writer, Body, CodeProofLog, Note, When};
use crate::core::NodeId;
use crate::error::{argument, Error, Result};
use crate::evidence::Json;
use crate::exploration::generate::{EventKind, Lasts, Placement};
use crate::exploration::set_path;
use crate::network::TraceEvent;
use std::collections::{BTreeMap, BTreeSet};

const KILL: &str = "kill";
const PAUSE: &str = "pause";
const CLOCK: &str = "clock";
const FAIL: &str = "fail";

/// The tick of a kill, a pause or a disk error is the one from which it waits for its step, as in a scenario file. The
/// older model refuses a file with `fail`.
pub static EVENTS: [EventKind; 4] = [
    EventKind {
        name: KILL,
        on: Some("a step as WRITER/before|during|after/STEP"),
        lasts: Lasts::Moment,
        occupies: None,
        place: |json, p| {
            let [writer, when, step] = parts(p, "WRITER/WHEN/STEP")?;
            if !When::ALL.iter().any(|w| w.word() == when) {
                return argument(format!(
                    "{}: {when} is not before, during or after",
                    p.label()
                ));
            }
            push(json, p.at, KILL, writer, (when, Json::str(step)), None)
        },
    },
    EventKind {
        name: PAUSE,
        on: Some("a step as WRITER/STEP"),
        lasts: Lasts::Always,
        // Two pauses of one writer at one step are one longer pause.
        occupies: Some(|on| format!("pause of {on}")),
        place: |json, p| {
            let [writer, step] = parts(p, "WRITER/STEP")?;
            let ticks = p.until.unwrap_or(p.at) - p.at;
            let before = ("before", Json::str(step));
            push(json, p.at, PAUSE, writer, before, Some(ticks))
        },
    },
    // One that ends is set right again.
    EventKind {
        name: CLOCK,
        on: Some("a change as WRITER/TICKS"),
        lasts: Lasts::MayStay,
        occupies: Some(|on| format!("clock of {}", on.split('/').next().unwrap_or(on))),
        place: |json, p| {
            let [writer, by] = parts(p, "WRITER/TICKS")?;
            let by: i64 = by
                .parse()
                .map_err(|_| Error::Argument(format!("{}: {by} is not a number", p.label())))?;
            push(json, p.at, CLOCK, writer, ("by", Json::int(by)), None)?;
            match p.until {
                Some(until) => push(json, until, CLOCK, writer, ("by", Json::int(-by)), None),
                None => Ok(()),
            }
        },
    },
    EventKind {
        name: FAIL,
        on: Some("a step as WRITER/STEP"),
        lasts: Lasts::Moment,
        occupies: None,
        place: |json, p| {
            let [writer, step] = parts(p, "WRITER/STEP")?;
            push(json, p.at, FAIL, writer, ("step", Json::str(step)), None)
        },
    },
];

/// A model whose notes say what an event struck.
pub trait Struck: Model {
    fn strikes(trace: &[TraceEvent<Self::Log>]) -> Vec<Strike>;
}

impl Struck for writer::Strike {
    fn strikes(trace: &[TraceEvent<CodeProofLog>]) -> Vec<Strike> {
        strikes(trace)
    }
}

fn parts<'a, const N: usize>(p: &'a Placement, form: &str) -> Result<[&'a str; N]> {
    let parts: Vec<&str> = p.on.split('/').collect();
    parts
        .try_into()
        .map_err(|_| Error::Argument(format!("{}: on is {form}", p.label())))
}

fn push(
    json: &mut Json,
    at: i64,
    kind: &str,
    writer: &str,
    what: (&str, Json),
    ticks: Option<i64>,
) -> Result<()> {
    let mut faults = match json.get("faults") {
        None => Vec::new(),
        Some(Json::Array(faults)) => faults.clone(),
        Some(_) => return argument("faults must be an array"),
    };
    let mut fault = vec![
        ("at".to_string(), Json::int(at)),
        ("kind".to_string(), Json::str(kind)),
        ("node".to_string(), Json::str(writer)),
        (what.0.to_string(), what.1),
    ];
    fault.extend(ticks.map(|t| ("ticks".to_string(), Json::int(t))));
    faults.push(Json::Object(fault));
    set_path(json, &["faults".to_string()], Json::Array(faults))
}

/// What a run has shown so far, from its notes alone.
#[derive(Default)]
struct State {
    /// The command each writer runs.
    running: BTreeMap<NodeId, u64>,
    /// The process whose lock file is there, and whether the file names it.
    lock: Option<(u64, bool)>,
    /// The processes between creating a lock and being done with it.
    holding: BTreeSet<u64>,
    dead: BTreeSet<u64>,
    /// The last line of the log has no newline yet.
    open_line: bool,
}

impl State {
    /// The lock as `own` sees it, then what else is out of the ordinary, joined by `+`.
    fn words(&self, own: Option<u64>) -> String {
        let mut words = vec![match self.lock {
            None => "no-lock",
            Some((_, false)) => "nameless-lock",
            Some((owner, true)) if Some(owner) == own => "own-lock",
            Some((owner, true)) if self.dead.contains(&owner) => "dead-lock",
            Some(_) => "others-lock",
        }];
        if self.holding.len() > 1 {
            words.push("two-holders");
        }
        if self.open_line {
            words.push("open-line");
        }
        words.join("+")
    }

    fn read(&mut self, node: NodeId, note: &Note) {
        match note {
            Note::Started { command, .. } => {
                self.running.insert(node, *command);
            }
            Note::LockTried {
                command,
                created: true,
            } => {
                self.lock = Some((*command, false));
                self.holding.insert(*command);
            }
            Note::LockWritten { command, whole } => {
                if let Some((owner, named)) = &mut self.lock {
                    *named |= owner == command && *whole;
                }
            }
            Note::TakenOver { .. } => self.lock = None,
            Note::LockRemoved { command, .. } => {
                self.lock = None;
                self.holding.remove(command);
            }
            Note::LockReread {
                command,
                own: false,
            } => {
                self.holding.remove(command);
            }
            Note::EntryWritten { .. } => self.open_line = true,
            Note::NewlineWritten { .. } => self.open_line = false,
            Note::Killed { command, .. } | Note::Exited { command, .. } => {
                self.running.remove(&node);
                self.holding.remove(command);
                self.dead.insert(*command);
            }
            _ => {}
        }
    }
}

/// Each event of the run with the state it struck: the step, and the two files as they were just before the event. The
/// words describe the notes of the run, so they are only as fine as the notes.
pub fn strikes(trace: &[TraceEvent<CodeProofLog>]) -> Vec<Strike> {
    let mut state = State::default();
    let mut out = Vec::new();
    for event in trace {
        match event {
            TraceEvent::Input(_, node, body, _) => {
                if let Body::Clock { .. } = &**body {
                    let own = state.running.get(node).copied();
                    let doing = if own.is_some() { "running" } else { "idle" };
                    out.push(Strike::new(CLOCK, format!("{doing}+{}", state.words(own))));
                }
            }
            TraceEvent::Observed(_, node, note) => {
                match note {
                    Note::Paused {
                        command, before, ..
                    } => out.push(Strike::new(
                        PAUSE,
                        format!("before-{}+{}", before.word(), state.words(Some(*command))),
                    )),
                    Note::Killed {
                        command,
                        when,
                        step,
                    } => out.push(Strike::new(
                        KILL,
                        format!(
                            "{}-{}+{}",
                            when.word(),
                            step.word(),
                            state.words(Some(*command))
                        ),
                    )),
                    _ => {}
                }
                state.read(*node, note);
            }
            _ => {}
        }
    }
    out
}

/// The same for the repaired log: who has the lock, whose file is at the path, and the end of the log.
#[derive(Default)]
struct Repaired {
    running: BTreeMap<NodeId, u64>,
    /// Who made or named the file at the path last, and whether it names that writer.
    lock: Option<(u64, bool)>,
    holder: Option<u64>,
    dead: BTreeSet<u64>,
    open_line: bool,
    line_before: bool,
}

impl Repaired {
    fn words(&self, own: Option<u64>) -> String {
        let mut words = vec![match (self.lock, self.holder) {
            (_, Some(holder)) if Some(holder) == own => "own-lock",
            (_, Some(_)) => "others-lock",
            (None, _) => "no-lock",
            (Some((_, false)), _) => "nameless-lock",
            (Some((by, true)), _) if self.dead.contains(&by) => "dead-lock",
            (Some(_), _) => "others-lock",
        }];
        if self.open_line {
            words.push("open-line");
        }
        words.join("+")
    }

    fn read(&mut self, node: NodeId, note: &repaired::Note) {
        use repaired::{Judged, Note, Part};
        match note {
            Note::Started { command, .. } => {
                self.running.insert(node, *command);
            }
            Note::LockTried {
                command,
                created: true,
            } => self.lock = Some((*command, false)),
            Note::LockNamed {
                command,
                over,
                whole,
            } => {
                if let Some(lock) = self.lock.as_mut().filter(|l| *over || l.0 == *command) {
                    *lock = (*command, *whole);
                }
            }
            Note::LockJudged {
                command,
                judged: Judged::Own | Judged::Dead(_) | Judged::Settled,
            } => self.holder = Some(*command),
            Note::LockRemoved { .. } => (self.lock, self.holder) = (None, None),
            Note::EntryWritten { part, .. } => {
                self.line_before = self.open_line;
                self.open_line = *part != Part::All;
            }
            Note::TakenBack { .. } => self.open_line = self.line_before,
            Note::Killed { command, .. } | Note::Exited { command, .. } => {
                self.running.remove(&node);
                self.dead.insert(*command);
                if self.holder == Some(*command) {
                    self.holder = None;
                }
            }
            _ => {}
        }
    }
}

impl Struck for repaired::writer::Strike {
    fn strikes(trace: &[TraceEvent<RepairedLog>]) -> Vec<Strike> {
        use repaired::Note;
        let mut state = Repaired::default();
        let mut out = Vec::new();
        for event in trace {
            match event {
                TraceEvent::Input(_, node, body, _) => {
                    if let Body::Clock { .. } = &**body {
                        let own = state.running.get(node).copied();
                        let doing = if own.is_some() { "running" } else { "idle" };
                        out.push(Strike::new(CLOCK, format!("{doing}+{}", state.words(own))));
                    }
                }
                TraceEvent::Observed(_, node, note) => {
                    let struck = match note {
                        Note::Paused {
                            command, before, ..
                        } => Some((PAUSE, format!("before-{}", before.word()), command)),
                        Note::Failed { command, step } => {
                            Some((FAIL, step.word().to_string(), command))
                        }
                        Note::Killed {
                            command,
                            when,
                            step,
                        } => {
                            let place = format!("{}-{}", when.word(), step.word());
                            Some((KILL, place, command))
                        }
                        _ => None,
                    };
                    if let Some((event, place, command)) = struck {
                        let words = state.words(Some(*command));
                        out.push(Strike::new(event, format!("{place}+{words}")));
                    }
                    state.read(*node, note);
                }
                _ => {}
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::run_file::Provenance;
    use crate::codeproof::scenario::LogScenario;
    use crate::exploration::Space;

    fn struck(text: &str) -> Vec<String> {
        let scenario = LogScenario::from_json(&Json::parse(text).unwrap()).unwrap();
        let outputs = super::super::Scenario::run(&scenario, &Provenance::unknown()).unwrap();
        let said = |s: &Strike| format!("{} {}", s.event, s.state);
        outputs.strikes.iter().map(said).collect()
    }

    macro_rules! file {
        ($name:literal) => {
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/scenarios/codeproof/",
                $name,
                ".json"
            ))
        };
    }

    #[test]
    fn an_event_is_told_with_the_step_and_the_files_it_struck() {
        assert_eq!(
            struck(file!("t4-two-takeovers")),
            [
                "kill before-write-entry+own-lock",
                "pause before-take-over+dead-lock",
                "pause before-write-entry+own-lock"
            ]
        );
        assert_eq!(
            struck(file!("t2-killed-before-newline")),
            ["kill after-write-entry+own-lock+open-line"]
        );
        assert_eq!(
            struck(file!("t5-unreadable-lock")),
            ["kill during-write-lock+nameless-lock"]
        );
        // Back, and right again.
        assert_eq!(
            struck(file!("t1-clock-back")),
            ["clock idle+no-lock", "clock idle+no-lock"]
        );
    }

    /// A harness sets the clock of a process when it starts it, so no campaign scenario may change it in between.
    #[test]
    fn the_campaign_changes_clocks_only_between_commands() {
        let directory = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/differential/codeproof-1.0.0-rc.5"
        );
        let mut changes = 0;
        for file in std::fs::read_dir(directory).unwrap() {
            let text = std::fs::read_to_string(file.unwrap().path()).unwrap();
            for strike in struck(&text).iter().filter(|s| s.starts_with(CLOCK)) {
                assert!(strike.starts_with("clock idle"), "{strike}: {text}");
                changes += 1;
            }
        }
        assert_eq!(changes, 6);
    }

    fn space(events: &str) -> Result<Space> {
        Space::parse(&format!(
            r#"{{"schema":"chronos-space/2","name":"s","seeds":{{"from":1,"to":1}},"axes":[],"target":"invariants",
            "base":{{"model":"codeproof-log-1.0.0-rc.5","scenario":"s","conditions":{{"jitter":0,"loss":0}},
            "cluster":{{"writers":2}},"workload":[{{"at":1,"node":"n1","append":{{"kind":"policy"}}}}]}},
            "generate":{{"events":[{events}],"ticks":{{"from":3,"to":3,"step":1}},"at_most":1}}}}"#
        ))
    }

    /// The scenario of the one schedule with an event.
    fn placed(events: &str) -> Result<Vec<Json>> {
        let space = space(events)?;
        let text = space.scenario(&space.points()[1])?;
        let json = Json::parse(&text)?;
        LogScenario::from_json(&json)?;
        Ok(json.get("faults").unwrap().as_array().unwrap().to_vec())
    }

    #[test]
    fn events_become_the_faults_of_a_scenario_file() {
        for (event, faults) in [
            (
                r#"{"event":"kill","on":["n1/during/write-entry"]}"#,
                r#"[{"at":3,"kind":"kill","node":"n1","during":"write-entry"}]"#,
            ),
            (
                r#"{"event":"pause","on":["n2/take-over"],"for":[50]}"#,
                r#"[{"at":3,"kind":"pause","node":"n2","before":"take-over","ticks":50}]"#,
            ),
            (
                r#"{"event":"clock","on":["n1/-60"],"for":[null]}"#,
                r#"[{"at":3,"kind":"clock","node":"n1","by":-60}]"#,
            ),
            (
                r#"{"event":"clock","on":["n1/-60"],"for":[7]}"#,
                r#"[{"at":3,"kind":"clock","node":"n1","by":-60},{"at":10,"kind":"clock","node":"n1","by":60}]"#,
            ),
        ] {
            let expected = Json::parse(faults).unwrap();
            assert_eq!(Json::Array(placed(event).unwrap()), expected, "{event}");
        }
    }

    #[test]
    fn an_event_on_something_else_is_refused() {
        for (event, says) in [
            (r#"{"event":"kill","on":["n1"]}"#, "WRITER/WHEN/STEP"),
            (r#"{"event":"kill","on":["n1/at/sync"]}"#, "at is not"),
            (
                r#"{"event":"kill","on":["n1/before/stop"]}"#,
                "Unknown step",
            ),
            (
                r#"{"event":"kill","on":["n3/before/sync"]}"#,
                "Unknown node",
            ),
            (
                r#"{"event":"pause","on":["n1/a/b"],"for":[1]}"#,
                "WRITER/STEP",
            ),
            (
                r#"{"event":"clock","on":["n1/x"],"for":[1]}"#,
                "not a number",
            ),
            (
                r#"{"event":"crash"}"#,
                "this model has kill, pause, clock, fail",
            ),
        ] {
            let error = placed(event).unwrap_err().to_string();
            assert!(error.contains(says), "{event}: {error}");
        }
    }
}

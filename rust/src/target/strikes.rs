//! ComputeMesh's events for generated schedules, and the state each event of a run struck (ADR-0066 P4).

use super::Strike;
use crate::computemesh::scenario::{CmScenario, Fault};
use crate::computemesh::{Body, ComputeMesh, Note, Status, Version, COORDINATOR};
use crate::core::NodeId;
use crate::error::{argument, Error, Result};
use crate::evidence::Json;
use crate::exploration::generate::{EventKind, Lasts, Placement};
use crate::exploration::set_path;
use crate::network::TraceEvent;
use std::collections::{BTreeMap, BTreeSet};

const COORDINATOR_CRASH: &str = "coordinator-crash";
const COORDINATOR_POWER_LOSS: &str = "coordinator-power-loss";
const WORKER_CRASH: &str = "worker-crash";
const PARTITION: &str = "partition";
const DISK_HOLD: &str = "disk-hold";
const START_FAILURE: &str = "start-failure";
const REPLICA_EXIT: &str = "replica-exit";
const HEALTH_FAIL: &str = "health-fail";
const CANCEL: &str = "cancel";

const REPLICA: Option<&str> = Some("a replica as JOB/SLOT");

pub static EVENTS: [EventKind; 9] = [
    EventKind {
        name: COORDINATOR_CRASH,
        on: None,
        lasts: Lasts::MayStay,
        occupies: Some(|_| "n1".into()),
        place: |json, p| outage(json, p, "crash", "n1"),
    },
    EventKind {
        name: COORDINATOR_POWER_LOSS,
        on: None,
        lasts: Lasts::MayStay,
        occupies: Some(|_| "n1".into()),
        place: |json, p| outage(json, p, "power-loss", "n1"),
    },
    EventKind {
        name: WORKER_CRASH,
        on: Some("a worker"),
        lasts: Lasts::MayStay,
        occupies: Some(str::to_string),
        place: |json, p| outage(json, p, "crash", worker(p)?),
    },
    EventKind {
        name: PARTITION,
        on: Some("a worker"),
        lasts: Lasts::MayStay,
        // A heal ends every partition.
        occupies: Some(|_| "network".into()),
        place: |json, p| {
            let side = Json::Array(vec![Json::str(worker(p)?)]);
            pair(json, p, ("partition", "heal"), &[("side", side)], &[])
        },
    },
    EventKind {
        name: DISK_HOLD,
        on: None,
        lasts: Lasts::Always,
        occupies: Some(|_| "disk".into()),
        place: |json, p| pair(json, p, ("commit-hold", "commit-release"), &[], &[]),
    },
    // Starts fail from the first tick until this one: the model has no later beginning (ADR-0057).
    EventKind {
        name: START_FAILURE,
        on: None,
        lasts: Lasts::Moment,
        occupies: Some(|_| "starts".into()),
        place: |json, p| {
            let path = ["cluster", "start_fails_until"].map(String::from);
            set_path(json, &path, Json::int(p.at))
        },
    },
    EventKind {
        name: REPLICA_EXIT,
        on: REPLICA,
        lasts: Lasts::Moment,
        occupies: None,
        place: |json, p| {
            let model = json.get("model").and_then(Json::as_str).unwrap_or("");
            let on = replica(p)?;
            if Version::named(model).is_some_and(|v| v.rules().rc4_spellings()) {
                let exit = ("exit".to_string(), Json::object(on));
                return push(json, "workload", p.at, vec![exit]);
            }
            push(json, "faults", p.at, fault("replica-exit", &on))
        },
    },
    EventKind {
        name: HEALTH_FAIL,
        on: REPLICA,
        lasts: Lasts::MayStay,
        occupies: Some(|on| format!("health of {on}")),
        place: |json, p| {
            let on = replica(p)?;
            pair(json, p, ("health-fail", "health-pass"), &on, &on)
        },
    },
    EventKind {
        name: CANCEL,
        on: Some("a job"),
        lasts: Lasts::Moment,
        occupies: None,
        place: |json, p| {
            let job = ("cancel".to_string(), Json::int(number(&p.on)?));
            push(json, "workload", p.at, vec![job])
        },
    },
];

fn number(text: &str) -> Result<i64> {
    text.parse()
        .map_err(|_| Error::Argument(format!("{text} is not a number")))
}

/// A partition or crash of a worker may not name the coordinator, which has events of its own.
fn worker(p: &Placement) -> Result<&str> {
    match p.on.as_str() {
        "n1" => argument(format!("{}: n1 is the coordinator", p.label())),
        on => Ok(on),
    }
}

fn replica(p: &Placement) -> Result<[(&'static str, Json); 2]> {
    let Some((job, slot)) = p.on.split_once('/') else {
        return argument(format!("{}: a replica is JOB/SLOT", p.label()));
    };
    Ok([
        ("job", Json::int(number(job)?)),
        ("slot", Json::int(number(slot)?)),
    ])
}

fn fault(kind: &str, fields: &[(&str, Json)]) -> Vec<(String, Json)> {
    let mut out = vec![("kind".to_string(), Json::str(kind))];
    out.extend(fields.iter().map(|(k, v)| (k.to_string(), v.clone())));
    out
}

fn push(json: &mut Json, array: &str, at: i64, fields: Vec<(String, Json)>) -> Result<()> {
    let mut entries = match json.get(array) {
        None => Vec::new(),
        Some(Json::Array(entries)) => entries.clone(),
        Some(_) => return argument(format!("{array} must be an array")),
    };
    let mut entry = vec![("at".to_string(), Json::int(at))];
    entry.extend(fields);
    entries.push(Json::Object(entry));
    set_path(json, &[array.to_string()], Json::Array(entries))
}

/// A fault and, when it ends, the fault that ends it.
fn pair(
    json: &mut Json,
    p: &Placement,
    (begin, end): (&str, &str),
    first: &[(&str, Json)],
    last: &[(&str, Json)],
) -> Result<()> {
    push(json, "faults", p.at, fault(begin, first))?;
    match p.until {
        Some(until) => push(json, "faults", until, fault(end, last)),
        None => Ok(()),
    }
}

fn outage(json: &mut Json, p: &Placement, kind: &str, node: &str) -> Result<()> {
    let node = [("node", Json::str(node))];
    pair(json, p, (kind, "recover"), &node, &node)
}

/// A task or replica as the coordinator and its worker see it.
#[derive(Clone, Copy, Default)]
struct Slot {
    assigned: bool,
    /// Its start is recorded, and that record has not been committed yet.
    unsaved: bool,
    running: bool,
    finished: bool,
}

#[derive(Default)]
struct Job {
    service: bool,
    slots: BTreeMap<usize, Slot>,
    stopping: bool,
    stopped: bool,
}

/// What a run has shown so far, from its notes alone.
#[derive(Default)]
struct State {
    down: bool,
    held: bool,
    /// Submissions received and not acknowledged.
    submitting: usize,
    jobs: BTreeMap<u64, Job>,
}

impl State {
    /// In words joined by `+`, in alphabetical order. Several jobs or replicas may give several words.
    fn words(&self) -> String {
        let mut words = BTreeSet::new();
        if self.held {
            words.insert("disk-held");
        }
        if self.down {
            words.insert("coordinator-down");
        } else {
            if self.submitting > 0 {
                words.insert("submit-being-saved");
            } else if self.jobs.is_empty() {
                words.insert("no-job");
            }
            for job in self.jobs.values() {
                if job.stopping || job.stopped {
                    words.insert(if job.stopped {
                        "stopped"
                    } else {
                        "stop-being-saved"
                    });
                    continue;
                }
                for slot in job.slots.values() {
                    if slot.unsaved {
                        words.insert("start-being-saved");
                    }
                    if slot.finished {
                        words.insert("finished");
                    } else if slot.running {
                        words.insert("running");
                    } else if !slot.assigned {
                        words.insert("waiting");
                    } else if !slot.unsaved {
                        words.insert("start-sent");
                    }
                }
            }
        }
        words.into_iter().collect::<Vec<_>>().join("+")
    }

    fn slot(&mut self, job: u64, slot: usize) -> &mut Slot {
        let job = self.jobs.entry(job).or_default();
        job.slots.entry(slot).or_default()
    }

    fn ended(&mut self, job: u64, slot: usize, status: Status) {
        *self.slot(job, slot) = Slot {
            finished: !matches!(status, Status::Pending | Status::Running),
            ..Slot::default()
        };
    }

    fn read(&mut self, note: &Note, starts_recorded: bool) {
        match note {
            Note::Submitted {
                job,
                tasks,
                service,
                ..
            } => {
                self.submitting = self.submitting.saturating_sub(1);
                let slots = service.as_ref().map_or(*tasks, |s| s.replicas);
                let entry = self.jobs.entry(*job).or_default();
                entry.service = service.is_some();
                for slot in 0..slots as usize {
                    entry.slots.entry(slot).or_default();
                }
            }
            Note::SubmitFailed { .. } => self.submitting = self.submitting.saturating_sub(1),
            Note::RestoredJob {
                job,
                service,
                cancelled,
                statuses,
                ..
            } => {
                let slot = |s: &Status| Slot {
                    assigned: *s == Status::Running,
                    running: *s == Status::Running,
                    finished: !matches!(s, Status::Pending | Status::Running),
                    unsaved: false,
                };
                let restored = Job {
                    service: service.is_some(),
                    slots: statuses.iter().map(slot).enumerate().collect(),
                    stopping: false,
                    stopped: *cancelled,
                };
                self.jobs.insert(*job, restored);
            }
            Note::Assigned { job, slot, .. } => {
                let service = self.jobs.get(job).is_some_and(|j| j.service);
                *self.slot(*job, *slot) = Slot {
                    assigned: true,
                    unsaved: service && starts_recorded,
                    ..Slot::default()
                };
            }
            // The persister commits everything that was waiting.
            Note::Committed { batches, lost, .. } if batches > lost => {
                for job in self.jobs.values_mut() {
                    job.slots.values_mut().for_each(|s| s.unsaved = false);
                }
            }
            Note::Unstarted { job, slot, .. } => *self.slot(*job, *slot) = Slot::default(),
            Note::TaskStarted { job, slot, .. } | Note::ReplicaStarted { job, slot, .. } => {
                self.slot(*job, *slot).running = true;
            }
            Note::Completed {
                job, slot, status, ..
            }
            | Note::Lost {
                job, slot, status, ..
            } => self.ended(*job, *slot, *status),
            Note::Cancelled { job } => self.jobs.entry(*job).or_default().stopping = true,
            Note::CancelOk { job } => {
                let job = self.jobs.entry(*job).or_default();
                (job.stopping, job.stopped) = (false, true);
            }
            Note::CancelFailed { job, .. } => {
                if let Some(job) = self.jobs.get_mut(job) {
                    job.stopping = false;
                }
            }
            _ => {}
        }
    }
}

/// Each event of the run with the state it struck: as it was just before the event. The words describe the notes of the
/// run, so they are only as fine as the notes.
pub fn strikes(scenario: &CmScenario, trace: &[TraceEvent<ComputeMesh>]) -> Vec<Strike> {
    let mut state = State::default();
    let mut out = Vec::new();
    let starts_recorded = scenario.version.rules().start_recorded;
    // What leaves no event of its own in the trace, by tick.
    let mut quiet: Vec<(i64, &Fault)> = scenario
        .faults
        .iter()
        .filter(|f| {
            matches!(
                f,
                Fault::CommitHold { .. } | Fault::CommitRelease { .. } | Fault::Health { .. }
            )
        })
        .map(|f| (f.at(), f))
        .collect();
    quiet.sort_by_key(|(at, _)| *at);
    let mut quiet = quiet.into_iter().peekable();
    let power = |at: i64, node: NodeId| {
        scenario
            .faults
            .iter()
            .any(|f| matches!(f, Fault::PowerLoss { at: a, node: n } if *a == at && *n == node))
    };
    for event in trace {
        let now = event.time().ticks() as i64;
        while let Some((_, fault)) = quiet.next_if(|(at, _)| *at <= now) {
            let words = state.words();
            let name = match fault {
                Fault::CommitHold { .. } => {
                    state.held = true;
                    DISK_HOLD
                }
                Fault::Health { pass: false, .. } => HEALTH_FAIL,
                Fault::CommitRelease { .. } => {
                    state.held = false;
                    continue;
                }
                _ => continue,
            };
            out.push(Strike::new(name, words));
        }
        match event {
            TraceEvent::Crashed(_, node) if *node == COORDINATOR => {
                let name = if power(now, *node) {
                    COORDINATOR_POWER_LOSS
                } else {
                    COORDINATOR_CRASH
                };
                out.push(Strike::new(name, state.words()));
                state = State {
                    down: true,
                    held: state.held,
                    ..State::default()
                };
            }
            TraceEvent::Crashed(..) => out.push(Strike::new(WORKER_CRASH, state.words())),
            TraceEvent::Recovered(_, node) if *node == COORDINATOR => state.down = false,
            TraceEvent::Partitioned(..) => out.push(Strike::new(PARTITION, state.words())),
            TraceEvent::Input(_, node, body, delivered) => match &**body {
                Body::Submit { .. } => state.submitting += usize::from(*delivered),
                Body::Cancel { .. } => out.push(Strike::new(CANCEL, state.words())),
                // Every worker gets it; the first stands for all.
                Body::ReplicaExit { .. } if *node == NodeId::of(2) => {
                    out.push(Strike::new(REPLICA_EXIT, state.words()));
                }
                _ => {}
            },
            TraceEvent::Observed(_, _, note) => {
                if matches!(note, Note::TaskEnded { how, .. } if *how == "not-started") {
                    out.push(Strike::new(START_FAILURE, state.words()));
                }
                state.read(note, starts_recorded);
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

    fn struck(json: &str) -> Vec<String> {
        let scenario = CmScenario::from_json(&Json::parse(json).unwrap()).unwrap();
        let outputs = super::super::Scenario::run(&scenario, &Provenance::unknown()).unwrap();
        let said = |s: &Strike| format!("{} {}", s.event, s.state);
        outputs.strikes.iter().map(said).collect()
    }

    fn scenario(model: &str, workload: &str, faults: &str) -> String {
        format!(
            r#"{{"schema":"chronos-scenario/1","name":"s","model":"{model}","scenario":"s","seed":1,
            "conditions":{{"jitter":0,"loss":0}},"cluster":{{"workers":2,"slots":1,"commit":10}},"horizon":300,
            "workload":[{workload}],"faults":[{faults}]}}"#
        )
    }

    /// The service is acknowledged at 15 and its start is saved at 25.
    #[test]
    fn an_event_is_told_with_the_state_it_struck() {
        let service = r#"{"at":5,"service":{"replicas":1}}"#;
        let crash = |at: i64| format!(r#"{{"at":{at},"kind":"crash","node":"n1"}}"#);
        for (at, state) in [
            (3, "no-job"),
            (8, "submit-being-saved"),
            (20, "start-being-saved"),
            (60, "running"),
        ] {
            assert_eq!(
                struck(&scenario("computemesh-1.3.0", service, &crash(at))),
                [format!("coordinator-crash {state}")]
            );
        }
        // rc.4 sends the start before it is saved: the state of CM13-04.
        assert_eq!(
            struck(&scenario("computemesh-1.3.0-rc.4", service, &crash(20))),
            ["coordinator-crash running+start-being-saved"]
        );
    }

    #[test]
    fn a_stop_a_held_disk_and_an_outage_are_part_of_the_state() {
        let work = r#"{"at":5,"service":{"replicas":1}},{"at":60,"cancel":1}"#;
        let faults = r#"{"at":50,"kind":"commit-hold"},{"at":65,"kind":"crash","node":"n2"},
            {"at":66,"kind":"commit-release"},{"at":120,"kind":"crash","node":"n1"},
            {"at":130,"kind":"partition","side":["n3"]}"#;
        assert_eq!(
            struck(&scenario("computemesh-1.3.0", work, faults)),
            [
                "disk-hold running",
                "cancel disk-held+running",
                "worker-crash disk-held+stop-being-saved",
                "coordinator-crash stopped",
                "partition coordinator-down"
            ]
        );
    }
}

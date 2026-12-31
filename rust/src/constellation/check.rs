//! The checks of ADR-0075 on one run, from the trace alone. The checker keeps its own books of what each device was
//! told and answered, and judges with its own reading; it never asks the model's `executor` or `device`, so it does not
//! share their mistakes.
//!
//! It knows only what the host knows. A calculation counts as unfinished from its `submit` until a `wait` says that it is
//! over, also if the device was done with it earlier, because the host has no right to assume that.
//!
//! A check of kind `invariant` is something that Constellation's documents promise at the commit in question
//! (`docs/runtime/ARCHITECTURE.md`, sections 9, 10 and 12). The others are hypotheses: a failure there is a question for
//! the maintainer, not a broken promise. The repairs came with promises, so a check can be a hypothesis for `0a79ab6`
//! and an invariant for `f38e3d1`.

use super::graph::Graph;
use super::outcome::Folder;
use super::scenario::ExecScenario;
use super::task::Step;
use super::{
    joined, Answer, Buffer, Call, Command, Device, Ending, Execution, FaultEvent, Note, Ticket,
    Trouble, Value, Version,
};
use crate::core::NodeId;
use crate::evidence::Json;
use crate::network::TraceEvent;
use crate::scenario::report::{Check, Classified, HYPOTHESIS, INVARIANT};
use std::collections::{BTreeMap, BTreeSet};

struct Spec {
    id: &'static str,
    /// Promised at `0a79ab6`, and at `f38e3d1`.
    promised: [bool; 2],
    title: &'static str,
    observed_from: &'static [&'static str],
}

const K1: usize = 0;
const K2: usize = 1;
const K3: usize = 2;
const K4: usize = 3;
const K5: usize = 4;
const K6: usize = 5;
const K7: usize = 6;
const K8: usize = 7;
const K9: usize = 8;
const K10: usize = 9;

#[rustfmt::skip]
const SPECS: [Spec; 10] = [
    Spec { id: "k1-same-result", promised: [true, true], title: "A run that succeeds returns what an undisturbed run returns, and uses no late result", observed_from: &["Called", "RunEnded"] },
    Spec { id: "k2-no-memory-in-use", promised: [true, true], title: "No memory is written, read or freed while unfinished work may use it", observed_from: &["Called"] },
    Spec { id: "k3-another-device-does-it", promised: [true, true], title: "If another device can do the work, or it is done, the run succeeds, up to the limit of recoveries", observed_from: &["Called", "RunEnded"] },
    Spec { id: "k4-left-alone-after-a-fault", promised: [true, true], title: "After a device fault, the device is not freed or written again in that run", observed_from: &["Called"] },
    Spec { id: "k5-quarantine-is-for-faults", promised: [true, true], title: "A device is in quarantine if and only if it had a device fault, until it is restored", observed_from: &["Called", "RunEnded", "Restored"] },
    Spec { id: "k6-memory-comes-back", promised: [true, true], title: "Memory is free again once no work can use it", observed_from: &["Called", "RunEnded", "Restored"] },
    Spec { id: "k7-only-allowed-devices", promised: [true, true], title: "A run uses only devices that the caller allowed, that are not in quarantine, and that did not run out of memory in it", observed_from: &["Planned", "Called"] },
    Spec { id: "k8-ok-file-is-this-run", promised: [false, true], title: "A result file that says ok belongs to this task and holds its outputs, the exit status agrees with it, and no report of an earlier task stays", observed_from: &["RunEnded", "Renamed", "Exited", "Killed"] },
    Spec { id: "k9-every-fault-is-told", promised: [false, true], title: "Every fault is in the report of its run, or in the answer of the restore", observed_from: &["Called", "RunEnded", "Restored"] },
    Spec { id: "k10-exit-status-0-means-success", promised: [true, true], title: "A task ends with exit status 0 only if its run succeeded", observed_from: &["RunEnded", "Exited"] },
];

/// What `k4` asks since `f38e3d1`, whose documents say more (the repair of T1).
const K4_REPAIRED: &str = "After a device fault, the device is not written again in that run, and its memory is freed only when none of its work is outstanding";

/// What `k10` asks since `f38e3d1` (the repair of T4).
const K10_REPAIRED: &str =
    "A task ends with exit status 0 only if its run succeeded and every output can be written";

/// The checks and the measurements of one run.
pub struct Checked {
    pub checks: Vec<Check>,
    pub measurements: Json,
}

#[derive(Default)]
struct Tally {
    observations: [u64; SPECS.len()],
    violations: [Vec<Classified>; SPECS.len()],
    /// What has been reported and is not reported again.
    said: BTreeSet<(usize, String)>,
}

/// When and where something was seen.
type Place = (i64, NodeId);

impl Tally {
    fn saw(&mut self, check: usize) {
        self.observations[check] += 1;
    }

    /// Reports a violation, once for each `about`.
    fn fail(&mut self, check: usize, about: impl ToString, place: Place, message: String) {
        if !self.said.insert((check, about.to_string())) {
            return;
        }
        let (tick, node) = place;
        let id = SPECS[check].id;
        self.violations[check].push(Classified {
            tick: Some(tick),
            node: Some(node.to_string()),
            rule: id,
            family: id,
            message: format!("t={tick} {node}: {message}"),
        });
    }
}

/// A calculation that is not known to be over.
struct Unfinished {
    device: Device,
    inputs: Vec<Buffer>,
    output: Buffer,
    given_up: bool,
    /// The command that submitted it.
    command: u64,
}

/// What happened since the current command began.
#[derive(Default)]
struct During {
    command: u64,
    is_run: bool,
    /// The devices that the caller allowed.
    allowed: Vec<Device>,
    /// In quarantine when it began.
    before: BTreeSet<Device>,
    /// The devices that failed or were out of memory, and whether it was a device fault.
    troubled: BTreeMap<Device, bool>,
    /// The device faults that calls told of.
    faults: BTreeSet<(Device, Trouble)>,
    /// The devices that had too little memory for the work of this command.
    without_memory: BTreeSet<Device>,
    /// The devices that refused to say whether work is over, or to free memory, and have not answered a wait since. What
    /// earlier commands left behind (true) is tried once, when a command begins, and this command's own when it ends.
    refused: BTreeSet<(Device, bool)>,
    plans: u64,
    /// How many tries at the work failed, and whether the present one has.
    failed_tries: i64,
    try_failed: bool,
    /// Whether the present try has begun. Before the first one, only what is old is cleared up.
    try_began: bool,
    /// What the run of a task returned.
    outputs: Option<Vec<Value>>,
    /// Whether a task has done anything.
    acted: bool,
}

struct Books<'a> {
    version: Version,
    graph: &'a Graph,
    recoveries: i64,
    tally: Tally,
    now: During,
    unfinished: BTreeMap<Ticket, Unfinished>,
    /// Where calculations that were given up on put their results.
    late: BTreeSet<Buffer>,
    /// The memory that is taken, and the command that took it.
    taken: BTreeMap<Buffer, (Device, u64)>,
    /// The devices that belong in quarantine.
    faulty: BTreeSet<Device>,
    /// The devices that are in quarantine, by the last answer.
    told: BTreeSet<Device>,
    folder: Folder,
    calls: u64,
    ran: u64,
    failed: u64,
    recovered: u64,
    struck: BTreeSet<usize>,
}

/// What an undisturbed run returns, worked out from the graph alone.
fn undisturbed(graph: &Graph) -> Vec<Value> {
    let given = graph.tensors[..graph.inputs].iter();
    let mut values: Vec<Value> = given.map(|name| Value::given(name)).collect();
    // An operation comes after everything that it is made from.
    for operation in &graph.operations {
        let inputs: Vec<Value> = operation.from.iter().map(|t| values[*t].clone()).collect();
        let name = &graph.tensors[operation.makes];
        values.push(Value::made(name, &inputs, !operation.infinite));
    }
    graph.returns.iter().map(|t| values[*t].clone()).collect()
}

pub fn check(trace: &[TraceEvent<Execution>], scenario: &ExecScenario) -> Checked {
    let mut books = Books {
        version: scenario.version,
        graph: &scenario.graph,
        recoveries: scenario.recoveries,
        tally: Tally::default(),
        now: During::default(),
        unfinished: BTreeMap::new(),
        late: BTreeSet::new(),
        taken: BTreeMap::new(),
        faulty: BTreeSet::new(),
        told: BTreeSet::new(),
        folder: Folder::default(),
        calls: 0,
        ran: 0,
        failed: 0,
        recovered: 0,
        struck: BTreeSet::new(),
    };
    let mut in_a_task = false;
    let mut over = 0;
    for event in trace {
        if let TraceEvent::Observed(time, node, note) = event {
            books.follow(note, (time.ticks() as i64, *node));
            match note {
                Note::Started { line, .. } => in_a_task = matches!(line, Command::Task { .. }),
                Note::RunEnded { .. } if in_a_task => {}
                Note::RunEnded { .. }
                | Note::Restored { .. }
                | Note::Exited { .. }
                | Note::Killed { .. } => over += 1,
                _ => {}
            }
        }
    }
    let measurements = Json::object([
        // Not 0 if the horizon cut the run. The checks have not seen all of it then.
        (
            "commands_not_over",
            Json::int(scenario.workload.len() as i64 - over),
        ),
        ("runs_that_succeeded", Json::int(books.ran)),
        ("runs_that_failed", Json::int(books.failed)),
        ("plans_after_a_fault", Json::int(books.recovered)),
        ("device_calls", Json::int(books.calls)),
        (
            "buffers_taken_at_the_end",
            Json::int(books.taken.len() as u64),
        ),
        (
            "faults_in_the_file",
            Json::int(scenario.faults.len() as u64),
        ),
        ("faults_that_struck", Json::int(books.struck.len() as u64)),
    ]);
    let Tally {
        observations,
        violations,
        ..
    } = books.tally;
    let version = usize::from(scenario.version.repaired());
    let checks = SPECS
        .iter()
        .zip(observations)
        .zip(violations)
        .map(|((spec, observations), violations)| Check {
            id: spec.id,
            kind: match spec.promised[version] {
                true => INVARIANT,
                false => HYPOTHESIS,
            },
            title: match scenario.version {
                Version::Repaired if spec.id == SPECS[K4].id => K4_REPAIRED,
                Version::Repaired if spec.id == SPECS[K10].id => K10_REPAIRED,
                _ => spec.title,
            },
            observed_from: spec.observed_from.to_vec(),
            observations,
            violations,
        })
        .collect();
    Checked {
        checks,
        measurements,
    }
}

impl Books<'_> {
    fn follow(&mut self, note: &Note, place: Place) {
        self.folder.follow(note);
        match note {
            Note::Started { command, line } => self.started(*command, line),
            Note::Planned { places, .. } => self.planned(places, place),
            Note::Struck { fault } => {
                self.struck.insert(*fault);
            }
            Note::Called {
                device,
                call,
                answer,
            } => self.called(*device, call, *answer, place),
            // The host does not know it.
            Note::Finished { .. } => {}
            Note::RunEnded {
                ending,
                quarantined,
                ..
            } => self.run_ended(ending, quarantined, place),
            Note::Restored {
                device,
                failed,
                quarantined,
                ..
            } => {
                self.restored(*device, *failed, place);
                self.settled(quarantined, place);
            }
            Note::Cleared { .. }
            | Note::Prepared { .. }
            | Note::Wrote { .. }
            | Note::Discarded { .. }
            | Note::Renamed { .. } => self.now.acted = true,
            Note::Exited { code, .. } => {
                self.now.acted = true;
                self.task_over(Some(*code), None, place);
            }
            Note::Killed { before, .. } => self.task_over(None, Some(*before), place),
        }
    }

    fn started(&mut self, command: u64, line: &Command) {
        self.now = During {
            command,
            before: self.told.clone(),
            ..During::default()
        };
        match line {
            Command::Run { devices } => {
                self.now.is_run = true;
                self.now.allowed = devices.clone();
            }
            Command::Task { devices, .. } => {
                // A new process, with nothing from an earlier one.
                self.now.is_run = true;
                self.now.allowed = devices.clone();
                self.now.before.clear();
                self.unfinished.clear();
                self.late.clear();
                self.taken.clear();
                self.faulty.clear();
                self.told.clear();
            }
            Command::Restore { device } => {
                self.faulty.remove(device);
                self.now.before.remove(device);
            }
        }
    }

    fn planned(&mut self, places: &[(String, Device)], place: Place) {
        self.now.plans += 1;
        self.now.try_failed = false;
        self.now.try_began = false;
        self.recovered += u64::from(self.now.plans > 1);
        // The first plan of a run without a fault says nothing about this.
        if self.now.plans > 1 || !self.now.before.is_empty() {
            self.tally.saw(K7);
        }
        for (operation, device) in places {
            if let Some(why) = self.not_to_be_used(*device) {
                let message = format!("{operation} was planned on {device}, {why}");
                self.tally
                    .fail(K7, format!("{} {device}", self.now.command), place, message);
            }
        }
    }

    /// Why a run may not use a device. After a device fault, `k4` speaks.
    fn not_to_be_used(&self, device: Device) -> Option<&'static str> {
        if !self.now.allowed.contains(&device) {
            return Some("which the caller did not allow");
        }
        if self.now.before.contains(&device) {
            return Some("which was in quarantine");
        }
        let failed = self.now.troubled.get(&device) == Some(&true);
        (self.now.without_memory.contains(&device) && !failed)
            .then_some("which ran out of memory in this run")
    }

    fn called(&mut self, device: Device, call: &Call, answer: Answer, place: Place) {
        self.calls += 1;
        self.memory_in_use(device, call, place);
        self.left_alone(device, call, place);
        let uses = matches!(
            call,
            Call::Reserve { .. } | Call::CopyIn { .. } | Call::Submit { .. }
        );
        self.now.try_began |= uses;
        if let Some(why) = self.not_to_be_used(device).filter(|_| uses) {
            let message = format!("{device} was used, {why}");
            self.tally
                .fail(K7, format!("{} {device}", self.now.command), place, message);
        }
        // `k1`: the documents say that late results are never used.
        if let Call::CopyOut { buffer, .. } = call {
            if self.late.contains(buffer) {
                let message = format!(
                    "{buffer} on {device} was read, the result of work that was given up on"
                );
                self.tally.fail(K1, buffer, place, message);
            }
        }
        self.trouble(device, call, answer);
        match call {
            Call::Reserve {
                buffer: Some(buffer),
            } => {
                self.taken.insert(*buffer, (device, self.now.command));
            }
            Call::Submit {
                ticket: Some(ticket),
                inputs,
                output,
                ..
            } => {
                let work = Unfinished {
                    device,
                    inputs: inputs.clone(),
                    output: *output,
                    given_up: false,
                    command: self.now.command,
                };
                self.unfinished.insert(*ticket, work);
            }
            Call::Wait { ticket } if !matches!(answer, Answer::Refused(_)) => {
                let work = self.unfinished.remove(ticket);
                // It answers again, so that the memory can be freed.
                let old = work.is_some_and(|w| w.command != self.now.command);
                self.now.refused.remove(&(device, old));
            }
            Call::Abandon { ticket } => {
                if let Some(work) = self.unfinished.get_mut(ticket) {
                    work.given_up = true;
                    self.late.insert(work.output);
                }
            }
            Call::Free { buffer } if answer == Answer::Ok => {
                self.taken.remove(buffer);
            }
            _ => {}
        }
    }

    /// `k2`. A call that the device refused counts too: nobody knows what it did.
    fn memory_in_use(&mut self, device: Device, call: &Call, place: Place) {
        let (buffer, what) = match call {
            Call::CopyIn { buffer, .. } => (buffer, "written"),
            Call::CopyOut { buffer, .. } => (buffer, "read"),
            Call::Free { buffer } => (buffer, "freed"),
            _ => return,
        };
        // Two may read the same memory at once.
        let reads = |w: &Unfinished| what != "read" && w.inputs.contains(buffer);
        self.tally.saw(K2);
        let user = self
            .unfinished
            .iter()
            .find(|(_, w)| w.output == *buffer || reads(w));
        if let Some((ticket, _)) = user {
            let message = format!("{buffer} on {device} was {what}, and {ticket} may still use it");
            self.tally
                .fail(K2, format!("{buffer} {what}"), place, message);
        }
    }

    /// `k4`, for the device faults of the run so far.
    fn left_alone(&mut self, device: Device, call: &Call, place: Place) {
        let faulted = self.now.troubled.get(&device) == Some(&true);
        if !self.now.is_run || !faulted {
            return;
        }
        self.tally.saw(K4);
        let outstanding = self.unfinished.values().any(|w| w.device == device);
        let what = match call {
            Call::Free { buffer } if !self.version.repaired() || outstanding => {
                format!("{buffer} was freed")
            }
            Call::CopyIn { buffer, .. } => format!("{buffer} was written"),
            Call::Reserve { .. } => "memory was reserved".into(),
            Call::Submit { makes, .. } => format!("{makes} was submitted"),
            _ => return,
        };
        let message = format!("{device} had a device fault in this run, and then {what} on it");
        self.tally
            .fail(K4, format!("{} {device}", self.now.command), place, message);
    }

    /// Whether an answer tells of a fault, and of which kind.
    fn trouble(&mut self, device: Device, call: &Call, answer: Answer) {
        let work = match call {
            Call::Wait { ticket } => self.unfinished.get(ticket),
            _ => None,
        };
        let given_up = work.is_some_and(|w| w.given_up);
        let from = match call {
            Call::Free { buffer } => self.taken.get(buffer).map(|(_, command)| *command),
            _ => work.map(|w| w.command),
        };
        // It is about something that an earlier command left behind.
        let old = from.is_some_and(|command| command != self.now.command);
        let (trouble, refused) = match answer {
            Answer::Ok => return,
            Answer::Refused(trouble) => (trouble, true),
            Answer::Failed(trouble) => (trouble, false),
        };
        let is_wait = matches!(call, Call::Wait { .. });
        if refused && (is_wait || matches!(call, Call::Free { .. })) {
            self.now.refused.insert((device, old));
        }
        // Work that was given up on says nothing new when it comes back, or when it is still not back.
        if given_up && (!refused || trouble == Trouble::Timeout) {
            return;
        }
        // Memory of an earlier run that a device has too little memory to free is tried again later, and nobody is told:
        // the documents say so.
        let is_free = matches!(call, Call::Free { .. });
        if is_free && old && trouble == Trouble::OutOfMemory {
            return;
        }
        // Since the repair, a wait that is refused leaves the state of the calculation unknown, whatever the reason.
        let unknown = is_wait && refused && self.version.repaired();
        let fault = trouble != Trouble::OutOfMemory || unknown;
        *self.now.troubled.entry(device).or_default() |= fault;
        if fault {
            self.faulty.insert(device);
            self.now.faults.insert((device, trouble));
        } else if !old {
            self.now.without_memory.insert(device);
        }
        // Memory is freed when a try is over, and what is old is looked at before the first one.
        if !old && !is_free && !self.now.try_failed {
            self.now.try_failed = true;
            self.now.failed_tries += 1;
        }
    }

    fn run_ended(&mut self, ending: &Ending, quarantined: &[Device], place: Place) {
        let During {
            command,
            allowed,
            before,
            troubled,
            ..
        } = &self.now;
        let command = *command;
        // k3
        let usable = allowed.iter().filter(|d| !before.contains(d));
        let healthy: Vec<Device> = usable
            .filter(|d| !troubled.contains_key(d))
            .copied()
            .collect();
        // Several devices may fail in one try, and one that fails before the first try costs none.
        let few = self.now.failed_tries <= self.recoveries;
        let gave_up = matches!(ending, Ending::Failed(_));
        if (!troubled.is_empty() || gave_up) && few && !healthy.is_empty() {
            self.tally.saw(K3);
            if let Ending::Failed(cause) = ending {
                let failed: Vec<Device> = troubled.keys().copied().collect();
                let message = format!(
                    "the run ended with {cause} although {} had no fault (with a fault: {})",
                    joined(&healthy),
                    joined(&failed)
                );
                self.tally.fail(K3, command, place, message);
            }
        }
        // Whoever fails after the work is done, while memory is freed, does not spoil the run.
        let done = self.now.try_began && !self.now.try_failed;
        if done && (!troubled.is_empty() || gave_up) {
            self.tally.saw(K3);
            if let Ending::Failed(cause) = ending {
                let message =
                    format!("the run ended with {cause} although its last try did not fail");
                self.tally.fail(K3, command, place, message);
            }
        }
        match ending {
            Ending::Failed(_) => self.failed += 1,
            Ending::Ran { outputs, report } => {
                self.ran += 1;
                self.tally.saw(K1);
                let right = undisturbed(self.graph);
                if *outputs != right {
                    let message = format!(
                        "command {command} returned {}, and an undisturbed run returns {}",
                        joined(outputs),
                        joined(&right)
                    );
                    self.tally.fail(K1, command, place, message);
                }
                self.now.outputs = Some(outputs.clone());
                self.in_the_report(report, place);
            }
        }
        self.settled(quarantined, place);
    }

    /// `k9` for a run. A device that was in quarantine already is no news.
    fn in_the_report(&mut self, report: &[FaultEvent], place: Place) {
        let command = self.now.command;
        for (device, fault) in &self.now.troubled {
            if self.now.before.contains(device) {
                continue;
            }
            self.tally.saw(K9);
            let told = report.iter().find(|e| e.device == *device);
            let what = match (told, fault) {
                (None, true) => "had a device fault, and the report does not name it",
                (None, false) => "was out of memory, and the report does not name it",
                (Some(event), true) if !event.sticky => {
                    "had a device fault, and the report says only that it was not used further"
                }
                // The repair promises that the event names the device's fault.
                (Some(event), true)
                    if self.version.repaired()
                        && !self.now.faults.contains(&(*device, event.trouble)) =>
                {
                    "had a device fault, and the report names another one"
                }
                (Some(event), false)
                    if self.version.repaired()
                        && (event.sticky || event.trouble != Trouble::OutOfMemory) =>
                {
                    "was only out of memory, and the report says that it failed"
                }
                _ => continue,
            };
            let message = format!("in command {command}, {device} {what}");
            self.tally
                .fail(K9, format!("{command} {device}"), place, message);
        }
        for event in report {
            if !self.now.troubled.contains_key(&event.device) {
                let device = event.device;
                let message =
                    format!("in command {command}, the report names {device}, which had no fault");
                self.tally
                    .fail(K9, format!("{command} {device}"), place, message);
            }
        }
    }

    /// `k9` for a restore, which answers for the device that it was asked about.
    fn restored(&mut self, device: Device, failed: Option<Trouble>, place: Place) {
        let fault = self.now.troubled.get(&device) == Some(&true);
        if fault || failed.is_some() {
            self.tally.saw(K9);
        }
        let command = self.now.command;
        let message = match (fault, failed) {
            (true, None) => format!(
                "{device} failed again while it was restored, and command {command} answered ok"
            ),
            (false, Some(trouble)) => format!(
                "command {command} answered {}, and {device} had no fault",
                trouble.word()
            ),
            (true, Some(trouble)) if !self.now.faults.contains(&(device, trouble)) => format!(
                "command {command} answered {}, and {device} had another fault",
                trouble.word()
            ),
            _ => return,
        };
        self.tally
            .fail(K9, format!("{command} {device}"), place, message);
    }

    /// `k5` and `k6`, at the end of each run and restore.
    fn settled(&mut self, quarantined: &[Device], place: Place) {
        self.told = quarantined.iter().copied().collect();
        self.tally.saw(K5);
        for device in self.told.symmetric_difference(&self.faulty) {
            let message = match self.told.contains(device) {
                true => format!("{device} is in quarantine, and it had no device fault"),
                false => format!("{device} had a device fault, and it is not in quarantine"),
            };
            let about = format!("{} {device}", self.now.command);
            self.tally.fail(K5, about, place, message);
        }
        // Said once: from here on the answer counts.
        self.faulty = self.told.clone();
        // A run without a usable device is refused before it begins, and clears nothing up.
        if self.now.is_run && self.now.plans == 0 {
            return;
        }
        self.tally.saw(K6);
        for (buffer, (device, command)) in &self.taken {
            let busy = self.unfinished.values().any(|w| w.device == *device);
            // It was tried in this command, and the device refused. It has to be tried again in the next one.
            let old = *command != self.now.command;
            if busy || self.now.refused.contains(&(*device, old)) {
                continue;
            }
            let message = format!(
                "{buffer} on {device}, taken by command {command}, was not freed, and none of the device's work is outstanding"
            );
            self.tally.fail(K6, buffer, place, message);
        }
    }

    /// `k8` and `k10`, when a task is over. One that was killed before its first step has done nothing.
    fn task_over(&mut self, code: Option<i64>, killed: Option<Step>, place: Place) {
        if !self.now.acted {
            return;
        }
        self.tally.saw(K8);
        let command = self.now.command;
        if let Some(code) = code {
            self.tally.saw(K10);
            let outputs = self.now.outputs.as_ref();
            let good = match self.version {
                Version::Found => outputs.is_some(),
                Version::Repaired => outputs.is_some_and(|o| o.iter().all(|v| v.finite)),
            };
            if code == 0 && !good {
                let message = match outputs {
                    None => "its run did not succeed",
                    Some(_) => "an output cannot be written",
                };
                let message = format!("task {command} ended with exit status 0, and {message}");
                self.tally.fail(K10, command, place, message);
            }
        }
        let ok = self.folder.result.as_ref().filter(|r| r.ok);
        let message = match (ok, code) {
            (Some(file), _) if file.command != command => format!(
                "task {command} is over, and result.json says ok and belongs to task {}",
                file.command
            ),
            (Some(file), _) if !holds(&file.outputs, self.now.outputs.as_deref()) => {
                let outputs: Vec<String> = file
                    .outputs
                    .iter()
                    .map(|o| o.as_ref().map_or("null".into(), Value::to_string))
                    .collect();
                format!(
                    "result.json of task {command} says ok and holds {}, and the run returned {}",
                    joined(&outputs),
                    joined(self.now.outputs.as_deref().unwrap_or(&[]))
                )
            }
            (None, Some(0)) => {
                format!("task {command} ended with exit status 0, and result.json does not say ok")
            }
            (Some(_), Some(code)) if code != 0 => {
                format!("task {command} ended with exit status {code}, and result.json says ok")
            }
            _ if self.folder.report.is_some_and(|of| of != command)
                && !self.comes_before_the_report_is_cleared(killed) =>
            {
                format!("task {command} is over, and an earlier task's report.txt is still there")
            }
            _ => return,
        };
        self.tally.fail(K8, command, place, message);
    }

    /// Whether a task was killed so early that an older report may still be there.
    fn comes_before_the_report_is_cleared(&self, killed: Option<Step>) -> bool {
        let steps = Step::of(self.version);
        let place = |step| steps.iter().position(|s| *s == step);
        match (killed.and_then(place), place(Step::ClearReport)) {
            (Some(killed), Some(cleared)) => killed <= cleared,
            // It is not killed, or this version removes nothing.
            (killed, _) => killed.is_some(),
        }
    }
}

/// Whether the file has every output that the run returned.
fn holds(file: &[Option<Value>], run: Option<&[Value]>) -> bool {
    let run = run.unwrap_or(&[]);
    file.len() == run.len() && file.iter().zip(run).all(|(f, r)| f.as_ref() == Some(r))
}

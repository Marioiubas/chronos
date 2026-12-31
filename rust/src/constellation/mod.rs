//! A model of Constellation's executor and of the task that writes its results (ADR-0075, K1), read from
//! `executor*.rs`, `memory_plan.rs`, `residual.rs`, `runtime.rs` and the ComputeMesh adapter's `task.rs` at two
//! commits. It is modeled behavior: a reading of the source, not Constellation's code, and a run of it is a simulated
//! result, never a measurement of a real system or of a real device.
//!
//! The parts are one host and up to three devices, each with its own memory and a queue. The host runs one command after
//! the other. **A tick is one step, and a step is one call to a device or one use of a file.** A device finishes its
//! work at any moment between the call that submits it and the end of the wait for it. Within a run nothing else can
//! come between two steps, except a fault, and a fault names the call it strikes ([`scenario::Fault`]). So the host works
//! a command out at once and tells it step by step.
//!
//! **The arithmetic is not modeled.** The value of a tensor is the list of what it was made from ([`Value`]). Two
//! results are the same if the lists are.

pub mod check;
pub mod device;
pub mod executor;
pub mod graph;
pub mod outcome;
pub mod program;
pub mod scenario;
pub mod task;

#[cfg(test)]
mod control_tests;
#[cfg(test)]
mod tests;

use crate::network::{MessageBody, Protocol};
use std::collections::BTreeSet;
use std::fmt;

/// Which commit of Constellation a scenario asks for. They differ in the repairs alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    /// `0a79ab6`, where the trials of ADR-0075 found the faults.
    Found,
    /// `f38e3d1`, with the repairs of T1 to T6.
    Repaired,
}

impl Version {
    pub const ALL: [Version; 2] = [Version::Found, Version::Repaired];

    /// The name a scenario gives as its `model`.
    pub fn model(self) -> &'static str {
        match self {
            Version::Found => "constellation-exec-0a79ab6",
            Version::Repaired => "constellation-exec-f38e3d1",
        }
    }

    pub fn source(self) -> &'static str {
        match self {
            Version::Found => {
                "constellation@0a79ab6d9687f99741bb6ffa5a01f73dfde3a4a3 (runtime-rust on 2026-12-25, not released)"
            }
            Version::Repaired => {
                "constellation@f38e3d111df76e4ca9e20c4e5602845df4f098de (fix-fault-and-result-reporting on 2026-12-31, not released)"
            }
        }
    }

    pub fn named(model: &str) -> Option<Version> {
        Version::ALL.into_iter().find(|v| v.model() == model)
    }

    pub fn repaired(self) -> bool {
        self == Version::Repaired
    }
}

/// A device: `d0`, `d1`, `d2`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Device(pub u32);

/// A piece of a device's memory. A number is never given twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Buffer(pub u64);

/// A submitted calculation. A number is never given twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ticket(pub u64);

impl fmt::Display for Device {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "d{}", self.0)
    }
}

impl fmt::Display for Buffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "b{}", self.0)
    }
}

impl fmt::Display for Ticket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "t{}", self.0)
    }
}

/// `d0+d1`, or `none`.
pub(crate) fn joined<T: fmt::Display>(items: &[T]) -> String {
    match items {
        [] => "none".into(),
        _ => {
            let words: Vec<String> = items.iter().map(T::to_string).collect();
            words.join("+")
        }
    }
}

/// What a tensor holds: every tensor that went into it, each with what it was made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Value {
    name: String,
    made_from: BTreeSet<String>,
    /// Whether every number in it is finite. A rule of this model alone: what is made from an infinite one is infinite too.
    pub finite: bool,
}

impl Value {
    /// An input of the graph.
    pub fn given(name: &str) -> Value {
        Value {
            name: name.into(),
            made_from: BTreeSet::from([name.to_string()]),
            finite: true,
        }
    }

    /// What nobody wrote, or what a call that failed left behind.
    pub fn garbage() -> Value {
        Value::given("?")
    }

    /// What an operation makes of its inputs.
    pub fn made(name: &str, inputs: &[Value], finite: bool) -> Value {
        let names: Vec<&str> = inputs.iter().map(|i| i.name.as_str()).collect();
        let mut made_from: BTreeSet<String> = inputs
            .iter()
            .flat_map(|i| i.made_from.iter().cloned())
            .collect();
        made_from.insert(format!("{name}<{}", names.join("&")));
        Value {
            name: name.into(),
            made_from,
            finite: finite && inputs.iter().all(|i| i.finite),
        }
    }
}

/// `c(a b c<a&b)`, with a `!` behind it if it is not finite.
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let parts: Vec<&str> = self.made_from.iter().map(String::as_str).collect();
        let mark = if self.finite { "" } else { "!" };
        write!(f, "{}({}){mark}", self.name, parts.join(" "))
    }
}

/// How a device fails a call or a calculation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Trouble {
    OutOfMemory,
    DeviceError,
    Timeout,
}

impl Trouble {
    pub const ALL: [Trouble; 3] = [Trouble::OutOfMemory, Trouble::DeviceError, Trouble::Timeout];

    pub fn word(self) -> &'static str {
        match self {
            Trouble::OutOfMemory => "out-of-memory",
            Trouble::DeviceError => "device-error",
            Trouble::Timeout => "timeout",
        }
    }
}

/// A call to a device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    /// No buffer if the device refused.
    Reserve {
        buffer: Option<Buffer>,
    },
    CopyIn {
        buffer: Buffer,
        tensor: String,
    },
    /// No ticket if the device refused.
    Submit {
        ticket: Option<Ticket>,
        makes: String,
        inputs: Vec<Buffer>,
        output: Buffer,
    },
    Wait {
        ticket: Ticket,
    },
    CopyOut {
        buffer: Buffer,
        tensor: String,
    },
    Free {
        buffer: Buffer,
    },
    /// The host gives up on a calculation. The device does nothing about it.
    Abandon {
        ticket: Ticket,
    },
}

impl fmt::Display for Call {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fn or_none<T: fmt::Display>(item: &Option<T>) -> String {
            item.as_ref().map_or("none".into(), T::to_string)
        }
        match self {
            Call::Reserve { buffer } => write!(f, "reserve, buffer={}", or_none(buffer)),
            Call::CopyIn { buffer, tensor } => {
                write!(f, "copy-in, buffer={buffer}, tensor={tensor}")
            }
            Call::Submit {
                ticket,
                makes,
                inputs,
                output,
            } => write!(
                f,
                "submit, ticket={}, makes={makes}, inputs={}, output={output}",
                or_none(ticket),
                joined(inputs)
            ),
            Call::Wait { ticket } => write!(f, "wait, ticket={ticket}"),
            Call::CopyOut { buffer, tensor } => {
                write!(f, "copy-out, buffer={buffer}, tensor={tensor}")
            }
            Call::Free { buffer } => write!(f, "free, buffer={buffer}"),
            Call::Abandon { ticket } => write!(f, "abandon, ticket={ticket}"),
        }
    }
}

/// What a device answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Ok,
    /// The call itself failed. After a wait, the calculation is still in the queue.
    Refused(Trouble),
    /// The wait found the calculation finished, and it had failed.
    Failed(Trouble),
}

impl fmt::Display for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Answer::Ok => write!(f, "ok"),
            Answer::Refused(trouble) => write!(f, "refused:{}", trouble.word()),
            Answer::Failed(trouble) => write!(f, "failed:{}", trouble.word()),
        }
    }
}

/// A line of a run's report about one device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaultEvent {
    pub device: Device,
    pub trouble: Trouble,
    /// The device was put in quarantine. Otherwise it is only not used in the rest of the run.
    pub sticky: bool,
    /// The operations that were planned again after it.
    pub again: Vec<String>,
}

/// `d0:device-error:quarantined:c&d`.
impl fmt::Display for FaultEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sticky = match self.sticky {
            true => "quarantined",
            false => "excluded",
        };
        let again = match self.again.is_empty() {
            true => "none".into(),
            false => self.again.join("&"),
        };
        write!(
            f,
            "{}:{}:{sticky}:{again}",
            self.device,
            self.trouble.word()
        )
    }
}

/// Why a run failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// More recoveries were needed than are allowed; the error that needed the last one.
    TooManyRecoveries(Trouble),
    /// No device is left, or none was there to begin with.
    NoDevice(Option<Trouble>),
}

impl fmt::Display for Cause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Cause::TooManyRecoveries(trouble) => {
                write!(f, "too-many-recoveries:{}", trouble.word())
            }
            Cause::NoDevice(None) => write!(f, "no-device"),
            Cause::NoDevice(Some(trouble)) => write!(f, "no-device:{}", trouble.word()),
        }
    }
}

/// What a run gives back: its outputs and its report, or only why it failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ending {
    Ran {
        outputs: Vec<Value>,
        report: Vec<FaultEvent>,
    },
    Failed(Cause),
}

impl fmt::Display for Ending {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ending::Ran { outputs, report } => {
                write!(
                    f,
                    "ok, outputs={}, report={}",
                    joined(outputs),
                    joined(report)
                )
            }
            Ending::Failed(cause) => write!(f, "failed:{cause}"),
        }
    }
}

/// What the host is told to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Run the graph on these devices, as far as they are not in quarantine.
    Run { devices: Vec<Device> },
    /// Take a device out of quarantine.
    Restore { device: Device },
    /// A process of its own that runs the graph and writes `result.json` and `report.txt`.
    Task {
        devices: Vec<Device>,
        /// Whether the runtime and the inputs are there. Without them the task fails before its run.
        ready: bool,
    },
}

impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Command::Run { devices } => write!(f, "run on {}", joined(devices)),
            Command::Restore { device } => write!(f, "restore {device}"),
            Command::Task { devices, ready } => {
                let ready = if *ready { "" } else { " without its inputs" };
                write!(f, "task on {}{ready}", joined(devices))
            }
        }
    }
}

/// A command with its number in the workload, from 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    pub command: u64,
    pub line: Command,
    /// Its tick in the scenario. The faults of that tick or before count calls from this command on.
    pub at: i64,
}

impl fmt::Display for Order {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Order[command={}, line={}]", self.command, self.line)
    }
}

impl MessageBody for Order {}

/// The two files of a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum File {
    Result,
    Report,
}

impl File {
    pub const ALL: [File; 2] = [File::Result, File::Report];

    pub fn word(self) -> &'static str {
        match self {
            File::Result => "result",
            File::Report => "report",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            File::Result => "result.json",
            File::Report => "report.txt",
        }
    }
}

/// What `result.json` says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Content {
    pub command: u64,
    pub ok: bool,
    /// `None` for an output that is written as `null`, because JSON has no infinite number.
    pub outputs: Vec<Option<Value>>,
}

/// `2:ok:c(a b c<a&b)`.
impl fmt::Display for Content {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ok = if self.ok { "ok" } else { "failed" };
        let outputs: Vec<String> = self
            .outputs
            .iter()
            .map(|o| o.as_ref().map_or("null".into(), Value::to_string))
            .collect();
        write!(f, "{}:{ok}:{}", self.command, joined(&outputs))
    }
}

/// What the trace tells of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    Started {
        command: u64,
        line: Command,
    },
    /// Each operation with its device; `recovery` is 0 for the plan the run began with.
    Planned {
        recovery: i64,
        places: Vec<(String, Device)>,
    },
    /// A fault of the scenario strikes for the first time. Its number is its place in the file, from 1.
    Struck {
        fault: usize,
    },
    Called {
        device: Device,
        call: Call,
        answer: Answer,
    },
    /// The device is done with a calculation. The host does not know before it waits.
    Finished {
        device: Device,
        ticket: Ticket,
        failed: Option<Trouble>,
    },
    RunEnded {
        command: u64,
        ending: Ending,
        quarantined: Vec<Device>,
    },
    Restored {
        command: u64,
        device: Device,
        failed: Option<Trouble>,
        quarantined: Vec<Device>,
    },
    /// A task removed the file of an earlier one, if there was one.
    Cleared {
        file: File,
    },
    /// A task read its inputs and built its runtime, or could not.
    Prepared {
        ready: bool,
    },
    /// The temporary file was written; not whole if the disk was full.
    Wrote {
        file: File,
        whole: bool,
    },
    /// The temporary file was removed after a write that failed.
    Discarded {
        file: File,
    },
    /// The temporary file has its final name. Of the report only that it is there is modeled.
    Renamed {
        file: File,
        content: Option<Content>,
    },
    Exited {
        command: u64,
        code: i64,
    },
    Killed {
        command: u64,
        before: task::Step,
    },
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let trouble = |t: &Option<Trouble>| t.map_or("none", Trouble::word);
        match self {
            Note::Started { command, line } => write!(f, "Started[command={command}, line={line}]"),
            Note::Planned { recovery, places } => {
                let places: Vec<String> =
                    places.iter().map(|(op, d)| format!("{op}@{d}")).collect();
                write!(
                    f,
                    "Planned[recovery={recovery}, places={}]",
                    joined(&places)
                )
            }
            Note::Struck { fault } => write!(f, "Struck[fault={fault}]"),
            Note::Called {
                device,
                call,
                answer,
            } => write!(f, "Called[device={device}, call={call}, answer={answer}]"),
            Note::Finished {
                device,
                ticket,
                failed,
            } => write!(
                f,
                "Finished[device={device}, ticket={ticket}, failed={}]",
                trouble(failed)
            ),
            Note::RunEnded {
                command,
                ending,
                quarantined,
            } => write!(
                f,
                "RunEnded[command={command}, ending={ending}, quarantined={}]",
                joined(quarantined)
            ),
            Note::Restored {
                command,
                device,
                failed,
                quarantined,
            } => write!(
                f,
                "Restored[command={command}, device={device}, failed={}, quarantined={}]",
                trouble(failed),
                joined(quarantined)
            ),
            Note::Cleared { file } => write!(f, "Cleared[file={}]", file.name()),
            Note::Prepared { ready } => write!(f, "Prepared[ready={ready}]"),
            Note::Wrote { file, whole } => {
                write!(f, "Wrote[file={}.tmp, whole={whole}]", file.word())
            }
            Note::Discarded { file } => write!(f, "Discarded[file={}.tmp]", file.word()),
            Note::Renamed { file, content } => {
                write!(f, "Renamed[file={}", file.name())?;
                match content {
                    Some(content) => write!(f, ", content={content}]"),
                    None => write!(f, "]"),
                }
            }
            Note::Exited { command, code } => write!(f, "Exited[command={command}, code={code}]"),
            Note::Killed { command, before } => {
                write!(f, "Killed[command={command}, before={}]", before.word())
            }
        }
    }
}

/// The model's messages and notes on the Chronos network.
#[derive(Debug)]
pub struct Execution;

impl Protocol for Execution {
    type Body = Order;
    type Note = Note;
}

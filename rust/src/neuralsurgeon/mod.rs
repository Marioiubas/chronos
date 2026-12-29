//! A model of NeuralSurgeon's run records (ADR-0073, N1), read from `store.py`, `recorder.py`, `analysis.py`,
//! `tune/registry.py` and `tune/adapters.py` at four commits of its `main`. It is modeled behavior: a reading of the
//! source, not NeuralSurgeon's code, and a run of it is a simulated result, never a measurement of a real system.
//!
//! The parts are one disk and up to four programs on one host. A program runs commands one after the other, each in a
//! process of its own; one that trains has a second thread, which writes the recorded numbers. **A tick is one step,
//! and a step is one thing that a kill or another process can come before** ([`Step`]): a file is opened, then
//! written, then renamed. Ticks say in which order things happen and never how long they take.
//!
//! **The mathematics of training is not modeled.** A model's weights are the list of what went into them: for each
//! step its data, its learning rate and its random numbers ([`Trained`]). Two trainings are the same if the lists are.

pub mod check;
pub mod disk;
pub mod outcome;
pub mod program;
mod rebuilt;
pub mod scenario;

#[cfg(test)]
mod control_tests;
#[cfg(test)]
mod tests;

use crate::network::{MessageBody, Protocol};
use std::fmt;
use std::rc::Rc;

/// Which commit of NeuralSurgeon a scenario asks for. They differ in the repairs alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    /// `6f4e202`, where the trials of ADR-0073 found the faults.
    Found,
    /// `de4f368`, the merge of the repairs of T1 and T3 to T6.
    Repaired,
    /// `1c74c4f`, where a run that ends early (T13) or while someone analyzes it (T14, T15) is repaired too.
    Settled,
    /// `afa2700`, where a run keeps its heartbeat until it has ended (T17), a late error is told of from the first
    /// iteration on (T18), and the command `analyze` looks whether the run ended meanwhile (T19). What it prints is not
    /// modeled.
    Kept,
}

impl Version {
    pub const ALL: [Version; 4] = [
        Version::Found,
        Version::Repaired,
        Version::Settled,
        Version::Kept,
    ];

    /// The model's name in a `chronos-scenario/1` file.
    pub fn model(self) -> &'static str {
        match self {
            Version::Found => "neuralsurgeon-run-6f4e202",
            Version::Repaired => "neuralsurgeon-run-de4f368",
            Version::Settled => "neuralsurgeon-run-1c74c4f",
            Version::Kept => "neuralsurgeon-run-afa2700",
        }
    }

    /// The source it was read from: a campaign research pin, never an acceptance pin. The repository uses SHA-256
    /// object names.
    pub fn source(self) -> &'static str {
        match self {
            Version::Found => "neuralsurgeon@6f4e202382d7b98fb6249fb90953b52b5bff42d5471436ad369a3bf9d4aab941 (main on 2026-12-20, not released)",
            Version::Repaired => "neuralsurgeon@de4f3687d6dcc5035ac9fdf4fbbe1f4e749a066bc4fac85b3dbc1972eff77eb4 (main on 2026-12-27, not released)",
            Version::Settled => "neuralsurgeon@1c74c4f7d6024c1297a49c81cb1db77612b20c1a022ec23918d7931c6322f0af (main on 2026-12-28, not released)",
            Version::Kept => "neuralsurgeon@afa2700607fc973e22392ae176049125bf2dc26c5e097710320e804e12c0b590 (main on 2026-12-28, not released)",
        }
    }

    pub fn named(model: &str) -> Option<Version> {
        Version::ALL.into_iter().find(|v| v.model() == model)
    }

    /// Whether the first repairs are in it.
    pub fn repaired(self) -> bool {
        self != Version::Found
    }

    /// Whether the repairs of how a run ends are in it.
    pub fn settled(self) -> bool {
        matches!(self, Version::Settled | Version::Kept)
    }

    /// Whether the repairs of T17 and T18 are in it.
    pub fn kept(self) -> bool {
        self == Version::Kept
    }
}

/// How the learning rate changes after each step, in the three ways that PyTorch's schedulers do it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheduler {
    None,
    /// From the rate the optimizer has now, at every step (`CosineAnnealingLR`).
    Cosine,
    /// From the rate the optimizer has now, at every so many steps (`StepLR`).
    Step {
        every: i64,
    },
    /// From the number of steps alone (`LambdaLR`, as in a warm-up).
    Lambda,
}

impl Scheduler {
    pub fn word(self) -> &'static str {
        match self {
            Scheduler::None => "none",
            Scheduler::Cosine => "cosine",
            Scheduler::Step { .. } => "step",
            Scheduler::Lambda => "lambda",
        }
    }

    /// The rate in the optimizer after the `count`-th call of `scheduler.step()`.
    fn next(self, rate: &Rate, count: i64) -> Rate {
        match (self, rate) {
            (Scheduler::Cosine, Rate::Changed(by)) => {
                Rate::Changed(by.iter().copied().chain([count]).collect())
            }
            (Scheduler::Step { every }, Rate::Changed(by)) if count % every == 0 => {
                Rate::Changed(by.iter().copied().chain([count]).collect())
            }
            (Scheduler::Lambda, _) => Rate::At(count),
            _ => rate.clone(),
        }
    }

    /// The rate in the optimizer before the first step.
    fn first(self) -> Rate {
        match self {
            Scheduler::Lambda => Rate::At(0),
            _ => Rate::Changed(Vec::new()),
        }
    }
}

/// A learning rate, as what it was made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rate {
    /// The first rate, changed by the scheduler's calls with these numbers.
    Changed(Vec<i64>),
    /// Computed for this number of calls.
    At(i64),
}

impl fmt::Display for Rate {
    /// `first`, `first*1-6,8`, or `at(7)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let by = match self {
            Rate::At(count) => return write!(f, "at({count})"),
            Rate::Changed(by) if by.is_empty() => return write!(f, "first"),
            Rate::Changed(by) => by,
        };
        write!(f, "first*{}", ranges(by))
    }
}

/// `1-6,8`, for numbers in order.
pub(crate) fn ranges(numbers: &[i64]) -> String {
    let mut out: Vec<(i64, i64)> = Vec::new();
    for &n in numbers {
        match out.last_mut() {
            Some((_, last)) if *last + 1 == n => *last = n,
            _ => out.push((n, n)),
        }
    }
    let part = |(a, b): &(i64, i64)| match a == b {
        true => a.to_string(),
        false => format!("{a}-{b}"),
    };
    out.iter().map(part).collect::<Vec<_>>().join(",")
}

/// What went into one step of the optimizer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trained {
    /// The step whose batch it used. The loop takes the batch of the step it is at.
    pub data: i64,
    pub rate: Rate,
    /// How many steps had drawn random numbers before it.
    pub random: i64,
}

/// Everything the next step depends on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Training {
    pub weights: Vec<Trained>,
    /// The learning rate in the optimizer.
    pub rate: Rate,
    /// The scheduler's own state: how often it was called.
    pub calls: i64,
    pub random: i64,
}

/// What every training of a scenario has in common.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub version: Version,
    pub steps: i64,
    pub scheduler: Scheduler,
    /// 0 for no snapshots.
    pub snapshot_every: i64,
    pub keep_snapshots: i64,
    pub flush_every: i64,
    /// How many batches may wait for the writing thread, for `max_pending_bytes` in the source.
    pub queue: i64,
    /// A step whose recorded numbers show a fault, which a detector finds if it sees them.
    pub bad_step: Option<i64>,
}

/// What ends a training loop before its last step. Each but the last comes after `optimizer.step()` and before the
/// loop's `scheduler.step()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// `neuralsurgeon surgery RUN stop`: a snapshot, and then the block is left.
    Stop,
    /// `inspect(max_steps=)`.
    MaxSteps,
    /// An exception in the user's own code, or Ctrl-C.
    Error,
    /// `break`: for NeuralSurgeon this is a normal end.
    Break,
    /// An exception after another forward pass, in training mode and with gradients. NeuralSurgeon takes it for one of the next iteration.
    LateError,
    /// Ctrl-C within `scheduler.step()`: it has counted the call and not yet set the rate.
    Interrupt,
}

impl Cause {
    pub const ALL: [Cause; 6] = [
        Cause::Stop,
        Cause::MaxSteps,
        Cause::Error,
        Cause::Break,
        Cause::LateError,
        Cause::Interrupt,
    ];

    /// Whether a commit since `1c74c4f` can tell that the loop was cut short.
    pub fn is_seen(self) -> bool {
        matches!(self, Cause::Stop | Cause::MaxSteps | Cause::Error)
    }

    pub fn word(self) -> &'static str {
        match self {
            Cause::Stop => "stop",
            Cause::MaxSteps => "max-steps",
            Cause::Error => "error",
            Cause::Break => "break",
            Cause::LateError => "late-error",
            Cause::Interrupt => "interrupt",
        }
    }
}

/// The step after which a training loop is left, if it does that step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct End {
    pub after: i64,
    pub by: Cause,
}

/// One command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// A training loop within `inspect(run=, state={"scheduler": ...})`.
    Train { run: String, end: Option<End> },
    /// `load_snapshot(step, model=, optimizers=, state=)` and then the rest of the training, recorded as a run of
    /// its own.
    Resume {
        from: String,
        step: Option<i64>,
        run: String,
        end: Option<End>,
    },
    /// `neuralsurgeon analyze RUN`, on a run that may still be going on. Since `afa2700` the command analyzes once more if
    /// the run ended meanwhile.
    Analyze { run: String },
    /// `tune.adapters.adapter_hash`, which remembers the digests of the files.
    Hash { adapter: String },
    /// `tune.adapters.register`.
    Register {
        adapter: String,
        name: Option<String>,
    },
    /// IntelligenceOS reads a run and judges it (`src/adapters/neuralsurgeon.rs` there, at `1f15753`).
    Judge { run: String },
}

impl Command {
    /// Whether it trains, and so has a run of its own.
    pub fn run(&self) -> Option<&str> {
        match self {
            Command::Train { run, .. } | Command::Resume { run, .. } => Some(run),
            _ => None,
        }
    }

    pub fn end(&self) -> Option<End> {
        match self {
            Command::Train { end, .. } | Command::Resume { end, .. } => *end,
            _ => None,
        }
    }
}

impl fmt::Display for End {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, " until {} by {}", self.after, self.by.word())
    }
}

impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Command::Train { run, end } => {
                write!(f, "train {run}")?;
                end.map_or(Ok(()), |end| end.fmt(f))
            }
            Command::Analyze { run } => write!(f, "analyze {run}"),
            Command::Resume {
                from,
                step,
                run,
                end,
            } => {
                write!(f, "resume {from}")?;
                if let Some(step) = step {
                    write!(f, " at {step}")?;
                }
                write!(f, " as {run}")?;
                end.map_or(Ok(()), |end| end.fmt(f))
            }
            Command::Hash { adapter } => write!(f, "hash {adapter}"),
            Command::Register { adapter, name } => {
                write!(f, "register {adapter}")?;
                name.as_ref().map_or(Ok(()), |name| write!(f, " as {name}"))
            }
            Command::Judge { run } => write!(f, "judge {run}"),
        }
    }
}

/// A file that is written under a temporary name and then renamed. `tensors.json`, the histograms and the black box
/// are left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum File {
    /// `stats/part-N.parquet`
    Stats,
    /// `scalars/part-N.parquet`
    Scalars,
    /// `meta.json` of a run that goes on.
    Meta,
    /// `meta.json` with the status the run ends with.
    FinalMeta,
    /// `snapshots/step-N.pt`
    Snapshot,
    /// `snapshots/state-N.pt`
    State,
    Findings,
    /// `cache/filehash.json`, the digests of files seen before.
    Cache,
    /// `registry/adapters/ID.json`
    Record,
    /// `tensors.json`. Only the models since `1c74c4f` have it: what follows it depends on whether it finds room.
    Tensors,
}

impl File {
    /// Those that each version has.
    pub const ALL: [File; 9] = [
        File::Stats,
        File::Scalars,
        File::Meta,
        File::FinalMeta,
        File::Snapshot,
        File::State,
        File::Findings,
        File::Cache,
        File::Record,
    ];

    pub fn word(self) -> &'static str {
        match self {
            File::Stats => "stats",
            File::Scalars => "scalars",
            File::Meta => "meta",
            File::FinalMeta => "final-meta",
            File::Snapshot => "snapshot",
            File::State => "state",
            File::Findings => "findings",
            File::Cache => "cache",
            File::Record => "record",
            File::Tensors => "tensors",
        }
    }
}

/// One thing that a process does. Each has a number, which a fault may name: the training step for what the loop does,
/// the snapshot's step for its files, the part for the recorded numbers, the steps that `meta.json` counts,
/// and otherwise 1. Where a number means something else, it is explained there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Looks for a name that no directory has.
    PickName,
    /// Makes the directory, or uses the one that is there.
    MakeDir,
    /// Makes a directory that was not there; its name is the first that is free.
    ClaimDir,
    /// `load_snapshot` lists the snapshots and chooses one.
    ListSnapshots,
    LoadSnapshot,
    LoadState,
    OptimizerStep,
    SchedulerStep,
    /// The rows since the last batch go to the writing thread, or are dropped if too many wait.
    QueueBatch,
    /// The temporary file is made, or emptied if it is there.
    Open(File),
    Write(File),
    Rename(File),
    /// An old snapshot, beyond `keep_snapshots`.
    RemoveSnapshot,
    RemoveState,
    /// A line in `events.jsonl`.
    AppendEvent,
    /// The loop has ended and waits for the writing thread.
    Join,
    /// The last try for events that found no room.
    CloseEvents,
    /// A run that is about to end says once more that it goes on: its last heartbeat may be old.
    Heartbeat,
    /// The heartbeat of a run that is about to end is taken away, or that of one that has ended.
    RemoveHeartbeat,
    /// Findings that may be about a part of the run are removed. Numbers 1 and 2 are the end of the run, before and
    /// after its last `meta.json`; 3 is an analysis that the end of the run overtook.
    RemoveFindings,
    /// The detectors read the run. Number 2 is an analysis that starts again. Since `afa2700` the command
    /// `neuralsurgeon analyze` may start another one, with the number after that.
    Analyze,
    /// An analysis of a run that was going on looks whether it still is: 1 whether it has a heartbeat, 2 before the
    /// findings are saved, 3 after. Since `afa2700` the command `neuralsurgeon analyze` looks too: 4 before the analysis,
    /// and 5 after it if the run was going on. If it is not any more, the command analyzes it once more.
    ReadStatus,
    /// Number 1 is the first look, 2 the one just before the file is written anew.
    ReadCache,
    /// Number 1 is for the digests, 2 for the registration.
    Lock,
    Unlock,
    /// Is the adapter registered? Number 1 is the first look, 2 the one just before the record is written.
    ReadRecord,
    /// What a killed process left of its copy is removed.
    ClearCopy,
    MakeCopy,
    FillCopy,
    /// The files under the final name are removed, if there are any.
    RemoveFiles,
    RenameCopy,
    /// The highest version of the name.
    ReadVersions,
    ReadMeta,
    ReadFindings,
    /// The process ends.
    Exit,
}

impl Step {
    /// The steps of a commit.
    pub fn of(version: Version) -> Vec<Step> {
        let mut steps = match version {
            Version::Found => vec![Step::PickName, Step::MakeDir],
            _ => vec![Step::ClaimDir, Step::CloseEvents, Step::Lock, Step::Unlock],
        };
        if version.settled() {
            steps.extend([
                Step::RemoveHeartbeat,
                Step::RemoveFindings,
                Step::ReadStatus,
            ]);
        }
        if version.kept() {
            steps.push(Step::Heartbeat);
        }
        steps.extend([
            Step::ListSnapshots,
            Step::LoadSnapshot,
            Step::LoadState,
            Step::OptimizerStep,
            Step::SchedulerStep,
            Step::QueueBatch,
        ]);
        for file in File::ALL {
            steps.extend([Step::Open(file), Step::Write(file), Step::Rename(file)]);
        }
        if version.settled() {
            let file = File::Tensors;
            steps.extend([Step::Open(file), Step::Write(file), Step::Rename(file)]);
        }
        steps.extend([
            Step::RemoveSnapshot,
            Step::RemoveState,
            Step::AppendEvent,
            Step::Join,
            Step::Analyze,
            Step::ReadCache,
            Step::ReadRecord,
            Step::ClearCopy,
            Step::MakeCopy,
            Step::FillCopy,
            Step::RemoveFiles,
            Step::RenameCopy,
            Step::ReadVersions,
            Step::ReadMeta,
            Step::ReadFindings,
            Step::Exit,
        ]);
        steps
    }

    pub fn word(self) -> String {
        let word = match self {
            Step::Open(file) => return format!("open-{}", file.word()),
            Step::Write(file) => return format!("write-{}", file.word()),
            Step::Rename(file) => return format!("rename-{}", file.word()),
            Step::PickName => "pick-name",
            Step::MakeDir => "make-dir",
            Step::ClaimDir => "claim-dir",
            Step::ListSnapshots => "list-snapshots",
            Step::LoadSnapshot => "load-snapshot",
            Step::LoadState => "load-state",
            Step::OptimizerStep => "optimizer-step",
            Step::SchedulerStep => "scheduler-step",
            Step::QueueBatch => "queue-batch",
            Step::RemoveSnapshot => "remove-snapshot",
            Step::RemoveState => "remove-state",
            Step::AppendEvent => "append-event",
            Step::Join => "join",
            Step::CloseEvents => "close-events",
            Step::Heartbeat => "heartbeat",
            Step::RemoveHeartbeat => "remove-heartbeat",
            Step::RemoveFindings => "remove-findings",
            Step::Analyze => "analyze",
            Step::ReadStatus => "read-status",
            Step::ReadCache => "read-cache",
            Step::Lock => "lock",
            Step::Unlock => "unlock",
            Step::ReadRecord => "read-record",
            Step::ClearCopy => "clear-copy",
            Step::MakeCopy => "make-copy",
            Step::FillCopy => "fill-copy",
            Step::RemoveFiles => "remove-files",
            Step::RenameCopy => "rename-copy",
            Step::ReadVersions => "read-versions",
            Step::ReadMeta => "read-meta",
            Step::ReadFindings => "read-findings",
            Step::Exit => "exit",
        };
        word.into()
    }
}

/// A line of `events.jsonl`. Only what the rules read is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Snapshot { step: i64 },
    SnapshotFailed { step: i64 },
    DroppedRecords { first: i64, last: i64 },
}

impl Event {
    /// The step it is written at.
    pub fn step(self) -> i64 {
        match self {
            Event::Snapshot { step } | Event::SnapshotFailed { step } => step,
            Event::DroppedRecords { last, .. } => last,
        }
    }
}

impl fmt::Display for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Event::Snapshot { step } => write!(f, "snapshot {step}"),
            Event::SnapshotFailed { step } => write!(f, "snapshot-failed {step}"),
            Event::DroppedRecords { first, last } => write!(f, "dropped-records {first}-{last}"),
        }
    }
}

/// What the detectors found. Both are of severity `warning`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finding {
    /// The planted fault.
    BadStep(i64),
    LostRecords,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Finding::BadStep(step) => write!(f, "bad-step-{step}"),
            Finding::LostRecords => write!(f, "lost-records"),
        }
    }
}

/// `none`, or the findings joined by `+`.
pub(crate) fn findings_text(findings: &[Finding]) -> String {
    match findings {
        [] => "none".into(),
        some => {
            let words: Vec<String> = some.iter().map(Finding::to_string).collect();
            words.join("+")
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Running,
    Ok,
    Error,
}

impl Status {
    pub fn word(self) -> &'static str {
        match self {
            Status::Running => "running",
            Status::Ok => "ok",
            Status::Error => "error",
        }
    }
}

/// `dropped_records`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Dropped {
    pub batches: i64,
    pub steps: i64,
    pub events: i64,
}

/// `meta.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Meta {
    pub command: u64,
    pub status: Status,
    /// Counted from the run's first step on, so a resumed run has the number of the whole training.
    pub steps: i64,
    pub dropped: Dropped,
}

/// What the second file of a snapshot says of a run that ended right after an optimizer step: did the loop still have to
/// call the scheduler?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unfinished {
    /// Yes: it was called after every optimizer step before.
    Missing,
    /// The run was too short to tell.
    Unknown,
}

impl Unfinished {
    pub fn word(self) -> &'static str {
        match self {
            Unfinished::Missing => "missing",
            Unfinished::Unknown => "unknown",
        }
    }
}

/// What a whole file says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Rows {
        command: u64,
        first: i64,
        last: i64,
    },
    Meta(Meta),
    /// Model, optimizer and random numbers, from within the optimizer's step.
    Snapshot {
        command: u64,
        step: i64,
        saved: Rc<Training>,
    },
    /// The scheduler, and since the repair the optimizer's settings after it.
    State {
        command: u64,
        step: i64,
        calls: i64,
        rate: Option<Rate>,
        unfinished: Option<Unfinished>,
    },
    Findings(Vec<Finding>),
    /// The adapters whose digests are known.
    Cache(Vec<String>),
    Record(Record),
    /// The files of an adapter.
    Files {
        adapter: String,
    },
    Tensors,
}

/// A registered adapter. Its identity is the digest of its files, and here the adapter's word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub adapter: String,
    pub name: Option<String>,
    pub version: Option<i64>,
}

impl fmt::Display for Record {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let (Some(name), Some(version)) = (&self.name, self.version) {
            write!(f, "{name}@{version}=")?;
        }
        write!(f, "{}", self.adapter)
    }
}

impl fmt::Display for Content {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Content::Rows {
                command,
                first,
                last,
            } => write!(f, "rows {first}-{last} of {command}"),
            Content::Meta(meta) => write!(
                f,
                "{} {} steps of {}, dropped {}/{}/{}",
                meta.status.word(),
                meta.steps,
                meta.command,
                meta.dropped.batches,
                meta.dropped.steps,
                meta.dropped.events
            ),
            Content::Snapshot {
                command,
                step,
                saved,
            } => write!(f, "step {step} of {command}, rate {}", saved.rate),
            Content::State {
                command,
                step,
                calls,
                rate,
                unfinished,
            } => {
                write!(f, "state {step} of {command}, calls {calls}")?;
                if let Some(rate) = rate {
                    write!(f, ", rate {rate}")?;
                }
                unfinished.map_or(Ok(()), |u| write!(f, ", scheduler step {}", u.word()))
            }
            Content::Findings(findings) => write!(f, "findings {}", findings_text(findings)),
            Content::Cache(known) => write!(f, "digests of {}", known.join("+")),
            Content::Record(record) => write!(f, "{record}"),
            Content::Files { adapter } => write!(f, "files of {adapter}"),
            Content::Tensors => f.write_str("tensors"),
        }
    }
}

/// Where in a step a process is killed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Before,
    After,
}

impl When {
    pub const ALL: [When; 2] = [When::Before, When::After];

    pub fn word(self) -> &'static str {
        match self {
            When::Before => "before",
            When::After => "after",
        }
    }
}

/// Why a command ended as it did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    Done,
    /// An `OSError`: no room, or a file that another process took away.
    Failed(String),
    /// The training loop was left by an exception of its own.
    Raised,
    /// The training is done and its last `meta.json` could not be written.
    Incomplete,
    NoSnapshots,
    /// The snapshot has no scheduler state, and no older one has.
    NoState(i64),
    /// A file under its final name is cut short.
    Unreadable(String),
    Missing(String),
    Registered(Record),
    Judged(Verdict),
}

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Why::Done => write!(f, "done"),
            Why::Failed(step) => write!(f, "failed-at-{step}"),
            Why::Raised => write!(f, "raised"),
            Why::Incomplete => write!(f, "incomplete"),
            Why::NoSnapshots => write!(f, "no-snapshots"),
            Why::NoState(step) => write!(f, "no-state-for-{step}"),
            Why::Unreadable(path) => write!(f, "unreadable {path}"),
            Why::Missing(path) => write!(f, "missing {path}"),
            Why::Registered(record) => write!(f, "registered {record}"),
            Why::Judged(verdict) => write!(f, "{}", verdict.word()),
        }
    }
}

/// What IntelligenceOS makes of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Passed,
    Failed,
    Inconclusive,
}

impl Verdict {
    pub fn word(self) -> &'static str {
        match self {
            Verdict::Passed => "passed",
            Verdict::Failed => "failed",
            Verdict::Inconclusive => "inconclusive",
        }
    }

    /// `from_run_bytes`, with its default threshold `warning`.
    pub fn of(status: Status, findings: Option<&[Finding]>) -> Verdict {
        match (status, findings) {
            (Status::Error, _) => Verdict::Failed,
            (_, None) => Verdict::Inconclusive,
            (_, Some([_, ..])) => Verdict::Failed,
            (Status::Running, _) => Verdict::Inconclusive,
            (Status::Ok, _) => Verdict::Passed,
        }
    }
}

/// What the trace records: each command's start, steps and end, and the faults that struck. `command` is the
/// command's number in the workload, from 1, and stands for its process id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    Started {
        command: u64,
        line: Command,
    },
    NamePicked {
        command: u64,
        dir: String,
    },
    /// `made` is false when the directory was there already.
    DirReady {
        command: u64,
        dir: String,
        made: bool,
    },
    /// `warned`: it said that it goes back to an older snapshot.
    Listed {
        command: u64,
        run: String,
        asked: Option<i64>,
        chosen: Option<i64>,
        warned: bool,
    },
    Loaded {
        command: u64,
        path: String,
        ok: bool,
    },
    Stepped {
        command: u64,
        step: i64,
        with: Trained,
    },
    Scheduled {
        command: u64,
        calls: i64,
        rate: Rate,
    },
    Queued {
        command: u64,
        part: i64,
        first: i64,
        last: i64,
        dropped: bool,
    },
    Opened {
        command: u64,
        path: String,
    },
    Wrote {
        command: u64,
        path: String,
        content: Content,
        ok: bool,
    },
    Renamed {
        command: u64,
        from: String,
        to: String,
        ok: bool,
    },
    Removed {
        command: u64,
        path: String,
        there: bool,
    },
    Appended {
        command: u64,
        event: Event,
        ok: bool,
    },
    EventsClosed {
        command: u64,
        lost: i64,
    },
    Joined {
        command: u64,
    },
    Analyzed {
        command: u64,
        dir: String,
        findings: Vec<Finding>,
    },
    /// A resumed training said that the run before ended right after this step, and that the scheduler's step is made
    /// now, or may be missing.
    EndedEarly {
        command: u64,
        step: i64,
        left: Unfinished,
        rate: Rate,
    },
    /// A run says that it goes on (noted since `afa2700`). `ok` is false when there was no room, and the one before stays.
    /// The last one of a run is a step of its own, and its time is `taken` before that step.
    Beat {
        command: u64,
        ok: bool,
        taken: Option<i64>,
    },
    HeartbeatGone {
        command: u64,
    },
    /// `live`: whether the run has a heartbeat, where that was asked.
    StatusRead {
        command: u64,
        dir: String,
        status: Status,
        live: Option<bool>,
    },
    CacheRead {
        command: u64,
        known: bool,
    },
    LockTried {
        command: u64,
        taken: bool,
    },
    Unlocked {
        command: u64,
    },
    RecordRead {
        command: u64,
        found: bool,
    },
    CopyMade {
        command: u64,
        path: String,
        ok: bool,
    },
    CopyFilled {
        command: u64,
        path: String,
        adapter: String,
        ok: bool,
    },
    VersionsRead {
        command: u64,
        next: i64,
    },
    ReadBack {
        command: u64,
        path: String,
        there: bool,
    },
    DiskFull {
        full: bool,
    },
    Paused {
        command: u64,
        before: Step,
        number: i64,
        ticks: i64,
    },
    Killed {
        command: u64,
        when: When,
        step: Step,
        number: i64,
    },
    Exited {
        command: u64,
        code: i64,
        why: Why,
    },
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let some = |n: &Option<i64>| n.map_or("none".to_string(), |n| n.to_string());
        match self {
            Note::Started { command, line } => write!(f, "Started[command={command}, line={line}]"),
            Note::NamePicked { command, dir } => {
                write!(f, "NamePicked[command={command}, dir={dir}]")
            }
            Note::DirReady { command, dir, made } => {
                write!(f, "DirReady[command={command}, dir={dir}, made={made}]")
            }
            Note::Listed {
                command,
                run,
                asked,
                chosen,
                warned,
            } => write!(
                f,
                "Listed[command={command}, run={run}, asked={}, chosen={}, warned={warned}]",
                some(asked),
                some(chosen)
            ),
            Note::Loaded { command, path, ok } => {
                write!(f, "Loaded[command={command}, path={path}, ok={ok}]")
            }
            Note::Stepped {
                command,
                step,
                with,
            } => write!(
                f,
                "Stepped[command={command}, step={step}, data={}, rate={}, random={}]",
                with.data, with.rate, with.random
            ),
            Note::Scheduled {
                command,
                calls,
                rate,
            } => write!(
                f,
                "Scheduled[command={command}, calls={calls}, rate={rate}]"
            ),
            Note::Queued {
                command,
                part,
                first,
                last,
                dropped,
            } => write!(
                f,
                "Queued[command={command}, part={part}, rows={first}-{last}, dropped={dropped}]"
            ),
            Note::Opened { command, path } => write!(f, "Opened[command={command}, path={path}]"),
            Note::Wrote {
                command,
                path,
                content,
                ok,
            } => write!(
                f,
                "Wrote[command={command}, path={path}, content={content}, ok={ok}]"
            ),
            Note::Renamed {
                command,
                from,
                to,
                ok,
            } => write!(
                f,
                "Renamed[command={command}, from={from}, to={to}, ok={ok}]"
            ),
            Note::Removed {
                command,
                path,
                there,
            } => write!(f, "Removed[command={command}, path={path}, there={there}]"),
            Note::Appended { command, event, ok } => {
                write!(f, "Appended[command={command}, event={event}, ok={ok}]")
            }
            Note::EventsClosed { command, lost } => {
                write!(f, "EventsClosed[command={command}, lost={lost}]")
            }
            Note::Joined { command } => write!(f, "Joined[command={command}]"),
            Note::Analyzed {
                command,
                dir,
                findings,
            } => write!(
                f,
                "Analyzed[command={command}, dir={dir}, findings={}]",
                findings_text(findings)
            ),
            Note::EndedEarly {
                command,
                step,
                left,
                rate,
            } => write!(
                f,
                "EndedEarly[command={command}, step={step}, scheduler-step={}, rate={rate}]",
                left.word()
            ),
            Note::Beat { command, ok, taken } => {
                write!(f, "Beat[command={command}, ok={ok}")?;
                taken.map_or(Ok(()), |tick| write!(f, ", taken={tick}"))?;
                write!(f, "]")
            }
            Note::HeartbeatGone { command } => write!(f, "HeartbeatGone[command={command}]"),
            Note::StatusRead {
                command,
                dir,
                status,
                live,
            } => {
                let status = status.word();
                write!(
                    f,
                    "StatusRead[command={command}, dir={dir}, status={status}"
                )?;
                live.map_or(Ok(()), |live| write!(f, ", live={live}"))?;
                write!(f, "]")
            }
            Note::CacheRead { command, known } => {
                write!(f, "CacheRead[command={command}, known={known}]")
            }
            Note::LockTried { command, taken } => {
                write!(f, "LockTried[command={command}, taken={taken}]")
            }
            Note::Unlocked { command } => write!(f, "Unlocked[command={command}]"),
            Note::RecordRead { command, found } => {
                write!(f, "RecordRead[command={command}, found={found}]")
            }
            Note::CopyMade { command, path, ok } => {
                write!(f, "CopyMade[command={command}, path={path}, ok={ok}]")
            }
            Note::CopyFilled {
                command,
                path,
                adapter,
                ok,
            } => write!(
                f,
                "CopyFilled[command={command}, path={path}, adapter={adapter}, ok={ok}]"
            ),
            Note::VersionsRead { command, next } => {
                write!(f, "VersionsRead[command={command}, next={next}]")
            }
            Note::ReadBack {
                command,
                path,
                there,
            } => write!(f, "ReadBack[command={command}, path={path}, there={there}]"),
            Note::DiskFull { full } => write!(f, "DiskFull[full={full}]"),
            Note::Paused {
                command,
                before,
                number,
                ticks,
            } => write!(
                f,
                "Paused[command={command}, before={} {number}, ticks={ticks}]",
                before.word()
            ),
            Note::Killed {
                command,
                when,
                step,
                number,
            } => write!(
                f,
                "Killed[command={command}, {}={} {number}]",
                when.word(),
                step.word()
            ),
            Note::Exited { command, code, why } => {
                write!(f, "Exited[command={command}, code={code}, why={why}]")
            }
        }
    }
}

/// What reaches a program from outside. Programs send each other nothing: they meet only on the disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub command: u64,
    pub line: Command,
}

impl fmt::Display for Run {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Run[command={}, line={}]", self.command, self.line)
    }
}

impl MessageBody for Run {}

/// The model's messages and notes on the Chronos network.
#[derive(Debug)]
pub struct RunRecords;

impl Protocol for RunRecords {
    type Body = Run;
    type Note = Note;
}

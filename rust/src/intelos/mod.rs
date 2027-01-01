//! A model of the decisions that IntelligenceOS makes from its ledger (ADR-0076), read from `src/` at two commits:
//! `209ae9f`, and `f9a021b`, which repairs what the trials found ([`Version`]). It is modeled behavior: a reading of the
//! source, not IntelligenceOS's code, and a run of it is a simulated result.
//!
//! The parts are one machine with one ledger, one configuration file and one clock; programs that each run one command;
//! one control API; and one gateway with the evidence it keeps in memory. Several commands run at once. **A tick is one
//! step, and a step is one read, one check, one append or one answer** ([`Step`]); ticks say in which order things
//! happen. A refresh, an age and a clock are given in ticks too, only so that their ends have a place in that order.
//!
//! What an evaluation, a training run or another tool's check finds is an input, and so is whether a record satisfies
//! the contract for simulations. The model knows which weights and which data an evaluation was made with.

pub mod check;
pub mod ledger;
pub mod machine;
pub mod outcome;
pub mod posture;
pub mod scenario;

#[cfg(test)]
mod case_tests;
#[cfg(test)]
mod control_tests;
#[cfg(test)]
mod tests;

use crate::network::{MessageBody, Protocol};
use ledger::Record;
use std::collections::BTreeMap;
use std::fmt;

/// An enum whose values have a word in files and traces.
macro_rules! words {
    ($(#[$meta:meta])* $name:ident { $($(#[$doc:meta])* $value:ident = $word:literal,)+ }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
        pub enum $name { $($(#[$doc])* $value,)+ }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$value,)+];

            pub fn word(self) -> &'static str {
                match self { $($name::$value => $word,)+ }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.word())
            }
        }
    };
}

/// A commit of IntelligenceOS that was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    /// The default branch on 2026-12-25, where the trials found T1 to T10.
    Found,
    /// The default branch after their repair (its pull request 21).
    Repaired,
    /// Model revision 2 of each: the same commit, with the time of a record corrected ([`Version::dates_as_read`]).
    FoundM2,
    RepairedM2,
    /// Model revision 3 of each: what the review of the campaign's first predictions found ([`Version::reviewed`]).
    FoundM3,
    RepairedM3,
    /// Model revision 4 of each: what the campaign's one unmet prediction showed ([`Version::answers_apart`]).
    FoundM4,
    RepairedM4,
}

impl Version {
    pub const ALL: [Version; 8] = [
        Version::Found,
        Version::Repaired,
        Version::FoundM2,
        Version::RepairedM2,
        Version::FoundM3,
        Version::RepairedM3,
        Version::FoundM4,
        Version::RepairedM4,
    ];

    /// Its name in a `chronos-scenario/1` file.
    pub fn model(self) -> &'static str {
        match self {
            Version::Found => "intelos-control-209ae9f",
            Version::Repaired => "intelos-control-f9a021b",
            Version::FoundM2 => "intelos-control-209ae9f+m2",
            Version::RepairedM2 => "intelos-control-f9a021b+m2",
            Version::FoundM3 => "intelos-control-209ae9f+m3",
            Version::RepairedM3 => "intelos-control-f9a021b+m3",
            Version::FoundM4 => "intelos-control-209ae9f+m4",
            Version::RepairedM4 => "intelos-control-f9a021b+m4",
        }
    }

    /// The source it was read from: a campaign research pin, never an acceptance pin.
    pub fn source(self) -> &'static str {
        match self {
            Version::Found | Version::FoundM2 | Version::FoundM3 | Version::FoundM4 => {
                "intelligenceos@209ae9fa5ff3c442b82ed1c0ed72d6d4bc505f85d23f33e1a994f5f63a733af0 (default branch, not tagged)"
            }
            Version::Repaired | Version::RepairedM2 | Version::RepairedM3 | Version::RepairedM4 => {
                "intelligenceos@f9a021bb3a5efcef585e1a9a177a56fe3512d435c8e86ddb14c83637aa9f9498 (default branch, not tagged)"
            }
        }
    }

    pub fn named(name: &str) -> Option<Version> {
        Version::ALL.into_iter().find(|v| v.model() == name)
    }

    pub fn repaired(self) -> bool {
        matches!(
            self,
            Version::Repaired | Version::RepairedM2 | Version::RepairedM3 | Version::RepairedM4
        )
    }

    /// The time of a record as the source has it (EXP-0115). A program takes it before it waits for its turn to write,
    /// and keeps whole seconds. And an age that reaches its limit is over it, because time goes on within a tick. The
    /// first models take the tick of the write: an error, kept because predictions name them.
    pub fn dates_as_read(self) -> bool {
        matches!(self, Version::FoundM2 | Version::RepairedM2) || self.reviewed()
    }

    /// What the first models have otherwise than the source, and an independent review found by comparing them with real
    /// runs (EXP-0117):
    ///
    /// - Requests that wait for the control API are served in the order in which they came.
    /// - The evaluations are fetched from the ledger once more where the bound inputs are looked at.
    /// - Where the ledger cannot be read, a command that only asks whether it may refuses, and does not fail.
    /// - NeuralSurgeon's own record of a training run is in the ledger, right before the one that counts.
    /// - A deployment that a rollback names is looked up when the rollback is started.
    pub fn reviewed(self) -> bool {
        matches!(self, Version::FoundM3 | Version::RepairedM3) || self.answers_apart()
    }

    /// The control API makes one change at a time. Its lock is free when the change is made, before the answer is sent
    /// (`write_lock` in `src/api.rs`), so a request that comes then goes in at once. One that was waiting already is woken
    /// by the thread that is about to send that answer, and runs there after it: at once in use, and only when the answer
    /// is out where the harness holds that thread. The models before let both wait for the answer. The campaign found it:
    /// EXP-0118.
    pub fn answers_apart(self) -> bool {
        matches!(self, Version::FoundM4 | Version::RepairedM4)
    }

    pub fn has_step(self, step: Step) -> bool {
        let new = [Step::ReadNewest, Step::ReadWaiver, Step::WriteDecision];
        self.repaired() || !new.contains(&step)
    }
}

/// How long the gateway decides from the same evidence: 5 s in the source.
pub const REFRESH: i64 = 50;
/// A second in the same measure: the ledger keeps no smaller part of one.
pub const SECOND: i64 = 10;
/// `MISSED_REFRESHES`: how many refreshes old the evidence may be while the ledger cannot be read, since `f9a021b`.
pub const MISSED_REFRESHES: i64 = 3;
/// `CLOCK_SKEW`: how far in the future a record may be, since `f9a021b`. 5 minutes in the source.
pub const CLOCK_SKEW: i64 = 3000;
/// How often a decision is made before a program gives up, since `f9a021b`.
pub const ATTEMPTS: i64 = 3;
/// The one task that everything is about.
pub const TASK: &str = "t";

words! {
    /// What a program does in one tick.
    Step {
        /// The control API makes one change at a time: this waits until the one before it is over.
        Enter = "enter",
        ReadConfig = "read-config",
        /// The check itself runs: an evaluation, a training, or another tool's check of a report.
        RunCheck = "run-check",
        /// Opening the ledger writes to it, so it fails if that is not possible.
        Open = "open",
        /// The number of the newest record, before anything is decided from the ledger.
        ReadNewest = "read-newest",
        ReadHistory = "read-history",
        ReadApproval = "read-approval",
        ReadEvaluations = "read-evaluations",
        /// The files and projects that evidence is bound to.
        CheckInputs = "check-inputs",
        ReadDeployments = "read-deployments",
        /// Whether an earlier waiver still belongs to the newest training run.
        ReadWaiver = "read-waiver",
        ReadTraining = "read-training",
        Append = "append",
        /// The gateway looks how old its evidence is.
        Look = "look",
        Route = "route",
        WriteDecision = "write-decision",
        /// The request goes to the model, which answers.
        Send = "send",
        WriteOutcome = "write-outcome",
        /// The program says what it did and ends, or the service answers.
        Say = "say",
    }
}

words! {
    Status {
        Pass = "pass",
        Inconclusive = "inconclusive",
        Fail = "fail",
    }
}

impl Status {
    /// The worse of two.
    pub fn combine(self, other: Status) -> Status {
        self.max(other)
    }
}

words! {
    /// What a training run ended with.
    Trained {
        Passed = "pass",
        /// Only warnings, which a person can waive for a deployment.
        Warned = "warned",
        Failed = "fail",
    }
}

words! {
    /// Whether a record says that it is a simulation.
    Claim {
        No = "no",
        /// It satisfies the contract, so it is in the simulation group.
        Valid = "valid",
        /// It does not satisfy it, and is operational evidence that cannot pass.
        False = "false",
    }
}

words! {
    /// What an envelope says that it is bound to.
    Binding {
        Nothing = "nothing",
        /// A commit of the project that it is about.
        Commit = "commit",
        /// A binding that nobody can read.
        Wrong = "wrong",
    }
}

/// A model in the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The weights it is pinned to.
    pub weights: Option<String>,
    /// The model that this one was trained from.
    pub base: Option<String>,
}

/// `intelos.toml`, as far as it matters here. Written out, it is its own digest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    pub models: BTreeMap<String, Entry>,
    pub max_age: Option<i64>,
}

impl Config {
    /// `policy::document`: what an approval is about. How old evidence may be is no part of it.
    pub fn policy(&self) -> Config {
        Config {
            max_age: None,
            ..self.clone()
        }
    }
}

impl fmt::Display for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let model = |(name, e): (&String, &Entry)| {
            let weights = e.weights.as_deref().unwrap_or("any");
            let base = e.base.iter().map(|b| format!("<{b}"));
            format!("{name}={weights}{}", base.collect::<String>())
        };
        let models: Vec<String> = self.models.iter().map(model).collect();
        write!(f, "{}", models.join("+"))?;
        self.max_age
            .map_or(Ok(()), |age| write!(f, "+max-age={age}"))
    }
}

/// One project that reports are about, on the same machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Project {
    pub commit: i64,
    /// Whether git can say which commit is checked out.
    pub readable: bool,
}

/// A change to a file, which no program of IntelligenceOS makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// The whole new configuration.
    Config(Config),
    /// The data set of the task is another one.
    Data(i64),
    Project {
        name: String,
        now: Project,
    },
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Change::Config(config) => write!(f, "config {config}"),
            Change::Data(version) => write!(f, "data {version}"),
            Change::Project { name, now } if now.readable => {
                write!(f, "project {name} at commit {}", now.commit)
            }
            Change::Project { name, .. } => write!(f, "project {name} unreadable"),
        }
    }
}

/// Evidence in the general form that any tool can write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    pub source: String,
    /// The model that it evaluates, or the subject that it is about.
    pub about: About,
    /// Its bytes: the same id is the same file.
    pub id: String,
    pub result: Status,
    pub weights: Option<String>,
    /// It says that it measured only a part of the data.
    pub part: bool,
    pub claim: Claim,
    pub binding: Binding,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum About {
    Model(String),
    Subject(String),
}

/// What somebody asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// A file changes. This is no program and takes no step.
    Change(Change),
    Approve,
    Evaluate {
        model: String,
        result: Status,
        /// `--limit`: only a part of the data.
        part: bool,
    },
    Train {
        model: String,
        weights: String,
        result: Trained,
    },
    /// CodeProof's report on a project, checked again when it is read.
    Read {
        subject: String,
        report: String,
        commit: i64,
        result: Status,
    },
    Ingest(Envelope),
    Deploy {
        alias: String,
        model: String,
        waive: bool,
        api: bool,
    },
    Rollback {
        alias: String,
        /// The command whose deployment the operator wants to undo; the one in force when it is asked, if absent.
        saw: Option<u64>,
        /// Whether the request says so.
        names: bool,
        api: bool,
    },
    Promote {
        alias: String,
        model: String,
        /// What the comparison of the two evaluations finds.
        better: bool,
        waive: bool,
    },
    Gate {
        /// `SOURCE` or `SOURCE/SUBJECT`; none for the operational verdict.
        requires: Vec<String>,
    },
    /// The gateway starts.
    Serve,
    /// A client's request to the gateway.
    Ask {
        /// A deployment's or a model's name, or `auto`.
        model: String,
        /// Whether the request itself names the task.
        task: bool,
    },
}

impl Command {
    /// The word of its key in a scenario file.
    pub fn word(&self) -> &'static str {
        match self {
            Command::Change(Change::Config(_)) => "edit",
            Command::Change(Change::Data(_)) => "data",
            Command::Change(Change::Project { .. }) => "project",
            Command::Approve => "approve",
            Command::Evaluate { .. } => "evaluate",
            Command::Train { .. } => "train",
            Command::Read { .. } => "read",
            Command::Ingest(_) => "envelope",
            Command::Deploy { .. } => "deploy",
            Command::Rollback { .. } => "rollback",
            Command::Promote { .. } => "promote",
            Command::Gate { .. } => "gate",
            Command::Serve => "serve",
            Command::Ask { .. } => "ask",
        }
    }

    /// It decides from the evidence what a name serves.
    pub fn deploys(&self) -> bool {
        matches!(
            self,
            Command::Deploy { .. } | Command::Promote { .. } | Command::Rollback { .. }
        )
    }

    pub fn by_api(&self) -> bool {
        matches!(
            self,
            Command::Deploy { api: true, .. } | Command::Rollback { api: true, .. }
        )
    }
}

impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let flag = |on: &bool, word: &'static str| if *on { word } else { "" };
        match self {
            Command::Change(change) => write!(f, "{change}"),
            Command::Approve | Command::Serve => f.write_str(self.word()),
            Command::Evaluate {
                model,
                result,
                part,
            } => write!(
                f,
                "evaluate {model} finds {result}{}",
                flag(part, " on a part")
            ),
            Command::Train {
                model,
                weights,
                result,
            } => write!(f, "train {model} makes {weights} with {result}"),
            Command::Read {
                subject,
                report,
                commit,
                result,
            } => write!(
                f,
                "read {report} on {subject} at commit {commit} finds {result}"
            ),
            Command::Ingest(e) => {
                let about = match &e.about {
                    About::Model(name) => format!("{TASK}/{name}"),
                    About::Subject(name) => name.clone(),
                };
                write!(
                    f,
                    "envelope {} from {} on {about} says {}",
                    e.id, e.source, e.result
                )
            }
            Command::Deploy {
                alias,
                model,
                waive,
                api,
            } => write!(
                f,
                "deploy {alias}={model}{}{}",
                flag(waive, " waived"),
                flag(api, " by-api")
            ),
            Command::Rollback {
                alias,
                saw,
                names,
                api,
            } => {
                write!(f, "rollback {alias}")?;
                if let Some(saw) = saw {
                    write!(f, " of command {saw}{}", flag(names, " by number"))?;
                }
                f.write_str(flag(api, " by-api"))
            }
            Command::Promote {
                alias,
                model,
                better,
                waive,
            } => write!(
                f,
                "promote {alias}={model} {}{}",
                if *better { "better" } else { "not-better" },
                flag(waive, " waived")
            ),
            Command::Gate { requires } if requires.is_empty() => f.write_str("gate"),
            Command::Gate { requires } => write!(f, "gate on {}", requires.join("+")),
            Command::Ask { model, task } => {
                write!(f, "ask {model}{}", flag(task, " for the task"))
            }
        }
    }
}

words! {
    /// Why a program said no.
    Reason {
        Policy = "policy",
        /// The configuration has no such model.
        Model = "model",
        Evaluation = "evaluation",
        Training = "training",
        /// Nothing is deployed under this name.
        NotDeployed = "not-deployed",
        /// There is no earlier model to go back to.
        NothingEarlier = "nothing-earlier",
        /// Another deployment is in force than the one to undo.
        AnotherOne = "another-one",
        /// The evaluation of the model in use cannot be compared with.
        Incumbent = "incumbent",
        NotBetter = "not-better",
        KeepsChanging = "keeps-changing",
        /// The ledger could not be read.
        Ledger = "ledger",
    }
}

/// What a command ended with, as its caller sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// A record with this number, and for an evaluation or a training its status.
    Recorded(u64, Option<Status>),
    /// The ledger has it already.
    Already(u64),
    Unchanged,
    Refused(Reason),
    Verdict(Status),
    Serving,
    /// The program could not do its work.
    Error,
    /// The gateway's answers.
    Served(String),
    Denied,
    NoEvidence,
    NoRecord,
    BadRequest,
    Unreachable,
}

impl fmt::Display for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Answer::Recorded(..) => f.write_str("recorded"),
            Answer::Already(_) => f.write_str("already"),
            Answer::Unchanged => f.write_str("unchanged"),
            Answer::Refused(reason) => write!(f, "refused:{reason}"),
            Answer::Verdict(status) => write!(f, "{status}"),
            Answer::Serving => f.write_str("serving"),
            Answer::Error => f.write_str("error"),
            Answer::Served(model) => write!(f, "served:{model}"),
            Answer::Denied => f.write_str("denied"),
            Answer::NoEvidence => f.write_str("no-evidence"),
            Answer::NoRecord => f.write_str("no-record"),
            Answer::BadRequest => f.write_str("bad-request"),
            Answer::Unreachable => f.write_str("unreachable"),
        }
    }
}

/// What the gateway makes of a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    Model {
        model: String,
        /// The evaluation it rests on; none if the request is for no task.
        evaluation: Option<u64>,
    },
    Nothing,
    BadRequest,
}

/// Something that happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    Started {
        command: u64,
        line: Command,
    },
    /// The program has the configuration, and does not read it again.
    Configured {
        command: u64,
        config: Config,
    },
    /// The check ran now and found what the command says.
    Checked {
        command: u64,
        data: i64,
    },
    /// A read of the ledger, whose newest record is this one; or the look at the bound inputs.
    Read {
        command: u64,
        step: Step,
        newest: u64,
    },
    Failed {
        command: u64,
        step: Step,
    },
    Appended {
        command: u64,
        record: Record,
    },
    /// Something newer is there than what this was decided from.
    Again {
        command: u64,
        attempt: i64,
    },
    /// The gateway has new evidence.
    Refreshed {
        command: u64,
    },
    /// `looked`: when the gateway compared its evidence's age; `refreshed`: since when it had that evidence.
    Routed {
        command: u64,
        choice: Choice,
        looked: i64,
        refreshed: i64,
    },
    Sent {
        command: u64,
        model: String,
    },
    /// `code`: the exit status, or the HTTP status of a service.
    Said {
        command: u64,
        answer: Answer,
        code: i64,
    },
    /// The program that ran these commands was killed.
    Killed {
        commands: Vec<u64>,
        gateway: bool,
    },
    /// The fault with this number, from 1, began or struck.
    Struck {
        fault: usize,
    },
    Ledger {
        readable: bool,
        writable: bool,
    },
    /// How far the clock is ahead of the ticks.
    Clock {
        ahead: i64,
    },
    /// What the ledger holds at the end, and whether each record follows the one before it.
    Kept {
        records: Vec<u64>,
        intact: bool,
    },
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Note::Started { command, line } => {
                write!(f, "Started[command={command}, line={line}]")
            }
            Note::Configured { command, config } => {
                write!(f, "Configured[command={command}, config={config}]")
            }
            Note::Checked { command, data } => {
                write!(f, "Checked[command={command}, data={data}]")
            }
            Note::Read {
                command,
                step,
                newest,
            } => write!(f, "Read[command={command}, step={step}, newest={newest}]"),
            Note::Failed { command, step } => write!(f, "Failed[command={command}, step={step}]"),
            Note::Appended { command, record } => {
                write!(f, "Appended[command={command}, record={record}]")
            }
            Note::Again { command, attempt } => {
                write!(f, "Again[command={command}, attempt={attempt}]")
            }
            Note::Refreshed { command } => write!(f, "Refreshed[command={command}]"),
            Note::Routed {
                command,
                choice,
                looked,
                refreshed,
            } => {
                write!(
                    f,
                    "Routed[command={command}, looked={looked}, refreshed={refreshed}, choice="
                )?;
                match choice {
                    Choice::Model {
                        model,
                        evaluation: Some(seq),
                    } => write!(f, "{model} on #{seq}]"),
                    Choice::Model { model, .. } => write!(f, "{model}]"),
                    Choice::Nothing => f.write_str("nothing]"),
                    Choice::BadRequest => f.write_str("bad-request]"),
                }
            }
            Note::Sent { command, model } => write!(f, "Sent[command={command}, model={model}]"),
            Note::Said {
                command,
                answer,
                code,
            } => {
                write!(f, "Said[command={command}, answer={answer}")?;
                if let Answer::Recorded(seq, _) | Answer::Already(seq) = answer {
                    write!(f, ", record=#{seq}")?;
                }
                write!(f, ", code={code}]")
            }
            Note::Killed { commands, gateway } => {
                let commands: Vec<String> = commands.iter().map(u64::to_string).collect();
                write!(
                    f,
                    "Killed[commands={}, gateway={gateway}]",
                    commands.join("+")
                )
            }
            Note::Struck { fault } => write!(f, "Struck[fault={fault}]"),
            Note::Ledger { readable, writable } => {
                write!(f, "Ledger[readable={readable}, writable={writable}]")
            }
            Note::Clock { ahead } => write!(f, "Clock[ahead={ahead}]"),
            Note::Kept { records, intact } => {
                write!(f, "Kept[records={}, intact={intact}]", records.len())
            }
        }
    }
}

/// What reaches the machine from outside. Nothing is sent between machines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Order {
    Command(u64),
    Fault(usize),
    /// A fault that lasts is over.
    Over(usize),
    End,
}

impl fmt::Display for Order {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Order::Command(command) => write!(f, "Command[command={command}]"),
            Order::Fault(fault) => write!(f, "Fault[fault={fault}]"),
            Order::Over(fault) => write!(f, "Over[fault={fault}]"),
            Order::End => f.write_str("End[]"),
        }
    }
}

impl MessageBody for Order {}

/// The protocol of the machine: orders from outside, and notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Control;

impl Protocol for Control {
    type Body = Order;
    type Note = Note;
}

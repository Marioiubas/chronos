//! The ledger, `src/ledger.rs`: records in one order, each following the one before it, and none is ever changed. An
//! append is one transaction, and what it checks first is part of it.

use super::{Binding, Claim, Config, Status};
use std::fmt;

/// The kinds of record, by the words of the source.
pub const EVALUATION: &str = "model_evaluation";
pub const DEPLOYMENT: &str = "deployment";
pub const TRAINING: &str = "training_run";
pub const APPROVAL: &str = "policy_approval";
pub const DECISION: &str = "routing_decision";
pub const OUTCOME: &str = "inference";
/// What this model calls every report and envelope that is no evaluation.
pub const REPORT: &str = "report";

/// Sources: the program itself, the readers of CodeProof and NeuralSurgeon, and the only one that may send simulations.
pub const INTELOS: &str = "intelos";
pub const CODEPROOF: &str = "codeproof";
/// It says itself what it makes of a training run.
pub const NEURALSURGEON: &str = "neuralsurgeon";
pub const CHRONOS: &str = "chronos";
/// How the subjects of simulations begin.
pub const SIMULATION: &str = "simulation:";

/// `decided_from`: what a deployment is decided from.
const DECIDED_FROM: [&str; 4] = [EVALUATION, DEPLOYMENT, TRAINING, APPROVAL];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deployed {
    pub model: String,
    pub evaluation: Option<u64>,
    /// The model and the number of the deployment that this one replaces, as it says itself.
    pub previous: Option<(String, u64)>,
    pub rollback_of: Option<u64>,
    /// The training run of a fine-tune, and whether its warnings were waived.
    pub training: Option<(u64, bool)>,
    /// For a promotion, the evaluation of the model in use that it was compared with.
    pub against: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Detail {
    Evaluation {
        weights: Option<String>,
        /// The version of the data set, if the record is bound to it.
        data: Option<i64>,
        part: bool,
    },
    Deployment(Deployed),
    Training {
        weights: String,
        /// Everything is well except for warnings.
        warned: bool,
    },
    /// The policy, without the settings that are none of it.
    Approval(Config),
    /// A report or an envelope, and what it is bound to.
    Evidence,
    /// What the gateway did with this request.
    Request {
        command: u64,
        refused: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub seq: u64,
    /// The record that it follows, `prev_hash`.
    pub after: u64,
    /// The clock when it was recorded.
    pub at: i64,
    pub source: String,
    pub subject: String,
    pub kind: &'static str,
    /// None is `info`: it is no evidence.
    pub status: Option<Status>,
    /// What it was made from; the same payload is the same record.
    pub payload: String,
    pub claim: Claim,
    pub binding: Binding,
    /// The commit of the project named by the subject, for `Binding::Commit`.
    pub commit: i64,
    pub detail: Detail,
}

impl fmt::Display for Record {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let status = self.status.map_or("info", Status::word);
        write!(
            f,
            "#{} {} {}/{} {status} at {}",
            self.seq, self.kind, self.source, self.subject, self.at
        )?;
        let seq = |s: &Option<u64>| s.map_or("none".into(), |s| format!("#{s}"));
        match &self.detail {
            Detail::Evaluation {
                weights,
                data,
                part,
            } => {
                let weights = weights.as_deref().unwrap_or("unknown");
                let data = data.map_or("unknown".into(), |d| d.to_string());
                write!(f, " weights={weights} data={data} part={part}")?;
            }
            Detail::Deployment(d) => {
                write!(f, " model={} evaluation={}", d.model, seq(&d.evaluation))?;
                match &d.previous {
                    Some((model, seq)) => write!(f, " after={model}#{seq}")?,
                    None => write!(f, " after=none")?,
                }
                if let Some((run, waived)) = d.training {
                    write!(f, " training=#{run} waived={waived}")?;
                }
                if d.rollback_of.is_some() {
                    write!(f, " undoes={}", seq(&d.rollback_of))?;
                }
                if d.against.is_some() {
                    write!(f, " against={}", seq(&d.against))?;
                }
            }
            Detail::Training { weights, warned } => {
                write!(f, " weights={weights} warned={warned}")?;
            }
            Detail::Approval(config) => write!(f, " policy={config}")?,
            Detail::Evidence => {}
            Detail::Request { command, refused } => {
                write!(f, " request={command} refused={refused}")?;
            }
        }
        if self.claim != Claim::No {
            write!(f, " simulation={}", self.claim)?;
        }
        match self.binding {
            Binding::Nothing => Ok(()),
            Binding::Commit => write!(f, " commit={}", self.commit),
            Binding::Wrong => f.write_str(" binding=wrong"),
        }
    }
}

/// What an append did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Appended {
    New(Box<Record>),
    /// The ledger has it already, under this number.
    Already(u64),
    /// Something newer is there than what it was decided from.
    Newer,
}

#[derive(Debug, Default)]
pub struct Ledger {
    pub records: Vec<Record>,
}

impl Ledger {
    /// The number of the newest record; 0 if there is none.
    pub fn newest(&self) -> u64 {
        self.records.last().map_or(0, |r| r.seq)
    }

    pub fn get(&self, seq: u64) -> Option<&Record> {
        self.records.iter().find(|r| r.seq == seq)
    }

    /// The newest record of this source, subject and kind.
    pub fn newest_of(&self, source: &str, subject: &str, kind: &str) -> Option<&Record> {
        let like = |r: &&Record| r.source == source && r.subject == subject && r.kind == kind;
        self.records.iter().rev().find(like)
    }

    /// `append`: the same source, subject, kind and payload is the record that is there.
    pub fn append(&mut self, new: Record) -> Appended {
        let same = |r: &&Record| {
            (&r.source, &r.subject, r.kind, &r.payload)
                == (&new.source, &new.subject, new.kind, &new.payload)
        };
        match self.records.iter().find(same) {
            Some(old) => Appended::Already(old.seq),
            None => self.insert(new),
        }
    }

    /// `append_unless_newer`: nothing is written if a deployment could be decided otherwise by now.
    pub fn append_decision(&mut self, new: Record, since: u64) -> Appended {
        let newer = |r: &Record| r.seq > since && DECIDED_FROM.contains(&r.kind);
        match self.records.iter().any(newer) {
            true => Appended::Newer,
            false => self.append(new),
        }
    }

    /// `append_readings` for one reading: it is a repetition only of the newest record.
    pub fn append_reading(&mut self, mut new: Record) -> Appended {
        let newest = self.newest_of(&new.source, &new.subject, new.kind);
        if let Some(old) = newest {
            let same = old.payload.split(" again after ").next() == Some(new.payload.as_str());
            if same && old.status == new.status {
                return Appended::Already(old.seq);
            }
            // Records are unique on their payload, so one that comes back gets another.
            if self.records.iter().any(|r| r.payload == new.payload) {
                new.payload = format!("{} again after #{}", new.payload, old.seq);
            }
        }
        self.insert(new)
    }

    fn insert(&mut self, mut new: Record) -> Appended {
        new.after = self.newest();
        new.seq = new.after + 1;
        self.records.push(new.clone());
        Appended::New(Box::new(new))
    }

    /// `verify`: each record follows the one before it.
    pub fn intact(&self) -> bool {
        let mut before = 0;
        self.records.iter().all(|r| {
            let follows = r.after == before && r.seq == before + 1;
            before = r.seq;
            follows
        })
    }
}

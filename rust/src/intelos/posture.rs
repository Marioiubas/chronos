//! What counts, `src/posture.rs` and `src/router.rs`: which records are outdated, what a gate says, and which model may
//! answer.

use super::ledger::{Detail, Ledger, Record, DEPLOYMENT, EVALUATION, INTELOS};
use super::{Binding, Choice, Claim, Config, Project, Reason, Status, Version, CLOCK_SKEW, TASK};
use std::collections::BTreeMap;

/// The files on the machine that evidence is bound to.
#[derive(Debug, Clone)]
pub struct Inputs {
    pub data: i64,
    pub projects: BTreeMap<String, Project>,
}

impl Inputs {
    /// A project that nobody has changed is at its first commit.
    pub fn project(&self, name: &str) -> Project {
        let first = Project {
            commit: 1,
            readable: true,
        };
        self.projects.get(name).copied().unwrap_or(first)
    }
}

/// A record that is the newest of its source, subject and kind, with what it counts for.
#[derive(Debug, Clone)]
pub struct Counted {
    pub record: Record,
    pub stale: bool,
    pub counts: Status,
}

/// `latest`: the newest record of each source, subject and kind that says more than `info`, in the order of these.
pub fn latest(ledger: &Ledger) -> Vec<Record> {
    let mut newest: BTreeMap<(&str, &str, &str), &Record> = BTreeMap::new();
    for record in ledger.records.iter().filter(|r| r.status.is_some()) {
        newest.insert((&record.source, &record.subject, record.kind), record);
    }
    newest.into_values().cloned().collect()
}

/// `compute`, for records that were read before and a clock that was looked at before that.
pub fn count(
    version: Version,
    config: &Config,
    now: i64,
    records: Vec<Record>,
    inputs: &Inputs,
) -> Vec<Counted> {
    let counted = |record: Record| {
        let stale = too_old(version, config, now, &record) || unbound(version, &record, inputs);
        let status = record.status.expect("only evidence is read");
        let effective = if stale { Status::Inconclusive } else { status };
        // A claim that does not hold turns a pass into inconclusive.
        let counts = match record.claim {
            Claim::False => effective.combine(Status::Inconclusive),
            _ => effective,
        };
        Counted {
            record,
            stale,
            counts,
        }
    };
    records.into_iter().map(counted).collect()
}

/// `staleness`, first part.
fn too_old(version: Version, config: &Config, now: i64, record: &Record) -> bool {
    let Some(max) = config.max_age else {
        return false;
    };
    let age = now - record.at;
    age > max
        || (version.dates_as_read() && age == max)
        || (version.repaired() && -age > CLOCK_SKEW)
}

/// `staleness`, second part, with `binds_stale` and `commit_moved`.
fn unbound(version: Version, record: &Record, inputs: &Inputs) -> bool {
    let bound = match &record.detail {
        Detail::Evaluation { data, .. } => data.is_some_and(|d| d != inputs.data),
        _ => false,
    };
    let moved = match record.binding {
        Binding::Nothing => false,
        Binding::Wrong => version.repaired(),
        Binding::Commit => {
            let project = inputs.project(&record.subject);
            match project.readable {
                true => project.commit != record.commit,
                false => version.repaired(),
            }
        }
    };
    bound || moved
}

/// `gate`: the operational verdict, or whether everything that a requirement names passes.
pub fn gate(entries: &[Counted], requires: &[String]) -> Status {
    let verdict = |matches: &dyn Fn(&Counted) -> bool| {
        let counts = entries.iter().filter(|e| matches(e)).map(|e| e.counts);
        counts
            .reduce(Status::combine)
            .unwrap_or(Status::Inconclusive)
    };
    if requires.is_empty() {
        return verdict(&|e| e.record.claim != Claim::Valid);
    }
    let one = |requirement: &String| {
        let (source, subject) = match requirement.split_once('/') {
            Some((source, subject)) => (source, Some(subject)),
            None => (requirement.as_str(), None),
        };
        verdict(&|e| e.record.source == source && subject.is_none_or(|s| e.record.subject == s))
    };
    requires.iter().map(one).fold(Status::Pass, Status::combine)
}

/// `EvalSummary`.
#[derive(Debug, Clone)]
pub struct Evaluation {
    pub seq: u64,
    pub status: Status,
    pub stale: bool,
    pub weights: Option<String>,
    pub data: Option<i64>,
    pub part: bool,
}

/// `Evidence`: what decides which model may answer.
#[derive(Debug, Clone, Default)]
pub struct Evidence {
    /// The newest evaluation of each model, whoever made it.
    pub evaluations: BTreeMap<String, Evaluation>,
    /// The model and the number of the deployment in force for each name.
    pub deployments: BTreeMap<String, (String, u64)>,
}

impl Evidence {
    pub fn of(entries: &[Counted], ledger: &Ledger) -> Evidence {
        let mut evidence = Evidence::default();
        for entry in entries.iter().filter(|e| e.record.kind == EVALUATION) {
            let Detail::Evaluation {
                weights,
                data,
                part,
            } = &entry.record.detail
            else {
                continue;
            };
            let model = entry.record.subject.strip_prefix(TASK);
            let Some(model) = model.and_then(|m| m.strip_prefix('/')) else {
                continue;
            };
            let summary = Evaluation {
                seq: entry.record.seq,
                status: entry.counts,
                stale: entry.stale,
                weights: weights.clone(),
                data: *data,
                part: *part,
            };
            let old = evidence.evaluations.get(model);
            if old.is_none_or(|old| old.seq < summary.seq) {
                evidence.evaluations.insert(model.to_string(), summary);
            }
        }
        evidence.deployments = deployments(ledger);
        evidence
    }

    /// The deployment that a request means by this name. `auto` never means one.
    pub fn deployment(&self, asked: &str) -> Option<&(String, u64)> {
        self.deployments.get(asked).filter(|_| asked != "auto")
    }
}

/// `load_deployments`.
fn deployments(ledger: &Ledger) -> BTreeMap<String, (String, u64)> {
    let of = |r: &Record| match &r.detail {
        Detail::Deployment(d) if r.kind == DEPLOYMENT && r.source == INTELOS => {
            Some((r.subject.clone(), (d.model.clone(), r.seq)))
        }
        _ => None,
    };
    ledger.records.iter().filter_map(of).collect()
}

/// `other_weights`: whether the evaluation is not one of the weights that are pinned now.
pub fn other_weights(config: &Config, model: &str, evaluation: &Evaluation) -> bool {
    let pinned = config.models.get(model).and_then(|e| e.weights.as_ref());
    pinned.is_some() && pinned != evaluation.weights.as_ref()
}

/// Whether the evidence lets this model answer for the task.
fn may_answer(version: Version, config: &Config, evidence: &Evidence, model: &str) -> bool {
    config.models.contains_key(model)
        && evidence.evaluations.get(model).is_some_and(|e| {
            e.status == Status::Pass
                && !other_weights(config, model, e)
                && !(version.repaired() && e.part)
        })
}

/// `check_deployable`: the evaluation that allows it.
pub fn deployable(
    version: Version,
    config: &Config,
    evidence: &Evidence,
    model: &str,
) -> Result<u64, Reason> {
    if !config.models.contains_key(model) {
        return Err(Reason::Model);
    }
    match may_answer(version, config, evidence, model) {
        true => Ok(evidence.evaluations[model].seq),
        false => Err(Reason::Evaluation),
    }
}

/// `route`: a deployment's name, a model's name or `auto`. A deployment brings its task along. Prices and qualities are
/// equal here, so the first name is taken.
pub fn route(
    version: Version,
    config: &Config,
    evidence: &Evidence,
    asked: &str,
    task: bool,
) -> Choice {
    let deployed = evidence.deployment(asked);
    let models: Vec<&String> = match (deployed, asked) {
        (Some((model, _)), _) => vec![model],
        (None, "auto") => config.models.keys().collect(),
        (None, _) => match config.models.get_key_value(asked) {
            Some((model, _)) => vec![model],
            None => return Choice::BadRequest,
        },
    };
    let for_the_task = task || deployed.is_some();
    let may = |model: &&&String| match for_the_task {
        true => may_answer(version, config, evidence, model),
        false => config.models.contains_key(**model),
    };
    match models.iter().find(may) {
        None => Choice::Nothing,
        Some(model) => Choice::Model {
            model: model.to_string(),
            evaluation: for_the_task.then(|| evidence.evaluations[*model].seq),
        },
    }
}

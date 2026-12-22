//! A `chronos-scenario/1` file for the ComputeMesh model (ADR-0047): its values, checked and with their defaults; the
//! network it builds; and the run's trace, checks, and report. File I/O stays in `app`.

use super::check::{self, Down};
use super::coordinator::CoordinatorNode;
use super::service_check;
use super::worker::{Probe, WorkerNode};
use super::{
    Body, ComputeMesh, Config, Health, Reading, Rules, Service, Version, COORDINATOR,
    MAX_BACKOFF_SECS, MAX_REPLICAS, TICKS_PER_SECOND,
};
use crate::core::{NodeId, SimTime};
use crate::digest::sha256;
use crate::error::{argument, Result};
use crate::evidence::Json;
use crate::network::{trace_format, NetworkConditions, NodeBehavior, SimulatedNetwork, Topology};
use crate::scenario::report::{InvariantReport, ModelExtra};
use crate::scenario::SCHEMA;
use std::collections::BTreeMap;
use std::rc::Rc;

const KEYS: [&str; 11] = [
    "schema",
    "name",
    "model",
    "scenario",
    "seed",
    "conditions",
    "cluster",
    "horizon",
    "workload",
    "faults",
    "description",
];
const CLUSTER_KEYS: [&str; 9] = [
    "workers",
    "slots",
    "latency",
    "commit",
    "sync",
    "checkpoint",
    "batch_fail",
    "task_ticks",
    "task_fail",
];
/// The one more cluster key of the names with [`Rules::rc4_spellings`] (ADR-0057).
const START_FAILS_UNTIL: &str = "start_fails_until";
/// The two more fault kinds of the names with [`Rules::disk_holds`] (ADR-0065).
const COMMIT_HOLD: &str = "commit-hold";
const COMMIT_RELEASE: &str = "commit-release";
pub const DEFAULT_HORIZON: i64 = 1200;
const MAX_HORIZON: i64 = 100_000;
const EVENT_BUDGET: i64 = 5_000_000;

pub const LIMITATIONS: [&str; 6] = [
    "One finite seeded run of a simulation: evidence about this run, not a proof for all runs.",
    "The model is a reading of ComputeMesh 1.2.1's source, not its code; a failure here is a reason to read and test the real code, not a finding about it.",
    "Simplified: every task takes one slot; memory, GPUs, tags, dependencies, client retries, tokens, TLS, and job garbage collection are not modeled.",
    "Sessions are a TCP-like abstraction (ordered, retransmitted, reset); process deaths reach peers as modeled EOFs and refusals.",
    "A not_exercised check had nothing to examine in this run; it is not a pass. A hypothesis is reported but does not decide the verdict.",
    "Times are ticks of 250 ms of simulated time; nothing here was measured on hardware.",
];

/// Added to a run's limitations when it has a service (ADR-0053 E4).
pub const SERVICE_LIMITATION: &str = "Services as read from 1.3.0-rc.3 (ADR-0053 E4): a probe's outcome at each check is a scheduled fault, not an HTTP or TCP probe, and it answers at once; an endpoint is a lease, not an address and port; a replica's command is not run.";

/// One client request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Work {
    Submit {
        at: i64,
        tasks: u32,
        max_attempts: u32,
    },
    Cancel {
        at: i64,
        job: u64,
    },
    /// `cmesh service run`; what may be given depends on the version's reading of services.
    Service {
        at: i64,
        service: Service,
    },
    /// The process of replica `(job, slot)` dies (`kill -9`), at whichever worker runs it: how a scenario of rc.4 to
    /// rc.9 spells rc.3's `replica-exit` fault. A name reads only its own spelling, so no recorded file changes meaning.
    Exit {
        at: i64,
        job: u64,
        slot: usize,
    },
}

/// One scheduled fault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    Crash {
        at: i64,
        node: NodeId,
    },
    PowerLoss {
        at: i64,
        node: NodeId,
    },
    Recover {
        at: i64,
        node: NodeId,
    },
    Partition {
        at: i64,
        side: Vec<NodeId>,
    },
    Heal {
        at: i64,
    },
    /// The process of replica `(job, slot)` dies (E4).
    ReplicaExit {
        at: i64,
        job: u64,
        slot: usize,
    },
    /// From `at`, probes of replica `(job, slot)` fail (`pass` false) or pass (E4).
    Health {
        at: i64,
        job: u64,
        slot: usize,
        pass: bool,
    },
    /// From `at`, another process holds the write lock of the coordinator's `state.db`, so nothing commits (ADR-0065).
    CommitHold {
        at: i64,
    },
    /// The lock is given back.
    CommitRelease {
        at: i64,
    },
}

impl Fault {
    pub fn at(&self) -> i64 {
        match self {
            Fault::Crash { at, .. }
            | Fault::PowerLoss { at, .. }
            | Fault::Recover { at, .. }
            | Fault::Partition { at, .. }
            | Fault::Heal { at }
            | Fault::ReplicaExit { at, .. }
            | Fault::Health { at, .. }
            | Fault::CommitHold { at }
            | Fault::CommitRelease { at } => *at,
        }
    }

    /// The same fault at another tick (ADR-0055's sweep moves one fault this way).
    pub fn with_at(&self, tick: i64) -> Fault {
        let mut moved = self.clone();
        match &mut moved {
            Fault::Crash { at, .. }
            | Fault::PowerLoss { at, .. }
            | Fault::Recover { at, .. }
            | Fault::Partition { at, .. }
            | Fault::Heal { at }
            | Fault::ReplicaExit { at, .. }
            | Fault::Health { at, .. }
            | Fault::CommitHold { at }
            | Fault::CommitRelease { at } => *at = tick,
        }
        moved
    }

    /// What the fault acts on, when it is one node, one replica or the disk: two faults with the same target must keep
    /// their order when one of them is moved. Partitions and heals act on the whole network and have none.
    pub fn target(&self) -> Option<String> {
        match self {
            Fault::Crash { node, .. }
            | Fault::PowerLoss { node, .. }
            | Fault::Recover { node, .. } => Some(format!("node {node}")),
            Fault::ReplicaExit { job, slot, .. } | Fault::Health { job, slot, .. } => {
                Some(format!("replica {job}/{slot}"))
            }
            Fault::CommitHold { .. } | Fault::CommitRelease { .. } => Some("disk".to_string()),
            Fault::Partition { .. } | Fault::Heal { .. } => None,
        }
    }

    /// Whether the fault is one of the service kinds (E4).
    pub fn is_service(&self) -> bool {
        matches!(self, Fault::ReplicaExit { .. } | Fault::Health { .. })
    }

    pub fn to_json(&self) -> Json {
        match self {
            Fault::Crash { at, node } => fault_json(*at, "crash", Some(*node)),
            Fault::PowerLoss { at, node } => fault_json(*at, "power-loss", Some(*node)),
            Fault::Recover { at, node } => fault_json(*at, "recover", Some(*node)),
            Fault::Heal { at } => fault_json(*at, "heal", None),
            Fault::CommitHold { at } => fault_json(*at, COMMIT_HOLD, None),
            Fault::CommitRelease { at } => fault_json(*at, COMMIT_RELEASE, None),
            Fault::ReplicaExit { at, job, slot } => {
                replica_fault_json(*at, "replica-exit", *job, *slot)
            }
            Fault::Health {
                at,
                job,
                slot,
                pass,
            } => replica_fault_json(
                *at,
                if *pass { "health-pass" } else { "health-fail" },
                *job,
                *slot,
            ),
            Fault::Partition { at, side } => Json::object([
                ("at", Json::int(*at)),
                ("kind", Json::str("partition")),
                (
                    "side",
                    Json::Array(side.iter().map(|n| Json::str(n.to_string())).collect()),
                ),
            ]),
        }
    }
}

fn replica_fault_json(at: i64, kind: &str, job: u64, slot: usize) -> Json {
    Json::object([
        ("at", Json::int(at)),
        ("kind", Json::str(kind)),
        ("job", Json::int(job)),
        ("slot", Json::int(slot as u64)),
    ])
}

fn fault_json(at: i64, kind: &str, node: Option<NodeId>) -> Json {
    let mut fields = vec![
        ("at".to_string(), Json::int(at)),
        ("kind".to_string(), Json::str(kind)),
    ];
    if let Some(node) = node {
        fields.push(("node".to_string(), Json::str(node.to_string())));
    }
    Json::Object(fields)
}

/// A ComputeMesh scenario, read and checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmScenario {
    pub name: String,
    /// The ComputeMesh revision the file names as its `model`.
    pub version: Version,
    pub scenario: String,
    pub seed: i64,
    pub jitter: i64,
    pub loss: i64,
    pub config: Config,
    pub horizon: i64,
    pub workload: Vec<Work>,
    pub faults: Vec<Fault>,
    pub description: Option<String>,
}

impl CmScenario {
    /// Reads a scenario's text as if it named `version` (`predict model=`). The whole file is read again, because the
    /// version decides how its services are read, not only the rules they run under (ADR-0064).
    pub fn read_as(text: &str, version: Version) -> Result<CmScenario> {
        let mut json = Json::parse(text)?;
        if let Json::Object(fields) = &mut json {
            for (_, value) in fields.iter_mut().filter(|(key, _)| key == "model") {
                *value = Json::Str(version.name().to_string());
            }
        }
        CmScenario::from_json(&json)
    }

    /// Reads the object of a `chronos-scenario/1` file whose model is a ComputeMesh version ([`Version::ALL`]).
    pub fn from_json(json: &Json) -> Result<CmScenario> {
        let Json::Object(fields) = json else {
            return argument(format!("A {SCHEMA} file is one JSON object"));
        };
        let model = text(json, "model")?;
        let Some(version) = Version::named(&model) else {
            return argument(format!("{model} is not a ComputeMesh model"));
        };
        for (key, _) in fields {
            if !KEYS.contains(&key.as_str()) {
                return argument(format!(
                    "Unknown key {key} in a {model} scenario; the keys are {}",
                    KEYS.join(", ")
                ));
            }
        }
        let schema = text(json, "schema")?;
        if schema != SCHEMA {
            return argument(format!("Expected the schema {SCHEMA} but got {schema}"));
        }
        let name = text(json, "name")?;
        if !crate::experiment::valid_name(&name) {
            return argument(format!(
                "A scenario name is lowercase words joined by hyphens: {name}"
            ));
        }
        let scenario = text(json, "scenario")?;
        if scenario.is_empty() || scenario.contains(char::is_whitespace) {
            return argument(format!("scenario must be one word: {scenario:?}"));
        }
        let seed = int(json, "seed")?;
        if seed < 0 {
            return argument(format!("The seed must not be negative: {seed}"));
        }
        let Some(conditions) = json.get("conditions") else {
            return argument("Missing the key conditions");
        };
        let Json::Object(condition_fields) = conditions else {
            return argument("conditions must be an object of jitter and loss");
        };
        for (key, _) in condition_fields {
            if key == "drift" {
                return argument(format!("The {model} model takes no drift"));
            }
            if key != "jitter" && key != "loss" {
                return argument(format!(
                    "Unknown condition {key}; the conditions are jitter and loss"
                ));
            }
        }
        let jitter = int(conditions, "jitter")?;
        let loss = int(conditions, "loss")?;
        NetworkConditions::seeded(seed, jitter, i32::try_from(loss).unwrap_or(-1))?;
        let config = cluster(json.get("cluster"), version)?;
        let horizon = match json.get("horizon") {
            None => DEFAULT_HORIZON,
            Some(_) => int(json, "horizon")?,
        };
        if !(1..=MAX_HORIZON).contains(&horizon) {
            return argument(format!(
                "horizon must be 1 to {MAX_HORIZON} ticks: {horizon}"
            ));
        }
        let nodes = config.workers + 1;
        let workload = match json.get("workload") {
            None => Vec::new(),
            Some(Json::Array(entries)) => entries
                .iter()
                .map(|e| work(e, horizon, version))
                .collect::<Result<_>>()?,
            Some(_) => return argument("workload must be an array"),
        };
        let faults = match json.get("faults") {
            None => Vec::new(),
            Some(Json::Array(entries)) => entries
                .iter()
                .map(|e| fault(e, horizon, nodes, version))
                .collect::<Result<_>>()?,
            Some(_) => return argument("faults must be an array"),
        };
        if faults.iter().any(Fault::is_service)
            && version.rules().services != Some(Reading::Endpoints)
        {
            return argument(format!(
                "replica-exit and health faults need one of the models {}, not {model}",
                Version::names_reading(Reading::Endpoints)
            ));
        }
        let description = match json.get("description") {
            None | Some(Json::Null) => None,
            Some(Json::Str(text)) => Some(text.clone()),
            Some(_) => return argument("description must be text or null"),
        };
        let scenario = CmScenario {
            name,
            version,
            scenario,
            seed,
            jitter,
            loss,
            config,
            horizon,
            workload,
            faults,
            description,
        };
        scenario.holds()?;
        Ok(scenario)
    }

    /// Every value, defaults included, in a fixed order.
    pub fn resolved(&self) -> Json {
        let c = &self.config;
        let workload = self
            .workload
            .iter()
            .map(|w| match w {
                Work::Submit {
                    at,
                    tasks,
                    max_attempts,
                } => Json::object([
                    ("at", Json::int(*at)),
                    (
                        "submit",
                        Json::object([
                            ("tasks", Json::int(*tasks)),
                            ("max_attempts", Json::int(*max_attempts)),
                        ]),
                    ),
                ]),
                Work::Cancel { at, job } => {
                    Json::object([("at", Json::int(*at)), ("cancel", Json::int(*job))])
                }
                Work::Service { at, service } => {
                    Json::object([("at", Json::int(*at)), ("service", service_json(service))])
                }
                Work::Exit { at, job, slot } => Json::object([
                    ("at", Json::int(*at)),
                    (
                        "exit",
                        Json::object([("job", Json::int(*job)), ("slot", Json::int(*slot as u64))]),
                    ),
                ]),
            })
            .collect();
        let mut cluster = vec![
            ("workers", Json::int(c.workers)),
            ("slots", Json::int(c.slots)),
            ("latency", Json::int(c.latency)),
            ("commit", Json::int(c.commit)),
            (
                "sync",
                Json::str(if c.full_sync { "full" } else { "normal" }),
            ),
            ("checkpoint", Json::int(c.checkpoint as u64)),
            ("batch_fail", Json::int(c.batch_fail)),
            (
                "task_ticks",
                Json::str(format!("{}-{}", c.task_min, c.task_max)),
            ),
            ("task_fail", Json::int(c.task_fail)),
        ];
        // ADR-0057: shown only when set, so every earlier scenario resolves as before.
        if c.start_fails_until != 0 {
            cluster.push((START_FAILS_UNTIL, Json::int(c.start_fails_until)));
        }
        Json::object([
            ("name", Json::str(&self.name)),
            ("model", Json::str(self.version.name())),
            ("scenario", Json::str(&self.scenario)),
            ("seed", Json::int(self.seed)),
            (
                "conditions",
                Json::object([
                    ("jitter", Json::int(self.jitter)),
                    ("loss", Json::int(self.loss)),
                ]),
            ),
            (
                "cluster",
                Json::Object(
                    cluster
                        .into_iter()
                        .map(|(key, value)| (key.to_string(), value))
                        .collect(),
                ),
            ),
            ("horizon", Json::int(self.horizon)),
            ("workload", Json::Array(workload)),
            (
                "faults",
                Json::Array(self.faults.iter().map(Fault::to_json).collect()),
            ),
        ])
    }

    /// Whether the scenario has a service: only then are service checks, notes, and measurements added.
    pub fn has_service(&self) -> bool {
        self.workload
            .iter()
            .any(|w| matches!(w, Work::Service { .. }))
    }

    /// The probe outcomes the fault schedule sets.
    pub fn probes(&self) -> Vec<Probe> {
        self.faults
            .iter()
            .filter_map(|f| match f {
                Fault::Health {
                    at,
                    job,
                    slot,
                    pass,
                } => Some(Probe {
                    at: *at,
                    job: *job,
                    slot: *slot,
                    pass: *pass,
                }),
                _ => None,
            })
            .collect()
    }

    /// Ticks `[hold, release)` when the coordinator's disk is held (ADR-0065). Every hold ends, and while one lasts the
    /// coordinator does not start or lose power: its start must write the new epoch, which would fail and end the
    /// process, and a power loss would take the holding process with it. Neither is modeled.
    fn holds(&self) -> Result<Vec<(i64, i64)>> {
        let mut out: Vec<(i64, i64)> = Vec::new();
        let mut held: Option<i64> = None;
        let mut sorted: Vec<&Fault> = self.faults.iter().collect();
        sorted.sort_by_key(|f| f.at());
        for fault in &sorted {
            match (*fault, held) {
                (Fault::CommitHold { at }, None) if out.last().is_none_or(|(_, r)| r < at) => {
                    held = Some(*at);
                }
                (Fault::CommitRelease { at }, Some(since)) if since < *at => {
                    out.push((since, *at));
                    held = None;
                }
                (Fault::CommitHold { at } | Fault::CommitRelease { at }, _) => {
                    return argument(format!(
                        "{COMMIT_HOLD} and {COMMIT_RELEASE} take turns, hold first, each at its own tick; the one at {at} does not"
                    ));
                }
                _ => {}
            }
        }
        if let Some(at) = held {
            return argument(format!(
                "The {COMMIT_HOLD} at {at} needs a {COMMIT_RELEASE} after it"
            ));
        }
        for fault in &self.faults {
            if let Fault::PowerLoss { at, node } | Fault::Recover { at, node } = fault {
                if *node == COORDINATOR && out.iter().any(|(h, r)| h <= at && at <= r) {
                    return argument(format!(
                        "The coordinator cannot recover or lose power at {at}, while its disk is held"
                    ));
                }
            }
        }
        Ok(out)
    }

    /// How each crash happened, keyed by its tick and node, for the checker.
    fn downs(&self) -> BTreeMap<(i64, NodeId), Down> {
        let mut downs = BTreeMap::new();
        for fault in &self.faults {
            match fault {
                Fault::Crash { at, node } => {
                    downs.entry((*at, *node)).or_insert(Down::Crash);
                }
                Fault::PowerLoss { at, node } => {
                    downs.insert((*at, *node), Down::PowerLoss);
                }
                _ => {}
            }
        }
        downs
    }

    /// Ticks `[start, end)` when the coordinator's process is down after a `crash` (its machine is up).
    fn refusals(&self) -> Vec<(i64, i64)> {
        let mut sorted: Vec<&Fault> = self.faults.iter().collect();
        sorted.sort_by_key(|f| f.at());
        let mut out = Vec::new();
        let mut down_since: Option<(i64, bool)> = None;
        for fault in sorted {
            match fault {
                Fault::Crash { at, node } if *node == COORDINATOR && down_since.is_none() => {
                    down_since = Some((*at, true));
                }
                Fault::PowerLoss { at, node } if *node == COORDINATOR => match down_since {
                    Some((start, true)) => {
                        out.push((start, *at));
                        down_since = Some((*at, false));
                    }
                    None => down_since = Some((*at, false)),
                    Some(_) => {}
                },
                Fault::Recover { at, node } if *node == COORDINATOR => {
                    if let Some((start, true)) = down_since {
                        out.push((start, *at));
                    }
                    down_since = None;
                }
                _ => {}
            }
        }
        if let Some((start, true)) = down_since {
            out.push((start, self.horizon + 1));
        }
        out
    }
}

fn text(json: &Json, key: &str) -> Result<String> {
    match json.get(key) {
        None => argument(format!("Missing the key {key}")),
        Some(Json::Str(text)) => Ok(text.clone()),
        Some(_) => argument(format!("{key} must be text")),
    }
}

fn int(json: &Json, key: &str) -> Result<i64> {
    match json.get(key) {
        None => argument(format!("Missing the key {key}")),
        Some(Json::Int(value)) => {
            i64::try_from(*value).or_else(|_| argument(format!("{key} is out of range: {value}")))
        }
        Some(_) => argument(format!("{key} must be an integer")),
    }
}

fn ranged(json: &Json, key: &str, low: i64, high: i64) -> Result<i64> {
    let value = int(json, key)?;
    if !(low..=high).contains(&value) {
        return argument(format!("{key} must be {low} to {high}: {value}"));
    }
    Ok(value)
}

fn cluster(json: Option<&Json>, version: Version) -> Result<Config> {
    let mut config = Config::default();
    let Some(json) = json else {
        return Ok(config);
    };
    let Json::Object(fields) = json else {
        return argument(format!(
            "cluster must be an object for the {} model",
            version.name()
        ));
    };
    let mut keys = CLUSTER_KEYS.to_vec();
    if version.rules().rc4_spellings() {
        keys.push(START_FAILS_UNTIL);
    }
    for (key, _) in fields {
        if !keys.contains(&key.as_str()) {
            return argument(format!(
                "Unknown cluster key {key}; the keys are {}",
                keys.join(", ")
            ));
        }
    }
    let has = |key: &str| json.get(key).is_some();
    if has("workers") {
        config.workers = ranged(json, "workers", 1, 64)? as u32;
    }
    if has("slots") {
        config.slots = ranged(json, "slots", 1, 64)? as u32;
    }
    if has("latency") {
        config.latency = ranged(json, "latency", 1, 100)?;
    }
    if has("commit") {
        config.commit = ranged(json, "commit", 1, 100)?;
    }
    if has("sync") {
        config.full_sync = match text(json, "sync")?.as_str() {
            "normal" => false,
            "full" => true,
            other => return argument(format!("sync must be normal or full: {other}")),
        };
    }
    if has("checkpoint") {
        config.checkpoint = ranged(json, "checkpoint", 1, 100_000)? as usize;
    }
    if has("batch_fail") {
        config.batch_fail = ranged(json, "batch_fail", 0, 1000)?;
    }
    if has("task_ticks") {
        let range = text(json, "task_ticks")?;
        let parsed = range
            .split_once('-')
            .and_then(|(a, b)| Some((a.parse::<i64>().ok()?, b.parse::<i64>().ok()?)));
        match parsed {
            Some((low, high)) if 1 <= low && low <= high && high <= MAX_HORIZON => {
                config.task_min = low;
                config.task_max = high;
            }
            _ => {
                return argument(format!(
                    "task_ticks is LOW-HIGH with 1 <= LOW <= HIGH: {range}"
                ))
            }
        }
    }
    if has("task_fail") {
        config.task_fail = ranged(json, "task_fail", 0, 1000)?;
    }
    if has(START_FAILS_UNTIL) {
        config.start_fails_until = ranged(json, START_FAILS_UNTIL, 0, MAX_HORIZON)?;
    }
    Ok(config)
}

fn at_of(entry: &Json, horizon: i64) -> Result<i64> {
    let at = int(entry, "at")?;
    if !(1..=horizon).contains(&at) {
        return argument(format!("at must be 1 to the horizon {horizon}: {at}"));
    }
    Ok(at)
}

fn only_keys(entry: &Json, keys: &[&str], what: &str) -> Result<()> {
    let Json::Object(fields) = entry else {
        return argument(format!("A {what} entry is an object"));
    };
    for (key, _) in fields {
        if !keys.contains(&key.as_str()) {
            return argument(format!("Unknown key {key} in a {what} entry"));
        }
    }
    Ok(())
}

fn work(entry: &Json, horizon: i64, version: Version) -> Result<Work> {
    only_keys(
        entry,
        &["at", "submit", "cancel", "service", "exit"],
        "workload",
    )?;
    let at = at_of(entry, horizon)?;
    let (service, exit) = (entry.get("service"), entry.get("exit"));
    if service.is_some() || exit.is_some() {
        let others = [entry.get("submit"), entry.get("cancel")];
        if others.iter().any(Option::is_some) || (service.is_some() && exit.is_some()) {
            return argument("A workload entry has one of submit, cancel, service or exit");
        }
        let Some(reading) = version.rules().services else {
            return argument(format!(
                "The {} model has no services; they are modeled for {} and {}",
                version.name(),
                Version::names_reading(Reading::Endpoints),
                Version::names_reading(Reading::Restarts)
            ));
        };
        if let Some(service) = service {
            return Ok(Work::Service {
                at,
                service: service_of(service, horizon, reading, &version.rules())?,
            });
        }
        let exit = exit.expect("one of the two is given");
        if !version.rules().rc4_spellings() {
            return argument(format!(
                "The {} model has no exit entry; a replica's exit is its replica-exit fault",
                version.name()
            ));
        }
        only_keys(exit, &["job", "slot"], "exit")?;
        return Ok(Work::Exit {
            at,
            job: ranged(exit, "job", 1, i64::MAX)? as u64,
            slot: ranged(exit, "slot", 0, MAX_REPLICAS as i64 - 1)? as usize,
        });
    }
    match (entry.get("submit"), entry.get("cancel")) {
        (Some(submit), None) => {
            only_keys(submit, &["tasks", "max_attempts"], "submit")?;
            let tasks = ranged(submit, "tasks", 1, 10_000)? as u32;
            let max_attempts = match submit.get("max_attempts") {
                None => 3,
                Some(_) => ranged(submit, "max_attempts", 0, 1000)? as u32,
            };
            Ok(Work::Submit {
                at,
                tasks,
                max_attempts,
            })
        }
        (None, Some(_)) => {
            let job = ranged(entry, "cancel", 1, i64::MAX)? as u64;
            Ok(Work::Cancel { at, job })
        }
        _ => argument("A workload entry has either submit or cancel"),
    }
}

/// A service as a scenario file gives it: seconds for `max_backoff` and the health check's times, ticks for
/// `run_ticks`; under [`Reading::Restarts`], its replicas alone.
fn service_json(service: &Service) -> Json {
    if service.reading == Reading::Restarts {
        return Json::object([("replicas", Json::int(service.replicas))]);
    }
    let mut fields = vec![
        ("replicas".to_string(), Json::int(service.replicas)),
        (
            "max_backoff".to_string(),
            Json::int(service.max_backoff_secs),
        ),
    ];
    if let Some(h) = service.health {
        fields.push((
            "health".to_string(),
            Json::object([
                ("interval", Json::int(h.interval / TICKS_PER_SECOND)),
                ("threshold", Json::int(h.threshold)),
                ("start_period", Json::int(h.start_period / TICKS_PER_SECOND)),
            ]),
        ));
    }
    if let Some(run) = service.run {
        fields.push(("run_ticks".to_string(), Json::int(run)));
    }
    Json::Object(fields)
}

fn service_of(json: &Json, horizon: i64, reading: Reading, rules: &Rules) -> Result<Service> {
    if reading == Reading::Restarts {
        only_keys(json, &["replicas"], "service")?;
        let replicas = ranged(json, "replicas", 1, MAX_REPLICAS as i64)? as u32;
        return Ok(Service::replicas_only(replicas));
    }
    only_keys(
        json,
        &["replicas", "max_backoff", "health", "run_ticks"],
        "service",
    )?;
    let replicas = ranged(json, "replicas", 1, MAX_REPLICAS as i64)? as u32;
    // Without a limit, rc.3's rows take 60 s, as recorded, though `protocol::ServiceSpec` says 300 s: their harness
    // always passes one. A name with the restart contract takes the program's own 300 s, as rc.9's row does.
    let max_backoff_secs = match json.get("max_backoff") {
        None if rules.rc4_spellings() => MAX_BACKOFF_SECS,
        None => 60,
        Some(_) => ranged(json, "max_backoff", 1, 86_400)? as u64,
    };
    let health = match json.get("health") {
        None | Some(Json::Null) => None,
        Some(h) => {
            only_keys(h, &["interval", "threshold", "start_period"], "health")?;
            let secs = |key: &str, default: i64| -> Result<i64> {
                match h.get(key) {
                    None => Ok(default),
                    Some(_) => ranged(h, key, if key == "start_period" { 0 } else { 1 }, 3600),
                }
            };
            let threshold = match h.get("threshold") {
                None => 3,
                Some(_) => ranged(h, "threshold", 1, 100)? as u32,
            };
            Some(Health {
                interval: secs("interval", 5)? * TICKS_PER_SECOND,
                threshold,
                start_period: secs("start_period", 60)? * TICKS_PER_SECOND,
            })
        }
    };
    let run = match json.get("run_ticks") {
        None | Some(Json::Null) => None,
        Some(_) => Some(ranged(json, "run_ticks", 1, horizon)?),
    };
    Ok(Service {
        replicas,
        max_backoff_secs,
        health,
        run,
        reading,
    })
}

fn node_of(value: &Json, nodes: u32) -> Result<NodeId> {
    let Some(text) = value.as_str() else {
        return argument("A node is text such as \"n2\"");
    };
    match text.strip_prefix('n').and_then(|n| n.parse::<u32>().ok()) {
        Some(n) if (1..=nodes).contains(&n) => Ok(NodeId::of(n)),
        _ => argument(format!("Unknown node {text}; the nodes are n1 to n{nodes}")),
    }
}

fn fault(entry: &Json, horizon: i64, nodes: u32, version: Version) -> Result<Fault> {
    only_keys(
        entry,
        &["at", "kind", "node", "side", "job", "slot"],
        "fault",
    )?;
    let at = at_of(entry, horizon)?;
    let kind = text(entry, "kind")?;
    if matches!(
        kind.as_str(),
        "replica-exit" | "health-fail" | "health-pass"
    ) {
        for key in ["node", "side"] {
            if entry.get(key).is_some() {
                return argument(format!("A {kind} fault has no {key}"));
            }
        }
        let job = ranged(entry, "job", 1, i64::MAX)? as u64;
        let slot = ranged(entry, "slot", 0, MAX_REPLICAS as i64 - 1)? as usize;
        return Ok(match kind.as_str() {
            "replica-exit" => Fault::ReplicaExit { at, job, slot },
            other => Fault::Health {
                at,
                job,
                slot,
                pass: other == "health-pass",
            },
        });
    }
    for key in ["job", "slot"] {
        if entry.get(key).is_some() {
            return argument(format!("A {kind} fault has no {key}"));
        }
    }
    let node = || match entry.get("node") {
        Some(value) => node_of(value, nodes),
        None => argument(format!("A {kind} fault names its node")),
    };
    let no = |key: &str| -> Result<()> {
        if entry.get(key).is_some() {
            return argument(format!("A {kind} fault has no {key}"));
        }
        Ok(())
    };
    match kind.as_str() {
        "crash" => {
            no("side")?;
            Ok(Fault::Crash { at, node: node()? })
        }
        "power-loss" => {
            no("side")?;
            Ok(Fault::PowerLoss { at, node: node()? })
        }
        "recover" => {
            no("side")?;
            Ok(Fault::Recover { at, node: node()? })
        }
        "heal" => {
            no("side")?;
            no("node")?;
            Ok(Fault::Heal { at })
        }
        "partition" => {
            no("node")?;
            let Some(Json::Array(side)) = entry.get("side") else {
                return argument("A partition fault names its side, an array of nodes");
            };
            let mut nodes_of: Vec<NodeId> = side
                .iter()
                .map(|n| node_of(n, nodes))
                .collect::<Result<_>>()?;
            nodes_of.sort();
            nodes_of.dedup();
            if nodes_of.is_empty() || nodes_of.len() as u32 == nodes {
                return argument("A partition side is a non-empty proper subset of the nodes");
            }
            Ok(Fault::Partition { at, side: nodes_of })
        }
        COMMIT_HOLD | COMMIT_RELEASE if version.rules().disk_holds => {
            no("side")?;
            no("node")?;
            Ok(if kind == COMMIT_HOLD {
                Fault::CommitHold { at }
            } else {
                Fault::CommitRelease { at }
            })
        }
        other => argument(format!(
            "Unknown fault kind {other}; the kinds are crash, power-loss, recover, partition, heal, replica-exit, health-fail, health-pass{}",
            if version.rules().disk_holds {
                format!(", {COMMIT_HOLD}, {COMMIT_RELEASE}")
            } else {
                String::new()
            }
        )),
    }
}

/// One finished run: the network, its `chronos-trace/4` text, and its report.
pub struct CmRun {
    pub network: SimulatedNetwork<ComputeMesh>,
    pub trace_text: String,
    pub trace_lines: usize,
    pub trace_sha256: String,
    pub report: InvariantReport,
}

/// Builds the scenario's network, runs it to the horizon, and checks its trace, under its version's rules.
pub fn run(scenario: &CmScenario) -> Result<CmRun> {
    run_rules(scenario, scenario.version.rules())
}

/// [`run`] with the rules chosen apart from the version: only the mutation tests give others, to show that a changed
/// rule is noticed.
pub(crate) fn run_rules(scenario: &CmScenario, rules: Rules) -> Result<CmRun> {
    let config = Rc::new(scenario.config.clone());
    let nodes = config.workers + 1;
    let topology = Topology::full_mesh(nodes as i32, config.latency)?;
    let conditions =
        NetworkConditions::seeded(scenario.seed, scenario.jitter, scenario.loss as i32)?;
    let power_losses: Rc<Vec<i64>> = Rc::new(
        scenario
            .faults
            .iter()
            .filter_map(|f| match f {
                Fault::PowerLoss { at, node } if *node == COORDINATOR => Some(*at),
                _ => None,
            })
            .collect(),
    );
    let refusals = Rc::new(scenario.refusals());
    let probes = Rc::new(scenario.probes());
    let holds = Rc::new(scenario.holds()?);
    let mut network = SimulatedNetwork::new(
        topology.clone(),
        |id| -> Box<dyn NodeBehavior<ComputeMesh>> {
            if id == COORDINATOR {
                Box::new(CoordinatorNode::new(
                    Rc::clone(&config),
                    Rc::clone(&power_losses),
                    Rc::clone(&holds),
                    rules,
                ))
            } else {
                Box::new(WorkerNode::new(
                    Rc::clone(&config),
                    Rc::clone(&refusals),
                    Rc::clone(&probes),
                ))
            }
        },
        conditions,
    );
    network.start()?;
    let latency = config.latency;
    for fault in &scenario.faults {
        let at = SimTime::new(fault.at())?;
        match fault {
            Fault::Crash { node, .. } => {
                network.schedule_crash(at, *node)?;
                // The operating system closes the dead process's connections: each peer reads EOF.
                let eof_at = SimTime::new(fault.at() + latency)?;
                if *node == COORDINATOR {
                    for worker in 2..=nodes {
                        network.schedule_input(
                            eof_at,
                            NodeId::of(worker),
                            Body::Eof { peer: *node },
                        )?;
                    }
                } else {
                    network.schedule_input(eof_at, COORDINATOR, Body::Eof { peer: *node })?;
                }
            }
            Fault::PowerLoss { node, .. } => network.schedule_crash(at, *node)?,
            Fault::Recover { node, .. } => network.schedule_recover(at, *node)?,
            Fault::Partition { side, .. } => network.schedule_partition(at, side)?,
            Fault::Heal { .. } => network.schedule_heal(at)?,
            Fault::ReplicaExit { job, slot, .. } => {
                for worker in 2..=nodes {
                    network.schedule_input(
                        at,
                        NodeId::of(worker),
                        Body::ReplicaExit {
                            job: *job,
                            slot: *slot,
                            reading: Reading::Endpoints,
                        },
                    )?;
                }
            }
            // Probe outcomes reach the workers, and holds the coordinator, through their schedules.
            Fault::Health { .. } | Fault::CommitHold { .. } | Fault::CommitRelease { .. } => {}
        }
    }
    for item in &scenario.workload {
        match item {
            Work::Submit {
                at,
                tasks,
                max_attempts,
            } => network.schedule_input(
                SimTime::new(*at)?,
                COORDINATOR,
                Body::Submit {
                    tasks: *tasks,
                    max_attempts: *max_attempts,
                    service: None,
                },
            )?,
            Work::Cancel { at, job } => network.schedule_input(
                SimTime::new(*at)?,
                COORDINATOR,
                Body::Cancel { job: *job },
            )?,
            Work::Service { at, service } => network.schedule_input(
                SimTime::new(*at)?,
                COORDINATOR,
                Body::Submit {
                    tasks: service.replicas,
                    max_attempts: service.max_attempts(),
                    service: Some(*service),
                },
            )?,
            Work::Exit { at, job, slot } => {
                for worker in 2..=nodes {
                    network.schedule_input(
                        SimTime::new(*at)?,
                        NodeId::of(worker),
                        Body::ReplicaExit {
                            job: *job,
                            slot: *slot,
                            reading: rules.services.unwrap_or(Reading::Restarts),
                        },
                    )?;
                }
            }
        }
    }
    let events = network.run_until(SimTime::new(scenario.horizon)?, EVENT_BUDGET)?;
    let mut lines = vec![trace_format::header(
        &scenario.scenario,
        &topology,
        &conditions,
    )];
    lines.extend(network.trace().iter().map(trace_format::line));
    lines.push(trace_format::footer(&network, "horizon", events));
    let mut trace_text = lines.join("\n");
    trace_text.push('\n');
    let trace_sha256 = sha256::hex_digest(trace_text.as_bytes());
    let has_service = scenario.has_service();
    let mut checked = check::check(
        network.trace(),
        &scenario.downs(),
        scenario.horizon,
        rules.restart_contract.filter(|_| has_service),
        scenario.config.start_fails_until,
        rules.replica_starts_only,
    );
    let mut limitations = LIMITATIONS.to_vec();
    if has_service && rules.services == Some(Reading::Endpoints) {
        let services = service_check::check(
            network.trace(),
            &scenario.probes(),
            scenario.horizon,
            &rules,
        );
        checked.checks.extend(services.checks);
        if let Json::Object(fields) = &mut checked.measurements {
            fields.extend(services.measurements);
        }
        limitations.push(SERVICE_LIMITATION);
    }
    let report = InvariantReport::from_checks(
        &scenario.name,
        scenario.version.name(),
        &scenario.scenario,
        scenario.seed,
        &trace_sha256,
        checked.checks,
        ModelExtra {
            model_source: scenario.version.source().to_string(),
            limitations,
            measurements: checked.measurements,
        },
    );
    Ok(CmRun {
        network,
        trace_lines: lines.len(),
        trace_text,
        trace_sha256,
        report,
    })
}

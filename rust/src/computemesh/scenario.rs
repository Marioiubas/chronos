//! A `chronos-scenario/1` file for the ComputeMesh model (ADR-0047): its values, checked and with their defaults; the
//! network it builds; and the run's trace, checks, and report. File I/O stays in `app`.

use super::check::{self, Down};
use super::coordinator::CoordinatorNode;
use super::worker::WorkerNode;
use super::{Body, ComputeMesh, Config, Pin, COORDINATOR};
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
const CLUSTER_KEYS: [&str; 10] = [
    "workers",
    "slots",
    "latency",
    "commit",
    "sync",
    "checkpoint",
    "batch_fail",
    "task_ticks",
    "task_fail",
    "start_fails_until",
];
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
    /// 1.3: `cmesh service run --replicas N` (ADR-0054 F2; the rc.4 pin only).
    Service {
        at: i64,
        replicas: u32,
    },
    /// 1.3: the process of replica `job`/`slot` exits (`kill -9`), at whichever worker runs it.
    Exit {
        at: i64,
        job: u64,
        slot: usize,
    },
}

/// One scheduled fault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    Crash { at: i64, node: NodeId },
    PowerLoss { at: i64, node: NodeId },
    Recover { at: i64, node: NodeId },
    Partition { at: i64, side: Vec<NodeId> },
    Heal { at: i64 },
}

impl Fault {
    pub fn at(&self) -> i64 {
        match self {
            Fault::Crash { at, .. }
            | Fault::PowerLoss { at, .. }
            | Fault::Recover { at, .. }
            | Fault::Partition { at, .. }
            | Fault::Heal { at } => *at,
        }
    }

    pub fn to_json(&self) -> Json {
        match self {
            Fault::Crash { at, node } => fault_json(*at, "crash", Some(*node)),
            Fault::PowerLoss { at, node } => fault_json(*at, "power-loss", Some(*node)),
            Fault::Recover { at, node } => fault_json(*at, "recover", Some(*node)),
            Fault::Heal { at } => fault_json(*at, "heal", None),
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
    /// The revision the file's `model` names.
    pub pin: Pin,
    pub name: String,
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
    /// Reads the object of a `chronos-scenario/1` file whose model is a ComputeMesh pin.
    pub fn from_json(json: &Json) -> Result<CmScenario> {
        let Json::Object(fields) = json else {
            return argument(format!("A {SCHEMA} file is one JSON object"));
        };
        let model = text(json, "model")?;
        let Some(pin) = super::pin(&model) else {
            return argument(format!("{model} is not a ComputeMesh model"));
        };
        let model = pin.name;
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
        let config = cluster(json.get("cluster"), model)?;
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
                .map(|e| work(e, horizon, pin))
                .collect::<Result<_>>()?,
            Some(_) => return argument("workload must be an array"),
        };
        let faults = match json.get("faults") {
            None => Vec::new(),
            Some(Json::Array(entries)) => entries
                .iter()
                .map(|e| fault(e, horizon, nodes))
                .collect::<Result<_>>()?,
            Some(_) => return argument("faults must be an array"),
        };
        let description = match json.get("description") {
            None | Some(Json::Null) => None,
            Some(Json::Str(text)) => Some(text.clone()),
            Some(_) => return argument("description must be text or null"),
        };
        Ok(CmScenario {
            pin,
            name,
            scenario,
            seed,
            jitter,
            loss,
            config,
            horizon,
            workload,
            faults,
            description,
        })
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
                Work::Service { at, replicas } => Json::object([
                    ("at", Json::int(*at)),
                    (
                        "service",
                        Json::object([("replicas", Json::int(*replicas as i64))]),
                    ),
                ]),
                Work::Exit { at, job, slot } => Json::object([
                    ("at", Json::int(*at)),
                    (
                        "exit",
                        Json::object([
                            ("job", Json::int(*job as i64)),
                            ("slot", Json::int(*slot as i64)),
                        ]),
                    ),
                ]),
            })
            .collect();
        let mut cluster = Json::object([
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
        ]);
        // ADR-0057: shown only when set, so every earlier scenario resolves as before.
        if c.start_fails_until != 0 {
            if let Json::Object(fields) = &mut cluster {
                fields.push((
                    "start_fails_until".to_string(),
                    Json::int(c.start_fails_until),
                ));
            }
        }
        Json::object([
            ("name", Json::str(&self.name)),
            ("model", Json::str(self.pin.name)),
            ("scenario", Json::str(&self.scenario)),
            ("seed", Json::int(self.seed)),
            (
                "conditions",
                Json::object([
                    ("jitter", Json::int(self.jitter)),
                    ("loss", Json::int(self.loss)),
                ]),
            ),
            ("cluster", cluster),
            ("horizon", Json::int(self.horizon)),
            ("workload", Json::Array(workload)),
            (
                "faults",
                Json::Array(self.faults.iter().map(Fault::to_json).collect()),
            ),
        ])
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

fn cluster(json: Option<&Json>, model: &str) -> Result<Config> {
    let mut config = Config::default();
    let Some(json) = json else {
        return Ok(config);
    };
    let Json::Object(fields) = json else {
        return argument(format!("cluster must be an object for the {model} model"));
    };
    for (key, _) in fields {
        if !CLUSTER_KEYS.contains(&key.as_str()) {
            return argument(format!(
                "Unknown cluster key {key}; the keys are {}",
                CLUSTER_KEYS.join(", ")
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
    if has("start_fails_until") {
        config.start_fails_until = ranged(json, "start_fails_until", 0, MAX_HORIZON)?;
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

fn work(entry: &Json, horizon: i64, pin: Pin) -> Result<Work> {
    if entry.get("service").is_some() || entry.get("exit").is_some() {
        if pin != super::V1_3_0_RC4
            && pin != super::V1_3_0_RC5
            && pin != super::V1_3_0_RC6
            && pin != super::V1_3_0_RC7
            && pin != super::V1_3_0_RC9
        {
            return argument(format!(
                "The {} model has no services; they are modeled for {}, {}, {}, {} and {} only (ADR-0054 to ADR-0057, ADR-0062)",
                pin.name,
                super::V1_3_0_RC4.name,
                super::V1_3_0_RC5.name,
                super::V1_3_0_RC6.name,
                super::V1_3_0_RC7.name,
                super::V1_3_0_RC9.name
            ));
        }
        only_keys(entry, &["at", "service", "exit"], "workload")?;
        let at = at_of(entry, horizon)?;
        return match (entry.get("service"), entry.get("exit")) {
            (Some(service), None) => {
                only_keys(service, &["replicas"], "service")?;
                Ok(Work::Service {
                    at,
                    replicas: ranged(service, "replicas", 1, 64)? as u32,
                })
            }
            (None, Some(exit)) => {
                only_keys(exit, &["job", "slot"], "exit")?;
                Ok(Work::Exit {
                    at,
                    job: ranged(exit, "job", 1, i64::MAX)? as u64,
                    slot: ranged(exit, "slot", 0, 63)? as usize,
                })
            }
            _ => argument("A workload entry has one of submit, cancel, service or exit"),
        };
    }
    only_keys(entry, &["at", "submit", "cancel"], "workload")?;
    let at = at_of(entry, horizon)?;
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

fn node_of(value: &Json, nodes: u32) -> Result<NodeId> {
    let Some(text) = value.as_str() else {
        return argument("A node is text such as \"n2\"");
    };
    match text.strip_prefix('n').and_then(|n| n.parse::<u32>().ok()) {
        Some(n) if (1..=nodes).contains(&n) => Ok(NodeId::of(n)),
        _ => argument(format!("Unknown node {text}; the nodes are n1 to n{nodes}")),
    }
}

fn fault(entry: &Json, horizon: i64, nodes: u32) -> Result<Fault> {
    only_keys(entry, &["at", "kind", "node", "side"], "fault")?;
    let at = at_of(entry, horizon)?;
    let kind = text(entry, "kind")?;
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
        other => argument(format!(
            "Unknown fault kind {other}; the kinds are crash, power-loss, recover, partition, heal"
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

/// Builds the scenario's network, runs it to the horizon, and checks its trace.
pub fn run(scenario: &CmScenario) -> Result<CmRun> {
    // ADR-0055: rc.5 holds a service replica's `Assign` until its start record commits, and documents `restarts`
    // as a bound; rc.4 sent it first and documented the exact count. ADR-0056: rc.6 keeps rc.5's dispatch and bound
    // and no longer counts a loss for a held replica whose `Assign` was never sent (CM13-05).
    // ADR-0057: rc.7 keeps rc.6 and counts no restart for a replica attempt whose process never started (CM13-06).
    // ADR-0062: rc.9 is rc.7's code; only its documented bound differs.
    let rc9 = scenario.pin == super::V1_3_0_RC9;
    let rc7 = rc9 || scenario.pin == super::V1_3_0_RC7;
    let rc6 = rc7 || scenario.pin == super::V1_3_0_RC6;
    let held = rc6 || scenario.pin == super::V1_3_0_RC5;
    let contract = if rc9 {
        check::RestartContract::DueBound
    } else if held {
        check::RestartContract::Bound
    } else {
        check::RestartContract::Exact
    };
    run_rules(scenario, held, rc6, rc7, contract)
}

/// [`run_rules`] without rc.7's CM13-06 rule.
#[cfg(test)]
pub(crate) fn run_as(
    scenario: &CmScenario,
    held_starts: bool,
    unsent_no_loss: bool,
    contract: check::RestartContract,
) -> Result<CmRun> {
    run_rules(scenario, held_starts, unsent_no_loss, false, contract)
}

/// [`run`] with the dispatch rule (`held_starts`: rc.5's held `Assign`; `unsent_no_loss`: rc.6's CM13-05 fix;
/// `not_started_no_restart`: rc.7's CM13-06 fix) and the `restarts` contract chosen apart from the pin: only the
/// mutation tests mix them.
pub(crate) fn run_rules(
    scenario: &CmScenario,
    held_starts: bool,
    unsent_no_loss: bool,
    not_started_no_restart: bool,
    contract: check::RestartContract,
) -> Result<CmRun> {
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
    let mut network = SimulatedNetwork::new(
        topology.clone(),
        |id| -> Box<dyn NodeBehavior<ComputeMesh>> {
            if id == COORDINATOR {
                Box::new(CoordinatorNode::new(
                    Rc::clone(&config),
                    Rc::clone(&power_losses),
                    held_starts,
                    unsent_no_loss,
                    not_started_no_restart,
                ))
            } else {
                Box::new(WorkerNode::new(Rc::clone(&config), Rc::clone(&refusals)))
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
                    service: false,
                },
            )?,
            Work::Service { at, replicas } => network.schedule_input(
                SimTime::new(*at)?,
                COORDINATOR,
                Body::Submit {
                    tasks: *replicas,
                    max_attempts: 0,
                    service: true,
                },
            )?,
            Work::Exit { at, job, slot } => {
                for worker in 2..=scenario.config.workers + 1 {
                    network.schedule_input(
                        SimTime::new(*at)?,
                        NodeId::of(worker),
                        Body::Exit {
                            job: *job,
                            slot: *slot,
                        },
                    )?;
                }
            }
            Work::Cancel { at, job } => network.schedule_input(
                SimTime::new(*at)?,
                COORDINATOR,
                Body::Cancel { job: *job },
            )?,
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
    let services = scenario
        .workload
        .iter()
        .any(|w| matches!(w, Work::Service { .. }));
    let checked = check::check(
        network.trace(),
        &scenario.downs(),
        scenario.horizon,
        services.then_some(contract),
        scenario.config.start_fails_until,
    );
    let report = InvariantReport::from_checks(
        &scenario.name,
        scenario.pin.name,
        &scenario.scenario,
        scenario.seed,
        &trace_sha256,
        checked.checks,
        ModelExtra {
            model_source: scenario.pin.source.to_string(),
            limitations: LIMITATIONS.to_vec(),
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

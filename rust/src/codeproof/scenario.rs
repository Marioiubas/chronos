//! A `chronos-scenario/1` file for a model of CodeProof's log (ADR-0069, ADR-0077): its values, checked and with their
//! defaults; the writers it builds; and the run's trace, checks, and report. File I/O stays in `app`.
//!
//! The models share everything but what a fault can strike. So a scenario is generic over that, a [`Model`].

use super::check::{self, Checked};
use super::file::Host;
use super::writer::{Strike, Writer};
use super::{Body, CodeProofLog, Command, Kind, Record, Step, Verdict, When, MODEL, MODEL_SOURCE};
use crate::core::{NodeId, SimTime};
use crate::digest::sha256;
use crate::error::{argument, Result};
use crate::evidence::Json;
use crate::network::{
    trace_format, NetworkConditions, NodeBehavior, Protocol, SimulatedNetwork, Topology, TraceEvent,
};
use crate::scenario::fields::{at_of, int, only_keys, ranged, text};
use crate::scenario::report::{InvariantReport, ModelExtra};
use crate::scenario::SCHEMA;
use std::cell::RefCell;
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
pub const DEFAULT_HORIZON: i64 = 1000;
pub const DEFAULT_WRITERS: i64 = 1;
/// How long a writer waits for a held lock, `CODEPROOF_LOG_LOCK_WAIT_SECS` in the source.
pub const DEFAULT_LOCK_WAIT: i64 = 200;
/// ADR-0069: one to three writers.
const MAX_WRITERS: i64 = 3;
const MAX_HORIZON: i64 = 100_000;
const MAX_JITTER: i64 = 1000;
const EVENT_BUDGET: i64 = 5_000_000;

pub const LIMITATIONS: [&str; 7] = [
    "One finite seeded run of a simulation: evidence about this run, not a proof for all runs.",
    "The model is a reading of CodeProof's source at one commit, not its code; a failure here is a reason to read and test the real code, not a finding about it.",
    "A tick is one step, an operation on a file. Ticks give an order; they are no lengths of time, and nothing here says how likely an order is.",
    "Hashes and signatures are assumed to work. Every logged decision sets a layer's floor, as for a gate without --sign-key.",
    "A writer killed during a write leaves half the text. Losing power, a full disk, several hosts and a reused process id are not modeled.",
    "A revoked key given to a gate is refused as in --log's own check; checkpoints, witnesses and keyrings are not modeled.",
    "A not_exercised check had nothing to examine in this run; it is not a pass. A hypothesis is reported but does not decide the verdict.",
];

/// A command and the writer that runs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    pub at: i64,
    pub node: NodeId,
    pub line: Command,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault<S = Strike> {
    Strike { node: NodeId, strike: S },
    Clock { at: i64, node: NodeId, by: i64 },
}

/// One reading of CodeProof's source, told apart by what strikes its writers.
pub trait Model: std::fmt::Debug + Copy + Eq + 'static {
    type Log: Protocol<Body = Body>;
    const NAME: &'static str;
    const SOURCE: &'static str;
    const LIMITATIONS: &'static [&'static str];
    /// The faults besides `clock`, each with the keys it may have.
    const FAULTS: &'static [(&'static str, &'static [&'static str])];

    /// Reads a fault of this kind, whose keys were checked.
    fn read(kind: &str, entry: &Json, at: i64) -> Result<Self>;
    /// The fault's tick, kind and own keys, as [`Model::read`] takes them.
    fn written(&self) -> (i64, &'static str, Vec<(&'static str, Json)>);
    /// What makes each writer. They share a host of their own.
    fn writers(
        scenario: &LogScenario<Self>,
    ) -> impl FnMut(NodeId) -> Box<dyn NodeBehavior<Self::Log>> + '_;
    fn check(trace: &[TraceEvent<Self::Log>], scenario: &LogScenario<Self>) -> Checked;
    fn outcome(trace: &[TraceEvent<Self::Log>], commands: usize) -> String;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogScenario<S = Strike> {
    pub name: String,
    pub scenario: String,
    pub seed: i64,
    pub jitter: i64,
    pub writers: i64,
    pub lock_wait: i64,
    pub horizon: i64,
    pub workload: Vec<Work>,
    pub faults: Vec<Fault<S>>,
    pub description: Option<String>,
}

impl LogScenario {
    pub fn from_json(json: &Json) -> Result<LogScenario> {
        LogScenario::read(json)
    }
}

impl<S: Model> LogScenario<S> {
    pub fn read(json: &Json) -> Result<LogScenario<S>> {
        only_keys(json, &KEYS, "scenario")?;
        let schema = text(json, "schema")?;
        if schema != SCHEMA {
            return argument(format!("Expected the schema {SCHEMA} but got {schema}"));
        }
        let model = text(json, "model")?;
        if model != S::NAME {
            return argument(format!("Expected the model {} but got {model}", S::NAME));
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
        only_keys(conditions, &["jitter", "loss"], "conditions")?;
        let jitter = ranged(conditions, "jitter", 0, MAX_JITTER)?;
        if int(conditions, "loss")? != 0 {
            return argument("The log's writers send no messages: loss must be 0");
        }
        let empty = Json::Object(Vec::new());
        let cluster = json.get("cluster").unwrap_or(&empty);
        only_keys(cluster, &["writers", "lock_wait"], "cluster")?;
        let or = |json: &Json, key: &str, low: i64, high: i64, default: i64| match json.get(key) {
            None => Ok(default),
            Some(_) => ranged(json, key, low, high),
        };
        let writers = or(cluster, "writers", 1, MAX_WRITERS, DEFAULT_WRITERS)?;
        let lock_wait = or(cluster, "lock_wait", 0, MAX_HORIZON, DEFAULT_LOCK_WAIT)?;
        let horizon = or(json, "horizon", 1, MAX_HORIZON, DEFAULT_HORIZON)?;
        let list = |key: &str| match json.get(key) {
            None => Ok(&[][..]),
            Some(Json::Array(entries)) => Ok(entries.as_slice()),
            Some(_) => argument(format!("{key} must be an array")),
        };
        let workload = list("workload")?
            .iter()
            .map(|entry| work(entry, horizon, writers))
            .collect::<Result<_>>()?;
        let faults = list("faults")?
            .iter()
            .map(|entry| fault(entry, horizon, writers))
            .collect::<Result<_>>()?;
        let description = match json.get("description") {
            None | Some(Json::Null) => None,
            Some(Json::Str(text)) => Some(text.clone()),
            Some(_) => return argument("description must be text or null"),
        };
        Ok(LogScenario {
            name,
            scenario,
            seed,
            jitter,
            writers,
            lock_wait,
            horizon,
            workload,
            faults,
            description,
        })
    }

    /// Every value, defaults included, in a fixed order.
    pub fn resolved(&self) -> Json {
        Json::object([
            ("schema", Json::str(SCHEMA)),
            ("name", Json::str(&self.name)),
            ("model", Json::str(S::NAME)),
            ("scenario", Json::str(&self.scenario)),
            ("seed", Json::int(self.seed)),
            (
                "conditions",
                Json::object([("jitter", Json::int(self.jitter)), ("loss", Json::int(0))]),
            ),
            (
                "cluster",
                Json::object([
                    ("writers", Json::int(self.writers)),
                    ("lock_wait", Json::int(self.lock_wait)),
                ]),
            ),
            ("horizon", Json::int(self.horizon)),
            (
                "workload",
                Json::Array(self.workload.iter().map(work_json).collect()),
            ),
            (
                "faults",
                Json::Array(self.faults.iter().map(fault_json).collect()),
            ),
            (
                "description",
                self.description.as_ref().map_or(Json::Null, Json::str),
            ),
        ])
    }

    /// The kills and pauses, which must each reach the step they name.
    pub(super) fn strikes(&self) -> impl Iterator<Item = (NodeId, S)> + '_ {
        self.faults.iter().filter_map(|f| match f {
            Fault::Strike { node, strike } => Some((*node, *strike)),
            Fault::Clock { .. } => None,
        })
    }
}

fn node_of(entry: &Json, writers: i64) -> Result<NodeId> {
    let node = text(entry, "node")?;
    match node.strip_prefix('n').and_then(|n| n.parse::<u32>().ok()) {
        Some(n) if (1..=writers).contains(&i64::from(n)) => Ok(NodeId::of(n)),
        _ => argument(format!(
            "Unknown node {node}; the writers are n1 to n{writers}"
        )),
    }
}

/// A key, a layer: one word.
fn word(json: &Json, key: &str) -> Result<Option<String>> {
    if json.get(key).is_none() {
        return Ok(None);
    }
    let word = text(json, key)?;
    if word.is_empty() || !word.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return argument(format!(
            "{key} is one word of letters, digits and hyphens: {word:?}"
        ));
    }
    Ok(Some(word))
}

fn record(json: &Json, kind: Kind) -> Result<Record> {
    let key = word(json, "key")?;
    let layer = match (word(json, "layer")?, json.get("serial")) {
        (None, None) => None,
        (Some(layer), Some(_)) => Some((layer, ranged(json, "serial", 0, i64::MAX)? as u64)),
        _ => return argument("layer and serial belong together"),
    };
    if layer.is_some() && (kind != Kind::Decision || key.is_none()) {
        return argument("Only a decision has a layer, and a layer needs its key");
    }
    if kind == Kind::Revocation && key.is_none() {
        return argument("A revocation names the key it revokes");
    }
    Ok(Record { kind, key, layer })
}

fn work(entry: &Json, horizon: i64, writers: i64) -> Result<Work> {
    only_keys(
        entry,
        &["at", "node", "append", "gate", "verify"],
        "workload",
    )?;
    let at = at_of(entry, horizon)?;
    let node = node_of(entry, writers)?;
    let line = match (entry.get("append"), entry.get("gate"), entry.get("verify")) {
        (Some(append), None, None) => {
            only_keys(append, &["kind", "key", "layer", "serial"], "append")?;
            let kind = text(append, "kind")?;
            let Some(kind) = Kind::ALL.into_iter().find(|k| k.word() == kind) else {
                return argument(format!(
                    "Unknown kind {kind}; the kinds are {}",
                    Kind::ALL.map(Kind::word).join(", ")
                ));
            };
            Command::Append(record(append, kind)?)
        }
        (None, Some(gate), None) => {
            only_keys(gate, &["verdict", "key", "layer", "serial"], "gate")?;
            let verdict = text(gate, "verdict")?;
            let Some(verdict) = Verdict::ALL.into_iter().find(|v| v.word() == verdict) else {
                return argument(format!(
                    "Unknown verdict {verdict}; the verdicts are {}",
                    Verdict::ALL.map(Verdict::word).join(", ")
                ));
            };
            Command::Gate(verdict, record(gate, Kind::Decision)?)
        }
        (None, None, Some(verify)) => {
            only_keys(verify, &[], "verify")?;
            Command::Verify
        }
        _ => return argument("A workload entry has one of append, gate and verify"),
    };
    Ok(Work { at, node, line })
}

fn step_of(entry: &Json, key: &str) -> Result<Step> {
    let name = text(entry, key)?;
    match Step::named(&name) {
        Some(step) => Ok(step),
        None => argument(format!(
            "Unknown step {name}; the steps are {}",
            Step::ALL.map(Step::word).join(", ")
        )),
    }
}

fn fault<S: Model>(entry: &Json, horizon: i64, writers: i64) -> Result<Fault<S>> {
    let kind = text(entry, "kind")?;
    let own = S::FAULTS.iter().find(|(name, _)| *name == kind);
    let keys: &[&str] = match own {
        Some((_, keys)) => keys,
        None if kind == "clock" => &["at", "kind", "node", "by"],
        None => {
            let names: Vec<&str> = S::FAULTS.iter().map(|(name, _)| *name).collect();
            return argument(format!(
                "Unknown fault {kind}; the faults are {}, clock",
                names.join(", ")
            ));
        }
    };
    only_keys(entry, keys, "fault")?;
    let at = at_of(entry, horizon)?;
    let node = node_of(entry, writers)?;
    if own.is_none() {
        let by = ranged(entry, "by", -MAX_HORIZON, MAX_HORIZON)?;
        return Ok(Fault::Clock { at, node, by });
    }
    let strike = S::read(&kind, entry, at)?;
    Ok(Fault::Strike { node, strike })
}

/// The one of before, during and after that a kill names.
pub(super) fn when_of(entry: &Json) -> Result<When> {
    let named: Vec<When> = When::ALL
        .into_iter()
        .filter(|w| entry.get(w.word()).is_some())
        .collect();
    match named[..] {
        [when] => Ok(when),
        _ => argument("A kill names one step, with before, during or after"),
    }
}

/// How long a pause is.
pub(super) fn ticks_of(entry: &Json) -> Result<i64> {
    ranged(entry, "ticks", 1, MAX_HORIZON)
}

impl Model for Strike {
    type Log = CodeProofLog;
    const NAME: &'static str = MODEL;
    const SOURCE: &'static str = MODEL_SOURCE;
    const LIMITATIONS: &'static [&'static str] = &LIMITATIONS;
    const FAULTS: &'static [(&'static str, &'static [&'static str])] = &[
        ("kill", &["at", "kind", "node", "before", "during", "after"]),
        ("pause", &["at", "kind", "node", "before", "ticks"]),
    ];

    fn read(kind: &str, entry: &Json, at: i64) -> Result<Strike> {
        if kind == "pause" {
            return Ok(Strike::Pause {
                at,
                before: step_of(entry, "before")?,
                ticks: ticks_of(entry)?,
            });
        }
        let when = when_of(entry)?;
        let step = step_of(entry, when.word())?;
        if when == When::During && !step.is_cut_short() {
            return argument(format!(
                "Nothing of the step {} can be half done; only write-lock and write-entry can",
                step.word()
            ));
        }
        if when == When::After && step == Step::Exit {
            return argument("After its exit a writer cannot be killed");
        }
        Ok(Strike::Kill { at, when, step })
    }

    fn written(&self) -> (i64, &'static str, Vec<(&'static str, Json)>) {
        match *self {
            Strike::Kill { at, when, step } => {
                (at, "kill", vec![(when.word(), Json::str(step.word()))])
            }
            Strike::Pause { at, before, ticks } => (
                at,
                "pause",
                vec![
                    ("before", Json::str(before.word())),
                    ("ticks", Json::int(ticks)),
                ],
            ),
        }
    }

    fn writers(
        scenario: &LogScenario,
    ) -> impl FnMut(NodeId) -> Box<dyn NodeBehavior<CodeProofLog>> + '_ {
        let host = Rc::new(RefCell::new(Host::default()));
        move |id| {
            let own = scenario.strikes().filter(|(node, _)| *node == id);
            Box::new(Writer::new(
                Rc::clone(&host),
                scenario.lock_wait,
                scenario.jitter,
                own.map(|(_, strike)| strike).collect(),
            ))
        }
    }

    fn check(trace: &[TraceEvent<CodeProofLog>], scenario: &LogScenario) -> Checked {
        check::check(trace, scenario.strikes().count())
    }

    fn outcome(trace: &[TraceEvent<CodeProofLog>], commands: usize) -> String {
        super::outcome::outcome(trace, commands)
    }
}

fn work_json(work: &Work) -> Json {
    let record = |first: (&'static str, &'static str), record: &Record| {
        let mut fields = vec![(first.0.to_string(), Json::str(first.1))];
        if let Some(key) = &record.key {
            fields.push(("key".into(), Json::str(key)));
        }
        if let Some((layer, serial)) = &record.layer {
            fields.push(("layer".into(), Json::str(layer)));
            fields.push(("serial".into(), Json::int(*serial)));
        }
        Json::Object(fields)
    };
    let (key, value) = match &work.line {
        Command::Append(r) => ("append", record(("kind", r.kind.word()), r)),
        Command::Gate(verdict, r) => ("gate", record(("verdict", verdict.word()), r)),
        Command::Verify => ("verify", Json::Object(Vec::new())),
    };
    Json::object([
        ("at", Json::int(work.at)),
        ("node", Json::str(work.node.to_string())),
        (key, value),
    ])
}

fn fault_json<S: Model>(fault: &Fault<S>) -> Json {
    let (at, kind, node, own) = match *fault {
        Fault::Clock { at, node, by } => (at, "clock", node, vec![("by", Json::int(by))]),
        Fault::Strike { node, strike } => {
            let (at, kind, own) = strike.written();
            (at, kind, node, own)
        }
    };
    let mut fields = vec![
        ("at", Json::int(at)),
        ("kind", Json::str(kind)),
        ("node", Json::str(node.to_string())),
    ];
    fields.extend(own);
    Json::Object(fields.into_iter().map(|(k, v)| (k.into(), v)).collect())
}

/// One run: its network with the trace, and what was made of it.
pub struct LogRun<P: Protocol = CodeProofLog> {
    pub network: SimulatedNetwork<P>,
    pub trace_lines: usize,
    pub trace_sha256: String,
    pub report: InvariantReport,
}

pub fn run<S: Model>(scenario: &LogScenario<S>) -> Result<LogRun<S::Log>> {
    let topology = Topology::full_mesh(scenario.writers as i32, 1)?;
    // The seed draws each step's extra ticks, from the writer's own stream; no message is ever sent.
    let conditions = NetworkConditions::seeded(scenario.seed, 0, 0)?;
    let mut network = SimulatedNetwork::new(topology.clone(), S::writers(scenario), conditions);
    network.start()?;
    for fault in &scenario.faults {
        if let Fault::Clock { at, node, by } = *fault {
            network.schedule_input(SimTime::new(at)?, node, Body::Clock { by })?;
        }
    }
    for (i, work) in scenario.workload.iter().enumerate() {
        network.schedule_input(
            SimTime::new(work.at)?,
            work.node,
            Body::Run {
                command: i as u64 + 1,
                line: work.line.clone(),
            },
        )?;
    }
    let events = network.run_until(SimTime::new(scenario.horizon)?, EVENT_BUDGET)?;
    let mut lines = vec![trace_format::header(
        &scenario.scenario,
        &topology,
        &conditions,
    )];
    lines.extend(network.trace().iter().map(trace_format::line));
    lines.push(trace_format::footer(&network, "horizon", events));
    let trace_sha256 = sha256::hex_digest((lines.join("\n") + "\n").as_bytes());
    let checked = S::check(network.trace(), scenario);
    let report = InvariantReport::from_checks(
        &scenario.name,
        S::NAME,
        &scenario.scenario,
        scenario.seed,
        &trace_sha256,
        checked.checks,
        ModelExtra {
            model_source: S::SOURCE.to_string(),
            limitations: S::LIMITATIONS.to_vec(),
            measurements: checked.measurements,
        },
    );
    Ok(LogRun {
        network,
        trace_lines: lines.len(),
        trace_sha256,
        report,
    })
}

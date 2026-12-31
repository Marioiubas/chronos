//! A `chronos-scenario/1` file for the Constellation model (ADR-0075): its values, checked and with their defaults; the
//! host it builds; and the run's trace, checks, and report. File I/O stays in `app`.

use super::check;
use super::device::Kind;
use super::graph::{Graph, Operation};
use super::program::Host;
use super::task::Step;
use super::{Command, Device, Execution, File, Order, Trouble, Version};
use crate::core::{NodeId, SimTime};
use crate::digest::sha256;
use crate::error::{argument, Result};
use crate::evidence::Json;
use crate::network::{trace_format, NetworkConditions, NodeBehavior, SimulatedNetwork, Topology};
use crate::scenario::fields::{at_of, int, only_keys, ranged, text};
use crate::scenario::report::{InvariantReport, ModelExtra};
use crate::scenario::SCHEMA;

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
pub const DEFAULT_HORIZON: i64 = 5000;
pub const DEFAULT_DEVICES: i64 = 2;
/// `max_recoveries` of the source.
pub const DEFAULT_RECOVERIES: i64 = 2;
const MAX_DEVICES: i64 = 3;
const MAX_RECOVERIES: i64 = 10;
const MAX_OPERATIONS: usize = 20;
const MAX_FROM: usize = 8;
const MAX_HORIZON: i64 = 100_000;
const MAX_JITTER: i64 = 1000;
const MAX_COUNT: i64 = 1000;
const EVENT_BUDGET: i64 = 5_000_000;

pub const LIMITATIONS: [&str; 10] = [
    "One finite seeded run of a simulation: evidence about this run, not a proof for all runs.",
    "The model is a reading of Constellation's source at one commit, not its code; a failure here is a reason to read and test the real code, not a finding about it.",
    "A device here is a list of memory and a queue. Nothing here says how a real GPU or its driver behaves, before or after a fault.",
    "A tick is one step. Ticks give an order; they are no lengths of time, and nothing here says how fast or how likely anything is.",
    "The placement is given in the file. Costs, planning, admission and calibration are not modeled, nor the arithmetic: a tensor's value is the list of what it was made from. All tensors have one size. That an infinite value makes all that is made from it infinite is a rule of this model.",
    "Operations are submitted in the order of the file, also after a fault, where the real planner may choose another order. Of the real report, only the faults and what is done again are modeled, not its counters and plans.",
    "Not modeled: errors that are neither too little memory nor a device's fault, several threads on one runtime, a copy that never returns, and calculations that are slower than the time a wait allows without hanging.",
    "A task is killed only between its steps. A kill during its run has the effect of one right before its next step, because the run touches no file. Losing power is not modeled.",
    "No check looks at these: a copy of what a failed calculation left behind, unless the result is wrong; a device that a report names twice; and a report that is missing when an output is infinite.",
    "A not_exercised check had nothing to examine in this run; it is not a pass. A hypothesis is reported but does not decide the verdict.",
];

/// What a fault strikes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// The device answers this call with an error, or its calculation fails.
    Device {
        device: Device,
        call: Kind,
        trouble: Trouble,
    },
    /// A calculation of the device does not end, or not before so many waits have run out of time.
    Hang { device: Device, waits: Option<i64> },
    /// The disk is full when a task writes this file.
    Full { file: File },
    /// The task's process is killed right before this step.
    Kill { before: Step },
}

/// A fault names what it strikes, and nothing is left to the time. If two name the same call, the first in the file
/// strikes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fault {
    /// What it names is counted from the first command of this tick or later.
    pub at: i64,
    pub what: What,
    /// The first one that it strikes, from 0.
    pub number: i64,
    /// How many it strikes one after the other; all later ones without a number.
    pub times: Option<i64>,
}

impl Fault {
    pub fn strikes_at(&self, seen: i64) -> bool {
        seen >= self.number && self.times.is_none_or(|times| seen < self.number + times)
    }
}

/// A command with its tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    pub at: i64,
    pub line: Command,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecScenario {
    pub name: String,
    pub scenario: String,
    pub version: Version,
    pub seed: i64,
    pub jitter: i64,
    pub devices: i64,
    pub recoveries: i64,
    pub graph: Graph,
    pub horizon: i64,
    pub workload: Vec<Work>,
    pub faults: Vec<Fault>,
    pub description: Option<String>,
}

fn or(json: &Json, key: &str, low: i64, high: i64, default: i64) -> Result<i64> {
    match json.get(key) {
        None => Ok(default),
        Some(_) => ranged(json, key, low, high),
    }
}

fn list<'a>(json: &'a Json, key: &str) -> Result<&'a [Json]> {
    match json.get(key) {
        None => Ok(&[]),
        Some(Json::Array(entries)) => Ok(entries),
        Some(_) => argument(format!("{key} must be an array")),
    }
}

impl ExecScenario {
    pub fn from_json(json: &Json) -> Result<ExecScenario> {
        only_keys(json, &KEYS, "scenario")?;
        let schema = text(json, "schema")?;
        if schema != SCHEMA {
            return argument(format!("Expected the schema {SCHEMA} but got {schema}"));
        }
        let model = text(json, "model")?;
        let Some(version) = Version::named(&model) else {
            return argument(format!(
                "Expected one of the models {} but got {model}",
                Version::ALL.map(Version::model).join(", ")
            ));
        };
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
            return argument("The host sends no messages: loss must be 0");
        }
        let Some(cluster) = json.get("cluster") else {
            return argument("Missing the key cluster");
        };
        only_keys(
            cluster,
            &["devices", "recoveries", "operations", "outputs"],
            "cluster",
        )?;
        let devices = or(cluster, "devices", 2, MAX_DEVICES, DEFAULT_DEVICES)?;
        let recoveries = or(cluster, "recoveries", 0, MAX_RECOVERIES, DEFAULT_RECOVERIES)?;
        let graph = graph(cluster, devices)?;
        let horizon = or(json, "horizon", 1, MAX_HORIZON, DEFAULT_HORIZON)?;
        let workload: Vec<Work> = list(json, "workload")?
            .iter()
            .map(|entry| work(entry, horizon, devices))
            .collect::<Result<_>>()?;
        if workload.is_empty() {
            return argument("A scenario has at least one command");
        }
        let is_task = |w: &Work| matches!(w.line, Command::Task { .. });
        if workload.iter().any(is_task) && !workload.iter().all(is_task) {
            return argument(
                "A task is a process of its own: a scenario has tasks, or runs and restores",
            );
        }
        let faults: Vec<Fault> = list(json, "faults")?
            .iter()
            .map(|entry| fault(entry, horizon, devices, version))
            .collect::<Result<_>>()?;
        let of_a_task = |f: &Fault| matches!(f.what, What::Full { .. } | What::Kill { .. });
        if !workload.iter().any(is_task) && faults.iter().any(of_a_task) {
            return argument("full and kill strike a task, and the scenario has none");
        }
        // A fault counts from the first command that the file gives its tick or a later one.
        let last = workload.iter().map(|w| w.at).max();
        if faults.iter().any(|f| Some(f.at) > last) {
            return argument("A fault after the last command strikes nothing");
        }
        let description = match json.get("description") {
            None | Some(Json::Null) => None,
            Some(Json::Str(text)) => Some(text.clone()),
            Some(_) => return argument("description must be text or null"),
        };
        Ok(ExecScenario {
            name,
            scenario,
            version,
            seed,
            jitter,
            devices,
            recoveries,
            graph,
            horizon,
            workload,
            faults,
            description,
        })
    }

    /// Every value, defaults included, in a fixed order.
    pub fn resolved(&self) -> Json {
        let graph = &self.graph;
        let name = |t: &usize| Json::str(&graph.tensors[*t]);
        let operation = |o: &Operation| {
            let mut fields = vec![
                ("makes", name(&o.makes)),
                ("from", Json::Array(o.from.iter().map(name).collect())),
                ("on", devices_json(&o.on)),
            ];
            if o.infinite {
                fields.push(("infinite", Json::Bool(true)));
            }
            object(fields)
        };
        let cluster = Json::object([
            ("devices", Json::int(self.devices)),
            ("recoveries", Json::int(self.recoveries)),
            (
                "operations",
                Json::Array(graph.operations.iter().map(operation).collect()),
            ),
            (
                "outputs",
                Json::Array(graph.returns.iter().map(name).collect()),
            ),
        ]);
        Json::object([
            ("schema", Json::str(SCHEMA)),
            ("name", Json::str(&self.name)),
            ("model", Json::str(self.version.model())),
            ("scenario", Json::str(&self.scenario)),
            ("seed", Json::int(self.seed)),
            (
                "conditions",
                Json::object([("jitter", Json::int(self.jitter)), ("loss", Json::int(0))]),
            ),
            ("cluster", cluster),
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
}

fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(k, v)| (k.into(), v)).collect())
}

fn devices_json(devices: &[Device]) -> Json {
    Json::Array(devices.iter().map(|d| Json::str(d.to_string())).collect())
}

fn texts(json: &Json, key: &str) -> Result<Vec<String>> {
    let text = |entry: &Json| match entry {
        Json::Str(text) => Ok(text.clone()),
        _ => argument(format!("{key} is an array of texts")),
    };
    list(json, key)?.iter().map(text).collect()
}

/// The name of a tensor.
fn tensor(name: &str) -> Result<&str> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric()) {
        return argument(format!(
            "A tensor's name is one word of letters and digits: {name:?}"
        ));
    }
    Ok(name)
}

fn graph(cluster: &Json, devices: i64) -> Result<Graph> {
    let entries = list(cluster, "operations")?;
    if entries.is_empty() || entries.len() > MAX_OPERATIONS {
        return argument(format!("A graph has 1 to {MAX_OPERATIONS} operations"));
    }
    let mut made = Vec::new();
    let mut inputs: Vec<String> = Vec::new();
    for entry in entries {
        only_keys(entry, &["makes", "from", "on", "infinite"], "operation")?;
        let from = texts(entry, "from")?;
        if from.is_empty() || from.len() > MAX_FROM {
            return argument(format!("An operation is made from 1 to {MAX_FROM} tensors"));
        }
        for name in &from {
            tensor(name)?;
            if !made.contains(name) && !inputs.contains(name) {
                inputs.push(name.clone());
            }
        }
        let makes = text(entry, "makes")?;
        tensor(&makes)?;
        // This finds a tensor that is used before it is made too, because it counts as an input then.
        if made.contains(&makes) || inputs.contains(&makes) {
            return argument(format!(
                "{makes} is there already when an operation makes it"
            ));
        }
        made.push(makes);
    }
    let count = inputs.len();
    let tensors: Vec<String> = inputs.into_iter().chain(made).collect();
    let place = |name: &String| tensors.iter().position(|t| t == name);
    let mut operations = Vec::new();
    for (i, entry) in entries.iter().enumerate() {
        let mut on = devices_of(entry, "on", devices)?;
        let others = all(devices).filter(|d| !on.contains(d)).collect::<Vec<_>>();
        on.extend(others);
        operations.push(Operation {
            makes: count + i,
            from: texts(entry, "from")?.iter().filter_map(place).collect(),
            on,
            infinite: flag(entry, "infinite")?.unwrap_or(false),
        });
    }
    let mut returns = Vec::new();
    for name in texts(cluster, "outputs")? {
        match place(&name).filter(|t| *t >= count && !returns.contains(t)) {
            Some(tensor) => returns.push(tensor),
            None => {
                return argument(format!(
                    "An output is made by an operation and named once: {name}"
                ))
            }
        }
    }
    if returns.is_empty() {
        return argument("A graph has at least one output");
    }
    Ok(Graph {
        tensors,
        inputs: count,
        operations,
        returns,
    })
}

fn all(devices: i64) -> impl Iterator<Item = Device> {
    (0..devices as u32).map(Device)
}

fn flag(json: &Json, key: &str) -> Result<Option<bool>> {
    match json.get(key) {
        None => Ok(None),
        Some(Json::Bool(value)) => Ok(Some(*value)),
        Some(_) => argument(format!("{key} must be true or false")),
    }
}

fn device(name: &str, devices: i64) -> Result<Device> {
    match all(devices).find(|d| d.to_string() == name) {
        Some(device) => Ok(device),
        None => argument(format!(
            "Unknown device {name}; the devices are d0 to d{}",
            devices - 1
        )),
    }
}

/// The devices of a list, each once.
fn devices_of(json: &Json, key: &str, devices: i64) -> Result<Vec<Device>> {
    let mut out = Vec::new();
    for name in texts(json, key)? {
        let device = device(&name, devices)?;
        if out.contains(&device) {
            return argument(format!("{key} names {device} twice"));
        }
        out.push(device);
    }
    Ok(out)
}

/// The devices that a run may use; all of them if the entry does not say.
fn allowed(json: &Json, devices: i64) -> Result<Vec<Device>> {
    if json.get("devices").is_none() {
        return Ok(all(devices).collect());
    }
    let mut allowed = devices_of(json, "devices", devices)?;
    allowed.sort();
    match allowed.is_empty() {
        true => argument("A run may use at least one device"),
        false => Ok(allowed),
    }
}

fn work(entry: &Json, horizon: i64, devices: i64) -> Result<Work> {
    only_keys(entry, &["at", "node", "run", "restore", "task"], "workload")?;
    let at = at_of(entry, horizon)?;
    let node = text(entry, "node")?;
    if node != "n1" {
        return argument(format!("Unknown node {node}; the host is n1"));
    }
    let line = match (entry.get("run"), entry.get("restore"), entry.get("task")) {
        (Some(run), None, None) => {
            only_keys(run, &["devices"], "run")?;
            Command::Run {
                devices: allowed(run, devices)?,
            }
        }
        (None, Some(restore), None) => {
            only_keys(restore, &["device"], "restore")?;
            Command::Restore {
                device: device(&text(restore, "device")?, devices)?,
            }
        }
        (None, None, Some(task)) => {
            only_keys(task, &["devices", "ready"], "task")?;
            Command::Task {
                devices: allowed(task, devices)?,
                ready: flag(task, "ready")?.unwrap_or(true),
            }
        }
        _ => return argument("A workload entry has one of run, restore and task"),
    };
    Ok(Work { at, line })
}

fn fault(entry: &Json, horizon: i64, devices: i64, version: Version) -> Result<Fault> {
    let kind = text(entry, "kind")?;
    let trouble = Trouble::ALL.into_iter().find(|t| t.word() == kind);
    let own: &[&str] = match kind.as_str() {
        _ if trouble.is_some() => &["device", "call", "times", "stays"],
        "hang" => &["device", "waits", "times", "stays"],
        "full" => &["file", "times", "stays"],
        "kill" => &["before"],
        _ => {
            return argument(format!(
                "Unknown fault {kind}; the faults are out-of-memory, device-error, timeout, hang, full, kill"
            ))
        }
    };
    only_keys(entry, &[&["at", "kind", "number"], own].concat(), "fault")?;
    let at = at_of(entry, horizon)?;
    let on = || device(&text(entry, "device")?, devices);
    let what = match (trouble, kind.as_str()) {
        (Some(trouble), _) => {
            let call = one_of(entry, "call", &Kind::ALL, Kind::word)?;
            if (call, trouble) == (Kind::Work, Trouble::Timeout) {
                return argument("A calculation that does not end in time is a hang");
            }
            What::Device {
                device: on()?,
                call,
                trouble,
            }
        }
        (None, "hang") => What::Hang {
            device: on()?,
            waits: match entry.get("waits") {
                None => None,
                Some(_) => Some(ranged(entry, "waits", 1, MAX_COUNT)?),
            },
        },
        (None, "full") => What::Full {
            file: one_of(entry, "file", &File::ALL, File::word)?,
        },
        _ => What::Kill {
            before: one_of(entry, "before", &Step::of(version), Step::word)?,
        },
    };
    let stays = flag(entry, "stays")?.unwrap_or(false);
    if stays && entry.get("times").is_some() {
        return argument("A fault has times, or it stays");
    }
    Ok(Fault {
        at,
        what,
        number: or(entry, "number", 0, MAX_COUNT, 0)?,
        times: match stays {
            true => None,
            false => Some(or(entry, "times", 1, MAX_COUNT, 1)?),
        },
    })
}

fn one_of<T: Copy>(entry: &Json, key: &str, items: &[T], word: fn(T) -> &'static str) -> Result<T> {
    let name = text(entry, key)?;
    match items.iter().find(|item| word(**item) == name) {
        Some(item) => Ok(*item),
        None => {
            let words: Vec<&str> = items.iter().map(|item| word(*item)).collect();
            argument(format!(
                "Unknown {key} {name}; it is one of {}",
                words.join(", ")
            ))
        }
    }
}

fn work_json(work: &Work) -> Json {
    let (key, value) = match &work.line {
        Command::Run { devices } => ("run", vec![("devices", devices_json(devices))]),
        Command::Restore { device } => ("restore", vec![("device", Json::str(device.to_string()))]),
        Command::Task { devices, ready } => (
            "task",
            vec![
                ("devices", devices_json(devices)),
                ("ready", Json::Bool(*ready)),
            ],
        ),
    };
    Json::object([
        ("at", Json::int(work.at)),
        ("node", Json::str("n1")),
        (key, object(value)),
    ])
}

fn fault_json(fault: &Fault) -> Json {
    let (kind, more) = match fault.what {
        What::Device {
            device,
            call,
            trouble,
        } => (
            trouble.word(),
            vec![
                ("device", Json::str(device.to_string())),
                ("call", Json::str(call.word())),
            ],
        ),
        What::Hang { device, waits } => {
            let mut more = vec![("device", Json::str(device.to_string()))];
            more.extend(waits.map(|w| ("waits", Json::int(w))));
            ("hang", more)
        }
        What::Full { file } => ("full", vec![("file", Json::str(file.word()))]),
        What::Kill { before } => ("kill", vec![("before", Json::str(before.word()))]),
    };
    let mut fields = vec![("at", Json::int(fault.at)), ("kind", Json::str(kind))];
    fields.extend(more);
    fields.push(("number", Json::int(fault.number)));
    match (fault.what, fault.times) {
        (What::Kill { .. }, _) => {}
        (_, Some(times)) => fields.push(("times", Json::int(times))),
        (_, None) => fields.push(("stays", Json::Bool(true))),
    }
    object(fields)
}

/// One run: its network with the trace, and what was made of it.
pub struct ExecRun {
    pub network: SimulatedNetwork<Execution>,
    pub trace_lines: usize,
    pub trace_sha256: String,
    pub report: InvariantReport,
}

pub fn run(scenario: &ExecScenario) -> Result<ExecRun> {
    let topology = Topology::full_mesh(1, 1)?;
    // The seed draws how long the calculations take and the order in which memory is freed; no message is ever sent.
    let conditions = NetworkConditions::seeded(scenario.seed, 0, 0)?;
    let mut network = SimulatedNetwork::new(
        topology.clone(),
        |_| -> Box<dyn NodeBehavior<Execution>> { Box::new(Host::new(scenario)) },
        conditions,
    );
    network.start()?;
    for (i, work) in scenario.workload.iter().enumerate() {
        let order = Order {
            command: i as u64 + 1,
            line: work.line.clone(),
            at: work.at,
        };
        network.schedule_input(SimTime::new(work.at)?, NodeId::of(1), order)?;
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
    let checked = check::check(network.trace(), scenario);
    let report = InvariantReport::from_checks(
        &scenario.name,
        scenario.version.model(),
        &scenario.scenario,
        scenario.seed,
        &trace_sha256,
        checked.checks,
        ModelExtra {
            model_source: scenario.version.source().to_string(),
            limitations: LIMITATIONS.to_vec(),
            measurements: checked.measurements,
        },
    );
    Ok(ExecRun {
        network,
        trace_lines: lines.len(),
        trace_sha256,
        report,
    })
}

//! A `chronos-scenario/1` file for the NeuralSurgeon model (ADR-0073): its values, checked and with their defaults;
//! the programs it builds; and the run's trace, checks, and report. File I/O stays in `app`.

use super::check;
use super::disk::Disk;
use super::program::{Place, Program, Strike};
use super::{Cause, Command, End, Run, RunRecords, Scheduler, Settings, Step, Version, When};
use crate::core::{NodeId, SimTime};
use crate::digest::sha256;
use crate::error::{argument, Result};
use crate::evidence::Json;
use crate::network::{trace_format, NetworkConditions, NodeBehavior, SimulatedNetwork, Topology};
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
pub const DEFAULT_HORIZON: i64 = 2000;
/// The whole numbers of a cluster, with their smallest value and their default. `every` and `bad_step` have none.
pub const CLUSTER: [(&str, i64, i64); 6] = [
    ("nodes", 1, 1),
    ("steps", 1, 20),
    ("snapshot_every", 0, 5),
    ("keep_snapshots", 1, 3),
    ("flush_every", 1, 5),
    ("queue", 1, 100),
];
pub const DEFAULT_SCHEDULER: &str = "none";
/// ADR-0073: up to two processes that train, two that register, and a reader. A program can do any of it.
const MAX_NODES: i64 = 4;
const MAX_STEPS: i64 = 1000;
const MAX_HORIZON: i64 = 100_000;
const MAX_JITTER: i64 = 1000;
const EVENT_BUDGET: i64 = 5_000_000;

pub const LIMITATIONS: [&str; 8] = [
    "One finite seeded run of a simulation: evidence about this run, not a proof for all runs.",
    "The model is a reading of NeuralSurgeon's source at one commit, not its code; a failure here is a reason to read and test the real code, not a finding about it.",
    "A tick is one step. Ticks give an order; they are no lengths of time, and nothing here says how likely an order is.",
    "The mathematics of training is not modeled: weights are the list of what went into them. The training has one optimizer and at most one scheduler, which steps after it.",
    "A process killed during a write leaves a file that is not whole. Losing power and changed bits are not modeled, nor a disk with room for some files and not for others; an empty file or directory always finds room.",
    "Not modeled: tensors.json, histograms, the black box, watching, surgery other than stop, distributed training, experiments, and writing out after a time instead of a number of steps.",
    "An adapter's directory does not change while it is registered: its digest and its copy are of the same files.",
    "A not_exercised check had nothing to examine in this run; it is not a pass. A hypothesis is reported but does not decide the verdict.",
];

const NOT_MODELED: &str = "Not modeled: tensors.json, ";
const NOT_MODELED_SETTLED: &str = "Not modeled: histograms, the black box, watching, surgery other than stop, distributed training, experiments, and writing out after a time instead of a number of steps.";

/// What else is said of the last two versions.
const LIMITATIONS_SETTLED: [&str; 5] = [
    "A loop calls its scheduler after every step, and not once per epoch. A run has a heartbeat and is analyzed at its end: control=False and analyze=False are not modeled, nor what the command line prints.",
    "Of tensors.json only whether it finds room is modeled.",
    "After an error that follows another forward pass, the real meta.json counts that pass as one more step.",
    "A heartbeat counts as old after 15 ticks, for the 15 seconds in the source. Whether an analysis of a live run finds one is therefore an order that can happen, and says nothing of how often.",
    "Who resumes a training and is warned that a step of the scheduler may be missing goes on without it.",
];

/// What else is said of `afa2700`.
const LIMITATIONS_KEPT: [&str; 3] = [
    "An analysis reads all of its files at one tick. A command that fails has exit status 1, whatever its own is.",
    "After an error that follows another forward pass, the real numbers have a row for that pass too.",
    "A heartbeat is written after each step. The source writes at most one in a second.",
];

/// A command and the program that runs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    pub at: i64,
    pub node: NodeId,
    pub line: Command,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fault {
    pub node: NodeId,
    pub strike: Strike,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunScenario {
    pub name: String,
    pub scenario: String,
    pub seed: i64,
    pub jitter: i64,
    pub nodes: i64,
    pub settings: Settings,
    pub horizon: i64,
    pub workload: Vec<Work>,
    pub faults: Vec<Fault>,
    pub description: Option<String>,
}

/// `high` bounds the value; without the key it is `default`.
fn or(json: &Json, key: &str, low: i64, high: i64, default: i64) -> Result<i64> {
    match json.get(key) {
        None => Ok(default),
        Some(_) => ranged(json, key, low, high),
    }
}

impl RunScenario {
    pub fn from_json(json: &Json) -> Result<RunScenario> {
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
            return argument("The programs send no messages: loss must be 0");
        }
        let empty = Json::Object(Vec::new());
        let (nodes, settings) = cluster(json.get("cluster").unwrap_or(&empty), version)?;
        let horizon = or(json, "horizon", 1, MAX_HORIZON, DEFAULT_HORIZON)?;
        let list = |key: &str| match json.get(key) {
            None => Ok(&[][..]),
            Some(Json::Array(entries)) => Ok(entries.as_slice()),
            Some(_) => argument(format!("{key} must be an array")),
        };
        let workload: Vec<Work> = list("workload")?
            .iter()
            .map(|entry| work(entry, horizon, nodes, settings.steps))
            .collect::<Result<_>>()?;
        let faults = list("faults")?
            .iter()
            .map(|entry| fault(entry, horizon, nodes, version))
            .collect::<Result<_>>()?;
        let description = match json.get("description") {
            None | Some(Json::Null) => None,
            Some(Json::Str(text)) => Some(text.clone()),
            Some(_) => return argument("description must be text or null"),
        };
        Ok(RunScenario {
            name,
            scenario,
            seed,
            jitter,
            nodes,
            settings,
            horizon,
            workload,
            faults,
            description,
        })
    }

    /// Every value, defaults included, in a fixed order.
    pub fn resolved(&self) -> Json {
        let settings = &self.settings;
        let mut cluster = vec![
            ("nodes", Json::int(self.nodes)),
            ("steps", Json::int(settings.steps)),
            ("scheduler", Json::str(settings.scheduler.word())),
        ];
        if let Scheduler::Step { every } = settings.scheduler {
            cluster.push(("every", Json::int(every)));
        }
        cluster.extend([
            ("snapshot_every", Json::int(settings.snapshot_every)),
            ("keep_snapshots", Json::int(settings.keep_snapshots)),
            ("flush_every", Json::int(settings.flush_every)),
            ("queue", Json::int(settings.queue)),
        ]);
        cluster.extend(settings.bad_step.map(|b| ("bad_step", Json::int(b))));
        Json::object([
            ("schema", Json::str(SCHEMA)),
            ("name", Json::str(&self.name)),
            ("model", Json::str(settings.version.model())),
            ("scenario", Json::str(&self.scenario)),
            ("seed", Json::int(self.seed)),
            (
                "conditions",
                Json::object([("jitter", Json::int(self.jitter)), ("loss", Json::int(0))]),
            ),
            ("cluster", object(cluster)),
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

    /// How many notes the faults leave if each strikes: a full disk that gets room again leaves two.
    fn expected_strikes(&self) -> usize {
        let notes = |f: &Fault| match f.strike {
            Strike::Full { until: Some(_), .. } => 2,
            _ => 1,
        };
        self.faults.iter().map(notes).sum()
    }
}

fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(k, v)| (k.into(), v)).collect())
}

fn cluster(json: &Json, version: Version) -> Result<(i64, Settings)> {
    let mut keys = CLUSTER.map(|(key, ..)| key).to_vec();
    keys.extend(["scheduler", "every", "bad_step"]);
    only_keys(json, &keys, "cluster")?;
    let mut values = [0; CLUSTER.len()];
    for (value, (key, low, default)) in values.iter_mut().zip(CLUSTER) {
        let high = match key {
            "nodes" => MAX_NODES,
            _ => MAX_STEPS,
        };
        *value = or(json, key, low, high, default)?;
    }
    let [nodes, steps, snapshot_every, keep_snapshots, flush_every, queue] = values;
    let word = match json.get("scheduler") {
        None => DEFAULT_SCHEDULER.to_string(),
        Some(_) => text(json, "scheduler")?,
    };
    let scheduler = match word.as_str() {
        "none" => Scheduler::None,
        "cosine" => Scheduler::Cosine,
        "lambda" => Scheduler::Lambda,
        "step" => Scheduler::Step {
            every: ranged(json, "every", 1, MAX_STEPS)?,
        },
        _ => {
            return argument(format!(
                "Unknown scheduler {word}; the schedulers are none, cosine, step, lambda"
            ))
        }
    };
    if word != "step" && json.get("every").is_some() {
        return argument("Only the scheduler step has an every");
    }
    let bad_step = match json.get("bad_step") {
        None => None,
        Some(_) => Some(ranged(json, "bad_step", 0, steps - 1)?),
    };
    let settings = Settings {
        version,
        steps,
        scheduler,
        snapshot_every,
        keep_snapshots,
        flush_every,
        queue,
        bad_step,
    };
    Ok((nodes, settings))
}

fn node_of(entry: &Json, nodes: i64) -> Result<NodeId> {
    let node = text(entry, "node")?;
    match node.strip_prefix('n').and_then(|n| n.parse::<u32>().ok()) {
        Some(n) if (1..=nodes).contains(&i64::from(n)) => Ok(NodeId::of(n)),
        _ => argument(format!("Unknown node {node}; the nodes are n1 to n{nodes}")),
    }
}

/// The name of a run or an adapter: one word.
fn word(json: &Json, key: &str) -> Result<String> {
    let word = text(json, key)?;
    if word.is_empty() || !word.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return argument(format!(
            "{key} is one word of letters, digits and hyphens: {word:?}"
        ));
    }
    Ok(word)
}

fn work(entry: &Json, horizon: i64, nodes: i64, steps: i64) -> Result<Work> {
    const COMMANDS: [&str; 6] = ["train", "resume", "analyze", "hash", "register", "judge"];
    let mut keys = vec!["at", "node"];
    keys.extend(COMMANDS);
    only_keys(entry, &keys, "workload")?;
    let at = at_of(entry, horizon)?;
    let node = node_of(entry, nodes)?;
    let mut given = COMMANDS
        .into_iter()
        .filter_map(|c| entry.get(c).map(|json| (c, json)));
    let (Some((command, json)), None) = (given.next(), given.next()) else {
        return argument(
            "A workload entry has one of train, resume, analyze, hash, register and judge",
        );
    };
    let keys: &[&str] = match command {
        "train" => &["run", "end"],
        "resume" => &["from", "step", "run", "end"],
        "hash" => &["adapter"],
        "register" => &["adapter", "name"],
        _ => &["run"],
    };
    only_keys(json, keys, command)?;
    let line = match command {
        "train" => Command::Train {
            run: word(json, "run")?,
            end: end(json, steps)?,
        },
        "analyze" => Command::Analyze {
            run: word(json, "run")?,
        },
        "resume" => Command::Resume {
            from: word(json, "from")?,
            step: match json.get("step") {
                None => None,
                Some(_) => Some(ranged(json, "step", 0, steps - 1)?),
            },
            run: word(json, "run")?,
            end: end(json, steps)?,
        },
        "hash" => Command::Hash {
            adapter: word(json, "adapter")?,
        },
        "register" => Command::Register {
            adapter: word(json, "adapter")?,
            name: match json.get("name") {
                None => None,
                Some(_) => Some(word(json, "name")?),
            },
        },
        _ => Command::Judge {
            run: word(json, "run")?,
        },
    };
    Ok(Work { at, node, line })
}

/// Where a training loop is left early. After its last step it ends anyway.
fn end(json: &Json, steps: i64) -> Result<Option<End>> {
    let Some(json) = json.get("end") else {
        return Ok(None);
    };
    only_keys(json, &["after", "by"], "end")?;
    let word = text(json, "by")?;
    let Some(by) = Cause::ALL.into_iter().find(|c| c.word() == word) else {
        let words = Cause::ALL.map(Cause::word).join(", ");
        return argument(format!("Unknown end {word}; the ends are {words}"));
    };
    let after = ranged(json, "after", 0, steps - 1)?;
    Ok(Some(End { after, by }))
}

fn place(entry: &Json, key: &str, number: &str, version: Version) -> Result<Place> {
    let name = text(entry, key)?;
    let steps = Step::of(version);
    let Some(step) = steps.iter().copied().find(|s| s.word() == name) else {
        let words: Vec<String> = steps.into_iter().map(Step::word).collect();
        return argument(format!(
            "Unknown step {name}; the steps of {} are {}",
            version.model(),
            words.join(", ")
        ));
    };
    let number = match entry.get(number) {
        None => None,
        Some(_) => Some(ranged(entry, number, 0, MAX_STEPS)?),
    };
    Ok(Place { step, number })
}

fn fault(entry: &Json, horizon: i64, nodes: i64, version: Version) -> Result<Fault> {
    let kind = text(entry, "kind")?;
    let more: &[&str] = match kind.as_str() {
        "kill" => &["before", "after", "number"],
        "pause" => &["before", "number", "ticks"],
        "full" => &["before", "number", "until", "until_number"],
        _ => {
            return argument(format!(
                "Unknown fault {kind}; the faults are kill, pause, full"
            ))
        }
    };
    only_keys(entry, &[&["at", "kind", "node"], more].concat(), "fault")?;
    let at = at_of(entry, horizon)?;
    let node = node_of(entry, nodes)?;
    let strike = match kind.as_str() {
        "kill" => {
            let named = When::ALL.map(|w| entry.get(w.word()).is_some());
            let when = match named {
                [true, false] => When::Before,
                [false, true] => When::After,
                _ => return argument("A kill names one step, with before or after"),
            };
            let place = place(entry, when.word(), "number", version)?;
            if when == When::After && place.step == Step::Exit {
                return argument("After its exit a process cannot be killed");
            }
            Strike::Kill { at, when, place }
        }
        "pause" => Strike::Pause {
            at,
            before: place(entry, "before", "number", version)?,
            ticks: ranged(entry, "ticks", 1, MAX_HORIZON)?,
        },
        _ => {
            if entry.get("until").is_none() && entry.get("until_number").is_some() {
                return argument("until_number needs an until");
            }
            Strike::Full {
                at,
                before: place(entry, "before", "number", version)?,
                until: match entry.get("until") {
                    None => None,
                    Some(_) => Some(place(entry, "until", "until_number", version)?),
                },
            }
        }
    };
    Ok(Fault { node, strike })
}

fn work_json(work: &Work) -> Json {
    let (key, value) = match &work.line {
        Command::Train { run, end } => {
            let mut fields = vec![("run", Json::str(run))];
            fields.extend(end.map(end_json));
            ("train", fields)
        }
        Command::Analyze { run } => ("analyze", vec![("run", Json::str(run))]),
        Command::Resume {
            from,
            step,
            run,
            end,
        } => {
            let mut fields = vec![("from", Json::str(from))];
            fields.extend(step.map(|s| ("step", Json::int(s))));
            fields.push(("run", Json::str(run)));
            fields.extend(end.map(end_json));
            ("resume", fields)
        }
        Command::Hash { adapter } => ("hash", vec![("adapter", Json::str(adapter))]),
        Command::Register { adapter, name } => {
            let mut fields = vec![("adapter", Json::str(adapter))];
            fields.extend(name.as_ref().map(|name| ("name", Json::str(name))));
            ("register", fields)
        }
        Command::Judge { run } => ("judge", vec![("run", Json::str(run))]),
    };
    Json::object([
        ("at", Json::int(work.at)),
        ("node", Json::str(work.node.to_string())),
        (key, object(value)),
    ])
}

fn end_json(end: End) -> (&'static str, Json) {
    let fields = [
        ("after", Json::int(end.after)),
        ("by", Json::str(end.by.word())),
    ];
    ("end", Json::object(fields))
}

fn fault_json(fault: &Fault) -> Json {
    let (at, kind, more) = match fault.strike {
        Strike::Kill { at, when, place } => (at, "kill", named(when.word(), "number", place)),
        Strike::Pause { at, before, ticks } => {
            let mut more = named("before", "number", before);
            more.push(("ticks", Json::int(ticks)));
            (at, "pause", more)
        }
        Strike::Full { at, before, until } => {
            let mut more = named("before", "number", before);
            more.extend(
                until
                    .into_iter()
                    .flat_map(|until| named("until", "until_number", until)),
            );
            (at, "full", more)
        }
    };
    let mut fields = vec![
        ("at", Json::int(at)),
        ("kind", Json::str(kind)),
        ("node", Json::str(fault.node.to_string())),
    ];
    fields.extend(more);
    object(fields)
}

fn named(key: &'static str, number_key: &'static str, place: Place) -> Vec<(&'static str, Json)> {
    let mut fields = vec![(key, Json::str(place.step.word()))];
    fields.extend(place.number.map(|n| (number_key, Json::int(n))));
    fields
}

/// One run: its network with the trace, and what was made of it.
pub struct RecordRun {
    pub network: SimulatedNetwork<RunRecords>,
    pub trace_lines: usize,
    pub trace_sha256: String,
    pub report: InvariantReport,
}

pub fn run(scenario: &RunScenario) -> Result<RecordRun> {
    let topology = Topology::full_mesh(scenario.nodes as i32, 1)?;
    // The seed draws each step's extra ticks, from the program's own stream; no message is ever sent.
    let conditions = NetworkConditions::seeded(scenario.seed, 0, 0)?;
    let disk = Rc::new(RefCell::new(Disk::default()));
    let mut network = SimulatedNetwork::new(
        topology.clone(),
        |id| -> Box<dyn NodeBehavior<RunRecords>> {
            let own = scenario.faults.iter().filter(|f| f.node == id);
            Box::new(Program::new(
                Rc::clone(&disk),
                scenario.settings.clone(),
                scenario.jitter,
                own.map(|f| f.strike),
            ))
        },
        conditions,
    );
    network.start()?;
    for (i, work) in scenario.workload.iter().enumerate() {
        let command = i as u64 + 1;
        let line = work.line.clone();
        network.schedule_input(SimTime::new(work.at)?, work.node, Run { command, line })?;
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
    let checked = check::check(
        network.trace(),
        &scenario.settings,
        scenario.expected_strikes(),
    );
    let version = scenario.settings.version;
    let mut limitations = LIMITATIONS.to_vec();
    if version.settled() {
        limitations.retain(|text| !text.starts_with(NOT_MODELED));
        limitations.push(NOT_MODELED_SETTLED);
        limitations.extend(LIMITATIONS_SETTLED);
        limitations.extend(LIMITATIONS_KEPT.iter().filter(|_| version.kept()));
    }
    let report = InvariantReport::from_checks(
        &scenario.name,
        version.model(),
        &scenario.scenario,
        scenario.seed,
        &trace_sha256,
        checked.checks,
        ModelExtra {
            model_source: version.source().to_string(),
            limitations,
            measurements: checked.measurements,
        },
    );
    Ok(RecordRun {
        network,
        trace_lines: lines.len(),
        trace_sha256,
        report,
    })
}
